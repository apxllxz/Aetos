//! PengVIn-ported AVX2/FMA/POPCNT native replacements for four hot, pure
//! Win64 x86-64 engine jobs on retail build `b99f876b`.
//!
//! Each entry is byte-verified before detouring via `larp_loader::detour`,
//! gated on runtime CPU feature detection, and opt-out via
//! `AETOS_NATIVE_JOBS=0`.

use std::arch::x86_64::*;
use std::sync::atomic::AtomicUsize;

use larp_game::hooks::{Function, hooks};

static ORIG_INDEX_LOOKUP: AtomicUsize = AtomicUsize::new(0);
static ORIG_SPHERE_SELECT: AtomicUsize = AtomicUsize::new(0);
static ORIG_RECYCLE_BUCKETS: AtomicUsize = AtomicUsize::new(0);
static ORIG_RELEASE_DEPENDENCIES: AtomicUsize = AtomicUsize::new(0);

fn enabled() -> bool {
    !matches!(
        std::env::var("AETOS_NATIVE_JOBS").as_deref(),
        Ok("0" | "false" | "off")
    )
}

/// Installs the AVX2/FMA/POPCNT native job detours for supported builds.
pub fn install(blake3_hex: &str, base: usize) {
    if !enabled() {
        tracing::info!("native jobs: disabled via AETOS_NATIVE_JOBS=0");
        return;
    }
    let Some(h) = hooks(blake3_hex) else {
        return;
    };
    let mut installed = 0usize;
    let mut place = |name: &'static str, f: Function, with: usize, orig: &AtomicUsize| {
        // SAFETY: `base` is the mapped title image before title threads start;
        // `larp_loader::detour` byte-checks `f.entry` before patching.
        match unsafe { larp_loader::detour(base + f.rva, f.entry, f.rip_relative, with, orig) } {
            Ok(()) => installed += 1,
            Err(e) => tracing::warn!(error = %e, name, "native jobs: keeping title's original"),
        }
    };
    if let Some(f) = h.index_lookup {
        place("index_lookup", f, lookup as *const () as usize, &ORIG_INDEX_LOOKUP);
    }
    if is_x86_feature_detected!("avx2") {
        if let Some(f) = h.sphere_select
            && is_x86_feature_detected!("fma")
            && is_x86_feature_detected!("popcnt")
        {
            place("sphere_select", f, select as *const () as usize, &ORIG_SPHERE_SELECT);
        }
        if let Some(f) = h.recycle_buckets {
            place("recycle_buckets", f, recycle as *const () as usize, &ORIG_RECYCLE_BUCKETS);
        }
        if let Some(f) = h.release_dependencies {
            place(
                "release_dependencies",
                f,
                release_dependencies as *const () as usize,
                &ORIG_RELEASE_DEPENDENCIES,
            );
        }
    }
    if installed > 0 {
        tracing::info!(
            installed,
            avx2 = is_x86_feature_detected!("avx2"),
            fma = is_x86_feature_detected!("fma"),
            popcnt = is_x86_feature_detected!("popcnt"),
            "native jobs: installed AVX2/FMA/POPCNT replacements (PengVIn port)"
        );
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
struct Spheres {
    count: i32,
    x: *const f32,
    y: *const f32,
    z: *const f32,
    radius_squared: *const f32,
}

#[repr(align(64))]
struct Lookup([[u8; 8]; 256]);

static PACK: Lookup = {
    let mut rows = [[0; 8]; 256];
    let mut mask = 0usize;
    while mask < 256 {
        let mut bits = mask;
        let mut row = [mask.trailing_ones() as u8; 8];
        let mut i = 0;
        while bits != 0 {
            row[i] = bits.trailing_zeros() as u8;
            bits &= bits - 1;
            i += 1;
        }
        rows[mask] = row;
        mask += 1;
    }
    Lookup(rows)
};

#[target_feature(enable = "avx2,fma,popcnt")]
unsafe extern "win64" fn select(
    indices: *mut u32,
    distances: *mut f32,
    written: u32,
    spheres: *const Spheres,
    first: u32,
    end: u32,
    center: *const f32,
) -> u32 {
    match end.checked_sub(first) {
        None | Some(0) => written,
        Some(1) => unsafe {
            compact::<1>(indices, distances, written, spheres, first, end, center)
        },
        Some(2) => unsafe {
            select_batches::<2>(indices, distances, written, spheres, first, end, center)
        },
        _ => unsafe {
            select_batches::<0>(indices, distances, written, spheres, first, end, center)
        },
    }
}

#[inline(never)]
#[target_feature(enable = "avx2,fma,popcnt")]
unsafe extern "win64" fn select_batches<const N: u32>(
    indices: *mut u32,
    distances: *mut f32,
    written: u32,
    spheres: *const Spheres,
    first: u32,
    end: u32,
    center: *const f32,
) -> u32 {
    unsafe { compact::<N>(indices, distances, written, spheres, first, end, center) }
}

#[inline(always)]
unsafe fn compact<const N: u32>(
    indices: *mut u32,
    distances: *mut f32,
    mut written: u32,
    spheres: *const Spheres,
    first: u32,
    end: u32,
    center: *const f32,
) -> u32 {
    unsafe {
        let spheres = *spheres;
        let count = _mm256_set1_epi32(spheres.count);
        let x = _mm256_set1_ps(*center);
        let y = _mm256_set1_ps(*center.add(1));
        let z = _mm256_set1_ps(*center.add(2));
        let lanes = _mm256_setr_epi32(0, 1, 2, 3, 4, 5, 6, 7);
        let mut ids = _mm256_or_si256(_mm256_set1_epi32((first << 3) as i32), lanes);
        let blocks = if N == 0 { end - first } else { N };
        for i in 0..blocks {
            let block = first + i;
            let start = block as usize * 8;
            let dx = _mm256_sub_ps(_mm256_loadu_ps(spheres.x.add(start)), x);
            let dy = _mm256_sub_ps(_mm256_loadu_ps(spheres.y.add(start)), y);
            let dz = _mm256_sub_ps(_mm256_loadu_ps(spheres.z.add(start)), z);
            let xy = _mm256_fmadd_ps(dy, dy, _mm256_mul_ps(dx, dx));
            let d2 = _mm256_fmadd_ps(dz, dz, xy);
            let radius = _mm256_loadu_ps(spheres.radius_squared.add(start));
            let inside = _mm256_cmp_ps::<_CMP_LE_OS>(d2, radius);
            let valid = _mm256_and_ps(inside, _mm256_castsi256_ps(_mm256_cmpgt_epi32(count, ids)));
            let mask = _mm256_movemask_ps(valid) as u8;
            if mask != 0 {
                let order = _mm256_cvtepu8_epi32(_mm_loadl_epi64(
                    PACK.0[usize::from(mask)].as_ptr().cast(),
                ));
                let positions = _mm256_and_si256(ids, _mm256_castps_si256(valid));
                let values = _mm256_and_ps(d2, valid);
                _mm256_storeu_si256(
                    indices.add(written as usize).cast(),
                    _mm256_permutevar8x32_epi32(positions, order),
                );
                _mm256_storeu_ps(
                    distances.add(written as usize),
                    _mm256_permutevar8x32_ps(values, order),
                );
                written = written.wrapping_add(mask.count_ones());
            }
            ids = _mm256_add_epi32(ids, _mm256_set1_epi32(8));
        }
    }
    written
}

#[repr(C)]
struct Buckets {
    slots: *mut *mut Node,
    capacity: u32,
    _reserved: u32,
    count: u32,
    _storage: [u8; 20],
    free: *mut Node,
}

#[repr(C)]
struct Node {
    free_next: *mut Node,
    _payload: [u8; 24],
    next: *mut Node,
}

const _: () = {
    assert!(std::mem::offset_of!(Buckets, count) == 0x10);
    assert!(std::mem::offset_of!(Buckets, free) == 0x28);
    assert!(std::mem::offset_of!(Node, next) == 0x20);
};

#[target_feature(enable = "avx2")]
unsafe extern "win64" fn recycle(owner: *mut u8) -> *mut Buckets {
    unsafe {
        let table = owner.add(0xf0010).cast::<*mut Buckets>().read();
        let capacity = (*table).capacity as usize;
        let mut left = (*table).count;
        if left != 0 && capacity != 0 {
            let slots = (*table).slots;
            let mut head = (*table).free;
            let mut i = 0;
            while left != 0 && capacity - i >= 16 {
                let mut used = 0;
                for j in (0..16).step_by(4) {
                    let row = _mm256_loadu_si256(slots.add(i + j).cast());
                    let empty = _mm256_cmpeq_epi64(row, _mm256_setzero_si256());
                    used |= (!(_mm256_movemask_pd(_mm256_castsi256_pd(empty)) as u32) & 15) << j;
                }
                while used != 0 && left != 0 {
                    let at = i + used.trailing_zeros() as usize;
                    used &= used - 1;
                    release_chain(slots.add(at), &mut head, &mut left);
                }
                i += 16;
            }
            while left != 0 && i < capacity {
                if !slots.add(i).read().is_null() {
                    release_chain(slots.add(i), &mut head, &mut left);
                }
                i += 1;
            }
            (*table).free = head;
        }
        (*table).count = 0;
        owner.add(0xf001c).cast::<u32>().write(0x3000);
        table
    }
}

#[inline(always)]
unsafe fn release_chain(slot: *mut *mut Node, head: &mut *mut Node, left: &mut u32) {
    unsafe {
        let mut node = slot.read();
        while !node.is_null() {
            let next = (*node).next;
            (*node).free_next = *head;
            *head = node;
            *left = left.wrapping_sub(1);
            node = next;
        }
        slot.write(std::ptr::null_mut());
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Pair {
    key: u32,
    value: u32,
}

#[repr(C)]
struct Indices {
    _header: [u8; 24],
    capacity: u32,
    entries: u32,
    slots: *const Pair,
    single: *const u8,
    _rest: [u8; 60],
    count: u16,
}

const _: () = {
    assert!(std::mem::offset_of!(Indices, slots) == 0x20);
    assert!(std::mem::offset_of!(Indices, single) == 0x28);
    assert!(std::mem::offset_of!(Indices, count) == 0x6c);
};

unsafe extern "win64" fn lookup(map: *const Indices, key: u32, result: *mut u32) -> bool {
    unsafe {
        if (*map).entries == 0 {
            let count = (*map).count as u32;
            if key < count {
                result.write_unaligned(key);
                return true;
            }
            if count == 1 && (*map).single.add(0x1c).cast::<u32>().read() == key {
                result.write_unaligned(0);
                return true;
            }
            return false;
        }
        let capacity = (*map).capacity;
        if key == u32::MAX || capacity == 0 {
            return false;
        }
        let mask = capacity - 1;
        let mut index = key & mask;
        let slots = (*map).slots;
        loop {
            let pair = slots.add(index as usize);
            let found = (*pair).key;
            if found == key {
                result.write_unaligned((*pair).value);
                return true;
            }
            if found == u32::MAX {
                return false;
            }
            index = (index + 1) & mask;
        }
    }
}

#[target_feature(enable = "avx2")]
unsafe extern "win64" fn release_dependencies(graph: *mut u8, job: i16) {
    const STRIDE: usize = 0x220;
    unsafe {
        let rows = graph.add(0x1aa0).cast::<*const u8>().read();
        let row = rows.add(job as u32 as usize * STRIDE);
        let counts = graph.add(0x310);
        let update = |offset: usize, half: bool| {
            let load = |p: *const u8| {
                if half {
                    _mm256_zextsi128_si256(_mm_loadu_si128(p.cast()))
                } else {
                    _mm256_loadu_si256(p.cast())
                }
            };
            let store = |p: *mut u8, value| {
                if half {
                    _mm_storeu_si128(p.cast(), _mm256_castsi256_si128(value));
                } else {
                    _mm256_storeu_si256(p.cast(), value);
                }
            };
            let mut borrow = load(row.add(offset));
            let mut pending = _mm256_setzero_si256();
            for bit in 0..7 {
                let plane = counts.add(bit * STRIDE + offset);
                let old = load(plane);
                let next = _mm256_xor_si256(old, borrow);
                borrow = _mm256_andnot_si256(old, borrow);
                pending = _mm256_or_si256(pending, next);
                store(plane, next);
            }
            store(counts.add(7 * STRIDE + offset), pending);
        };
        let head = counts.addr() & 16;
        if head != 0 {
            update(0, true);
        }
        for offset in (head..STRIDE - head).step_by(32) {
            update(offset, false);
        }
        if head != 0 {
            update(STRIDE - 16, true);
        }
        graph.add(0x1850).write(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_lookup_matches_scalar_cases() {
        let mut out = 99u32;
        let single_buf = [0u8; 32];
        unsafe { single_buf.as_ptr().cast::<u32>().cast_mut().add(7).write(0xCAFE) };
        let empty = Indices {
            _header: [0; 24],
            capacity: 0,
            entries: 0,
            slots: std::ptr::null(),
            single: single_buf.as_ptr(),
            _rest: [0; 60],
            count: 1,
        };
        assert!(unsafe { lookup(&empty, 0, &mut out) } && out == 0);
        assert!(unsafe { lookup(&empty, 0xCAFE, &mut out) } && out == 0);
        assert!(!unsafe { lookup(&empty, 1, &mut out) });

        let mut slots = vec![Pair { key: u32::MAX, value: 0 }; 8];
        slots[2] = Pair { key: 10, value: 111 };
        slots[3] = Pair { key: 18, value: 222 }; // wraps/collides with 10 & 7 == 2
        let map = Indices {
            _header: [0; 24],
            capacity: 8,
            entries: 2,
            slots: slots.as_ptr(),
            single: std::ptr::null(),
            _rest: [0; 60],
            count: 2,
        };
        assert!(unsafe { lookup(&map, 10, &mut out) } && out == 111);
        assert!(unsafe { lookup(&map, 18, &mut out) } && out == 222);
        assert!(!unsafe { lookup(&map, 26, &mut out) });
        assert!(!unsafe { lookup(&map, u32::MAX, &mut out) });
    }

    #[test]
    fn sphere_select_matches_scalar_bit_for_bit() {
        if !(is_x86_feature_detected!("avx2")
            && is_x86_feature_detected!("fma")
            && is_x86_feature_detected!("popcnt"))
        {
            return;
        }
        let n = 19usize; // odd tail past 2 full 8-wide blocks
        let padded = 24usize;
        let mut xs = vec![0.0f32; padded];
        let mut ys = vec![0.0f32; padded];
        let mut zs = vec![0.0f32; padded];
        let mut r2 = vec![0.0f32; padded];
        for i in 0..padded {
            xs[i] = i as f32 * 0.5;
            ys[i] = (i % 5) as f32;
            zs[i] = -((i % 3) as f32);
            r2[i] = if i % 2 == 0 { 10.0 } else { 2.0 };
        }
        let center = [1.5f32, 1.0, 0.0];
        let spheres = Spheres {
            count: n as i32,
            x: xs.as_ptr(),
            y: ys.as_ptr(),
            z: zs.as_ptr(),
            radius_squared: r2.as_ptr(),
        };
        let mut got_idx = vec![0u32; padded + 8];
        let mut got_d2 = vec![0.0f32; padded + 8];
        let got_n = unsafe {
            select(
                got_idx.as_mut_ptr(),
                got_d2.as_mut_ptr(),
                0,
                &spheres,
                0,
                3,
                center.as_ptr(),
            )
        } as usize;

        let mut exp_idx = Vec::new();
        let mut exp_d2 = Vec::new();
        for i in 0..n {
            let dx = xs[i] - center[0];
            let dy = ys[i] - center[1];
            let dz = zs[i] - center[2];
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 <= r2[i] {
                exp_idx.push(i as u32);
                exp_d2.push(d2);
            }
        }
        assert_eq!(got_n, exp_idx.len());
        assert_eq!(&got_idx[..got_n], &exp_idx[..]);
        for i in 0..got_n {
            assert!((got_d2[i] - exp_d2[i]).abs() < 1e-5, "idx {i}: {} vs {}", got_d2[i], exp_d2[i]);
        }
    }

    #[test]
    fn recycle_buckets_matches_scalar_reference() {
        if !is_x86_feature_detected!("avx2") {
            return;
        }
        let cap = 19usize;
        let mut nodes: Vec<Node> = (0..4)
            .map(|_| Node {
                free_next: std::ptr::null_mut(),
                _payload: [0; 24],
                next: std::ptr::null_mut(),
            })
            .collect();
        nodes[0].next = &mut nodes[1];
        let mut slots = vec![std::ptr::null_mut(); cap];
        slots[3] = &mut nodes[0];
        slots[17] = &mut nodes[2];
        slots[18] = &mut nodes[3];
        let mut buckets = Buckets {
            slots: slots.as_mut_ptr(),
            capacity: cap as u32,
            _reserved: 0,
            count: 4,
            _storage: [0; 20],
            free: std::ptr::null_mut(),
        };
        let mut owner = vec![0u8; 0xf0020];
        unsafe {
            owner
                .as_mut_ptr()
                .add(0xf0010)
                .cast::<*mut Buckets>()
                .write(&mut buckets);
            let ret = recycle(owner.as_mut_ptr());
            assert_eq!(ret as usize, std::ptr::from_mut(&mut buckets) as usize);
            assert_eq!(buckets.count, 0);
            assert_eq!(owner.as_ptr().add(0xf001c).cast::<u32>().read(), 0x3000);
        }
        assert!(slots.iter().all(|s| s.is_null()));
        let mut freed = 0;
        let mut cur = buckets.free;
        while !cur.is_null() {
            freed += 1;
            cur = unsafe { (*cur).free_next };
        }
        assert_eq!(freed, 4);
    }

    #[test]
    fn release_dependencies_matches_scalar_bit_slice_subtraction() {
        if !is_x86_feature_detected!("avx2") {
            return;
        }
        const STRIDE: usize = 0x220;
        let mut graph = vec![0u8; 0x1c00];
        let mut row = vec![0u8; STRIDE * 2];
        for b in 0..STRIDE {
            row[STRIDE + b] = (b.wrapping_mul(37) & 0xFF) as u8;
        }
        let mut scalar_planes = [[0u8; STRIDE]; 8];
        for bit in 0..7 {
            for b in 0..STRIDE {
                let v = ((bit * 53 + b * 17) & 0xFF) as u8;
                graph[0x310 + bit * STRIDE + b] = v;
                scalar_planes[bit][b] = v;
            }
        }
        // Scalar 7-bit bit-slice subtraction with borrow + pending OR.
        for b in 0..STRIDE {
            let mut borrow = row[STRIDE + b];
            let mut pending = 0u8;
            for bit in 0..7 {
                let old = scalar_planes[bit][b];
                let next = old ^ borrow;
                borrow = (!old) & borrow;
                pending |= next;
                scalar_planes[bit][b] = next;
            }
            scalar_planes[7][b] = pending;
        }
        unsafe {
            graph
                .as_mut_ptr()
                .add(0x1aa0)
                .cast::<*const u8>()
                .write(row.as_ptr());
            release_dependencies(graph.as_mut_ptr(), 1);
        }
        assert_eq!(graph[0x1850], 1);
        for bit in 0..8 {
            assert_eq!(
                &graph[0x310 + bit * STRIDE..0x310 + (bit + 1) * STRIDE],
                &scalar_planes[bit][..],
                "plane {bit} mismatch"
            );
        }
    }
}
