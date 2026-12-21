//! The title's barrier groups and the layer's own waits on host lists.
//!
//! The title records its orderings as barrier groups only (`BarrierX`,
//! `crate::list` `barrier_groups`): PC `D3D12_BARRIER_GROUP`s of buffer and
//! texture barriers, the values PC sync, access and layout constants.
//! Each call goes to the host as one `Barrier` call: its buffer
//! entries as global barriers, one per entry with its four values
//! unchanged (those that order nothing on the host, SyncBefore or
//! SyncAfter NONE, are dropped), and its texture entries as texture
//! barriers on the host textures ([`Read::texture`]). A buffer barrier's
//! resource has no host counterpart: a title buffer's bytes are served by
//! whichever host buffer holds their address (its host copy,
//! `crate::shadow`; the graphics heap's one buffer, `crate::heapfeed`; a
//! piece's buffer, `crate::pieces`), so no one host
//! resource stands for it. The layer's own waits become global barriers
//! that name what follows them ([`Wait`]).
//!
//! # Textures
//!
//! A title texture's host texture is in the layout the title's records
//! state, subresource by subresource, at every point of the order in which
//! the lists are submitted. The title makes that true by itself: it creates
//! the texture with its initial layout (the host texture is made in it,
//! `crate::resource` `hosted`, at its first use or at the first barrier
//! that names it, so that none is recorded without it), records a barrier
//! wherever a use needs another layout, and states a list's first use of a
//! texture in a list of its own that it submits ahead.
//! The layer changes no title texture's
//! layout for a use that mirrors a title command (a draw's targets, a
//! table's views, a copy, a clear, a resolve): the title recorded the
//! layout each needs. A host texture named by enhanced barriers is named by
//! no legacy `ResourceBarrier` (the specification allows the two on one
//! texture only through the common state): a legacy transition of the
//! title's is recorded as the texture barrier it stands for
//! ([`title_transition`]), its other legacy barriers of a texture name no
//! resource (`crate::list` `host_barrier`). The layer's own textures (a
//! depth texture's twins, an object at a loaded handle,
//! `crate::resource::HostTexture::rest`) keep legacy states, and an entry
//! of the title's that names one is not passed.
//!
//! An entry is translated by itself, so the layout before one entry is the
//! layout after the entry before it without the layer keeping any
//! ([`side`]):
//! - SHADER_RESOURCE becomes GENERIC_READ, and an access SHADER_RESOURCE
//!   in a read layout also has COPY_SOURCE, its sync COPY: a texture the
//!   title's shaders read is one the layer's copies read too (frame
//!   generation's copies of the upscaler's inputs, a cast view's copy),
//!   with no barrier of the layer's. A list cannot bracket such a read: it
//!   does not know the layout a texture has at its start.
//! - Layout 31, the back buffer handed to the display (state 22), becomes
//!   the common layout with any access: the layer reads the frame from it
//!   there (`crate::host` `present`).
//! - UNORDERED_ACCESS on a depth texture becomes the common layout with
//!   any access. The host gives a depth texture no unordered access: the
//!   shaders write its colour twin (`crate::resource::Twin`), and the
//!   common layout holds the reads and writes of the copies between the
//!   two, which stand at these entries: behind one that enters the layout
//!   the depth texture is copied to the twin, ahead of one that leaves it
//!   the twin to the depth texture ([`Read::twins`]). The entry's sync
//!   and access are also passed as a global barrier, which orders the
//!   twin's writes and reads: the texture barrier does not name the twin.
//! - Everything else, the subresource range and the flags, is the title's.
//!
//! What the layer records of its own on a title texture outside these: at
//! a submission, ahead of or behind its lists (uploads, the copy back of
//! written textures, the capture, the present), bracketed from and to the
//! layout each subresource has there ([`bracket`]), which each list's
//! entries are applied to when the list is submitted
//! (`crate::host::HostList::layouts_submitted`).
//!
//! An indirect record is ordered before its fetch by the title's barriers
//! alone, passed through, wherever they stand on the one host queue, and by
//! its waits for memory values, which need no barrier: the write a queue
//! waits for ends its `ExecuteCommandLists` call
//! (`crate::host::Host::send_groups`), the waiter's list is sent after it,
//! and D3D12 finishes and flushes a call's work at its completion
//! (DirectX-Specs `D3D12EnhancedBarriers.md`). The layer orders only what it
//! writes itself, the clamp's scratch ([`Wait::ClampAfter`]).
//!
//! With diagnostics each call and each wait of the layer's own is a line of
//! the frame dump's ops file, and the diagnostics report counts them.

use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_BARRIER_ACCESS_COMMON, D3D12_BARRIER_ACCESS_CONSTANT_BUFFER,
    D3D12_BARRIER_ACCESS_COPY_DEST, D3D12_BARRIER_ACCESS_COPY_SOURCE,
    D3D12_BARRIER_ACCESS_DEPTH_STENCIL_READ, D3D12_BARRIER_ACCESS_DEPTH_STENCIL_WRITE,
    D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT, D3D12_BARRIER_ACCESS_NO_ACCESS,
    D3D12_BARRIER_ACCESS_PREDICATION,
    D3D12_BARRIER_ACCESS_RAYTRACING_ACCELERATION_STRUCTURE_READ,
    D3D12_BARRIER_ACCESS_RAYTRACING_ACCELERATION_STRUCTURE_WRITE,
    D3D12_BARRIER_ACCESS_RENDER_TARGET, D3D12_BARRIER_ACCESS_RESOLVE_DEST,
    D3D12_BARRIER_ACCESS_RESOLVE_SOURCE, D3D12_BARRIER_ACCESS_SHADER_RESOURCE,
    D3D12_BARRIER_ACCESS_SHADING_RATE_SOURCE, D3D12_BARRIER_ACCESS_STREAM_OUTPUT,
    D3D12_BARRIER_ACCESS_UNORDERED_ACCESS, D3D12_BARRIER_GROUP, D3D12_BARRIER_GROUP_0,
    D3D12_BARRIER_SYNC_ALL, D3D12_BARRIER_SYNC_ALL_SHADING,
    D3D12_BARRIER_SYNC_BUILD_RAYTRACING_ACCELERATION_STRUCTURE,
    D3D12_BARRIER_SYNC_CLEAR_UNORDERED_ACCESS_VIEW, D3D12_BARRIER_SYNC_COMPUTE_SHADING,
    D3D12_BARRIER_SYNC_COPY, D3D12_BARRIER_SYNC_COPY_RAYTRACING_ACCELERATION_STRUCTURE,
    D3D12_BARRIER_SYNC_DEPTH_STENCIL, D3D12_BARRIER_SYNC_DRAW,
    D3D12_BARRIER_SYNC_EMIT_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO,
    D3D12_BARRIER_SYNC_EXECUTE_INDIRECT, D3D12_BARRIER_SYNC_INDEX_INPUT,
    D3D12_BARRIER_SYNC_NONE, D3D12_BARRIER_SYNC_NON_PIXEL_SHADING,
    D3D12_BARRIER_SYNC_PIXEL_SHADING, D3D12_BARRIER_SYNC_PREDICATION,
    D3D12_BARRIER_SYNC_RAYTRACING, D3D12_BARRIER_SYNC_RENDER_TARGET,
    D3D12_BARRIER_SYNC_RESOLVE, D3D12_BARRIER_SYNC_SPLIT, D3D12_BARRIER_SYNC_VERTEX_SHADING,
    D3D12_BARRIER_TYPE_BUFFER, D3D12_BARRIER_TYPE_GLOBAL, D3D12_BARRIER_TYPE_TEXTURE,
    D3D12_BUFFER_BARRIER, D3D12_GLOBAL_BARRIER, D3D12_TEXTURE_BARRIER,
    ID3D12GraphicsCommandList, ID3D12GraphicsCommandList7, ID3D12Resource,
};
use windows::core::Interface;

use crate::host::HostList;

/// Lock-free per-frame barrier optimization telemetry: `[narrowed, rr_dropped, global_kept, pruned]`.
static BARRIER_STATS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const STAT_NARROWED: usize = 0;
const STAT_RR_DROPPED: usize = 1;
const STAT_GLOBAL_KEPT: usize = 2;
const STAT_PRUNED: usize = 3;

/// Swaps and returns `[narrowed, rr_dropped, global_kept]` since the last call.
pub(crate) fn take_perf_stats() -> [u64; 3] {
    let _ = BARRIER_STATS[STAT_PRUNED].swap(0, Ordering::Relaxed);
    [
        BARRIER_STATS[STAT_NARROWED].swap(0, Ordering::Relaxed),
        BARRIER_STATS[STAT_RR_DROPPED].swap(0, Ordering::Relaxed),
        BARRIER_STATS[STAT_GLOBAL_KEPT].swap(0, Ordering::Relaxed),
    ]
}

/// Opt-in (`AETOS_NARROW_BARRIERS=1`): defaults to OFF because resolving
/// ~7,400–8,062 buffer barriers/frame against host heap buffers caused ~35–56 ms/f
/// thread-sum CPU overhead and 4,872 `Barrier()` flushes/frame. When OFF, buffer
/// barriers still drop pure Read->Read / `SYNC_NONE` entries before coalescing
/// into minimal `D3D12_GLOBAL_BARRIER`s.
fn narrow_barriers_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        matches!(
            std::env::var("AETOS_NARROW_BARRIERS").as_deref(),
            Ok("1" | "true" | "on")
        )
    })
}

/// Default ON (`AETOS_BARRIER_PRUNE=0` disables): elides redundant global
/// barriers whose `SyncBefore` stages have no work recorded since the previous
/// flushing barrier on the same command list (ported from PengVIn's `DirtyStages`).
fn barrier_prune_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !matches!(
            std::env::var("AETOS_BARRIER_PRUNE").as_deref(),
            Ok("0" | "false" | "off")
        )
    })
}

/// 6-bit per-`HostList` dirty-stage tracker (ported from PengVIn's `DirtyStages`):
/// starts `ALL` on list creation/reset because earlier work on the queue may
/// still be in flight. `SHADER_WRITE` clears only when every writing shader
/// stage has drained through a global barrier covering shader writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DirtyStages(u8);

impl DirtyStages {
    const GFX_EXEC: u8 = 1 << 0;
    const CS_EXEC: u8 = 1 << 1;
    const SHADER_WRITE: u8 = 1 << 2;
    pub(crate) const GFX_SHADERS: u8 = Self::GFX_EXEC | Self::SHADER_WRITE;
    pub(crate) const COMPUTE: u8 = Self::CS_EXEC | Self::SHADER_WRITE;
    pub(crate) const COLOR_ATT: u8 = 1 << 3;
    pub(crate) const DEPTH_ATT: u8 = 1 << 4;
    pub(crate) const TRANSFER: u8 = 1 << 5;
    pub(crate) const ALL: u8 =
        Self::GFX_SHADERS | Self::COMPUTE | Self::COLOR_ATT | Self::DEPTH_ATT | Self::TRANSFER;

    #[cfg(test)]
    pub(crate) const fn empty() -> Self {
        Self(0)
    }

    pub(crate) const fn from_raw(bits: u8) -> Self {
        Self(bits)
    }

    pub(crate) const fn raw(self) -> u8 {
        self.0
    }

    const fn is_shader_write_access(a: u32) -> bool {
        a == ACCESS_COMMON || (a & ACCESS_UNORDERED_ACCESS) != 0
    }

    /// Prunes a global barrier's `sync[0]` against currently dirty stages.
    /// Returns `None` if no dirty stage needs synchronization.
    pub(crate) fn prune_global(self, g: Global) -> Option<Global> {
        let s0 = g.sync[0];
        if s0 == SYNC_NONE || (s0 & SYNC_ALL) != 0 || (s0 & SYNC_SPLIT) != 0 {
            return Some(g);
        }
        let mut keep = s0;
        let need_shader_write =
            (self.0 & Self::SHADER_WRITE) != 0 && Self::is_shader_write_access(g.access[0]);
        let cs_dirty = (self.0 & Self::CS_EXEC) != 0;
        let gfx_dirty = (self.0 & Self::GFX_EXEC) != 0;
        let cs_sync_bits = SYNC_COMPUTE_SHADING
            | SYNC_RAYTRACING
            | SYNC_EMIT_RTAS_POSTBUILD
            | SYNC_CLEAR_UAV
            | SYNC_BUILD_RTAS
            | SYNC_COPY_RTAS;
        let gfx_sync_bits =
            SYNC_DRAW | SYNC_INDEX_INPUT | SYNC_VERTEX_SHADING | SYNC_PIXEL_SHADING;
        let cs_needed = cs_dirty || (need_shader_write && !gfx_dirty && (keep & cs_sync_bits) != 0);
        let gfx_needed = gfx_dirty || (need_shader_write && !cs_needed);

        if !gfx_needed {
            keep &= !gfx_sync_bits;
        }
        if !cs_needed {
            keep &= !cs_sync_bits;
        }
        if !gfx_needed && !cs_needed {
            keep &= !(SYNC_ALL_SHADING | SYNC_NON_PIXEL_SHADING | SYNC_EXECUTE_INDIRECT);
        }
        if (self.0 & Self::COLOR_ATT) == 0 {
            keep &= !SYNC_RENDER_TARGET;
        }
        if (self.0 & Self::DEPTH_ATT) == 0 {
            keep &= !SYNC_DEPTH_STENCIL;
        }
        if (self.0 & Self::TRANSFER) == 0 {
            keep &= !(SYNC_COPY | SYNC_RESOLVE);
        }
        if keep == 0 {
            return None;
        }
        Some(Global {
            sync: [keep, g.sync[1]],
            access: g.access,
        })
    }

    /// Clears stages drained by an emitted global barrier.
    pub(crate) fn update_after_global(&mut self, g: Global) {
        let s0 = g.sync[0];
        let a0 = g.access[0];
        let flushes_shader_writes = Self::is_shader_write_access(a0);
        if (s0 & SYNC_ALL) != 0 {
            self.0 &= !(Self::GFX_EXEC | Self::CS_EXEC);
            if flushes_shader_writes {
                self.0 &= !Self::SHADER_WRITE;
            }
            if a0 == ACCESS_COMMON || (a0 & (ACCESS_COPY_DEST | ACCESS_RESOLVE_DEST)) != 0 {
                self.0 &= !Self::TRANSFER;
            }
            if a0 == ACCESS_COMMON || (a0 & ACCESS_RENDER_TARGET) != 0 {
                self.0 &= !Self::COLOR_ATT;
            }
            if a0 == ACCESS_COMMON || (a0 & ACCESS_DEPTH_STENCIL_WRITE) != 0 {
                self.0 &= !Self::DEPTH_ATT;
            }
            return;
        }
        let gfx_drained = (s0 & SYNC_ALL_SHADING) != 0
            || ((s0 & (SYNC_VERTEX_SHADING | SYNC_NON_PIXEL_SHADING)) != 0
                && (s0 & SYNC_PIXEL_SHADING) != 0);
        let cs_drained = (s0 & (SYNC_COMPUTE_SHADING | SYNC_ALL_SHADING | SYNC_NON_PIXEL_SHADING)) != 0;
        if gfx_drained {
            self.0 &= !Self::GFX_EXEC;
        }
        if cs_drained {
            self.0 &= !Self::CS_EXEC;
        }
        if flushes_shader_writes
            && (gfx_drained || cs_drained)
            && (self.0 & (Self::GFX_EXEC | Self::CS_EXEC)) == 0
        {
            self.0 &= !Self::SHADER_WRITE;
        }
        if (s0 & SYNC_RENDER_TARGET) != 0
            && (a0 == ACCESS_COMMON || (a0 & ACCESS_RENDER_TARGET) != 0)
        {
            self.0 &= !Self::COLOR_ATT;
        }
        if (s0 & SYNC_DEPTH_STENCIL) != 0
            && (a0 == ACCESS_COMMON || (a0 & ACCESS_DEPTH_STENCIL_WRITE) != 0)
        {
            self.0 &= !Self::DEPTH_ATT;
        }
        if (s0 & (SYNC_COPY | SYNC_RESOLVE)) != 0
            && (a0 == ACCESS_COMMON || (a0 & (ACCESS_COPY_DEST | ACCESS_RESOLVE_DEST)) != 0)
        {
            self.0 &= !Self::TRANSFER;
        }
    }
}

// D3D12_BARRIER_SYNC bits (sourced directly from `windows` crate).
pub(crate) const SYNC_NONE: u32 = D3D12_BARRIER_SYNC_NONE.0 as u32;
pub(crate) const SYNC_ALL: u32 = D3D12_BARRIER_SYNC_ALL.0 as u32;
const SYNC_DRAW: u32 = D3D12_BARRIER_SYNC_DRAW.0 as u32;
const SYNC_INDEX_INPUT: u32 = D3D12_BARRIER_SYNC_INDEX_INPUT.0 as u32;
const SYNC_VERTEX_SHADING: u32 = D3D12_BARRIER_SYNC_VERTEX_SHADING.0 as u32;
const SYNC_PIXEL_SHADING: u32 = D3D12_BARRIER_SYNC_PIXEL_SHADING.0 as u32;
const SYNC_DEPTH_STENCIL: u32 = D3D12_BARRIER_SYNC_DEPTH_STENCIL.0 as u32;
const SYNC_RENDER_TARGET: u32 = D3D12_BARRIER_SYNC_RENDER_TARGET.0 as u32;
const SYNC_COMPUTE_SHADING: u32 = D3D12_BARRIER_SYNC_COMPUTE_SHADING.0 as u32;
const SYNC_RAYTRACING: u32 = D3D12_BARRIER_SYNC_RAYTRACING.0 as u32;
pub(crate) const SYNC_COPY: u32 = D3D12_BARRIER_SYNC_COPY.0 as u32;
const SYNC_RESOLVE: u32 = D3D12_BARRIER_SYNC_RESOLVE.0 as u32;
pub(crate) const SYNC_EXECUTE_INDIRECT: u32 = D3D12_BARRIER_SYNC_EXECUTE_INDIRECT.0 as u32;
const SYNC_PREDICATION: u32 = D3D12_BARRIER_SYNC_PREDICATION.0 as u32;
pub(crate) const SYNC_ALL_SHADING: u32 = D3D12_BARRIER_SYNC_ALL_SHADING.0 as u32;
const SYNC_NON_PIXEL_SHADING: u32 = D3D12_BARRIER_SYNC_NON_PIXEL_SHADING.0 as u32;
const SYNC_EMIT_RTAS_POSTBUILD: u32 =
    D3D12_BARRIER_SYNC_EMIT_RAYTRACING_ACCELERATION_STRUCTURE_POSTBUILD_INFO.0 as u32;
const SYNC_CLEAR_UAV: u32 = D3D12_BARRIER_SYNC_CLEAR_UNORDERED_ACCESS_VIEW.0 as u32;
const SYNC_BUILD_RTAS: u32 = D3D12_BARRIER_SYNC_BUILD_RAYTRACING_ACCELERATION_STRUCTURE.0 as u32;
const SYNC_COPY_RTAS: u32 = D3D12_BARRIER_SYNC_COPY_RAYTRACING_ACCELERATION_STRUCTURE.0 as u32;
const SYNC_SPLIT: u32 = D3D12_BARRIER_SYNC_SPLIT.0 as u32;
// D3D12_BARRIER_ACCESS bits (sourced directly from `windows` crate).
pub(crate) const ACCESS_COMMON: u32 = D3D12_BARRIER_ACCESS_COMMON.0 as u32;
const ACCESS_CONSTANT_BUFFER: u32 = D3D12_BARRIER_ACCESS_CONSTANT_BUFFER.0 as u32;
const ACCESS_RENDER_TARGET: u32 = D3D12_BARRIER_ACCESS_RENDER_TARGET.0 as u32;
pub(crate) const ACCESS_UNORDERED_ACCESS: u32 = D3D12_BARRIER_ACCESS_UNORDERED_ACCESS.0 as u32;
const ACCESS_DEPTH_STENCIL_WRITE: u32 = D3D12_BARRIER_ACCESS_DEPTH_STENCIL_WRITE.0 as u32;
const ACCESS_DEPTH_STENCIL_READ: u32 = D3D12_BARRIER_ACCESS_DEPTH_STENCIL_READ.0 as u32;
pub(crate) const ACCESS_SHADER_RESOURCE: u32 = D3D12_BARRIER_ACCESS_SHADER_RESOURCE.0 as u32;
const ACCESS_STREAM_OUTPUT: u32 = D3D12_BARRIER_ACCESS_STREAM_OUTPUT.0 as u32;
pub(crate) const ACCESS_INDIRECT_ARGUMENT: u32 = D3D12_BARRIER_ACCESS_INDIRECT_ARGUMENT.0 as u32;
const ACCESS_PREDICATION: u32 = D3D12_BARRIER_ACCESS_PREDICATION.0 as u32;
pub(crate) const ACCESS_COPY_DEST: u32 = D3D12_BARRIER_ACCESS_COPY_DEST.0 as u32;
pub(crate) const ACCESS_COPY_SOURCE: u32 = D3D12_BARRIER_ACCESS_COPY_SOURCE.0 as u32;
const ACCESS_RESOLVE_DEST: u32 = D3D12_BARRIER_ACCESS_RESOLVE_DEST.0 as u32;
const ACCESS_RESOLVE_SOURCE: u32 = D3D12_BARRIER_ACCESS_RESOLVE_SOURCE.0 as u32;
const ACCESS_RTAS_READ: u32 =
    D3D12_BARRIER_ACCESS_RAYTRACING_ACCELERATION_STRUCTURE_READ.0 as u32;
const ACCESS_RTAS_WRITE: u32 =
    D3D12_BARRIER_ACCESS_RAYTRACING_ACCELERATION_STRUCTURE_WRITE.0 as u32;
const ACCESS_SHADING_RATE_SOURCE: u32 = D3D12_BARRIER_ACCESS_SHADING_RATE_SOURCE.0 as u32;
const ACCESS_NO_ACCESS: u32 = D3D12_BARRIER_ACCESS_NO_ACCESS.0 as u32;
// D3D12_BARRIER_LAYOUT values; 31 is the console's for a back buffer handed
// to the display.
pub(crate) const LAYOUT_UNDEFINED: u32 = u32::MAX;
pub(crate) const LAYOUT_COMMON: u32 = 0;
const LAYOUT_GENERIC_READ: u32 = 1;
const LAYOUT_RENDER_TARGET: u32 = 2;
pub(crate) const LAYOUT_UNORDERED_ACCESS: u32 = 3;
const LAYOUT_DEPTH_STENCIL_WRITE: u32 = 4;
const LAYOUT_DEPTH_STENCIL_READ: u32 = 5;
const LAYOUT_SHADER_RESOURCE: u32 = 6;
pub(crate) const LAYOUT_COPY_SOURCE: u32 = 7;
pub(crate) const LAYOUT_COPY_DEST: u32 = 8;
const LAYOUT_RESOLVE_SOURCE: u32 = 9;
const LAYOUT_RESOLVE_DEST: u32 = 10;
const LAYOUT_SHADING_RATE_SOURCE: u32 = 11;
const LAYOUT_DIRECT_GENERIC_READ: u32 = 19;
const LAYOUT_DISPLAYED: u32 = 31;

/// The sync bits the title's sync mapping gives (`gctx_state_code_to_barrier_sync`
/// 0x144E3A780; the title's global barrier ORs pending ones): ALL,
/// INDEX_INPUT, VERTEX_SHADING, PIXEL_SHADING, DEPTH_STENCIL, RENDER_TARGET,
/// COMPUTE_SHADING, COPY, RESOLVE, EXECUTE_INDIRECT, ALL_SHADING.
const SYNC_IMAGE: u32 =
    0x1 | 0x4 | 0x8 | 0x10 | 0x20 | 0x40 | 0x80 | 0x200 | 0x400 | 0x800 | 0x1000;
/// The access bits its access mapping gives (`gctx_state_code_to_barrier_access`
/// 0x144E3A820); NO_ACCESS only alone.
const ACCESS_IMAGE: u32 = 0x1
    | 0x2
    | 0x4
    | 0x8
    | 0x10
    | 0x20
    | 0x40
    | 0x80
    | 0x200
    | 0x400
    | 0x800
    | 0x1000
    | 0x2000
    | 0x10000;

/// The accesses each texture layout allows, for the layouts no other
/// contains (the specification's "Layout Access Compatibility", a direct
/// queue's): COMMON (SHADER_RESOURCE, COPY_DEST, COPY_SOURCE,
/// UNORDERED_ACCESS), GENERIC_READ (SHADER_RESOURCE, COPY_SOURCE,
/// DEPTH_STENCIL_READ, RESOLVE_SOURCE, SHADING_RATE_SOURCE), RENDER_TARGET,
/// DEPTH_STENCIL_WRITE (with DEPTH_STENCIL_READ), RESOLVE_DEST. The other
/// access bits are a buffer's, which has no layout.
const LAYOUTS: [u32; 5] = [
    0x80 | 0x400 | 0x800 | 0x10,
    0x80 | 0x800 | 0x40 | 0x2000 | 0x10000,
    0x8,
    0x20 | 0x40,
    0x1000,
];

/// The most groups a title call has (its batch holds 256), and records of
/// one kind (1,024).
const MOST_GROUPS: u32 = 256;
const MOST_RECORDS: u32 = 1024;

const GROUP_TEXTURE: u32 = 1;
const GROUP_BUFFER: u32 = 2;

/// `D3D12_BARRIER_GROUP` as the title builds it.
#[repr(C)]
struct Group {
    kind: u32,
    count: u32,
    records: *const u8,
}

/// `D3D12_BUFFER_BARRIER`.
#[repr(C)]
struct BufferRecord {
    sync: [u32; 2],
    access: [u32; 2],
    resource: usize,
    offset: u64,
    size: u64,
}

/// `D3D12_TEXTURE_BARRIER`, with its `D3D12_BARRIER_SUBRESOURCE_RANGE`
/// (first mip, mips, first slice, slices, first plane, planes).
#[repr(C)]
struct TextureRecord {
    sync: [u32; 2],
    access: [u32; 2],
    layout: [u32; 2],
    resource: usize,
    sub: [u32; 6],
    flags: u32,
    _pad: u32,
}
/// A texture barrier's first mip level when it names every subresource.
const ALL_SUBRESOURCES: u32 = u32::MAX;
const _: () = assert!(size_of::<Group>() == 16);
const _: () = assert!(size_of::<BufferRecord>() == 40);
const _: () = assert!(size_of::<TextureRecord>() == 64);
const _: () = assert!(size_of::<Global>() == size_of::<D3D12_GLOBAL_BARRIER>());
const _: () = assert!(size_of::<Buffer>() == size_of::<D3D12_BUFFER_BARRIER>());
const _: () = assert!(size_of::<Texture>() == size_of::<D3D12_TEXTURE_BARRIER>());
const _: () = assert!(size_of::<Texture>() == size_of::<TextureRecord>());

/// A per-resource buffer barrier (`D3D12_BUFFER_BARRIER`'s exact layout).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Buffer {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
    pub(crate) resource: usize,
    pub(crate) offset: u64,
    pub(crate) size: u64,
}

// D3D12 buffer write access bits (any write requires synchronization on the host).
const BUFFER_WRITE_ACCESS: u32 =
    ACCESS_UNORDERED_ACCESS | ACCESS_COPY_DEST | ACCESS_STREAM_OUTPUT | ACCESS_RTAS_WRITE;

// Access bits that are only valid on textures, never on `D3D12_BUFFER_BARRIER`.
const TEXTURE_ONLY_ACCESS: u32 = ACCESS_RENDER_TARGET
    | ACCESS_DEPTH_STENCIL_WRITE
    | ACCESS_DEPTH_STENCIL_READ
    | ACCESS_RESOLVE_DEST
    | ACCESS_RESOLVE_SOURCE
    | ACCESS_SHADING_RATE_SOURCE;

// Sync bits that are only valid on textures, never on `D3D12_BUFFER_BARRIER`.
const TEXTURE_ONLY_SYNC: u32 = SYNC_DEPTH_STENCIL | SYNC_RENDER_TARGET | SYNC_RESOLVE;

#[inline]
fn normalize_sync(s: u32) -> u32 {
    if (s & SYNC_ALL) != 0 { SYNC_ALL } else { s }
}

#[inline]
fn buffer_sync_valid(sync: [u32; 2]) -> bool {
    (sync[0] & TEXTURE_ONLY_SYNC) == 0 && (sync[1] & TEXTURE_ONLY_SYNC) == 0
}

#[inline]
fn buffer_access_valid(access: [u32; 2]) -> bool {
    const RTAS_ACCESS: u32 = ACCESS_RTAS_READ | ACCESS_RTAS_WRITE;
    access[0] != ACCESS_NO_ACCESS
        && access[1] != ACCESS_NO_ACCESS
        && (access[0] & (TEXTURE_ONLY_ACCESS | RTAS_ACCESS)) == 0
        && (access[1] & (TEXTURE_ONLY_ACCESS | RTAS_ACCESS)) == 0
}

/// Whether a buffer barrier's access pair requires host synchronization (RAW, WAR, WAW, or COMMON).
/// Pure read->read buffer barriers need no GPU barrier because buffers have no layouts in D3D12.
#[inline]
fn buffer_barrier_needs_host(access: [u32; 2]) -> bool {
    access[0] == ACCESS_COMMON
        || access[1] == ACCESS_COMMON
        || access[0] == ACCESS_NO_ACCESS
        || access[1] == ACCESS_NO_ACCESS
        || ((access[0] | access[1]) & BUFFER_WRITE_ACCESS) != 0
}

#[inline]
fn merge_buffer_access(a: u32, b: u32) -> u32 {
    if a == ACCESS_COMMON || b == ACCESS_COMMON || a == ACCESS_NO_ACCESS || b == ACCESS_NO_ACCESS {
        ACCESS_COMMON
    } else {
        a | b
    }
}

/// Resolves a title buffer `ID3D12Resource*` to every overlapping live host
/// `ID3D12Resource` across `heapfeed`, `shadow::BUFFERS`, and `shadow::LOOSE`.
/// Returns `false` if unresolved, empty, inside `pieces`, or aliased (caller falls back to global).
fn resolve_buffer(resource: usize, out: &mut Vec<ID3D12Resource>) -> bool {
    out.clear();
    let res = resource as crate::object::This;
    if res.is_null() {
        return false;
    }
    let Some((ptr, size)) = crate::resource::buffer_bytes(res) else {
        return false;
    };
    if size == 0 {
        return false;
    }
    let start = ptr as u64;
    let Some(end) = start.checked_add(size) else {
        return false;
    };
    if crate::pieces::answer(start).is_some() {
        return false;
    }
    let mut push_unique = |buf: &ID3D12Resource| {
        let raw = buf.as_raw();
        if !out.iter().any(|existing| existing.as_raw() == raw) {
            out.push(buf.clone());
        }
    };
    if let Some((fed, hf_start, hf_len)) = crate::heapfeed::card_buffer()
        && hf_start < end
        && hf_start.saturating_add(hf_len) > start
    {
        if crate::heapfeed::copy_holding(start, size).is_some_and(|s| s.has_element_aliases()) {
            return false;
        }
        push_unique(&fed);
    }
    if !crate::shadow::for_each_overlapping(start, size, |buf| push_unique(buf)) {
        return false;
    }
    !out.is_empty()
}

/// A texture barrier on a host texture (`D3D12_TEXTURE_BARRIER`'s layout):
/// sync, access and layout before and after, the texture (borrowed: whoever
/// records the barrier holds it), the subresource range (an index with no
/// mip count, all of them for `u32::MAX`; or first mip, mips, first slice,
/// slices, first plane, planes) and the flags (1: discard).
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Texture {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
    pub(crate) layout: [u32; 2],
    resource: *mut core::ffi::c_void,
    pub(crate) sub: [u32; 6],
    flags: u32,
}

/// Every subresource of a texture, as a barrier's range.
pub(crate) const WHOLE: [u32; 6] = [ALL_SUBRESOURCES, 0, 0, 0, 0, 0];

/// The title layouts in which the title writes a texture (target,
/// unordered access, depth write, copy and resolve destination, the direct
/// queue's of these): a list whose entry takes a texture to one names it
/// as written for the order between the host queues
/// (`crate::host::HostList::stated`).
fn written_layout(layout: u32) -> bool {
    matches!(layout, 2 | 3 | 4 | 8 | 10 | 20 | 23)
}

/// One side of a title texture entry on the host: the layout, access and
/// sync of the title's `(layout, access, sync)` (the module's notes say why
/// each). `depth_unordered`: the texture is a depth texture the title also
/// asks unordered access for.
fn side(layout: u32, access: u32, sync: u32, depth_unordered: bool) -> (u32, u32, u32) {
    // (ALL names every stage: no other bit goes with it. NONE goes with no
    // access.)
    let with_copy = |sync: u32| {
        if sync & SYNC_ALL != 0 || sync == SYNC_NONE {
            sync
        } else {
            sync | SYNC_COPY
        }
    };
    match layout {
        LAYOUT_DISPLAYED => (LAYOUT_COMMON, ACCESS_COMMON, SYNC_ALL),
        LAYOUT_UNORDERED_ACCESS if depth_unordered => {
            if access == ACCESS_NO_ACCESS {
                (LAYOUT_COMMON, access, sync)
            } else {
                (LAYOUT_COMMON, ACCESS_COMMON, with_copy(sync))
            }
        }
        LAYOUT_SHADER_RESOURCE | LAYOUT_GENERIC_READ | LAYOUT_DIRECT_GENERIC_READ => {
            let layout = if layout == LAYOUT_SHADER_RESOURCE {
                LAYOUT_GENERIC_READ
            } else {
                layout
            };
            if access != ACCESS_NO_ACCESS && access & ACCESS_SHADER_RESOURCE != 0 {
                (layout, access | ACCESS_COPY_SOURCE, with_copy(sync))
            } else {
                (layout, access, sync)
            }
        }
        _ => (layout, access, sync),
    }
}

/// The layout a title texture's host texture is made in for the layout the
/// title creates it with ([`side`]'s; a texture the title creates in no
/// layout, a member of its alias pool, in the common one: the first
/// barrier that names it leaves UNDEFINED, which any layout may be left
/// as).
pub(crate) fn made_in(layout: u32, depth_unordered: bool) -> u32 {
    match side(layout, ACCESS_COMMON, SYNC_ALL, depth_unordered).0 {
        LAYOUT_UNDEFINED => LAYOUT_COMMON,
        layout => layout,
    }
}

/// A legacy resource state the title creates a texture in, as the layout
/// the enhanced barriers specification gives a texture created in it.
pub(crate) fn state_layout(state: u32) -> u32 {
    match crate::host::texture_state(state) {
        0 => LAYOUT_COMMON,
        0x4 => LAYOUT_RENDER_TARGET,
        0x8 => LAYOUT_UNORDERED_ACCESS,
        0x10 => LAYOUT_DEPTH_STENCIL_WRITE,
        0x20 => LAYOUT_DEPTH_STENCIL_READ,
        0x40 | 0x80 | 0xc0 => LAYOUT_SHADER_RESOURCE,
        0x400 => LAYOUT_COPY_DEST,
        0x800 => LAYOUT_COPY_SOURCE,
        0x1000 => LAYOUT_RESOLVE_DEST,
        0x2000 => LAYOUT_RESOLVE_SOURCE,
        0x100_0000 => LAYOUT_SHADING_RATE_SOURCE,
        // Several read states together: with the depth read, the direct
        // queue's (every host queue is one), which holds it.
        state if state & 0x20 != 0 => LAYOUT_DIRECT_GENERIC_READ,
        _ => LAYOUT_GENERIC_READ,
    }
}

/// Whether a texture in host layout `layout` may be used with `access`
/// (one of COPY_SOURCE, COPY_DEST, SHADER_RESOURCE) with no change of
/// layout, by the specification's table of the accesses each layout is
/// compatible with.
pub(crate) fn holds(layout: u32, access: u32) -> bool {
    match access {
        ACCESS_SHADER_RESOURCE => matches!(layout, 0 | 1 | 6 | 18 | 19 | 21),
        ACCESS_COPY_SOURCE => matches!(layout, 0 | 1 | 7 | 18 | 19 | 22),
        ACCESS_COPY_DEST => matches!(layout, 0 | 8 | 18 | 23),
        _ => false,
    }
}

/// Whether `D3D12_BARRIER_SUBRESOURCE_RANGE` `sub` covers flattened
/// `subresource` on a texture of `shape = [mips, slices, planes]`.
pub(crate) fn subresource_in_range(shape: [u32; 3], sub: [u32; 6], subresource: u32) -> bool {
    let [mips, slices, planes] = shape;
    let Some(total) = mips.checked_mul(slices).and_then(|n| n.checked_mul(planes)) else {
        return false;
    };
    if subresource >= total {
        return false;
    }
    if sub[1] == 0 {
        return sub[0] == u32::MAX || sub[0] == subresource;
    }
    let mip = subresource % mips;
    let slice = (subresource / mips) % slices;
    let plane = subresource / (mips * slices);
    mip >= sub[0]
        && mip < sub[0].saturating_add(sub[1])
        && slice >= sub[2]
        && slice < sub[2].saturating_add(sub[3])
        && plane >= sub[4]
        && plane < sub[4].saturating_add(sub[5])
}

/// Resolves the current host layout of flattened `subresource` starting from
/// `initial` and applying barrier `(sub, layout)` entries in recording order.
pub(crate) fn resolve_subresource_layout(
    shape: [u32; 3],
    initial: u32,
    entries: impl IntoIterator<Item = ([u32; 6], u32)>,
    subresource: u32,
) -> Option<u32> {
    let [mips, slices, planes] = shape;
    let total = mips.checked_mul(slices)?.checked_mul(planes)?;
    if subresource >= total {
        return None;
    }
    let mut layout = initial;
    for (sub, stated) in entries {
        if subresource_in_range(shape, sub, subresource) {
            layout = stated;
        }
    }
    Some(layout)
}

/// The texture barriers that take host texture `texture` of a title
/// texture, at a submission (ahead of or behind its lists: the layouts it
/// has are those of the lists submitted, `HostTexture::layouts`), to a
/// layout in which a list of the layer's may use it with `access`
/// ([`ACCESS_COPY_SOURCE`], [`ACCESS_COPY_DEST`] or, for a shader of the
/// layer's that reads it, [`ACCESS_SHADER_RESOURCE`]), and those that take
/// it back: none for a subresource whose layout holds the access. One in
/// no layout (the title's last barrier left it UNDEFINED) is taken from
/// and back to UNDEFINED with no access, as the specification asks.
pub(crate) fn bracket(
    texture: &crate::resource::HostTexture,
    access: u32,
) -> (Vec<Texture>, Vec<Texture>) {
    let mut there = Vec::new();
    let mut back = Vec::new();
    for (sub, layout) in texture.layouts() {
        if holds(layout, access) {
            continue;
        }
        let [to, from] = around(&texture.texture, sub, layout, access);
        there.push(to);
        back.push(from);
    }
    #[cfg(feature = "diagnostics")]
    stats::add(stats::BRACKETS, there.len() as u64);
    (there, back)
}

/// The two barriers that take the subresources `sub` of `texture` from
/// `layout` to the layout of `access` ([`ACCESS_COPY_SOURCE`],
/// [`ACCESS_COPY_DEST`] or [`ACCESS_SHADER_RESOURCE`]) and back.
pub(crate) fn around(
    texture: &ID3D12Resource,
    sub: [u32; 6],
    layout: u32,
    access: u32,
) -> [Texture; 2] {
    use windows::core::Interface;
    let (to, used) = match access {
        ACCESS_COPY_DEST => (LAYOUT_COPY_DEST, SYNC_COPY),
        ACCESS_SHADER_RESOURCE => (LAYOUT_SHADER_RESOURCE, SYNC_ALL_SHADING),
        _ => (LAYOUT_COPY_SOURCE, SYNC_COPY),
    };
    let resource = texture.as_raw();
    // (UNDEFINED holds no access, and is left and entered with no sync.)
    let (sync, held) = if layout == LAYOUT_UNDEFINED {
        (SYNC_NONE, ACCESS_NO_ACCESS)
    } else {
        (SYNC_ALL, ACCESS_COMMON)
    };
    [
        Texture {
            sync: [sync, used],
            access: [held, access],
            layout: [layout, to],
            resource,
            sub,
            flags: 0,
        },
        Texture {
            sync: [used, sync],
            access: [access, held],
            layout: [to, layout],
            resource,
            sub,
            flags: 0,
        },
    ]
}

/// Diagnostics (the pass recorder's and the capture's copies inside a
/// title list): the two barriers around a copy out of the first
/// subresource of title texture `texture` where a command of the title's
/// in the list just used it with legacy state `last`
/// (`crate::host::HostList::last_use`), by the layout that use needs: a
/// target's, an unordered access view's, a written depth plane's. None
/// where the layout holds the copy's read: any use that reads the texture
/// through a shader's view ([`side`]), and unordered access to a depth
/// texture, which is its twin's. (Not told apart: a depth view that
/// writes the stencil plane alone, which has the depth plane in a read
/// layout; a depth view that writes no plane and is not sampled, whose
/// layout, DEPTH_STENCIL_READ, does not hold the copy's read.)
#[cfg(feature = "diagnostics")]
pub(crate) fn read_first(texture: &ID3D12Resource, last: u32, depth: bool) -> Option<[Texture; 2]> {
    let layout = match last {
        0x4 => LAYOUT_RENDER_TARGET,
        0x8 if !depth => LAYOUT_UNORDERED_ACCESS,
        0x10 => LAYOUT_DEPTH_STENCIL_WRITE,
        _ => return None,
    };
    Some(around(
        texture,
        [0, 0, 0, 0, 0, 0],
        layout,
        ACCESS_COPY_SOURCE,
    ))
}

/// One `Barrier` call of the texture barriers `barriers` into `list`, a
/// list of the layer's own (nothing for none).
pub(crate) fn record_textures(list: &ID3D12GraphicsCommandList, barriers: &[Texture]) {
    if barriers.is_empty() {
        return;
    }
    match list.cast::<ID3D12GraphicsCommandList7>() {
        Ok(list7) => record(&list7, &[], &[], barriers),
        Err(e) => crate::host::fail(format_args!(
            "a host list is no ID3D12GraphicsCommandList7 ({e})"
        )),
    }
}

/// Like [`record_textures`], but sanitizes barriers when `list` is a
/// `D3D12_COMMAND_LIST_TYPE_COMPUTE` command list.
pub(crate) fn record_textures_for(list: &HostList, barriers: &[Texture]) {
    if barriers.is_empty() {
        return;
    }
    record_for(list, &[], &[], barriers);
}

/// The barriers that take the whole of a depth texture from the common
/// layout to DEPTH_STENCIL_WRITE and back: around the pass that draws a
/// depth plane's twin into the plane (`crate::host::HostList::twin_out`),
/// where an entry takes the whole texture out of UNORDERED_ACCESS.
pub(crate) fn depth_written(texture: &crate::resource::HostTexture) -> [Texture; 2] {
    use windows::core::Interface;
    let resource = texture.texture.as_raw();
    let (common, write) = (LAYOUT_COMMON, LAYOUT_DEPTH_STENCIL_WRITE);
    [
        Texture {
            sync: [SYNC_ALL, SYNC_DEPTH_STENCIL],
            access: [ACCESS_COMMON, ACCESS_DEPTH_STENCIL_WRITE],
            layout: [common, write],
            resource,
            sub: WHOLE,
            flags: 0,
        },
        Texture {
            sync: [SYNC_DEPTH_STENCIL, SYNC_ALL],
            access: [ACCESS_DEPTH_STENCIL_WRITE, ACCESS_COMMON],
            layout: [write, common],
            resource,
            sub: WHOLE,
            flags: 0,
        },
    ]
}

/// A global barrier: sync before and after, access before and after
/// (`D3D12_GLOBAL_BARRIER`'s layout).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Global {
    pub(crate) sync: [u32; 2],
    pub(crate) access: [u32; 2],
}

/// What a group of an unknown type or an entry with a value outside the
/// title's mappings becomes: everything before, everything after.
pub(crate) const FULL: Global = Global {
    sync: [SYNC_ALL, SYNC_ALL],
    access: [ACCESS_COMMON, ACCESS_COMMON],
};

impl Global {
    /// Whether what follows it reads indirect arguments behind it: SyncAfter
    /// covers execute-indirect and AccessAfter names indirect arguments or
    /// any access (the test vkd3d-proton makes,
    /// `d3d12_barrier_invalidates_indirect_arguments`).
    pub(crate) fn orders_indirect(&self) -> bool {
        self.sync[1] & (SYNC_ALL | SYNC_EXECUTE_INDIRECT) != 0
            && (self.access[1] == ACCESS_COMMON || self.access[1] & ACCESS_INDIRECT_ARGUMENT != 0)
    }

    /// Whether D3D12 takes its access pair in a global barrier. A global
    /// barrier changes no texture's layout, so it "may not be used in
    /// transitions that otherwise would require a layout change"
    /// (Microsoft's D3D12EnhancedBarriers.md, "Global Barriers"; the debug
    /// layer's id 1331, and the list does not close): the accesses a
    /// texture can be given, before and after together, must be ones a
    /// single layout allows ([`LAYOUTS`]; that this is the runtime's test
    /// is read from its two refusals, DEPTH_STENCIL_WRITE to
    /// SHADER_RESOURCE and the rule for COMMON, not from the
    /// specification). Any access before (COMMON) goes with any after
    /// alone, and NO_ACCESS is no global barrier's.
    fn global_takes(&self) -> bool {
        let [before, after] = self.access;
        if before == ACCESS_COMMON || after == ACCESS_COMMON {
            return after == ACCESS_COMMON && before != ACCESS_NO_ACCESS;
        }
        if before == ACCESS_NO_ACCESS || after == ACCESS_NO_ACCESS {
            return false;
        }
        let textures = (before | after) & LAYOUTS.iter().fold(0, |all, l| all | l);
        LAYOUTS.iter().any(|layout| textures & !layout == 0)
    }

    /// Whether its values are in the image of the title's mappings.
    fn known(&self) -> bool {
        let access = |a: u32| a == ACCESS_NO_ACCESS || a & !ACCESS_IMAGE == 0;
        self.sync.iter().all(|&s| s & !SYNC_IMAGE == 0) && self.access.iter().all(|&a| access(a))
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn text(&self) -> String {
        format!(
            "sync {}>{} access {}>{}",
            sync_name(self.sync[0]),
            sync_name(self.sync[1]),
            access_name(self.access[0]),
            access_name(self.access[1])
        )
    }
}

#[cfg(feature = "diagnostics")]
const SYNC_NAMES: [(u32, &str); 19] = [
    (0x1, "ALL"),
    (0x2, "DRAW"),
    (0x4, "INDEX_INPUT"),
    (0x8, "VERTEX_SHADING"),
    (0x10, "PIXEL_SHADING"),
    (0x20, "DEPTH_STENCIL"),
    (0x40, "RENDER_TARGET"),
    (0x80, "COMPUTE_SHADING"),
    (0x100, "RAYTRACING"),
    (0x200, "COPY"),
    (0x400, "RESOLVE"),
    (0x800, "EXECUTE_INDIRECT"),
    (0x1000, "ALL_SHADING"),
    (0x2000, "NON_PIXEL_SHADING"),
    (0x4000, "EMIT_RTAS_POSTBUILD_INFO"),
    (0x8000, "CLEAR_UAV"),
    (0x80_0000, "BUILD_RTAS"),
    (0x100_0000, "COPY_RTAS"),
    (0x8000_0000, "SPLIT"),
];

#[cfg(feature = "diagnostics")]
const ACCESS_NAMES: [(u32, &str); 18] = [
    (0x1, "VERTEX_BUFFER"),
    (0x2, "CONSTANT_BUFFER"),
    (0x4, "INDEX_BUFFER"),
    (0x8, "RENDER_TARGET"),
    (0x10, "UNORDERED_ACCESS"),
    (0x20, "DEPTH_STENCIL_WRITE"),
    (0x40, "DEPTH_STENCIL_READ"),
    (0x80, "SHADER_RESOURCE"),
    (0x100, "STREAM_OUTPUT"),
    (0x200, "INDIRECT_ARGUMENT"),
    (0x400, "COPY_DEST"),
    (0x800, "COPY_SOURCE"),
    (0x1000, "RESOLVE_DEST"),
    (0x2000, "RESOLVE_SOURCE"),
    (0x4000, "RTAS_READ"),
    (0x8000, "RTAS_WRITE"),
    (0x1_0000, "SHADING_RATE_SOURCE"),
    (0x8000_0000, "NO_ACCESS"),
];

/// The names of the bits of `value`, joined by `|`; bits without a name in
/// hex; `zero` for none.
#[cfg(feature = "diagnostics")]
fn bit_names(value: u32, names: &[(u32, &str)], zero: &str) -> String {
    if value == 0 {
        return zero.to_owned();
    }
    let mut text = String::new();
    let mut left = value;
    for &(bit, name) in names {
        if value & bit != 0 {
            if !text.is_empty() {
                text.push('|');
            }
            text.push_str(name);
            left &= !bit;
        }
    }
    if left != 0 {
        if !text.is_empty() {
            text.push('|');
        }
        text.push_str(&format!("{left:#x}"));
    }
    text
}

#[cfg(feature = "diagnostics")]
fn sync_name(sync: u32) -> String {
    bit_names(sync, &SYNC_NAMES, "NONE")
}

#[cfg(feature = "diagnostics")]
fn access_name(access: u32) -> String {
    bit_names(access, &ACCESS_NAMES, "COMMON")
}

#[cfg(feature = "diagnostics")]
fn layout_name(layout: u32) -> String {
    if layout == u32::MAX {
        "UNDEFINED".to_owned()
    } else {
        layout.to_string()
    }
}

/// What a title call states, read.
#[derive(Default)]
pub(crate) struct Read {
    /// Entries kept, as global barriers, in the title's order.
    pub(crate) kept: Vec<Global>,
    /// Narrowed per-resource buffer barriers (`AETOS_NARROW_BARRIERS`).
    buffers: Vec<Buffer>,
    /// Live host buffer handles retained for `buffers` (handed to `list.keep()`).
    kept_buffers: Vec<ID3D12Resource>,
    /// Reusable scratch buffer for [`resolve_buffer`].
    resolve_scratch: Vec<ID3D12Resource>,
    /// Entries dropped: SyncBefore NONE; SyncAfter NONE (SyncBefore not).
    pub(crate) dropped: [u32; 2],
    /// Whether a kept entry orders execute-indirect after it
    /// ([`Global::orders_indirect`]).
    pub(crate) orders_indirect: bool,
    /// Kept entries given the clamp's read ([`Read::widen`]).
    widened: u32,
    /// Kept entries given any access ([`Read::host_access`]).
    any_access: u32,
    /// The call's texture entries as barriers on the host textures, in the
    /// title's order ([`Read::texture`]), and the host textures they
    /// borrow.
    textures: Vec<Texture>,
    copies: Vec<std::sync::Arc<crate::resource::HostTexture>>,
    /// What each of `textures` says of its texture to the list
    /// (`crate::host::HostList::stated`): its place in `copies`, and
    /// whether the entry goes to a layout the title writes it in.
    says: Vec<(usize, bool)>,
    /// The entries that take a depth texture with a colour twin into
    /// UNORDERED_ACCESS (true) or out of it: the texture's place in
    /// `copies`, its twin and the entry's subresource range. The twin is
    /// given what the depth texture holds behind the first kind, the depth
    /// texture what the twin holds ahead of the second (not where the
    /// other layout is UNDEFINED: nothing is held).
    twins: Vec<(bool, usize, std::sync::Arc<crate::resource::Twin>, [u32; 6])>,
    /// Texture entries whose texture has no host texture (the host refused
    /// it): not passed.
    refused: u32,
    /// Diagnostics: what the call's texture entries that name a whole
    /// texture state of its layout, one entry a texture in the title's
    /// order: the resource and the layout its last entry goes to; and the
    /// textures of the entries that name a range ([`stated`]).
    #[cfg(feature = "diagnostics")]
    told: Vec<(usize, u32)>,
    #[cfg(feature = "diagnostics")]
    ranged_named: Vec<usize>,
}

/// The groups of a title call `(count, groups)`, read into `read` (emptied
/// first). A group of an unknown type or with a record count outside
/// 1..=1024, a call of more than 256 groups, and an entry with a value
/// outside the title's mappings, become [`FULL`] (counted).
pub(crate) fn read(count: u32, groups: *const u8, read: &mut Read) {
    read.kept.clear();
    read.buffers.clear();
    read.kept_buffers.clear();
    read.dropped = [0; 2];
    read.orders_indirect = false;
    read.widened = 0;
    read.any_access = 0;
    read.textures.clear();
    read.copies.clear();
    read.says.clear();
    read.twins.clear();
    read.refused = 0;
    #[cfg(feature = "diagnostics")]
    {
        read.told.clear();
        read.ranged_named.clear();
    }
    if groups.is_null() || count > MOST_GROUPS {
        #[cfg(feature = "diagnostics")]
        stats::add(stats::UNKNOWN_GROUPS, 1);
        read.keep(FULL);
    } else {
        // SAFETY: the title passes `count` groups.
        let groups = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
        #[cfg(feature = "diagnostics")]
        let mut pairs = stats::PAIRS.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "diagnostics")]
        let pairs = pairs.get_or_insert_with(Default::default);
        #[cfg(feature = "diagnostics")]
        let mut objects = stats::OBJECTS.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(feature = "diagnostics")]
        let objects = objects.get_or_insert_with(Default::default);
        for group in groups {
            if group.records.is_null() || group.count == 0 || group.count > MOST_RECORDS {
                #[cfg(feature = "diagnostics")]
                stats::add(stats::UNKNOWN_GROUPS, 1);
                read.keep(FULL);
                continue;
            }
            match group.kind {
                GROUP_BUFFER => {
                    // SAFETY: the group holds `count` buffer barriers.
                    let records = unsafe {
                        std::slice::from_raw_parts(
                            group.records.cast::<BufferRecord>(),
                            group.count as usize,
                        )
                    };
                    #[cfg(feature = "diagnostics")]
                    stats::add(stats::BUFFER_ENTRIES, u64::from(group.count));
                    let narrow = narrow_barriers_on();
                    for r in records {
                        let g = Global {
                            sync: r.sync,
                            access: r.access,
                        };
                        #[cfg(feature = "diagnostics")]
                        {
                            *pairs.entry(g).or_insert(0) += 1;
                            *objects.entry(r.resource).or_insert(0) += 1;
                        }
                        if narrow {
                            read.take_buffer(r.resource, g);
                        } else {
                            // Even in coalesced-global mode, drop SYNC_NONE and pure
                            // Read->Read buffer barriers before emitting global barriers.
                            if !g.known() {
                                read.keep(FULL);
                                BARRIER_STATS[STAT_GLOBAL_KEPT].fetch_add(1, Ordering::Relaxed);
                            } else if g.sync[0] == SYNC_NONE {
                                read.dropped[0] += 1;
                            } else if g.sync[1] == SYNC_NONE {
                                read.dropped[1] += 1;
                            } else if !buffer_barrier_needs_host(g.access) {
                                BARRIER_STATS[STAT_RR_DROPPED].fetch_add(1, Ordering::Relaxed);
                            } else {
                                read.keep(Global {
                                    sync: [normalize_sync(g.sync[0]), normalize_sync(g.sync[1])],
                                    access: g.access,
                                });
                                BARRIER_STATS[STAT_GLOBAL_KEPT].fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                }
                GROUP_TEXTURE => {
                    // SAFETY: the group holds `count` texture barriers.
                    let records = unsafe {
                        std::slice::from_raw_parts(
                            group.records.cast::<TextureRecord>(),
                            group.count as usize,
                        )
                    };
                    #[cfg(feature = "diagnostics")]
                    stats::add(stats::TEXTURE_ENTRIES, u64::from(group.count));
                    for r in records {
                        #[cfg(feature = "diagnostics")]
                        {
                            *pairs
                                .entry(Global {
                                    sync: r.sync,
                                    access: r.access,
                                })
                                .or_insert(0) += 1;
                            if r.sub[1] != 0 || r.sub[0] != ALL_SUBRESOURCES {
                                read.ranged_named.push(r.resource);
                            } else if let Some(t) = read.told.iter_mut().find(|t| t.0 == r.resource)
                            {
                                t.1 = r.layout[1];
                            } else {
                                read.told.push((r.resource, r.layout[1]));
                            }
                        }
                        read.texture(r);
                    }
                }
                _ => {
                    #[cfg(feature = "diagnostics")]
                    stats::add(stats::UNKNOWN_GROUPS, 1);
                    read.keep(FULL);
                }
            }
        }
    }
    #[cfg(feature = "diagnostics")]
    {
        stats::add(stats::PASSED, read.kept.len() as u64);
        stats::add(stats::DROPPED_BEFORE, u64::from(read.dropped[0]));
        stats::add(stats::DROPPED_AFTER, u64::from(read.dropped[1]));
        stats::add(stats::CALLS, 1);
        stats::add(stats::TEXTURES_PASSED, read.textures.len() as u64);
        stats::add(stats::TEXTURES_REFUSED, u64::from(read.refused));
        if read.kept.is_empty() && read.textures.is_empty() {
            stats::add(stats::EMPTY_CALLS, 1);
        }
        if read.orders_indirect {
            stats::add(stats::CALLS_ORDERING_INDIRECT, 1);
        }
    }
}

impl Read {
    /// Processes a `GROUP_BUFFER` entry under `AETOS_NARROW_BARRIERS`:
    /// drops `SYNC_NONE` and pure read->read no-ops, resolves valid buffer entries
    /// to per-resource `D3D12_BUFFER_BARRIER`s (coalescing entries targeting the
    /// same host buffer), and falls back safely to `self.take(g)` otherwise.
    fn take_buffer(&mut self, resource: usize, mut g: Global) {
        if !g.known() {
            self.keep(FULL);
            BARRIER_STATS[STAT_GLOBAL_KEPT].fetch_add(1, Ordering::Relaxed);
            return;
        }
        if g.sync[0] == 0 {
            self.dropped[0] += 1;
            return;
        }
        if g.sync[1] == 0 {
            self.dropped[1] += 1;
            return;
        }
        g.sync = [normalize_sync(g.sync[0]), normalize_sync(g.sync[1])];
        if !buffer_barrier_needs_host(g.access) {
            BARRIER_STATS[STAT_RR_DROPPED].fetch_add(1, Ordering::Relaxed);
            return;
        }
        if buffer_sync_valid(g.sync)
            && buffer_access_valid(g.access)
            && resolve_buffer(resource, &mut self.resolve_scratch)
        {
            if g.orders_indirect() {
                self.orders_indirect = true;
            }
            for res in self.resolve_scratch.drain(..) {
                let raw = res.as_raw() as usize;
                if let Some(existing) = self.buffers.iter_mut().find(|b| b.resource == raw) {
                    existing.sync = [
                        normalize_sync(existing.sync[0] | g.sync[0]),
                        normalize_sync(existing.sync[1] | g.sync[1]),
                    ];
                    existing.access = [
                        merge_buffer_access(existing.access[0], g.access[0]),
                        merge_buffer_access(existing.access[1], g.access[1]),
                    ];
                } else {
                    self.buffers.push(Buffer {
                        sync: g.sync,
                        access: g.access,
                        resource: raw,
                        offset: 0,
                        size: u64::MAX,
                    });
                    self.kept_buffers.push(res);
                }
            }
            BARRIER_STATS[STAT_NARROWED].fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.take(g);
        BARRIER_STATS[STAT_GLOBAL_KEPT].fetch_add(1, Ordering::Relaxed);
    }

    /// The kept entries that order execute-indirect after them also order
    /// the clamp's read of the record, a compute shader's (`crate::indirect`)
    /// that stands between them and the fetch: SyncAfter EXECUTE_INDIRECT gets
    /// COMPUTE_SHADING, AccessAfter INDIRECT_ARGUMENT gets SHADER_RESOURCE.
    /// (vkd3d-proton's mapping of the two has both already; D3D12 does not
    /// promise it.)
    fn widen(&mut self) {
        for g in &mut self.kept {
            let before = *g;
            if g.sync[1] & SYNC_EXECUTE_INDIRECT != 0 && (g.sync[1] & SYNC_ALL) == 0 {
                g.sync[1] |= SYNC_COMPUTE_SHADING;
            }
            if g.access[1] & ACCESS_INDIRECT_ARGUMENT != 0 {
                g.access[1] |= ACCESS_SHADER_RESOURCE;
            }
            self.widened += u32::from(*g != before);
        }
        for b in &mut self.buffers {
            let before = *b;
            if b.sync[1] & SYNC_EXECUTE_INDIRECT != 0 && (b.sync[1] & SYNC_ALL) == 0 {
                b.sync[1] |= SYNC_COMPUTE_SHADING;
            }
            if b.access[1] & ACCESS_INDIRECT_ARGUMENT != 0 {
                b.access[1] |= ACCESS_SHADER_RESOURCE;
            }
            self.widened += u32::from(*b != before);
        }
    }

    /// The kept entries whose access pair D3D12 refuses in a global barrier
    /// ([`Global::global_takes`]: the title states them of one buffer)
    /// keep their syncs, which order, and name any access before and
    /// after.
    fn host_access(&mut self) {
        for g in &mut self.kept {
            if !g.global_takes() {
                g.access = [ACCESS_COMMON, ACCESS_COMMON];
                self.any_access += 1;
            }
        }
        #[cfg(feature = "diagnostics")]
        stats::add(stats::ANY_ACCESS, u64::from(self.any_access));
    }

    /// Coalesces duplicate and redundant global barriers in `kept` within the
    /// same `Barrier()` call: `FULL` subsumes all others, identical entries are
    /// deduplicated, and entries with matching `(sync[0], sync[1])` merge their
    /// access masks when neither side uses `NO_ACCESS`.
    fn coalesce(&mut self) {
        if self.kept.len() <= 1 {
            return;
        }
        if self.kept.contains(&FULL) {
            self.kept.clear();
            self.kept.push(FULL);
            return;
        }
        let mut out: Vec<Global> = Vec::with_capacity(self.kept.len());
        let merge_access = |a: u32, b: u32| -> Option<u32> {
            if a == b {
                return Some(a);
            }
            if a == ACCESS_NO_ACCESS || b == ACCESS_NO_ACCESS {
                return None;
            }
            if a == ACCESS_COMMON || b == ACCESS_COMMON {
                return Some(ACCESS_COMMON);
            }
            Some(a | b)
        };
        for g in self.kept.drain(..) {
            let mut merged = false;
            for existing in &mut out {
                if existing.sync == g.sync
                    && let (Some(a0), Some(a1)) = (
                        merge_access(existing.access[0], g.access[0]),
                        merge_access(existing.access[1], g.access[1]),
                    )
                {
                    existing.access = [a0, a1];
                    merged = true;
                    break;
                }
            }
            if !merged {
                out.push(g);
            }
        }
        self.kept = out;
    }

    /// One texture entry of a group, as a barrier on the texture's host
    /// texture (made now if it is not: the module's notes), with what it
    /// says to the list and to the texture's twin.
    fn texture(&mut self, r: &TextureRecord) {
        use windows::core::Interface;
        let resource = r.resource as crate::object::This;
        let Some((copy, twin)) = (!resource.is_null())
            .then(|| crate::resource::host_side(resource))
            .flatten()
        else {
            self.refused += 1;
            return;
        };
        // A texture of the layer's own (an object at a loaded handle,
        // `crate::resource::HostTexture::rest`): its uses move it.
        if copy.rest().is_some() {
            return;
        }
        let depth_unordered = crate::resource::depth_and_unordered(resource);
        let [before, after] =
            [0, 1].map(|i| side(r.layout[i], r.access[i], r.sync[i], depth_unordered));
        let at = match self
            .copies
            .iter()
            .position(|c| std::sync::Arc::ptr_eq(c, &copy))
        {
            Some(at) => at,
            None => {
                self.copies.push(copy.clone());
                self.copies.len() - 1
            }
        };
        if let Some(twin) = twin {
            // The shaders' unordered access is the twin's, a texture the
            // entry does not name: its sync and access also as a global
            // barrier, which orders the twin's writes and reads as the
            // entry orders the depth texture's.
            self.take(Global {
                sync: r.sync,
                access: r.access,
            });
            let [from, to] = r.layout;
            if to == LAYOUT_UNORDERED_ACCESS
                && !matches!(from, LAYOUT_UNORDERED_ACCESS | LAYOUT_UNDEFINED)
            {
                self.twins.push((true, at, twin, r.sub));
            } else if from == LAYOUT_UNORDERED_ACCESS
                && !matches!(to, LAYOUT_UNORDERED_ACCESS | LAYOUT_UNDEFINED)
            {
                self.twins.push((false, at, twin, r.sub));
            }
        }
        self.textures.push(Texture {
            sync: [before.2, after.2],
            access: [before.1, after.1],
            layout: [before.0, after.0],
            resource: copy.texture.as_raw(),
            sub: r.sub,
            flags: r.flags,
        });
        self.says.push((at, written_layout(r.layout[1])));
    }

    fn keep(&mut self, g: Global) {
        self.orders_indirect |= g.orders_indirect();
        self.kept.push(g);
    }

    /// One entry of a group: kept, dropped, or made [`FULL`].
    fn take(&mut self, g: Global) {
        if !g.known() {
            #[cfg(feature = "diagnostics")]
            stats::add(stats::UNKNOWN_VALUES, 1);
            self.keep(FULL);
        } else if g.sync[0] == SYNC_NONE {
            self.dropped[0] += 1;
        } else if g.sync[1] == SYNC_NONE {
            self.dropped[1] += 1;
        } else {
            self.keep(g);
        }
    }
}

/// The ops line of a title call `(count, groups)` that [`read`] read into
/// `read`: each entry in the title's order, then what was kept, and what the
/// host was given (`recorded`).
#[cfg(feature = "diagnostics")]
pub(crate) fn describe(count: u32, groups: *const u8, read: &Read, recorded: &str) -> String {
    let mut text = String::from("title barriers:");
    if groups.is_null() || count > MOST_GROUPS {
        text.push_str(&format!(" {count} groups at {groups:?}: not read"));
    } else {
        // SAFETY: as in `read`.
        let groups = unsafe { std::slice::from_raw_parts(groups.cast::<Group>(), count as usize) };
        let mut first = true;
        for group in groups {
            let mut entry = |s: String| {
                text.push_str(if first { " " } else { "; " });
                text.push_str(&s);
                first = false;
            };
            match group.kind {
                _ if group.records.is_null() || group.count == 0 || group.count > MOST_RECORDS => {
                    entry(format!(
                        "group of type {} with {} records: not read",
                        group.kind, group.count
                    ))
                }
                GROUP_BUFFER => {
                    // SAFETY: as in `read`.
                    let records = unsafe {
                        std::slice::from_raw_parts(
                            group.records.cast::<BufferRecord>(),
                            group.count as usize,
                        )
                    };
                    for r in records {
                        let range = if (r.offset, r.size) == (0, u64::MAX) {
                            String::new()
                        } else {
                            format!(" range {:#x}+{:#x}", r.offset, r.size)
                        };
                        entry(format!(
                            "buffer {:#x}{range} {}",
                            r.resource,
                            Global {
                                sync: r.sync,
                                access: r.access
                            }
                            .text()
                        ));
                    }
                }
                GROUP_TEXTURE => {
                    // SAFETY: as in `read`.
                    let records = unsafe {
                        std::slice::from_raw_parts(
                            group.records.cast::<TextureRecord>(),
                            group.count as usize,
                        )
                    };
                    for r in records {
                        let s = r.sub;
                        entry(format!(
                            "texture {:#x} sub {}+{} {}+{} plane {}+{} {} layout {}>{} flags {:#x}",
                            r.resource,
                            s[0],
                            s[1],
                            s[2],
                            s[3],
                            s[4],
                            s[5],
                            Global {
                                sync: r.sync,
                                access: r.access
                            }
                            .text(),
                            layout_name(r.layout[0]),
                            layout_name(r.layout[1]),
                            r.flags
                        ));
                    }
                }
                kind => entry(format!(
                    "group of unknown type {kind} with {} records",
                    group.count
                )),
            }
        }
    }
    let widened = if read.widened > 0 {
        format!(
            " ({} given COMPUTE_SHADING / SHADER_RESOURCE for the clamp's read)",
            read.widened
        )
    } else {
        String::new()
    };
    let widened = if read.any_access > 0 {
        format!(
            "{widened} ({} given any access: pairs no global barrier takes)",
            read.any_access
        )
    } else {
        widened
    };
    text.push_str(&format!(
        " -> {} global{widened}, {} dropped (SyncBefore NONE {}, SyncAfter NONE {}){}; {recorded}",
        read.kept.len(),
        read.dropped[0] + read.dropped[1],
        read.dropped[0],
        read.dropped[1],
        if read.orders_indirect {
            ", orders execute-indirect"
        } else {
            ""
        },
    ));
    text
}

/// A wait of the layer's own: what follows it, and why.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    /// After the clamp's dispatch, before the executions read its scratch
    /// (`crate::indirect`).
    ClampAfter,
    /// Before a copy on the card (`crate::list` `copy_owned`, the texture
    /// and buffer copies of memory the GPU owns).
    CopyBefore,
    /// Between the two copies through a list buffer of `copy_owned`.
    CopyBetween,
    /// After a copy on the card.
    CopyAfter,
    /// Before the byte dump's copies (`LARP_DUMP_DRAW_BYTES`).
    #[cfg(feature = "diagnostics")]
    Dump,
}

impl Wait {
    /// The global barrier it is: from the accesses that may have written
    /// what follows reads, to the access that follows.
    /// - After the clamp: its compute writes before; the fetch after.
    /// - Before a copy: shader accesses before (copies before it waited
    ///   behind them already); the copy after, named by its sync alone.
    /// - Between the two copies through a list buffer: the first copy's
    ///   read of a range the second writes.
    /// - After a copy: its writes before; anything after.
    /// - Before the dump's copies: anything before; the copies after.
    ///
    /// A global barrier whose access before is any (COMMON) has any after:
    /// D3D12 refuses another (the list does not close; vkd3d-proton takes
    /// it), so such a wait names what follows by its sync.
    fn global(self) -> Global {
        match self {
            Wait::ClampAfter => Global {
                sync: [SYNC_COMPUTE_SHADING, SYNC_EXECUTE_INDIRECT],
                access: [ACCESS_UNORDERED_ACCESS, ACCESS_INDIRECT_ARGUMENT],
            },
            Wait::CopyBefore => Global {
                sync: [SYNC_ALL_SHADING, SYNC_COPY],
                access: [ACCESS_COMMON, ACCESS_COMMON],
            },
            Wait::CopyBetween => Global {
                sync: [SYNC_COPY, SYNC_COPY],
                access: [ACCESS_COPY_SOURCE, ACCESS_COPY_DEST],
            },
            Wait::CopyAfter => Global {
                sync: [SYNC_COPY, SYNC_ALL],
                access: [ACCESS_COPY_DEST, ACCESS_COMMON],
            },
            #[cfg(feature = "diagnostics")]
            Wait::Dump => Global {
                sync: [SYNC_ALL, SYNC_COPY],
                access: [ACCESS_COMMON, ACCESS_COMMON],
            },
        }
    }

    #[cfg(feature = "diagnostics")]
    fn name(self) -> &'static str {
        match self {
            Wait::ClampAfter => "after a clamp",
            Wait::CopyBefore => "before a copy on the card",
            Wait::CopyBetween => "between the copies through a list buffer",
            Wait::CopyAfter => "after a copy on the card",
            Wait::Dump => "before the dump's copies of the draw above",
        }
    }

    #[cfg(feature = "diagnostics")]
    fn site(self) -> usize {
        match self {
            Wait::ClampAfter => stats::SITE_CLAMP_AFTER,
            Wait::CopyBefore => stats::SITE_COPY_BEFORE,
            Wait::CopyBetween => stats::SITE_COPY_BETWEEN,
            Wait::CopyAfter => stats::SITE_COPY_AFTER,
            Wait::Dump => stats::SITE_DUMP,
        }
    }
}

/// Pending enhanced barriers queued on a [`HostList`] to be coalesced into a
/// single `ID3D12GraphicsCommandList7::Barrier` call before the next GPU
/// command that depends on them.
#[derive(Default)]
pub(crate) struct Pending {
    globals: Vec<Global>,
    buffers: Vec<Buffer>,
    textures: Vec<Texture>,
}

// SAFETY: `Texture.resource` and `Buffer.resource` hold raw `ID3D12Resource*` pointers
// whose backing resources are retained in `HostList` until `HostList::clear()`.
unsafe impl Send for Pending {}

impl Pending {
    pub(crate) fn clear(&mut self) {
        self.globals.clear();
        self.buffers.clear();
        self.textures.clear();
    }

    fn is_empty(&self) -> bool {
        self.globals.is_empty() && self.buffers.is_empty() && self.textures.is_empty()
    }

    /// Returns true if any incoming texture or buffer barrier targets a host
    /// resource already present in `self`.
    fn overlaps(&self, incoming_buffers: &[Buffer], incoming_textures: &[Texture]) -> bool {
        (!self.textures.is_empty()
            && !incoming_textures.is_empty()
            && incoming_textures
                .iter()
                .any(|t| self.textures.iter().any(|p| p.resource == t.resource)))
            || (!self.buffers.is_empty()
                && !incoming_buffers.is_empty()
                && incoming_buffers
                    .iter()
                    .any(|b| self.buffers.iter().any(|p| p.resource == b.resource)))
    }

    fn push_batch(&mut self, globals: &[Global], buffers: &[Buffer], textures: &[Texture]) {
        for &g in globals {
            if !self.globals.contains(&g) {
                self.globals.push(g);
            }
        }
        self.buffers.extend_from_slice(buffers);
        self.textures.extend_from_slice(textures);
    }
}

/// Queues `globals`, `buffers`, and `textures` onto `list`'s pending barrier batch,
/// flushing first if an incoming barrier targets a resource already pending.
pub(crate) fn enqueue(list: &HostList, globals: &[Global], textures: &[Texture]) {
    enqueue_all(list, globals, &[], textures);
}

fn enqueue_all(list: &HostList, globals: &[Global], buffers: &[Buffer], textures: &[Texture]) {
    if globals.is_empty() && buffers.is_empty() && textures.is_empty() {
        return;
    }
    let mut pending = list
        .pending_barriers
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if pending.overlaps(buffers, textures) {
        {
            let _prof_d3d = crate::prof::scope(crate::prof::Bucket::BarriersD3d12);
            record_for(list, &pending.globals, &pending.buffers, &pending.textures);
        }
        pending.clear();
    }
    pending.push_batch(globals, buffers, textures);
    list.has_pending_barriers
        .store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Flushes any pending coalesced barriers on `list` into a single
/// `ID3D12GraphicsCommandList7::Barrier` call. Fast-path is a single relaxed
/// atomic load when no barriers are pending.
#[inline]
pub(crate) fn flush(list: &HostList) {
    if !list
        .has_pending_barriers
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return;
    }
    flush_slow(list);
}

#[cold]
#[inline(never)]
fn flush_slow(list: &HostList) {
    let mut pending = list
        .pending_barriers
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if !pending.is_empty() {
        {
            let _prof_d3d = crate::prof::scope(crate::prof::Bucket::BarriersD3d12);
            record_for(list, &pending.globals, &pending.buffers, &pending.textures);
        }
        pending.clear();
    }
    list.has_pending_barriers
        .store(false, std::sync::atomic::Ordering::Relaxed);
}

/// Records the wait `wait` of the layer's own into `list`: its global
/// barrier ([`Wait::global`]), coalesced with any pending barriers and flushed
/// immediately.
pub(crate) fn wait(list: &HostList, wait: Wait) {
    #[cfg(feature = "diagnostics")]
    {
        let line = || {
            format!(
                "wait (ours, {}): global {}",
                wait.name(),
                wait.global().text()
            )
        };
        if wait == Wait::Dump {
            // (Not the dump's draw's number for what follows.)
            crate::capture::keep_last_op(|| list.note_op(line));
        } else {
            list.note_op(line);
        }
        recorded(list, wait.site());
    }
    #[cfg(feature = "diagnostics")]
    crate::passes::by(wait.site());
    enqueue(list, &[wait.global()], &[]);
    flush(list);
}

/// Sanitizes a `D3D12_BARRIER_SYNC` bitmask for `D3D12_COMMAND_LIST_TYPE_COMPUTE`:
/// maps `ALL_SHADING`/`NON_PIXEL_SHADING` to `COMPUTE_SHADING`, strips
/// graphics-only stages, and widens to `SYNC_ALL` if non-`NONE` becomes empty.
pub(crate) fn sanitize_compute_sync(sync: u32) -> u32 {
    if sync == SYNC_NONE {
        return SYNC_NONE;
    }
    if (sync & SYNC_ALL) != 0 {
        return SYNC_ALL;
    }
    const COMPUTE_LEGAL_SYNC: u32 = SYNC_ALL
        | SYNC_COMPUTE_SHADING
        | SYNC_RAYTRACING
        | SYNC_COPY
        | SYNC_EXECUTE_INDIRECT
        | SYNC_PREDICATION
        | SYNC_ALL_SHADING
        | SYNC_NON_PIXEL_SHADING
        | SYNC_EMIT_RTAS_POSTBUILD
        | SYNC_CLEAR_UAV
        | SYNC_BUILD_RTAS
        | SYNC_COPY_RTAS
        | SYNC_SPLIT;
    let mut bits = sync;
    if (bits & (SYNC_ALL_SHADING | SYNC_NON_PIXEL_SHADING)) != 0 {
        bits = (bits & !(SYNC_ALL_SHADING | SYNC_NON_PIXEL_SHADING)) | SYNC_COMPUTE_SHADING;
    }
    let filtered = bits & COMPUTE_LEGAL_SYNC;
    if filtered == 0 { SYNC_ALL } else { filtered }
}

/// Sanitizes a `D3D12_BARRIER_ACCESS` bitmask for `D3D12_COMMAND_LIST_TYPE_COMPUTE`.
pub(crate) fn sanitize_compute_access(access: u32) -> u32 {
    if access == ACCESS_COMMON || access == ACCESS_NO_ACCESS {
        return access;
    }
    const COMPUTE_LEGAL_ACCESS: u32 = ACCESS_CONSTANT_BUFFER
        | ACCESS_UNORDERED_ACCESS
        | ACCESS_SHADER_RESOURCE
        | ACCESS_INDIRECT_ARGUMENT
        | ACCESS_PREDICATION
        | ACCESS_COPY_DEST
        | ACCESS_COPY_SOURCE
        | ACCESS_RTAS_READ
        | ACCESS_RTAS_WRITE;
    let filtered = access & COMPUTE_LEGAL_ACCESS;
    if filtered == 0 {
        ACCESS_COMMON
    } else {
        filtered
    }
}

/// Sanitizes a `(sync, access)` pair for `D3D12_COMMAND_LIST_TYPE_COMPUTE`,
/// enforcing `SYNC_NONE <-> ACCESS_NO_ACCESS` and full D3D12 sync/access
/// compatibility for every remaining access bit.
pub(crate) fn sanitize_compute_sync_access(sync: u32, access: u32) -> (u32, u32) {
    let mut s = sanitize_compute_sync(sync);
    if s == SYNC_NONE {
        return (SYNC_NONE, ACCESS_NO_ACCESS);
    }
    let a = sanitize_compute_access(access);
    if a == ACCESS_NO_ACCESS {
        return (SYNC_NONE, ACCESS_NO_ACCESS);
    }
    if (s & SYNC_ALL) != 0 {
        return (SYNC_ALL, a);
    }
    // Ensure every remaining access bit has at least one legally compatible sync bit.
    if (a & (ACCESS_SHADER_RESOURCE | ACCESS_CONSTANT_BUFFER)) != 0
        && (s & (SYNC_COMPUTE_SHADING | SYNC_RAYTRACING | SYNC_NON_PIXEL_SHADING | SYNC_ALL_SHADING))
            == 0
    {
        s |= SYNC_COMPUTE_SHADING;
    }
    if (a & ACCESS_UNORDERED_ACCESS) != 0
        && (s & (SYNC_COMPUTE_SHADING | SYNC_RAYTRACING | SYNC_CLEAR_UAV | SYNC_ALL_SHADING)) == 0
    {
        s |= SYNC_COMPUTE_SHADING;
    }
    if (a & (ACCESS_COPY_DEST | ACCESS_COPY_SOURCE)) != 0 && (s & SYNC_COPY) == 0 {
        s |= SYNC_COPY;
    }
    if (a & (ACCESS_INDIRECT_ARGUMENT | ACCESS_PREDICATION)) != 0
        && (s & (SYNC_EXECUTE_INDIRECT | SYNC_PREDICATION)) == 0
    {
        s |= SYNC_EXECUTE_INDIRECT;
    }
    if (a & ACCESS_RTAS_READ) != 0
        && (s & (SYNC_COMPUTE_SHADING | SYNC_RAYTRACING | SYNC_BUILD_RTAS | SYNC_COPY_RTAS)) == 0
    {
        s |= SYNC_COMPUTE_SHADING;
    }
    if (a & ACCESS_RTAS_WRITE) != 0 && (s & (SYNC_BUILD_RTAS | SYNC_COPY_RTAS)) == 0 {
        s |= SYNC_BUILD_RTAS;
    }
    (s, a)
}

/// Sanitizes a `D3D12_BARRIER_LAYOUT` value for `D3D12_COMMAND_LIST_TYPE_COMPUTE`.
pub(crate) fn sanitize_compute_layout(layout: u32) -> u32 {
    match layout {
        LAYOUT_UNDEFINED
        | LAYOUT_COMMON
        | LAYOUT_GENERIC_READ
        | LAYOUT_UNORDERED_ACCESS
        | LAYOUT_SHADER_RESOURCE
        | LAYOUT_COPY_SOURCE
        | LAYOUT_COPY_DEST
        | 24..=29 /* COMPUTE_QUEUE_* */ => layout,
        _ => LAYOUT_COMMON,
    }
}

/// Sanitizes a legacy `D3D12_RESOURCE_STATES` bitmask for `D3D12_COMMAND_LIST_TYPE_COMPUTE`.
pub(crate) fn sanitize_compute_legacy_state(state: u32) -> u32 {
    const PSR: u32 = 0x80;
    const NON_PSR: u32 = 0x40;
    const LEGAL: u32 = 0x1 /* VCB */
        | 0x8 /* UAV */
        | NON_PSR
        | 0x200 /* INDIRECT */
        | 0x400 /* COPY_DEST */
        | 0x800 /* COPY_SOURCE */
        | 0x40_0000 /* RT_AS */;
    let mut s = state;
    if (s & PSR) != 0 {
        s = (s & !PSR) | NON_PSR;
    }
    s & LEGAL
}

fn sanitize_compute_global(g: Global) -> Option<Global> {
    let (mut s0, mut a0) = sanitize_compute_sync_access(g.sync[0], g.access[0]);
    let (mut s1, mut a1) = sanitize_compute_sync_access(g.sync[1], g.access[1]);
    // Global barriers with SYNC_NONE/NO_ACCESS on either side are invalid (unless
    // dropped as a no-op).
    if s0 == SYNC_NONE && s1 == SYNC_NONE {
        return None;
    }
    if s0 == SYNC_NONE {
        s0 = SYNC_ALL;
        a0 = ACCESS_COMMON;
    }
    if s1 == SYNC_NONE {
        s1 = SYNC_ALL;
        a1 = ACCESS_COMMON;
    }
    if a0 == ACCESS_NO_ACCESS {
        a0 = ACCESS_COMMON;
    }
    if a1 == ACCESS_NO_ACCESS {
        a1 = ACCESS_COMMON;
    }
    let mut out = Global {
        sync: [s0, s1],
        access: [a0, a1],
    };
    // D3D12 forbids mixing ACCESS_COMMON on one side with non-COMMON on the
    // other, or incompatible texture access pairs, on a D3D12_GLOBAL_BARRIER.
    if !out.global_takes() {
        out.access = [ACCESS_COMMON, ACCESS_COMMON];
    }
    Some(out)
}

/// Sanitizes a raw `(sync_before, sync_after, access_before, access_after)`
/// global barrier for `D3D12_COMMAND_LIST_TYPE_COMPUTE` (used by `rt::global_barrier`).
pub(crate) fn sanitize_compute_global_parts(
    sync_before: u32,
    sync_after: u32,
    access_before: u32,
    access_after: u32,
) -> Option<(u32, u32, u32, u32)> {
    let g = sanitize_compute_global(Global {
        sync: [sync_before, sync_after],
        access: [access_before, access_after],
    })?;
    Some((g.sync[0], g.sync[1], g.access[0], g.access[1]))
}

fn sanitize_compute_buffer(b: Buffer) -> Option<Buffer> {
    const RTAS_ACCESS: u32 = ACCESS_RTAS_READ | ACCESS_RTAS_WRITE;
    const RTAS_SYNC: u32 = SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_EMIT_RTAS_POSTBUILD;
    let strip_rtas = |s: u32, a: u32| -> (u32, u32) {
        let a2 = if a == ACCESS_NO_ACCESS || a == ACCESS_COMMON {
            a
        } else {
            let stripped = a & !RTAS_ACCESS;
            if stripped == 0 {
                ACCESS_COMMON
            } else {
                stripped
            }
        };
        let s2 = if (s & RTAS_SYNC) != 0 {
            let stripped = s & !RTAS_SYNC;
            if stripped == 0 { SYNC_ALL } else { stripped }
        } else {
            s
        };
        (s2, a2)
    };
    let (mut s0, mut a0) = sanitize_compute_sync_access(b.sync[0], b.access[0]);
    let (mut s1, mut a1) = sanitize_compute_sync_access(b.sync[1], b.access[1]);
    (s0, a0) = strip_rtas(s0, a0);
    (s1, a1) = strip_rtas(s1, a1);
    if s0 == SYNC_NONE && s1 == SYNC_NONE {
        return None;
    }
    // D3D12_BUFFER_BARRIER forbids ACCESS_NO_ACCESS.
    if a0 == ACCESS_NO_ACCESS {
        s0 = SYNC_ALL;
        a0 = ACCESS_COMMON;
    }
    if a1 == ACCESS_NO_ACCESS {
        s1 = SYNC_ALL;
        a1 = ACCESS_COMMON;
    }
    // Re-ensure sync covers remaining access after stripping RTAS bits.
    if a0 != ACCESS_COMMON && (s0 & SYNC_ALL) == 0 {
        (s0, a0) = sanitize_compute_sync_access(s0, a0);
    }
    if a1 != ACCESS_COMMON && (s1 & SYNC_ALL) == 0 {
        (s1, a1) = sanitize_compute_sync_access(s1, a1);
    }
    Some(Buffer {
        sync: [s0, s1],
        access: [a0, a1],
        ..b
    })
}

fn sanitize_compute_texture(t: Texture) -> Option<Texture> {
    let l0 = sanitize_compute_layout(t.layout[0]);
    let l1 = sanitize_compute_layout(t.layout[1]);
    let (s0, mut a0) = if l0 == LAYOUT_UNDEFINED {
        (SYNC_NONE, ACCESS_NO_ACCESS)
    } else {
        sanitize_compute_sync_access(t.sync[0], t.access[0])
    };
    let (s1, mut a1) = if l1 == LAYOUT_UNDEFINED {
        (SYNC_NONE, ACCESS_NO_ACCESS)
    } else {
        sanitize_compute_sync_access(t.sync[1], t.access[1])
    };
    // Ensure access bits are compatible with the resulting compute layouts.
    if l0 != LAYOUT_UNDEFINED && !holds(l0, a0) {
        a0 = ACCESS_COMMON;
    }
    if l1 != LAYOUT_UNDEFINED && !holds(l1, a1) {
        a1 = ACCESS_COMMON;
    }
    if s0 == SYNC_NONE {
        a0 = ACCESS_NO_ACCESS;
    }
    if s1 == SYNC_NONE {
        a1 = ACCESS_NO_ACCESS;
    }
    // Drop pure no-op transitions.
    if l0 == l1 && s0 == SYNC_NONE && s1 == SYNC_NONE {
        return None;
    }
    Some(Texture {
        sync: [s0, s1],
        access: [a0, a1],
        layout: [l0, l1],
        ..t
    })
}

fn record_for(list: &HostList, globals: &[Global], buffers: &[Buffer], textures: &[Texture]) {
    let prune = barrier_prune_on();
    let compute = list.is_compute();
    thread_local! {
        static SCRATCH: std::cell::RefCell<(Vec<Global>, Vec<Buffer>, Vec<Texture>)> =
            const { std::cell::RefCell::new((Vec::new(), Vec::new(), Vec::new())) };
    }
    SCRATCH.with_borrow_mut(|(sg, sb, st)| {
        sg.clear();
        sb.clear();
        st.clear();
        let mut dirty = DirtyStages::from_raw(list.dirty_stages());
        for &raw_g in globals {
            let g = if compute {
                let Some(cg) = sanitize_compute_global(raw_g) else {
                    continue;
                };
                cg
            } else {
                raw_g
            };
            let emitted = if prune {
                match dirty.prune_global(g) {
                    Some(pruned) => {
                        if compute {
                            match sanitize_compute_global(pruned) {
                                Some(cg) => cg,
                                None => {
                                    BARRIER_STATS[STAT_PRUNED].fetch_add(1, Ordering::Relaxed);
                                    continue;
                                }
                            }
                        } else {
                            pruned
                        }
                    }
                    None => {
                        BARRIER_STATS[STAT_PRUNED].fetch_add(1, Ordering::Relaxed);
                        continue;
                    }
                }
            } else {
                g
            };
            dirty.update_after_global(emitted);
            if !sg.contains(&emitted) {
                sg.push(emitted);
            }
        }
        list.set_dirty_stages(dirty.raw());
        if compute {
            sb.extend(buffers.iter().copied().filter_map(sanitize_compute_buffer));
            st.extend(textures.iter().copied().filter_map(sanitize_compute_texture));
            if !sg.is_empty() || !sb.is_empty() || !st.is_empty() {
                record(&list.list7, sg, sb, st);
            }
        } else if !sg.is_empty() || !buffers.is_empty() || !textures.is_empty() {
            record(&list.list7, sg, buffers, textures);
        }
    });
}

/// One `Barrier` call of the global, buffer, and texture barriers (not all empty),
/// a group of each kind there is.
fn record(
    list7: &ID3D12GraphicsCommandList7,
    globals: &[Global],
    buffers: &[Buffer],
    textures: &[Texture],
) {
    let mut groups = [
        D3D12_BARRIER_GROUP::default(),
        D3D12_BARRIER_GROUP::default(),
        D3D12_BARRIER_GROUP::default(),
    ];
    let mut count = 0;
    if !globals.is_empty() {
        groups[count] = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_GLOBAL,
            NumBarriers: globals.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 {
                pGlobalBarriers: globals.as_ptr().cast(),
            },
        };
        count += 1;
    }
    if !buffers.is_empty() {
        groups[count] = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_BUFFER,
            NumBarriers: buffers.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 {
                pBufferBarriers: buffers.as_ptr().cast(),
            },
        };
        count += 1;
    }
    if !textures.is_empty() {
        groups[count] = D3D12_BARRIER_GROUP {
            Type: D3D12_BARRIER_TYPE_TEXTURE,
            NumBarriers: textures.len() as u32,
            Anonymous: D3D12_BARRIER_GROUP_0 {
                pTextureBarriers: textures.as_ptr().cast(),
            },
        };
        count += 1;
    }
    // SAFETY: an open list; `Global`, `Buffer`, and `Texture` match the exact
    // D3D12 barrier layouts, the slices outlive the call, and referenced
    // resources are held alive by `HostList`.
    unsafe { list7.Barrier(&groups[..count]) };
}

/// Narrows legacy buffer `ResourceBarrier` entries into per-resource
/// `D3D12_BUFFER_BARRIER`s instead of a GPU-wide NULL `UAV_BARRIER`.
/// Returns `true` if every buffer resolved cleanly, or `false` if the caller
/// must fall back to a global `UAV_BARRIER`.
pub(crate) fn legacy_buffers_narrow(list: &HostList, resources: &[usize]) -> bool {
    if !narrow_barriers_on() {
        return false;
    }
    if resources.is_empty() {
        return true;
    }
    let mut kept: Vec<ID3D12Resource> = Vec::new();
    let mut scratch: Vec<ID3D12Resource> = Vec::new();
    let mut barriers: Vec<Buffer> = Vec::new();
    for &r in resources {
        if !resolve_buffer(r, &mut scratch) {
            return false;
        }
        for res in scratch.drain(..) {
            let raw = res.as_raw() as usize;
            if !barriers.iter().any(|b| b.resource == raw) {
                barriers.push(Buffer {
                    sync: [SYNC_ALL, SYNC_ALL],
                    access: [ACCESS_COMMON, ACCESS_COMMON],
                    resource: raw,
                    offset: 0,
                    size: u64::MAX,
                });
                kept.push(res);
            }
        }
    }
    if barriers.is_empty() {
        return false;
    }
    for res in &kept {
        list.keep(res);
    }
    enqueue_all(list, &[], &barriers, &[]);
    BARRIER_STATS[STAT_NARROWED].fetch_add(barriers.len() as u64, Ordering::Relaxed);
    true
}

/// A title call `(count, groups)` on `list`: read, and recorded as one
/// `Barrier` call of its buffer entries as global barriers (those
/// ordering execute-indirect widened for the clamp's read,
/// [`Read::widen`]) and its texture entries as texture barriers (nothing
/// when no entry is left), with the copies of depth textures' twins ahead
/// of and behind it ([`Read::twins`]). The list is told what the entries
/// say of each texture (`HostList::stated`). Whether an entry orders
/// execute-indirect after it.
pub(crate) fn title_groups(list: &HostList, count: u32, groups: *const u8) -> bool {
    thread_local! {
        static READ: std::cell::RefCell<Read> = Default::default();
        static STATED: std::cell::RefCell<Vec<([u32; 6], u32, usize, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    READ.with_borrow_mut(|read| {
        let prof_read = crate::prof::scope(crate::prof::Bucket::BarriersRead);
        self::read(count, groups, read);
        read.widen();
        // Before `host_access`: merging two barriers that each pass `global_takes()`
        // can give an access pair no texture layout supports, and the merged one
        // must be sanitized too (Copilot, #787).
        read.coalesce();
        read.host_access();
        #[cfg(feature = "diagnostics")]
        list.note_op(|| {
            let recorded = if read.kept.is_empty() && read.textures.is_empty() {
                "nothing recorded".to_owned()
            } else {
                format!(
                    "one Barrier call of {} global and {} texture barriers ({} twins given their depth textures, {} depth textures their twins)",
                    read.kept.len(),
                    read.textures.len(),
                    read.twins.iter().filter(|t| t.0).count(),
                    read.twins.iter().filter(|t| !t.0).count(),
                )
            };
            describe(count, groups, read, &recorded)
        });
        #[cfg(feature = "diagnostics")]
        stated(list, read);
        if !read.textures.is_empty() {
            STATED.with_borrow_mut(|buf| {
                buf.clear();
                buf.extend(
                    read.textures
                        .iter()
                        .zip(&read.says)
                        .map(|(t, &(at, says))| (t.sub, t.layout[1], at, says)),
                );
                list.stated_batch(&read.copies, buf);
            });
        }
        for res in &read.kept_buffers {
            list.keep(res);
        }
        let has_twins = !read.twins.is_empty();
        if has_twins {
            drop(prof_read);
            flush(list);
            for (_, at, twin, sub) in read.twins.iter().filter(|t| !t.0) {
                list.twin_out(&read.copies[*at], twin, *sub);
            }
            if !(read.kept.is_empty() && read.buffers.is_empty() && read.textures.is_empty()) {
                #[cfg(feature = "diagnostics")]
                crate::passes::by(stats::SITE_TITLE);
                {
                    let _prof_d3d = crate::prof::scope(crate::prof::Bucket::BarriersD3d12);
                    record_for(list, &read.kept, &read.buffers, &read.textures);
                }
                #[cfg(feature = "diagnostics")]
                recorded(list, stats::SITE_TITLE);
            }
            for (_, at, twin, sub) in read.twins.iter().filter(|t| t.0) {
                list.twin_in(&read.copies[*at], twin, *sub);
            }
        } else {
            drop(prof_read);
            if !(read.kept.is_empty() && read.buffers.is_empty() && read.textures.is_empty()) {
                #[cfg(feature = "diagnostics")]
                crate::passes::by(stats::SITE_TITLE);
                enqueue_all(list, &read.kept, &read.buffers, &read.textures);
                #[cfg(feature = "diagnostics")]
                recorded(list, stats::SITE_TITLE);
            }
        }
        // (The list holds the textures & buffers from here.)
        read.buffers.clear();
        read.kept_buffers.clear();
        read.textures.clear();
        read.copies.clear();
        read.twins.clear();
        read.orders_indirect
    })
}

/// A legacy transition of the title's (`ResourceBarrier`) of title texture
/// `resource` from state `before` to `after`, of one subresource or all
/// (`u32::MAX`): the texture barrier between the layouts the specification
/// gives the two states, with every access either holds, recorded as a
/// title entry is ([`title_groups`]). A title texture is driven by
/// enhanced barriers alone.
#[allow(dead_code)]
pub(crate) fn title_transition(
    list: &HostList,
    resource: usize,
    subresource: u32,
    before: u32,
    after: u32,
) {
    title_transitions(list, &[(resource, subresource, before, after)]);
}

/// Batched legacy transitions (`ResourceBarrier`): emits all texture transitions
/// from a single title `ResourceBarrier(count, barriers)` call in one
/// [`title_groups`] / `ID3D12GraphicsCommandList7::Barrier` invocation.
pub(crate) fn title_transitions(list: &HostList, entries: &[(usize, u32, u32, u32)]) {
    if entries.is_empty() {
        return;
    }
    thread_local! {
        static RECORDS: std::cell::RefCell<Vec<TextureRecord>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    RECORDS.with_borrow_mut(|records| {
        records.clear();
        records.reserve(entries.len());
        for &(resource, subresource, before, after) in entries {
            records.push(TextureRecord {
                sync: [SYNC_ALL, SYNC_ALL],
                access: [ACCESS_COMMON, ACCESS_COMMON],
                layout: [state_layout(before), state_layout(after)],
                resource,
                sub: [subresource, 0, 0, 0, 0, 0],
                flags: 0,
                _pad: 0,
            });
        }
        let group = Group {
            kind: GROUP_TEXTURE,
            count: records.len() as u32,
            records: records.as_ptr().cast(),
        };
        title_groups(list, 1, std::ptr::from_ref(&group).cast());
    });
}

/// The title's wait for earlier work (pipeline sync 0x420) on `list`: a
/// global barrier ALL / COMMON to ALL / COMMON.
pub(crate) fn sync_wait(list: &HostList) {
    #[cfg(feature = "diagnostics")]
    crate::passes::by(stats::SITE_SYNC);
    enqueue(list, &[FULL], &[]);
    #[cfg(feature = "diagnostics")]
    recorded(list, stats::SITE_SYNC);
}

/// The title's wait for earlier work as [`sync_wait`] records it, into
/// `list`, a list of ours; the error of its cast to
/// `ID3D12GraphicsCommandList7` if that fails (the host device's lists
/// have the interface, `crate::host` `enhanced_barriers`).
pub(crate) fn sync_on(list: &ID3D12GraphicsCommandList) -> windows::core::Result<()> {
    record(&list.cast()?, &[FULL], &[], &[]);
    Ok(())
}

/// What `crate::barriers` keeps of a host list's draws and barrier calls
/// (`crate::host::HostList::barrier_marks`), for the list numbered `id`
/// ([`HostList::id`]): taken anew when the number is not the list's now.
#[cfg(feature = "diagnostics")]
#[derive(Default)]
pub(crate) struct Marks {
    id: u64,
    /// A key of the target set of the list's last draw, and the barrier
    /// calls recorded since ([`drawn`]).
    targets: u64,
    since_draw: u32,
    /// Barrier calls of any kind recorded into the list ([`recorded`],
    /// [`other_barrier`]).
    calls: u64,
    /// The title's barrier calls ordering execute-indirect after them, and
    /// its syncs 0x420 ([`title_ordered_indirect`]).
    ordering: u64,
    /// The layout the title's barriers in this list last stated of each
    /// texture they named ([`stated`]): of the whole texture, or none where
    /// its last entry named a range of subresources.
    stated: std::collections::HashMap<usize, Option<u32>>,
    /// The uses in this list of textures no barrier of the list had named,
    /// each its texture, the host state the use needs and the use's place
    /// in the code: counted when the list is submitted ([`submitted`]).
    pending: Vec<(usize, u32, (&'static str, u32))>,
}

#[cfg(feature = "diagnostics")]
fn marks(list: &HostList) -> std::sync::MutexGuard<'_, Marks> {
    let mut marks = list.barrier_marks();
    let id = list.id();
    if marks.id != id {
        *marks = Marks {
            id,
            ..Default::default()
        };
    }
    marks
}

/// Diagnostics: the layouts a title call states of its textures are kept
/// for the list ([`Marks::stated`]), for [`used`] and
/// [`submitted`]. (A texture a call names both whole and by a range counts
/// as named by the range: the call's order between the two is not kept.)
#[cfg(feature = "diagnostics")]
fn stated(list: &HostList, read: &Read) {
    if read.told.is_empty() && read.ranged_named.is_empty() {
        return;
    }
    let mut marks = marks(list);
    for &(resource, after) in &read.told {
        marks.stated.insert(resource, Some(after));
    }
    for &resource in &read.ranged_named {
        marks.stated.insert(resource, None);
    }
}

/// The host states a texture in layout `layout` (a `D3D12_BARRIER_LAYOUT`)
/// may be used in, by the enhanced barriers specification's table of the
/// accesses each layout is compatible with: shader reads 0x40 | 0x80, depth
/// read 0x20 and write 0x10, render target 0x4, unordered access 0x8, copy
/// destination 0x400 and source 0x800, resolve destination 0x1000 and
/// source 0x2000; as the host has the title's layout ([`side`]). A layout
/// not in the table holds none.
#[cfg(feature = "diagnostics")]
fn layout_holds(layout: u32) -> u32 {
    const SHADER: u32 = 0x40 | 0x80;
    match layout {
        // COMMON; GENERIC_READ.
        0 => SHADER | 0x400 | 0x800,
        1 => SHADER | 0x800,
        // RENDER_TARGET, UNORDERED_ACCESS, DEPTH_STENCIL_WRITE and _READ,
        // SHADER_RESOURCE, COPY_SOURCE, COPY_DEST, RESOLVE_SOURCE and _DEST.
        2 => 0x4,
        3 => 0x8,
        4 => 0x10 | 0x20,
        5 => 0x20,
        // (GENERIC_READ on the host, [`side`].)
        6 => SHADER | 0x800,
        7 => 0x800,
        8 => 0x400,
        9 => 0x2000,
        10 => 0x1000,
        // The back buffer handed to the display: the common layout on the
        // host ([`side`]).
        31 => SHADER | 0x400 | 0x800,
        // The direct queue's COMMON, GENERIC_READ, UNORDERED_ACCESS,
        // SHADER_RESOURCE, COPY_SOURCE, COPY_DEST.
        18 => SHADER | 0x400 | 0x800 | 0x8,
        19 => SHADER | 0x800 | 0x20 | 0x2000,
        20 => 0x8,
        21 => SHADER,
        22 => 0x800,
        23 => 0x400,
        _ => 0,
    }
}

/// Diagnostics: a command of the title's in `list` uses title texture
/// `resource` in a way that needs host state `wanted` (the legacy state of
/// the use: a target, a depth target read or written, a shader's read or
/// unordered access, a copy's or resolve's side), at `at` in the code.
/// Counted by what the title's own barriers said of the texture
/// ([`stats::Moved`]): the layer records no layout change for the use, so
/// the layout the title states must hold it. With a barrier of the texture
/// in the list already, by that; else when the list is submitted
/// ([`submitted`]), by the barriers of the lists submitted before it: the
/// title states a list's first use of a texture in a list of its own,
/// recorded when the lists are submitted and submitted ahead of them
/// (`gctx_barrier_record_transition`'s first uses).
#[cfg(feature = "diagnostics")]
pub(crate) fn used(
    list: &HostList,
    resource: usize,
    wanted: u32,
    at: &'static std::panic::Location<'static>,
) {
    use stats::Moved;
    let site = (at.file(), at.line());
    let said = {
        let mut marks = marks(list);
        let Some(&said) = marks.stated.get(&resource) else {
            marks.pending.push((resource, wanted, site));
            return;
        };
        said
    };
    count_move(
        said,
        wanted,
        site,
        [Moved::Stated, Moved::Other, Moved::Ranged],
    );
}

/// Diagnostics: `list` is submitted, in the title's order. Its uses of
/// textures no barrier of its own had named ([`used`]) are counted
/// by what the lists submitted before it said, and what its own barriers
/// say is kept for the lists after it ([`stats::NAMED`]).
#[cfg(feature = "diagnostics")]
pub(crate) fn submitted(list: &HostList) {
    use stats::Moved;
    let (pending, stated) = {
        let mut marks = marks(list);
        let stated: Vec<(usize, Option<u32>)> =
            marks.stated.iter().map(|(&r, &s)| (r, s)).collect();
        (std::mem::take(&mut marks.pending), stated)
    };
    if pending.is_empty() && stated.is_empty() {
        return;
    }
    let said: Vec<Option<Option<u32>>> = {
        let mut named = stats::NAMED.lock().unwrap_or_else(|e| e.into_inner());
        let named = named.get_or_insert_with(Default::default);
        let said = pending.iter().map(|p| named.get(&p.0).copied()).collect();
        named.extend(stated);
        said
    };
    for (&(_, wanted, site), said) in pending.iter().zip(said) {
        match said {
            Some(said) => count_move(
                said,
                wanted,
                site,
                [
                    Moved::EarlierStated,
                    Moved::EarlierOther,
                    Moved::EarlierRanged,
                ],
            ),
            None => count_move(None, wanted, site, [Moved::Never; 3]),
        }
    }
}

/// One use counted ([`stats::MOVED`]): `said`, the layout
/// the title's last barrier left the whole texture in (none: it named a
/// range), holds host state `wanted`, does not, or is none, as `classes`.
#[cfg(feature = "diagnostics")]
fn count_move(
    said: Option<u32>,
    wanted: u32,
    site: (&'static str, u32),
    classes: [stats::Moved; 3],
) {
    // (The common state, no bit: held by the common layouts alone.)
    let holds = |layout: u32| {
        if wanted == 0 {
            matches!(layout, 0 | 18)
        } else {
            layout_holds(layout) & wanted == wanted
        }
    };
    let class = match said {
        Some(layout) if holds(layout) => classes[0],
        Some(layout) => {
            let mut other = stats::MOVED_OTHER.lock().unwrap_or_else(|e| e.into_inner());
            *other
                .get_or_insert_with(Default::default)
                .entry((layout, wanted))
                .or_insert(0) += 1;
            classes[1]
        }
        None => classes[2],
    };
    let mut moved = stats::MOVED.lock().unwrap_or_else(|e| e.into_inner());
    moved
        .get_or_insert_with(Default::default)
        .entry(site)
        .or_insert([0; 7])[class as usize] += 1;
}

/// A host barrier call of site `site` was recorded into `list`.
#[cfg(feature = "diagnostics")]
pub(crate) fn recorded(list: &HostList, site: usize) {
    stats::add(site, 1);
    let mut marks = marks(list);
    marks.since_draw += 1;
    marks.calls += 1;
}

/// A barrier call of no site above was recorded into `list` (the title's
/// legacy barriers): for [`epochs`] only.
#[cfg(feature = "diagnostics")]
pub(crate) fn other_barrier(list: &HostList) {
    marks(list).calls += 1;
}

/// A title barrier call with an entry ordering execute-indirect after it,
/// or a sync 0x420, was recorded into `list`: for [`epochs`].
#[cfg(feature = "diagnostics")]
pub(crate) fn title_ordered_indirect(list: &HostList) {
    marks(list).ordering += 1;
}

/// The barrier calls of any kind recorded into `list` so far, and the
/// title's calls ordering execute-indirect ([`Marks`]): what
/// `crate::draw::State`'s count of unordered views compares.
#[cfg(feature = "diagnostics")]
pub(crate) fn epochs(list: &HostList) -> (u64, u64) {
    let marks = marks(list);
    (marks.calls, marks.ordering)
}

/// A draw into the target set `targets` (a key of its handles) is
/// recorded into `list`: the barrier calls recorded since the list's last
/// draw into the same set are counted (each may end a render pass that
/// the draws could have shared).
#[cfg(feature = "diagnostics")]
pub(crate) fn drawn(list: &HostList, targets: u64) {
    let mut marks = marks(list);
    if marks.targets == targets {
        stats::add(stats::BETWEEN_DRAWS, u64::from(marks.since_draw));
    }
    marks.targets = targets;
    marks.since_draw = 0;
}

/// What orders the record of an indirect execution of the title's own
/// record on the host (counted).
#[cfg(feature = "diagnostics")]
pub(crate) enum Execution {
    /// Unclamped, the record in an unordered access range bound earlier in
    /// its host list; whether a title barrier ordering execute-indirect
    /// stands after the last such bind.
    Bound(bool),
    /// Unclamped, the record bound as a UAV nowhere earlier in its host
    /// list (written in another list, or not by a shader).
    Elsewhere,
    /// Clamped (the clamp reads the record in a shader).
    Clamped,
}

/// An indirect execution of the title's record, `first` of its host list.
#[cfg(feature = "diagnostics")]
pub(crate) fn execution(e: Execution, first: bool) {
    stats::add(
        match e {
            Execution::Bound(true) => stats::INDIRECT_BOUND_ORDERED,
            Execution::Bound(false) => stats::INDIRECT_BOUND_OPEN,
            Execution::Elsewhere => stats::INDIRECT_ELSEWHERE,
            Execution::Clamped => stats::INDIRECT_CLAMPED,
        },
        1,
    );
    if first {
        stats::add(stats::INDIRECT_FIRST, 1);
    }
}

/// A command binding an unordered access view that a command which may
/// store bound earlier in its host list, with no barrier call between
/// (`indirect`: an indirect execution), counted.
#[cfg(feature = "diagnostics")]
pub(crate) fn unordered(indirect: bool) {
    stats::add(
        if indirect {
            stats::UNORDERED_INDIRECT
        } else {
            stats::UNORDERED_OTHER
        },
        1,
    );
}

/// A pipeline sync of the title's: vt+0x418 (`cache`, a cache write-back
/// or invalidate) or vt+0x420 (a wait for earlier work), counted and noted.
#[cfg(feature = "diagnostics")]
pub(crate) fn sync_seen(list: &HostList, cache: bool, flags: u32, control: u32, recorded: &str) {
    stats::add(
        if cache {
            stats::SYNC_418
        } else {
            stats::SYNC_420
        },
        1,
    );
    list.note_op(|| {
        format!(
            "pipeline sync {} flags {flags:#x} control {control:#x}: {recorded}",
            if cache {
                "0x418 (caches)"
            } else {
                "0x420 (wait for earlier work)"
            }
        )
    });
}

#[cfg(feature = "diagnostics")]
pub(crate) mod stats {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

    use super::Global;

    pub(crate) const CALLS: usize = 0;
    pub(crate) const BUFFER_ENTRIES: usize = 1;
    pub(crate) const TEXTURE_ENTRIES: usize = 2;
    pub(crate) const PASSED: usize = 3;
    pub(crate) const DROPPED_BEFORE: usize = 4;
    pub(crate) const DROPPED_AFTER: usize = 5;
    pub(crate) const EMPTY_CALLS: usize = 6;
    pub(crate) const UNKNOWN_GROUPS: usize = 7;
    pub(crate) const UNKNOWN_VALUES: usize = 8;
    pub(crate) const CALLS_ORDERING_INDIRECT: usize = 9;
    pub(crate) const INDIRECT_FIRST: usize = 10;
    pub(crate) const INDIRECT_BOUND_ORDERED: usize = 11;
    pub(crate) const INDIRECT_BOUND_OPEN: usize = 12;
    pub(crate) const INDIRECT_ELSEWHERE: usize = 13;
    pub(crate) const INDIRECT_CLAMPED: usize = 14;
    pub(crate) const SITE_TITLE: usize = 15;
    pub(crate) const SITE_COPY_BEFORE: usize = 16;
    pub(crate) const SITE_COPY_BETWEEN: usize = 17;
    pub(crate) const SITE_COPY_AFTER: usize = 18;
    pub(crate) const SITE_DUMP: usize = 19;
    pub(crate) const SITE_SYNC: usize = 20;
    pub(crate) const BETWEEN_DRAWS: usize = 21;
    pub(crate) const SYNC_418: usize = 22;
    pub(crate) const SYNC_420: usize = 23;
    pub(crate) const SITE_CLAMP_AFTER: usize = 24;
    pub(crate) const UNORDERED_INDIRECT: usize = 25;
    pub(crate) const UNORDERED_OTHER: usize = 26;
    pub(crate) const ANY_ACCESS: usize = 27;
    pub(crate) const TEXTURES_PASSED: usize = 28;
    pub(crate) const TEXTURES_REFUSED: usize = 29;
    pub(crate) const BRACKETS: usize = 30;
    pub(crate) const TWINS_IN: usize = 31;
    pub(crate) const TWINS_OUT: usize = 32;
    pub(crate) const TWINS_NOT: usize = 33;
    const COUNTERS: usize = 34;

    static COUNT: [AtomicU64; COUNTERS] = [const { AtomicU64::new(0) }; COUNTERS];
    /// Entries by their four values (all read, kept or not).
    pub(crate) static PAIRS: Mutex<Option<HashMap<Global, u64>>> = Mutex::new(None);
    /// Buffer entries by the object they name.
    pub(crate) static OBJECTS: Mutex<Option<HashMap<usize, u64>>> = Mutex::new(None);

    pub(crate) fn add(c: usize, n: u64) {
        COUNT[c].fetch_add(n, Relaxed);
    }

    /// What the title's barriers said of a texture a command of the
    /// title's uses (`super::used`). The last one in the same list: left the
    /// whole texture in a layout that holds the use; in one that does not;
    /// named a range of its subresources. With none in the list yet, the
    /// last one of the lists submitted before it (`super::submitted`), the
    /// same three. Or no barrier of the title's in a list submitted before
    /// named the texture.
    #[derive(Clone, Copy)]
    pub(crate) enum Moved {
        Stated = 0,
        Other = 1,
        Ranged = 2,
        EarlierStated = 3,
        EarlierOther = 4,
        EarlierRanged = 5,
        Never = 6,
    }
    /// The uses by their place in the code and [`Moved`].
    pub(crate) static MOVED: Mutex<Option<HashMap<(&'static str, u32), [u64; 7]>>> =
        Mutex::new(None);
    /// Those of [`Moved::Other`] and [`Moved::EarlierOther`] by the
    /// title's layout and the host state the use needs.
    pub(crate) static MOVED_OTHER: Mutex<Option<HashMap<(u32, u32), u64>>> = Mutex::new(None);
    /// The textures a title barrier named in a list submitted so far, each
    /// with the layout the last one left the whole of it in (none: it named
    /// a range), in the order of submission. By the resource object's
    /// address: one made again at an address has what was said of the one
    /// before.
    pub(crate) static NAMED: Mutex<Option<HashMap<usize, Option<u32>>>> = Mutex::new(None);

    /// The barrier lines of the diagnostics report, per frame.
    pub(crate) fn report(frames: f64) {
        let c: Vec<f64> = COUNT
            .iter()
            .map(|a| a.swap(0, Relaxed) as f64 / frames)
            .collect();
        let pairs = PAIRS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default();
        let objects = OBJECTS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .unwrap_or_default();
        let mut objects: Vec<(usize, u64)> = objects.into_iter().collect();
        objects.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let most = objects.first().map_or_else(
            || "none".to_owned(),
            |&(object, n)| {
                let size = crate::resource::buffer_bytes(object as crate::object::This)
                    .map_or_else(
                        || "not a title buffer now".to_owned(),
                        |(_, size)| format!("{size:#x} bytes"),
                    );
                format!(
                    "{:.1} name the most-named object {object:#x} ({size})",
                    n as f64 / frames
                )
            },
        );
        let others: u64 = objects.iter().skip(1).map(|&(_, n)| n).sum();
        tracing::debug!(
            "  title barriers per frame: {:.1} calls ({:.1} with nothing passed to the host, {:.1} with an entry \
             ordering execute-indirect after it); entries {:.1} buffer, {:.1} texture; of the buffer entries {:.1} \
             kept as global barriers ({:.1} of them given any access, their pair being none a global barrier takes), \
             dropped {:.1} with SyncBefore NONE and {:.1} with SyncAfter NONE; of the texture entries {:.1} passed as \
             texture barriers on their host textures and {:.1} not (the host refused the texture; must be 0); {:.1} \
             groups of an unknown type or count and {:.1} entries with a value outside the title's mappings, each \
             made a full barrier; of the buffer entries {most}, {:.1} name {} other objects",
            c[CALLS],
            c[EMPTY_CALLS],
            c[CALLS_ORDERING_INDIRECT],
            c[BUFFER_ENTRIES],
            c[TEXTURE_ENTRIES],
            c[PASSED],
            c[ANY_ACCESS],
            c[DROPPED_BEFORE],
            c[DROPPED_AFTER],
            c[TEXTURES_PASSED],
            c[TEXTURES_REFUSED],
            c[UNKNOWN_GROUPS],
            c[UNKNOWN_VALUES],
            others as f64 / frames,
            objects.len().saturating_sub(1),
        );
        tracing::debug!(
            "  the layer's own on title textures per frame: {:.1} subresource ranges taken to a copy layout and back at \
             a submission (uploads, the copy back, the capture, the present); at the title's barriers of depth \
             textures with a colour twin, {:.1} twins given what the depth texture holds (entering UNORDERED_ACCESS) \
             and {:.1} depth textures what the twin holds (leaving it), {:.1} not given (a range of a depth texture \
             with a stencil plane; must be 0)",
            c[BRACKETS],
            c[TWINS_IN],
            c[TWINS_OUT],
            c[TWINS_NOT],
        );
        {
            let moved = MOVED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
                .unwrap_or_default();
            let other = MOVED_OTHER
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
                .unwrap_or_default();
            let mut sites: Vec<((&'static str, u32), [u64; 7])> = moved.into_iter().collect();
            sites.sort_by_key(|(_, n)| std::cmp::Reverse(n.iter().sum::<u64>()));
            let mut all = [0u64; 7];
            for (_, n) in &sites {
                for (a, n) in all.iter_mut().zip(n) {
                    *a += n;
                }
            }
            let per = |n: u64| n as f64 / frames;
            let row = |n: &[u64; 7]| {
                let n: Vec<String> = n.iter().map(|&n| format!("{:.1}", per(n))).collect();
                n.join(" / ")
            };
            let by_site: Vec<String> = sites
                .iter()
                .take(16)
                .map(|((file, line), n)| {
                    format!(
                        "{}:{line} {}",
                        file.rsplit(['/', '\\']).next().unwrap_or(file),
                        row(n)
                    )
                })
                .collect();
            let mut other: Vec<((u32, u32), u64)> = other.into_iter().collect();
            other.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
            let other: Vec<String> = other
                .iter()
                .take(8)
                .map(|((layout, wanted), n)| {
                    format!(
                        "layout {} for state {wanted:#x} {:.1}",
                        super::layout_name(*layout),
                        per(*n)
                    )
                })
                .collect();
            tracing::debug!(
                "  uses of title textures by the title's commands per frame (once a list and texture and kind of use), by \
                 what the title's barriers said of the texture (its last one in the same list left the whole texture \
                 in a layout that holds the use / in one that does not / named a range of it / none in the list yet, \
                 and the last one of the lists submitted before it left it in a layout that holds the use / in one \
                 that does not / named a range of it / no title barrier submitted before named it: a texture the \
                 title does not track, in the common layout): {} in all; by the use's place in the code: {}; those \
                 in a layout that does not hold the use (must be none): {}",
                row(&all),
                by_site.join("; "),
                if other.is_empty() {
                    "none".to_owned()
                } else {
                    other.join(", ")
                },
            );
        }
        let mut pairs: Vec<(Global, u64)> = pairs.into_iter().collect();
        pairs.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        let all = pairs.len();
        let top: Vec<String> = pairs
            .iter()
            .take(10)
            .map(|(g, n)| format!("{} {:.1}", g.text(), *n as f64 / frames))
            .collect();
        tracing::debug!(
            "  title barrier entries per frame by their values, the ten most frequent of {all}: {}",
            top.join(", ")
        );
        tracing::debug!(
            "  indirect executions of the title's own record per frame, by what orders the record: {:.1} unclamped \
             with the record in a UAV range bound earlier in its host list, {:.1} of them with a title barrier \
             ordering execute-indirect after the last such bind and {:.1} with none; {:.1} unclamped with the record \
             bound as a UAV nowhere earlier in its host list (written in another list or not by a shader: the dump's \
             scan places them); {:.1} clamped; {:.1} the first of their host list",
            c[INDIRECT_BOUND_ORDERED] + c[INDIRECT_BOUND_OPEN],
            c[INDIRECT_BOUND_ORDERED],
            c[INDIRECT_BOUND_OPEN],
            c[INDIRECT_ELSEWHERE],
            c[INDIRECT_CLAMPED],
            c[INDIRECT_FIRST],
        );
        tracing::debug!(
            "  commands per frame binding an unordered access view that a command which may store bound earlier in \
             the same host list, with no barrier call between: {:.1} indirect executions, {:.1} draws and dispatches \
             (views: textures by resource, buffers by title range, root views by address and set size, a table \
             entry's first view; views a program picks from the heap by index are not seen)",
            c[UNORDERED_INDIRECT],
            c[UNORDERED_OTHER],
        );
        tracing::debug!(
            "  host barrier calls per frame by site: {:.1} for the title's groups, {:.1} before, {:.1} between and \
             {:.1} after copies on the card, {:.1} before the dump's copies, {:.1} for pipeline syncs, {:.1} after a \
             clamp; {:.1} of these between \
             two draws of one target set in a host list (an upper bound on the render passes they end); pipeline \
             syncs seen: {:.1} 0x420, {:.1} 0x418",
            c[SITE_TITLE],
            c[SITE_COPY_BEFORE],
            c[SITE_COPY_BETWEEN],
            c[SITE_COPY_AFTER],
            c[SITE_DUMP],
            c[SITE_SYNC],
            c[SITE_CLAMP_AFTER],
            c[BETWEEN_DRAWS],
            c[SYNC_420],
            c[SYNC_418],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_source_holds_only_compatible_layouts() {
        for layout in [
            LAYOUT_COMMON,
            LAYOUT_GENERIC_READ,
            LAYOUT_COPY_SOURCE,
            LAYOUT_DIRECT_GENERIC_READ,
        ] {
            assert!(
                holds(layout, ACCESS_COPY_SOURCE),
                "layout {layout} should allow COPY_SOURCE"
            );
        }
        for layout in [
            LAYOUT_RENDER_TARGET,
            LAYOUT_UNORDERED_ACCESS,
            LAYOUT_COPY_DEST,
            LAYOUT_SHADER_RESOURCE,
            LAYOUT_UNDEFINED,
        ] {
            assert!(
                !holds(layout, ACCESS_COPY_SOURCE),
                "layout {layout} must be bracketed before COPY_SOURCE"
            );
        }
    }

    #[test]
    fn multi_subresource_nonzero_mip_and_slice_layouts_require_copy_source_bracket() {
        // 4 mips x 3 array slices x 1 plane (12 subresources total)
        let shape = [4, 3, 1];
        let mip2_slice0 = 2; // mip 2, slice 0
        let mip1_slice2 = 1 + 2 * 4; // mip 1, slice 2 => flattened index 9

        let entries = [
            // Whole texture starts in shader resource
            (WHOLE, LAYOUT_SHADER_RESOURCE),
            // Transition mip 2, slice 0 (single-subresource index) to render target
            ([mip2_slice0, 0, 0, 0, 0, 0], LAYOUT_RENDER_TARGET),
            // Transition mips 1..3 of slices 1..3 (range) to UAV
            ([1, 2, 1, 2, 0, 1], LAYOUT_UNORDERED_ACCESS),
            // Unrelated transition on slice 0 mip 0 must not overwrite mip 2 or slice 2
            ([0, 0, 0, 0, 0, 0], LAYOUT_COPY_SOURCE),
        ];

        let rt_layout =
            resolve_subresource_layout(shape, LAYOUT_COMMON, entries, mip2_slice0).unwrap();
        assert_eq!(rt_layout, LAYOUT_RENDER_TARGET);
        assert!(!holds(rt_layout, ACCESS_COPY_SOURCE));

        let uav_layout =
            resolve_subresource_layout(shape, LAYOUT_COMMON, entries, mip1_slice2).unwrap();
        assert_eq!(uav_layout, LAYOUT_UNORDERED_ACCESS);
        assert!(!holds(uav_layout, ACCESS_COPY_SOURCE));

        // Mip 0, slice 0 was moved to COPY_SOURCE and needs no layout bracket
        let copy_layout = resolve_subresource_layout(shape, LAYOUT_COMMON, entries, 0).unwrap();
        assert_eq!(copy_layout, LAYOUT_COPY_SOURCE);
        assert!(holds(copy_layout, ACCESS_COPY_SOURCE));

        // Out-of-bounds subresource returns None
        assert_eq!(
            resolve_subresource_layout(shape, LAYOUT_COMMON, entries, 12),
            None
        );
    }

    #[test]
    fn pending_coalesces_dedups_and_detects_overlap() {
        let mut p = Pending::default();
        assert!(p.is_empty());

        let t = |ptr: usize| Texture {
            sync: [SYNC_ALL, SYNC_ALL],
            access: [ACCESS_COMMON, ACCESS_COMMON],
            layout: [LAYOUT_COMMON, LAYOUT_GENERIC_READ],
            resource: ptr as *mut core::ffi::c_void,
            sub: WHOLE,
            flags: 0,
        };

        let g1 = Global {
            sync: [SYNC_COMPUTE_SHADING, SYNC_ALL],
            access: [ACCESS_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE],
        };
        p.push_batch(&[g1, g1], &[], &[t(0x1000)]);
        assert_eq!(p.globals.len(), 1);
        assert_eq!(p.textures.len(), 1);

        // Disjoint texture does not overlap and coalesces cleanly.
        assert!(!p.overlaps(&[], &[t(0x2000)]));
        p.push_batch(&[g1, FULL], &[], &[t(0x2000)]);
        assert_eq!(p.globals.len(), 2);
        assert_eq!(p.textures.len(), 2);

        // Same resource pointer MUST trigger overlap flush before appending.
        assert!(p.overlaps(&[], &[t(0x1000)]));
        assert!(p.overlaps(&[], &[t(0x3000), t(0x2000)]));
        p.clear();
        assert!(p.is_empty());

        // Narrow buffer barrier predicates: pure Read->Read needs no host barrier.
        assert!(!buffer_barrier_needs_host([
            ACCESS_SHADER_RESOURCE,
            ACCESS_COPY_SOURCE
        ]));
        assert!(!buffer_barrier_needs_host([
            ACCESS_SHADER_RESOURCE,
            ACCESS_INDIRECT_ARGUMENT
        ]));
        assert!(buffer_barrier_needs_host([
            ACCESS_UNORDERED_ACCESS,
            ACCESS_SHADER_RESOURCE
        ]));
        assert!(buffer_barrier_needs_host([
            ACCESS_SHADER_RESOURCE,
            ACCESS_UNORDERED_ACCESS
        ]));
        assert!(buffer_barrier_needs_host([
            ACCESS_COPY_DEST,
            ACCESS_INDIRECT_ARGUMENT
        ]));
        assert!(buffer_barrier_needs_host([
            ACCESS_COMMON,
            ACCESS_SHADER_RESOURCE
        ]));
        assert!(buffer_access_valid([
            ACCESS_UNORDERED_ACCESS,
            ACCESS_SHADER_RESOURCE
        ]));
        assert!(!buffer_access_valid([
            ACCESS_NO_ACCESS,
            ACCESS_SHADER_RESOURCE
        ]));
        assert!(!buffer_access_valid([
            0x8, /* RENDER_TARGET */
            ACCESS_SHADER_RESOURCE
        ]));
        assert!(buffer_sync_valid([
            SYNC_COMPUTE_SHADING,
            SYNC_EXECUTE_INDIRECT
        ]));
        assert!(!buffer_sync_valid([
            0x40, /* RENDER_TARGET */
            SYNC_COMPUTE_SHADING
        ]));
        assert_eq!(normalize_sync(SYNC_ALL | SYNC_COMPUTE_SHADING), SYNC_ALL);

        // Compute queue sanitization strips graphics-only bits and preserves legal compute bits.
        assert_eq!(
            sanitize_compute_sync_access(SYNC_NONE, ACCESS_SHADER_RESOURCE),
            (SYNC_NONE, ACCESS_NO_ACCESS)
        );
        assert_eq!(sanitize_compute_sync(0x40 /* RENDER_TARGET */), SYNC_ALL);
        assert_eq!(
            sanitize_compute_sync(SYNC_ALL_SHADING),
            SYNC_COMPUTE_SHADING
        );
        assert_eq!(
            sanitize_compute_access(0x8 /* RENDER_TARGET */),
            ACCESS_COMMON
        );
        assert_eq!(sanitize_compute_layout(LAYOUT_RENDER_TARGET), LAYOUT_COMMON);
        assert_eq!(
            sanitize_compute_layout(LAYOUT_UNORDERED_ACCESS),
            LAYOUT_UNORDERED_ACCESS
        );
        assert_eq!(
            sanitize_compute_legacy_state(0x80 /* PSR */),
            0x40 /* NON_PSR */
        );
        assert_eq!(sanitize_compute_legacy_state(0x4 /* RENDER_TARGET */), 0);

        // Verify fixed D3D12 hex constants match windows crate values.
        assert_eq!(SYNC_RAYTRACING, 0x100);
        assert_eq!(SYNC_RESOLVE, 0x400);
        assert_eq!(SYNC_EMIT_RTAS_POSTBUILD, 0x4000);
        assert_eq!(SYNC_CLEAR_UAV, 0x8000);
        assert_eq!(SYNC_BUILD_RTAS, 0x80_0000);
        assert_eq!(SYNC_COPY_RTAS, 0x100_0000);
        assert_eq!(ACCESS_STREAM_OUTPUT, 0x100);
        assert_eq!(ACCESS_RTAS_READ, 0x4000);
        assert_eq!(ACCESS_RTAS_WRITE, 0x8000);
        assert!(!buffer_barrier_needs_host([
            ACCESS_SHADER_RESOURCE,
            ACCESS_RTAS_READ
        ]));
        assert!(buffer_barrier_needs_host([
            ACCESS_RTAS_WRITE,
            ACCESS_RTAS_READ
        ]));
        assert!(buffer_barrier_needs_host([
            ACCESS_STREAM_OUTPUT,
            ACCESS_SHADER_RESOURCE
        ]));
    }

    #[test]
    fn dirty_stages_prunes_redundant_and_tracks_shader_writes() {
        let mut d = DirtyStages::from_raw(DirtyStages::ALL);
        let cs_uav_to_srv = Global {
            sync: [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
            access: [ACCESS_UNORDERED_ACCESS, ACCESS_SHADER_RESOURCE],
        };
        let copy_to_srv = Global {
            sync: [SYNC_COPY, SYNC_COMPUTE_SHADING],
            access: [ACCESS_COPY_DEST, ACCESS_SHADER_RESOURCE],
        };
        // Fresh list starts ALL dirty: first barrier stays.
        let kept = d.prune_global(cs_uav_to_srv).unwrap();
        d.update_after_global(kept);
        // Back-to-back identical compute barrier with no dispatch is elided.
        assert_eq!(d.prune_global(cs_uav_to_srv), None);
        // Copy barrier is still dirty and kept.
        let kept_copy = d.prune_global(copy_to_srv).unwrap();
        d.update_after_global(kept_copy);
        assert_eq!(d.prune_global(copy_to_srv), None);
        // Recording a dispatch re-dirties compute + shader write.
        let mut d2 = DirtyStages::empty();
        d2 = DirtyStages::from_raw(d2.raw() | DirtyStages::COMPUTE);
        assert!(d2.prune_global(cs_uav_to_srv).is_some());
        assert_eq!(d2.prune_global(copy_to_srv), None);
    }

    #[test]
    fn sanitize_compute_global_always_passes_global_takes() {
        let cases = [
            Global {
                sync: [SYNC_RENDER_TARGET, SYNC_PIXEL_SHADING],
                access: [ACCESS_RENDER_TARGET, ACCESS_SHADER_RESOURCE],
            },
            Global {
                sync: [SYNC_BUILD_RTAS, SYNC_COMPUTE_SHADING],
                access: [ACCESS_RTAS_WRITE, ACCESS_SHADER_RESOURCE],
            },
            Global {
                sync: [SYNC_DEPTH_STENCIL, SYNC_DEPTH_STENCIL],
                access: [ACCESS_DEPTH_STENCIL_WRITE, ACCESS_DEPTH_STENCIL_READ],
            },
            Global {
                sync: [SYNC_NONE, SYNC_COMPUTE_SHADING],
                access: [ACCESS_NO_ACCESS, ACCESS_UNORDERED_ACCESS],
            },
            Global {
                sync: [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
                access: [ACCESS_COMMON, ACCESS_SHADER_RESOURCE],
            },
            // All 7 rt.rs::global_barrier patterns:
            Global {
                sync: [
                    SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING | SYNC_PIXEL_SHADING,
                    SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING,
                ],
                access: [
                    ACCESS_RTAS_WRITE | ACCESS_UNORDERED_ACCESS | ACCESS_SHADER_RESOURCE,
                    ACCESS_RTAS_READ | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [
                    SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING,
                    SYNC_BUILD_RTAS | SYNC_COMPUTE_SHADING | SYNC_PIXEL_SHADING,
                ],
                access: [
                    ACCESS_RTAS_WRITE | ACCESS_UNORDERED_ACCESS,
                    ACCESS_RTAS_READ | ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [SYNC_ALL_SHADING | SYNC_COPY, SYNC_COMPUTE_SHADING],
                access: [
                    ACCESS_UNORDERED_ACCESS | ACCESS_SHADER_RESOURCE | ACCESS_COPY_DEST,
                    ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING],
                access: [
                    ACCESS_UNORDERED_ACCESS,
                    ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [
                    SYNC_ALL_SHADING | SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_COPY,
                    SYNC_COMPUTE_SHADING | SYNC_BUILD_RTAS,
                ],
                access: [
                    ACCESS_UNORDERED_ACCESS
                        | ACCESS_RTAS_WRITE
                        | ACCESS_COPY_DEST
                        | ACCESS_SHADER_RESOURCE,
                    ACCESS_SHADER_RESOURCE
                        | ACCESS_UNORDERED_ACCESS
                        | ACCESS_RTAS_READ
                        | ACCESS_RTAS_WRITE,
                ],
            },
            Global {
                sync: [
                    SYNC_BUILD_RTAS | SYNC_EMIT_RTAS_POSTBUILD | SYNC_COMPUTE_SHADING,
                    SYNC_COMPUTE_SHADING | SYNC_PIXEL_SHADING | SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_COPY,
                ],
                access: [
                    ACCESS_RTAS_WRITE | ACCESS_UNORDERED_ACCESS,
                    ACCESS_RTAS_READ | ACCESS_SHADER_RESOURCE | ACCESS_COPY_SOURCE | ACCESS_COPY_DEST,
                ],
            },
            Global {
                sync: [SYNC_COPY, SYNC_ALL_SHADING | SYNC_COPY],
                access: [
                    ACCESS_COPY_DEST,
                    ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS | ACCESS_COPY_SOURCE,
                ],
            },
        ];
        for c in cases {
            if let Some(out) = sanitize_compute_global(c) {
                assert!(out.global_takes(), "invalid compute global: {out:?}");
                assert_ne!(out.access[0], ACCESS_NO_ACCESS);
                assert_ne!(out.access[1], ACCESS_NO_ACCESS);
            }
        }
    }

    #[test]
    fn real_d3d12_compute_command_list_closes_with_sanitized_barriers() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_COMMAND_LIST_TYPE_COMPUTE, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
            D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION_BUFFER,
            D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COMMON, D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12CreateDevice, ID3D12CommandAllocator, ID3D12Device,
            ID3D12GraphicsCommandList7, ID3D12Resource,
        };
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::CreateDXGIFactory1;
        use windows::Win32::Graphics::Dxgi::IDXGIFactory4;

        let mut device: Option<ID3D12Device> = None;
        let hr = unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) };
        let device = match (hr, device) {
            (Ok(()), Some(d)) => d,
            _ => {
                let mut warp_device: Option<ID3D12Device> = None;
                let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory4>() }) else {
                    return;
                };
                let Ok(warp) = (unsafe { factory.EnumWarpAdapter::<windows::core::IUnknown>() })
                else {
                    return;
                };
                if unsafe { D3D12CreateDevice(&warp, D3D_FEATURE_LEVEL_12_0, &mut warp_device) }
                    .is_err()
                {
                    return;
                }
                match warp_device {
                    Some(d) => d,
                    None => return,
                }
            }
        };

        let alloc: ID3D12CommandAllocator = unsafe {
            device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COMPUTE)
                .unwrap()
        };
        let list7: ID3D12GraphicsCommandList7 = unsafe {
            device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COMPUTE, &alloc, None)
                .unwrap()
        };

        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let buf_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 65536,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut buf: Option<ID3D12Resource> = None;
        unsafe {
            device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &buf_desc,
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut buf,
                )
                .unwrap();
        }
        let buf = buf.unwrap();

        let tex_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: 64,
            Height: 64,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut tex: Option<ID3D12Resource> = None;
        unsafe {
            device
                .CreateCommittedResource(
                    &heap,
                    D3D12_HEAP_FLAG_NONE,
                    &tex_desc,
                    D3D12_RESOURCE_STATE_COMMON,
                    None,
                    &mut tex,
                )
                .unwrap();
        }
        let tex = tex.unwrap();

        let raw_globals = [
            Global {
                sync: [SYNC_RENDER_TARGET, SYNC_PIXEL_SHADING],
                access: [ACCESS_RENDER_TARGET, ACCESS_SHADER_RESOURCE],
            },
            Global {
                sync: [SYNC_BUILD_RTAS, SYNC_COMPUTE_SHADING],
                access: [ACCESS_RTAS_WRITE, ACCESS_SHADER_RESOURCE],
            },
            Global {
                sync: [SYNC_DEPTH_STENCIL, SYNC_DEPTH_STENCIL],
                access: [ACCESS_DEPTH_STENCIL_WRITE, ACCESS_DEPTH_STENCIL_READ],
            },
            Global {
                sync: [SYNC_NONE, SYNC_COMPUTE_SHADING],
                access: [ACCESS_NO_ACCESS, ACCESS_UNORDERED_ACCESS],
            },
            Global {
                sync: [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
                access: [ACCESS_COMMON, ACCESS_SHADER_RESOURCE],
            },
            // All 7 rt.rs::global_barrier patterns:
            Global {
                sync: [
                    SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING | SYNC_PIXEL_SHADING,
                    SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING,
                ],
                access: [
                    ACCESS_RTAS_WRITE | ACCESS_UNORDERED_ACCESS | ACCESS_SHADER_RESOURCE,
                    ACCESS_RTAS_READ | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [
                    SYNC_COPY_RTAS | SYNC_COMPUTE_SHADING,
                    SYNC_BUILD_RTAS | SYNC_COMPUTE_SHADING | SYNC_PIXEL_SHADING,
                ],
                access: [
                    ACCESS_RTAS_WRITE | ACCESS_UNORDERED_ACCESS,
                    ACCESS_RTAS_READ | ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [SYNC_ALL_SHADING | SYNC_COPY, SYNC_COMPUTE_SHADING],
                access: [
                    ACCESS_UNORDERED_ACCESS | ACCESS_SHADER_RESOURCE | ACCESS_COPY_DEST,
                    ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [SYNC_COMPUTE_SHADING, SYNC_ALL_SHADING],
                access: [
                    ACCESS_UNORDERED_ACCESS,
                    ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS,
                ],
            },
            Global {
                sync: [
                    SYNC_ALL_SHADING | SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_COPY,
                    SYNC_COMPUTE_SHADING | SYNC_BUILD_RTAS,
                ],
                access: [
                    ACCESS_UNORDERED_ACCESS
                        | ACCESS_RTAS_WRITE
                        | ACCESS_COPY_DEST
                        | ACCESS_SHADER_RESOURCE,
                    ACCESS_SHADER_RESOURCE
                        | ACCESS_UNORDERED_ACCESS
                        | ACCESS_RTAS_READ
                        | ACCESS_RTAS_WRITE,
                ],
            },
            Global {
                sync: [
                    SYNC_BUILD_RTAS | SYNC_EMIT_RTAS_POSTBUILD | SYNC_COMPUTE_SHADING,
                    SYNC_COMPUTE_SHADING | SYNC_PIXEL_SHADING | SYNC_BUILD_RTAS | SYNC_COPY_RTAS | SYNC_COPY,
                ],
                access: [
                    ACCESS_RTAS_WRITE | ACCESS_UNORDERED_ACCESS,
                    ACCESS_RTAS_READ | ACCESS_SHADER_RESOURCE | ACCESS_COPY_SOURCE | ACCESS_COPY_DEST,
                ],
            },
            Global {
                sync: [SYNC_COPY, SYNC_ALL_SHADING | SYNC_COPY],
                access: [
                    ACCESS_COPY_DEST,
                    ACCESS_SHADER_RESOURCE | ACCESS_UNORDERED_ACCESS | ACCESS_COPY_SOURCE,
                ],
            },
        ];
        let globals: Vec<Global> = raw_globals
            .into_iter()
            .filter_map(sanitize_compute_global)
            .collect();
        let buffers: Vec<Buffer> = [
            Buffer {
                sync: [SYNC_BUILD_RTAS, SYNC_COMPUTE_SHADING],
                access: [ACCESS_RTAS_WRITE, ACCESS_SHADER_RESOURCE],
                resource: buf.as_raw() as usize,
                offset: 0,
                size: u64::MAX,
            },
            Buffer {
                sync: [SYNC_RENDER_TARGET, SYNC_COPY],
                access: [ACCESS_RENDER_TARGET, ACCESS_COPY_SOURCE],
                resource: buf.as_raw() as usize,
                offset: 0,
                size: u64::MAX,
            },
        ]
        .into_iter()
        .filter_map(sanitize_compute_buffer)
        .collect();
        let textures: Vec<Texture> = [
            Texture {
                sync: [SYNC_DEPTH_STENCIL, SYNC_PIXEL_SHADING],
                access: [ACCESS_DEPTH_STENCIL_WRITE, ACCESS_SHADER_RESOURCE],
                layout: [LAYOUT_DEPTH_STENCIL_WRITE, LAYOUT_DIRECT_GENERIC_READ],
                resource: tex.as_raw(),
                sub: WHOLE,
                flags: 0,
            },
            Texture {
                sync: [SYNC_COMPUTE_SHADING, SYNC_COMPUTE_SHADING],
                access: [ACCESS_SHADER_RESOURCE, ACCESS_UNORDERED_ACCESS],
                layout: [LAYOUT_COMMON, LAYOUT_UNORDERED_ACCESS],
                resource: tex.as_raw(),
                sub: WHOLE,
                flags: 0,
            },
        ]
        .into_iter()
        .filter_map(sanitize_compute_texture)
        .collect();

        // Test each barrier group and entry individually so any driver rejection is pinpointed.
        unsafe { list7.Close().ok(); }
        for (i, g) in globals.iter().enumerate() {
            unsafe {
                alloc.Reset().unwrap();
                list7.Reset(&alloc, None).unwrap();
            }
            record(&list7, &[*g], &[], &[]);
            let closed = unsafe { list7.Close() };
            assert!(
                closed.is_ok(),
                "global[{i}] failed to close: {g:?} (from {:?}): {closed:?}",
                raw_globals[i]
            );
        }
        for (i, b) in buffers.iter().enumerate() {
            unsafe {
                alloc.Reset().unwrap();
                list7.Reset(&alloc, None).unwrap();
            }
            record(&list7, &[], &[*b], &[]);
            let closed = unsafe { list7.Close() };
            assert!(closed.is_ok(), "buffer[{i}] failed to close: {b:?}: {closed:?}");
        }
        for (i, t) in textures.iter().enumerate() {
            unsafe {
                alloc.Reset().unwrap();
                list7.Reset(&alloc, None).unwrap();
            }
            record(&list7, &[], &[], &[*t]);
            let closed = unsafe { list7.Close() };
            assert!(
                closed.is_ok(),
                "texture[{i}] failed to close: sync={:?} access={:?} layout={:?} sub={:?}: {closed:?}",
                t.sync, t.access, t.layout, t.sub
            );
        }
        unsafe {
            alloc.Reset().unwrap();
            list7.Reset(&alloc, None).unwrap();
        }
        record(&list7, &globals, &buffers, &textures);
        let closed = unsafe { list7.Close() };
        assert!(closed.is_ok(), "combined compute command list failed to close: {closed:?}");

        // Verify legacy ResourceBarrier transitions used by host::card_read and host::prelude
        // on D3D12_COMMAND_LIST_TYPE_COMPUTE.
        use windows::Win32::Graphics::Direct3D12::{
            D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT,
            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER,
        };
        let list_base: ID3D12GraphicsCommandList = list7.cast().unwrap();
        let legacy_cases = [
            (
                "card_read",
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER
                    | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
            ),
            (
                "prelude",
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER
                    | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE
                    | D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT
                    | D3D12_RESOURCE_STATE_COPY_SOURCE,
            ),
        ];
        for (name, before, after) in legacy_cases {
            unsafe {
                alloc.Reset().unwrap();
                list7.Reset(&alloc, None).unwrap();
                list_base.ResourceBarrier(&[crate::host::transition(&buf, before, after)]);
            }
            let closed = unsafe { list7.Close() };
            assert!(closed.is_ok(), "legacy compute transition {name} failed to close: {closed:?}");
        }
    }
}
