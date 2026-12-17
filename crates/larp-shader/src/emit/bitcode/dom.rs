//! [`DOM_LOADS`](super::opt::DOM_LOADS): exact cross-block reuse of
//! read-only buffer SRV loads and per-lane RayQuery state reads. A load may
//! be reused across blocks only inside a region where no write can have
//! changed its value. Backported from the vendor-neutral optimizer in
//! clancy-larp PR #1029; the rest of its pass pipeline is not required.

use super::opt::{Effect, Tree};
use super::{Const, Module, Op, V};

/// Structural key for a read that may be reused across dominated blocks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum DomKey {
    BufferRead(usize, u32, Vec<V>),
    RayQueryRead(usize, u32, Vec<V>),
}

impl Module {
    /// Whether instruction `i` can modify or synchronize global buffer memory.
    pub(super) fn is_global_buffer_write(&self, effects: &[Effect], i: u32) -> bool {
        if self.class(effects, i) != Effect::Writes {
            return false;
        }
        match &self.insts[i as usize].op {
            // Address-space 0 stores in this module are output/scratch/stack
            // writes, not raw SRV-backed memory.
            Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => false,
            Op::Call(f, args) => {
                let name = self.funcs[*f as usize].name.as_str();
                let short = name.strip_prefix("dx.op.").unwrap_or(name);
                if short.starts_with("storeOutput")
                    || short.starts_with("storePatchConstant")
                    || short.starts_with("storeVertexOutput")
                    || short.starts_with("storePrimitiveOutput")
                    || short.starts_with("setMeshOutputCounts")
                    || short.starts_with("emitStream")
                    || short.starts_with("cutStream")
                    || short.starts_with("discard")
                    || short.starts_with("textureStore")
                    || short.starts_with("rayQuery_")
                    || short == "allocateRayQuery"
                {
                    return false;
                }
                if short == "barrier" {
                    // DXIL barrier mode: bit 1 = UAV_FENCE_GLOBAL, bit 2 =
                    // UAV_FENCE_THREAD_GROUP. Unknown modes conservatively
                    // count as a global memory change.
                    return args
                        .get(1)
                        .and_then(|v| self.int_k(*v))
                        .is_none_or(|(_, m)| m & 6 != 0);
                }
                true
            }
            _ => true,
        }
    }

    /// Assign each block an entry memory region. Within one region no
    /// global-buffer write can have happened since the region was entered.
    /// A join whose predecessors exited different regions gets its own
    /// fresh entry region.
    pub(super) fn srv_memory_regions(&self, tree: &Tree, effects: &[Effect]) -> Vec<usize> {
        let n = self.blocks.len();
        let any_global = tree.order.iter().any(|&b| {
            self.blocks[b]
                .body
                .iter()
                .any(|&i| self.is_global_buffer_write(effects, i))
        });
        if !any_global {
            return vec![0; n];
        }
        let mut entry: Vec<_> = (0..n).collect();
        let mut exit = vec![None; n];
        for &b in &tree.order {
            if let Some((&p, rest)) = tree.preds[b].split_first()
                && let Some(region) = exit[p]
                && rest.iter().all(|&p| exit[p] == Some(region))
            {
                entry[b] = region;
            }
            exit[b] = Some(
                self.blocks[b]
                    .body
                    .iter()
                    .rev()
                    .find(|&&i| self.is_global_buffer_write(effects, i))
                    .map_or(entry[b], |&i| n + i as usize),
            );
        }
        entry
    }

    /// Whether instruction `i` mutates per-lane `RayQuery` handle state.
    pub(super) fn is_rayquery_mutator(&self, i: u32) -> bool {
        let Op::Call(f, _) = &self.insts[i as usize].op else {
            return false;
        };
        matches!(
            self.funcs[*f as usize].name.as_str(),
            "dx.op.rayQuery_TraceRayInline"
                | "dx.op.rayQuery_Proceed.i1"
                | "dx.op.rayQuery_Abort"
                | "dx.op.rayQuery_CommitNonOpaqueTriangleHit"
                | "dx.op.rayQuery_CommitProceduralPrimitiveHit"
        )
    }

    /// Whether instruction `i` is a side-effect-free `RayQuery` state read.
    pub(super) fn rayquery_state_read(&self, i: u32) -> Option<(u32, &[V])> {
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return None;
        };
        let name = self.funcs[*f as usize].name.as_str();
        (name.starts_with("dx.op.rayQuery_StateScalar.")
            || name.starts_with("dx.op.rayQuery_StateVector.")
            || name.starts_with("dx.op.rayQuery_StateMatrix."))
        .then_some((*f, args.as_slice()))
    }

    /// Per-block RayQuery-state regions, or `None` when the module has no
    /// state reads. Each mutation starts a fresh region.
    pub(super) fn rayquery_regions(&self, tree: &Tree) -> Option<Vec<usize>> {
        let any_rq = tree.order.iter().any(|&b| {
            self.blocks[b]
                .body
                .iter()
                .any(|&i| self.rayquery_state_read(i).is_some())
        });
        if !any_rq {
            return None;
        }
        let n = self.blocks.len();
        let mut entry: Vec<_> = (0..n).collect();
        let mut exit = vec![None; n];
        for &b in &tree.order {
            if let Some((&p, rest)) = tree.preds[b].split_first()
                && let Some(region) = exit[p]
                && rest.iter().all(|&p| exit[p] == Some(region))
            {
                entry[b] = region;
            }
            exit[b] = Some(
                self.blocks[b]
                    .body
                    .iter()
                    .rev()
                    .find(|&&i| self.is_rayquery_mutator(i))
                    .map_or(entry[b], |&i| n + i as usize),
            );
        }
        Some(entry)
    }

    /// Key a read-only raw or typed Buffer SRV load inside `region`. Only
    /// resource properties without a UAV/coherent/ROV flag qualify: raw and
    /// structured SRVs have kind 11/12 (`rawBufferLoad`) and typed buffers
    /// kind 10 (`bufferLoad`).
    pub(super) fn raw_srv_key(&self, i: u32, region: usize) -> Option<DomKey> {
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return None;
        };
        let fname = self.funcs[*f as usize].name.as_str();
        let is_raw = fname.starts_with("dx.op.rawBufferLoad.");
        let is_typed = !is_raw && fname.starts_with("dx.op.bufferLoad.");
        if !is_raw && !is_typed {
            return None;
        }
        let V::Inst(handle) = *args.get(1)? else {
            return None;
        };
        let Op::Call(annotate, a) = &self.insts[handle as usize].op else {
            return None;
        };
        if self.funcs[*annotate as usize].name != "dx.op.annotateHandle" {
            return None;
        }
        let V::Const(props) = *a.get(2)? else {
            return None;
        };
        let Const::Aggregate(words) = &self.consts[props as usize].1 else {
            return None;
        };
        let kind = self.int_k(V::Const(*words.first()?));
        let ok = if is_raw {
            matches!(kind, Some((32, 11 | 12)))
        } else {
            kind == Some((32, 10))
        };
        ok.then(|| DomKey::BufferRead(region, *f, args.clone()))
    }
}
