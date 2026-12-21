//! Ported from Darner (`crates/darner-shader/src/emit/postfx.rs`, GPL-3.0, TrustNo1,
//! release v2026.12.04.01) via `skuza-oss/vodka` (commit `16cf2f16`).
//!
//! Leaves out the final composite's vignette (`vignette = off`, `LARP_VIGNETTE=0`) by
//! patching `s_cbranch_scc1 +83` (`0xbf85_0053`) to `s_branch +83` (`0xbf82_0053`) in the
//! console GFX10 code before translation, only where a program has the exact four-instruction
//! `ApplyVignette` guard shape. Programs covered by a hash code rule ([`super::by_hash`]) are
//! left untouched so rule matching stays intact.

use super::Container;
use crate::dxbc::FourCC;
use crate::gfx10::{self, Fields, Operand};
use crate::native::{HwStage, NativeProgram};

/// Which screen effects a translation leaves out.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Strips {
    pub vignette: bool,
}

impl Strips {
    pub fn any(self) -> bool {
        self != Strips::default()
    }
}

thread_local! {
    /// What this thread's translations leave out.
    static STRIPS: std::cell::Cell<Strips> = const {
        std::cell::Cell::new(Strips {
            vignette: false,
        })
    };
}

/// `s_cbranch_scc1 +83` and the `s_branch +83` that replaces it.
const GUARD: u32 = 0xbf85_0053;
const ALWAYS: u32 = 0xbf82_0053;

/// Runs `f` with `strips` left out of what it translates. The strips before
/// are put back when `f` returns or unwinds.
pub fn with_postfx_strips<R>(strips: Strips, f: impl FnOnce() -> R) -> R {
    struct Restore(Strips);
    impl Drop for Restore {
        fn drop(&mut self) {
            STRIPS.set(self.0);
        }
    }
    let _restore = Restore(STRIPS.replace(strips));
    f()
}

fn ruled(native: &NativeProgram) -> bool {
    super::by_hash::code_rules(&native.code).next().is_some()
}

/// The vignette's guard (`PS_Composite*` and `PS_LateComposite` share an
/// inline `ApplyVignette` block behind one constant):
/// `s_buffer_load_dwordx4 s[d:d+3], _, 544` ; `s_waitcnt` ;
/// `s_cmp_eq_u32 s[d+3], 0` ; `s_cbranch_scc1 +83`.
/// Returns the branch's byte offset and the replacement word.
fn vignette_branch(native: &NativeProgram) -> Option<(usize, u32)> {
    if native.stage != HwStage::Ps {
        return None;
    }
    let insns = gfx10::decode(&native.code).ok()?;
    insns.windows(4).find_map(|w| {
        let [load, wait, cmp, branch] = w else {
            return None;
        };
        if load.name() != Some("s_buffer_load_dwordx4")
            || wait.name() != Some("s_waitcnt")
            || cmp.name() != Some("s_cmp_eq_u32")
            || branch.name() != Some("s_cbranch_scc1")
            || branch.words.first().copied() != Some(GUARD)
        {
            return None;
        }
        let Fields::Smem {
            data: Some(Operand::Scalar { code: d, dwords: 4 }),
            offset: 544,
            ..
        } = load.fields(native.wave64)
        else {
            return None;
        };
        let Fields::Sop { src, .. } = cmp.fields(native.wave64) else {
            return None;
        };
        let weight = [
            Operand::Scalar {
                code: d.saturating_add(3),
                dwords: 1,
            },
            Operand::Const(128),
        ];
        (src.as_slice() == weight).then_some((branch.offset, ALWAYS))
    })
}

/// Patches `native` with what [`with_postfx_strips`] asks.
pub(super) fn apply(native: &mut NativeProgram) {
    let strips = STRIPS.get();
    if !strips.any() || ruled(native) {
        return;
    }
    if strips.vignette
        && let Some((at, word)) = vignette_branch(native)
    {
        native.code[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
}

/// Which of `asked` change something in the program of `container`.
pub fn postfx_strips_for(container: &[u8], asked: Strips) -> Strips {
    let none = Strips::default();
    if !asked.any() {
        return none;
    }
    // Cheap filter first: this is asked of every shader while an effect is left out.
    let composite = container.len() <= 16_384 && container.windows(9).any(|w| w == b"Composite");
    if !composite {
        return none;
    }
    let Ok(c) = Container::parse(container) else {
        return none;
    };
    let Some(dxil) = c.part(FourCC::DXIL) else {
        return none;
    };
    let Ok(programs) = crate::native_programs(dxil.data) else {
        return none;
    };
    Strips {
        vignette: asked.vignette
            && programs
                .iter()
                .filter(|p| !ruled(p))
                .any(|p| vignette_branch(p).is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_any_tracks_vignette() {
        let none = Strips::default();
        assert!(!none.any());
        assert!(Strips { vignette: true }.any());
    }

    #[test]
    fn with_postfx_strips_restores_on_return_and_panic() {
        let before = STRIPS.get();
        let seen = with_postfx_strips(Strips { vignette: true }, || {
            assert!(STRIPS.get().vignette);
            with_postfx_strips(Strips::default(), || {
                assert!(!STRIPS.get().vignette);
                42
            })
        });
        assert_eq!(seen, 42);
        assert_eq!(STRIPS.get(), before);

        let panicked = std::panic::catch_unwind(|| {
            with_postfx_strips(Strips { vignette: true }, || {
                assert!(STRIPS.get().vignette);
                panic!("unwind check");
            });
        });
        assert!(panicked.is_err());
        assert_eq!(STRIPS.get(), before);
    }
}
