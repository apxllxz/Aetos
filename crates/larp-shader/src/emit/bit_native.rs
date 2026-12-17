//! Native DXIL integer operations behind `LARP_NATIVE_BIT_OPS=1`.
//!
//! These replace arithmetic expansions that the host optimizer does not
//! reliably fold into the RDNA instructions the console executes directly:
//! bitfield extract, masked byte SAD, integer min/max/median, and the high
//! dword of a 32x32 multiply. The flag defaults off so each family can be
//! enabled and validated independently.

use super::super::bitcode::{Attr, Bin, V, pred};
use super::super::shader::flags;
use super::Lower;

impl Lower<'_> {
    /// DXIL `Ibfe` (51) / `Ubfe` (52):
    /// `dx.op.tertiary.i32(op, width, offset, value)`.
    ///
    /// `width_lt32` promises that the width has already been reduced to five
    /// bits. Otherwise the operator's width may run past bit 31, where the
    /// console takes the remaining bits by a plain shift. DXIL's field
    /// operator only accepts 0..32, so preserve that case explicitly.
    pub(super) fn bfe_native(
        &mut self,
        a: V,
        off: V,
        width: V,
        signed: bool,
        width_lt32: bool,
    ) -> V {
        let c = self.cur;
        let i32t = self.s.t.i32;
        let op = if signed { 51 } else { 52 };
        let res = self.s.op(
            c,
            "tertiary.i32",
            Attr::ReadNone,
            i32t,
            op,
            &[width, off, a],
        );
        if width_lt32 {
            return res;
        }
        let k31 = self.s.m.i32(31);
        let k32 = self.s.m.i32(32);
        let off5 = self.s.m.bin(c, Bin::And, off, k31);
        let shift = if signed { Bin::AShr } else { Bin::LShr };
        let full_val = self.s.m.bin(c, shift, a, off5);
        let full = self.s.m.cmp(c, pred::IUGE, width, k32);
        self.s.m.select(c, full, full_val, res)
    }

    /// DXIL `Msad` (50): `dx.op.tertiary.i32(50, ref, src, accum)`.
    /// The reference operand masks bytes; `b` is `src1` of `v_msad_u8`.
    pub(super) fn msad_native(&mut self, a: V, b: V, d: V) -> V {
        let c = self.cur;
        let i32t = self.s.t.i32;
        self.s.flags |= flags::SHADER_EXTENSIONS_11_1;
        self.s
            .op(c, "tertiary.i32", Attr::ReadNone, i32t, 50, &[b, a, d])
    }

    /// DXIL `IMax` (37) / `IMin` (38) / `UMax` (39) / `UMin` (40).
    pub(super) fn minmax_i32_native(&mut self, name: &str, a: V, b: V) -> V {
        let c = self.cur;
        let i32t = self.s.t.i32;
        let op = match name {
            "v_max_i32" => 37,
            "v_min_i32" => 38,
            "v_max_u32" => 39,
            _ => 40,
        };
        self.s
            .op(c, "binary.i32", Attr::ReadNone, i32t, op, &[a, b])
    }

    /// Native three-operand integer min/max/median through DXIL min/max.
    pub(super) fn minmax3_i32_native(&mut self, name: &str, a: V, b: V, d: V) -> V {
        let c = self.cur;
        let i32t = self.s.t.i32;
        let (min_op, max_op) = if name.ends_with("i32") {
            (38, 37)
        } else {
            (40, 39)
        };
        let mut op2 = |op, x, y| {
            self.s
                .op(c, "binary.i32", Attr::ReadNone, i32t, op, &[x, y])
        };
        match &name[2..6] {
            "min3" => {
                let t = op2(min_op, a, b);
                op2(min_op, t, d)
            }
            "max3" => {
                let t = op2(max_op, a, b);
                op2(max_op, t, d)
            }
            _ => {
                let lo = op2(min_op, a, b);
                let hi = op2(max_op, a, b);
                let t = op2(min_op, hi, d);
                op2(max_op, lo, t)
            }
        }
    }

    /// High dword of a 32x32 product via `dx.op.binaryWithTwoOuts.i32`
    /// (`IMul` 41 / `UMul` 42), without promoting to 64-bit integers.
    /// Field 0 of `%dx.types.twoi32` is the high dword.
    pub(super) fn mul_hi_native(&mut self, a: V, b: V, signed: bool) -> V {
        let c = self.cur;
        let i32t = self.s.t.i32;
        let two = self.s.m.named_struct("dx.types.twoi32", vec![i32t, i32t]);
        let op = if signed { 41 } else { 42 };
        let res = self
            .s
            .op(c, "binaryWithTwoOuts.i32", Attr::ReadNone, two, op, &[a, b]);
        self.s.m.extract(c, res, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{TEST_NATIVE_BIT_OPS, container, emit};
    use crate::dxbc::{Container, FourCC};
    use crate::native::{
        ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
    };
    use crate::{io, ir, resource, structure};

    const S_ENDPGM: u32 = 0xBF81_0000;

    struct Guard(Option<bool>);
    impl Guard {
        fn set(on: bool) -> Self {
            Self(TEST_NATIVE_BIT_OPS.with(|v| v.replace(Some(on))))
        }
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            TEST_NATIVE_BIT_OPS.with(|v| v.set(self.0));
        }
    }

    fn vgpr(n: u32) -> u32 {
        256 + n
    }

    fn vop3(op: u32, vdst: u32, src0: u32, src1: u32, src2: u32) -> [u32; 2] {
        [
            0xD400_0000 | (op << 16) | (vdst & 0xFF),
            (src0 & 0x1FF) | ((src1 & 0x1FF) << 9) | ((src2 & 0x1FF) << 18),
        ]
    }

    /// Minimal compute shader: moves s0..s3 to v0..v3, runs `body`, stores
    /// v0 to a UAV. The move instructions give each family distinct inputs.
    fn emit_cs(body: &[u32]) -> Vec<u8> {
        let mut words = vec![
            0xBE85_0380,
            0x3D << 26 | 0x02 << 18 | 8 << 6 | 2,
            125 << 25,
            0x7E00_0200,
            0x7E02_0201,
            0x7E04_0202,
            0x7E06_0203,
        ];
        words.extend_from_slice(body);
        words.extend_from_slice(&[0x38 << 26 | 0x1C << 18, 0x80 << 24 | 2 << 16, S_ENDPGM]);
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 16,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
            ],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 4,
                slot: 1,
            }],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 5 << 1,
                threads: [1, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let bytes = container::build(&[]);
        let c = Container::parse(&bytes).unwrap();
        let p = ir::build(&native.patched_code(), native.wave64, native.vgprs).unwrap();
        let st = structure::structure(&p).unwrap();
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
        let io = io::raise(&p, &native).unwrap();
        emit(&c, &native, &p, &st, &io, &res).expect("emit cs").dxil
    }

    fn sfi0(dxil: &[u8]) -> u64 {
        let c = Container::parse(dxil).expect("parse DXIL");
        let part = c.part(FourCC::SFI0).expect("SFI0 part");
        u64::from_le_bytes(part.data[..8].try_into().unwrap())
    }

    fn validate_dxil(dxil: &[u8]) -> bool {
        #[cfg(windows)]
        {
            if let Ok(mut v) = crate::emit::validator::Validator::load(
                crate::emit::validator::Validator::default_path().as_deref(),
            ) {
                v.validate(&mut dxil.to_vec())
                    .unwrap_or_else(|e| panic!("DXIL validation failed: {e}"));
                return true;
            }
        }
        eprintln!("dxil.dll validator not installed; structural checks only");
        false
    }

    fn both(body: &[u32]) -> (Vec<u8>, Vec<u8>) {
        let off = {
            let _g = Guard::set(false);
            emit_cs(body)
        };
        let on = {
            let _g = Guard::set(true);
            emit_cs(body)
        };
        validate_dxil(&off);
        validate_dxil(&on);
        if let Ok(dir) = std::env::var("LARP_DUMP_DXIL_DIR") {
            let n = std::sync::atomic::AtomicUsize::fetch_add(
                &DUMP_INDEX,
                1,
                std::sync::atomic::Ordering::Relaxed,
            );
            let _ = std::fs::write(
                std::path::Path::new(&dir).join(format!("{n}-off.dxil")),
                &off,
            );
            let _ = std::fs::write(std::path::Path::new(&dir).join(format!("{n}-on.dxil")), &on);
        }
        (off, on)
    }

    static DUMP_INDEX: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[test]
    fn native_bit_fields_emit_smaller_code() {
        let mut body = Vec::new();
        // v_bfe_u32 (0x148), v_bfe_i32 (0x149), and two dynamic-width ops.
        body.extend_from_slice(&vop3(0x148, 0, vgpr(0), vgpr(1), vgpr(2)));
        body.extend_from_slice(&vop3(0x149, 0, vgpr(0), vgpr(1), vgpr(2)));
        body.extend_from_slice(&vop3(0x148, 0, vgpr(0), vgpr(2), vgpr(1)));
        body.extend_from_slice(&vop3(0x149, 0, vgpr(0), vgpr(1), vgpr(2)));
        // s_bfe_u32 with literal offset 4 / width 8, and s_bfe_i32 from s1.
        body.push((0b10 << 30) | (0x26 << 23) | (2 << 16) | (255 << 8) | 0);
        body.push(0x0008_0004);
        body.push((0b10 << 30) | (0x27 << 23) | (3 << 16) | (1 << 8) | 2);
        body.push(0x3600_0003);
        let (off, on) = both(&body);
        assert!(
            on.len() < off.len(),
            "native bfe should emit smaller DXIL ({} vs {})",
            on.len(),
            off.len()
        );
    }

    #[test]
    fn native_msad_u8_needs_the_extension_flag_only_when_live() {
        // v_msad_u8 v0, v0, v1, v2 (VOP3 0x171)
        let body = vop3(0x171, 0, vgpr(0), vgpr(1), vgpr(2));
        let (off, on) = both(&body);
        assert_eq!(sfi0(&off) & 0x40, 0);
        assert_ne!(sfi0(&on) & 0x40, 0);
        assert!(
            on.len() < off.len(),
            "native msad should emit smaller DXIL ({} vs {})",
            on.len(),
            off.len()
        );
        // Removing the sole Msad must also remove the feature declaration.
        // The emitted DXIL is already optimized, so just prove the flag is
        // tied to live use: a non-Msad shader emitted with native ops on.
        let (_, add) = {
            let g = Guard::set(true);
            let dx = emit_cs(&[0x3600_0003]); // v_or_b32 v0, s3, v0
            drop(g);
            (Vec::<u8>::new(), dx)
        };
        assert_eq!(sfi0(&add) & 0x40, 0);
    }

    #[test]
    fn native_integer_minmax_median_validate() {
        let mut body = Vec::new();
        // v_max_i32 (0x112), v_min_i32 (0x111), v_max_u32 (0x114), v_min_u32 (0x113).
        body.extend_from_slice(&vop3(0x112, 0, vgpr(0), vgpr(1), 0));
        body.extend_from_slice(&vop3(0x111, 0, vgpr(0), vgpr(2), 0));
        body.extend_from_slice(&vop3(0x114, 0, vgpr(0), vgpr(1), 0));
        body.extend_from_slice(&vop3(0x113, 0, vgpr(0), vgpr(3), 0));
        // v_min3_i32, v_max3_i32, v_min3_u32, v_max3_u32, v_med3_i32, v_med3_u32.
        for op in [0x152, 0x153, 0x155, 0x156, 0x158, 0x159] {
            body.extend_from_slice(&vop3(op, 0, vgpr(0), vgpr(1), vgpr(2)));
        }
        let (_off, _on) = both(&body);
        // Binary min/max already lowers to compare+select which DXC can fold.
        // The intended gain here is the 3-input selections, so size is not a
        // correctness predicate for this mixed instruction set.
    }

    #[test]
    fn native_mul_hi_does_not_declare_int64() {
        let mut body = Vec::new();
        // v_mul_hi_u32, v_mul_hi_i32, s_mul_hi_u32, s_mul_hi_i32, then OR.
        body.extend_from_slice(&vop3(0x16A, 0, vgpr(0), vgpr(1), 0));
        body.extend_from_slice(&vop3(0x16C, 0, vgpr(0), vgpr(2), 0));
        body.push((0b10 << 30) | (0x35 << 23) | (2 << 16) | (1 << 8) | 0);
        body.push((0b10 << 30) | (0x36 << 23) | (3 << 16) | (3 << 8) | 2);
        body.push(0x3600_0003);
        let (off, on) = both(&body);
        assert_ne!(
            sfi0(&off) & 0x8000,
            0,
            "fallback mul_hi should declare INT64"
        );
        assert_eq!(
            sfi0(&on) & 0x8000,
            0,
            "native mul_hi should not declare INT64"
        );
        // Native mul_hi trades some code size for removing the i64 promotion;
        // size is not a correctness predicate here.
    }
}
