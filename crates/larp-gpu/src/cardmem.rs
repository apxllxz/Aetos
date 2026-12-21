//! The card's memory as one budget for the whole layer: what the system
//! allows, what the layer aims to stay under, and what each pool may be
//! asked to give up for it.
//!
//! The system accounts a budget of the card's own memory to the process and
//! does not refuse what goes past it: it moves the excess to the PC's
//! memory, the card then reads it from there, and frames take seconds until
//! the device is removed (two release runs on a card with a budget of
//! 7.1 GB, as a Series S: 11.8 and 13.6 GB in use at the removal). Nothing
//! of the title's sizes itself by the host's card (its budgets are constants
//! by console), so the bound is the layer's to keep. `crate::hostmem` is
//! the account of what each pool holds; this module is what is done with it.
//!
//! **The figures.** The system's budget and use ([`figures`]) are asked once
//! a frame and held: every reader in a frame goes by the same figures, and
//! a copy made on a title thread costs no call into the system. The launch
//! may name a lower budget (`larp run --card-budget`, [`ask`]): for a
//! card other programs share, and for a run on a large card that is to
//! behave as a small one.
//!
//! **The target** is the budget less a margin ([`Figures::target`]): the
//! system's budget moves by hundreds of MB while a title runs, and what no
//! pool names (the runtime's and the driver's own) grows with it. The layer
//! aims to keep the use at or under the target.
//!
//! **The classes.** A pool is of one class ([`Class`]), which says what is
//! done with it when the use nears the target, in this order:
//! - a cache is dropped (the kept mip textures, `crate::mips` `Store::trim`;
//!   free space of the layer's heaps);
//! - what can be placed in the PC's memory instead is placed there
//!   ([`may_place`], asked when a copy is made);
//! - the title's own demand is left to the title, which bounds it by its
//!   stream budget: that budget stepped down while the world ran had the
//!   title retry refused loads tens of thousands of times a frame and shed
//!   slowly, so nothing here moves it; the player can ask for coarser
//!   streamed textures (the texture detail, [`ask_texture_drop`]), which the
//!   title then streams by its own level choice;
//! - the rest is required and is never refused.
//!
//! What was given up is counted in every build and said with the account's
//! line ([`line`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use crate::hostmem::Pool;

/// What may be done with a pool's memory when the use nears the target
/// (module comment), in the order it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// Held to save work, made again from what the title or the layer still
    /// has: dropped first.
    Cache = 0,
    /// On the card for speed, with a variant in the PC's memory.
    Placeable,
    /// What the title streams, bounded by its own stream budget.
    TitleDemand,
    /// What the title's frame cannot do without.
    Required,
}

/// Every class, in [`Class`]'s order, with its name in the line.
pub(crate) const CLASSES: [(Class, &str); 4] = [
    (Class::Cache, "cache"),
    (Class::Placeable, "placeable"),
    (Class::TitleDemand, "the title's streaming"),
    (Class::Required, "required"),
];

/// The class of `pool`'s memory on the card. The streamed textures are two
/// classes in one pool: the kept ones are a cache, counted apart by the
/// caller (`crate::mips::kept_bytes`).
pub(crate) fn class(pool: Pool) -> Class {
    match pool {
        Pool::Streamed | Pool::Geometry => Class::TitleDemand,
        Pool::Copies | Pool::Bind => Class::Placeable,
        Pool::Textures
        | Pool::FedHeap
        | Pool::RayTracing
        | Pool::FrameGen
        | Pool::Sharpen
        | Pool::Upload
        | Pool::ReadBack
        | Pool::Diagnostics
        | Pool::AliasPool => Class::Required,
    }
}

/// The budget the launch asked for, in bytes; 0: the system's.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The launch names a budget of the card's memory (`larp run
/// --card-budget`), in bytes: it takes the place of the system's where it
/// is lower. Call before the title runs.
pub fn ask(budget: Option<u64>) {
    ASKED.store(budget.unwrap_or(0), Relaxed);
    if let Some(b) = budget {
        tracing::info!(
            "card memory: budget {} MB (--card-budget); the lower of it and the system's holds",
            b >> 20
        );
    }
}

/// The card's memory as the layer goes by it, in bytes.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Figures {
    /// The budget: the system's, or the launch's where that is lower.
    pub(crate) budget: u64,
    /// The system's own budget.
    pub(crate) system: u64,
    /// The card's own memory in use, by the system's count.
    pub(crate) used: u64,
}

impl Figures {
    /// What the layer aims to stay under: the budget less a sixteenth of
    /// it, at least [`MARGIN_LEAST`].
    pub(crate) fn target(&self) -> u64 {
        self.budget
            .saturating_sub((self.budget / 16).max(MARGIN_LEAST))
    }

    /// The free space the streamed textures' heaps are held at while the
    /// use is near the target (`crate::mips` `Store::trim`): what the
    /// textures of the next frames take with no heap made. A sixteenth of
    /// the budget, between [`RESERVE_LEAST`] and [`RESERVE_MOST`].
    pub(crate) fn reserve(&self) -> u64 {
        (self.budget / 16).clamp(RESERVE_LEAST, RESERVE_MOST)
    }
}

/// The least margin between the budget and the target.
const MARGIN_LEAST: u64 = 256 << 20;
/// The bounds of [`Figures::reserve`].
const RESERVE_LEAST: u64 = 256 << 20;
const RESERVE_MOST: u64 = 1 << 30;

/// How long figures are held when no frame begins (a load).
const HELD: Duration = Duration::from_millis(50);

/// The last look at the system: the frame and the time of it, what it
/// gave, and the bytes of the streamed textures' heaps then.
struct Look {
    frame: u64,
    at: Option<Instant>,
    figures: Option<Figures>,
    heaps: u64,
}

static LOOK: Mutex<Look> = Mutex::new(Look {
    frame: 0,
    at: None,
    figures: None,
    heaps: 0,
});

/// The figures of this frame and the streamed textures' heaps' bytes at the
/// look that gave them; the system is asked at the first call of a frame
/// (and after [`HELD`] where none begins). `None`: the system reports none.
fn look() -> (Option<Figures>, u64) {
    let frame = crate::frame::current();
    let mut l = LOOK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.at
        .is_some_and(|at| l.frame == frame && at.elapsed() < HELD)
    {
        return (l.figures, l.heaps);
    }
    let asked = ASKED.load(Relaxed);
    let vm = crate::host::host().and_then(|h| h.video_memory());
    l.figures = vm.map(|[system, used, ..]| Figures {
        budget: if asked == 0 {
            system
        } else {
            system.min(asked)
        },
        system,
        used,
    });
    l.heaps = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps);
    crate::texheap::note_frame(frame);
    PLACED_SINCE.store(0, Relaxed);
    (l.frame, l.at) = (frame, Some(Instant::now()));
    add(LOOKS, 1);
    let (figures, heaps) = (l.figures, l.heaps);
    drop(l);
    if let (Some(f), Some([_, _, _, shared_used])) = (figures, vm) {
        OVER_TARGET.store(f.used >= f.target(), Relaxed);
        if f.used > f.target() {
            add(LOOKS_OVER, 1);
        }
        vram_guard_tick(Instant::now(), f, shared_used);
        static LAST_LOG: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
        let over_budget = f.used > f.budget;
        let should_log = {
            let mut g = LAST_LOG
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let now = Instant::now();
            let due = match *g {
                None => true,
                Some((prev, prev_over)) => {
                    (over_budget && !prev_over)
                        || (over_budget && now.duration_since(prev) >= Duration::from_secs(15))
                        || now.duration_since(prev) >= Duration::from_secs(60)
                }
            };
            if due {
                *g = Some((now, over_budget));
            }
            due
        };
        if should_log {
            let kept_mips_mb = crate::mips::kept_bytes() >> 20;
            if over_budget {
                tracing::warn!(
                    local_mb = f.used >> 20,
                    budget_mb = f.budget >> 20,
                    target_mb = f.target() >> 20,
                    shared_mb = shared_used >> 20,
                    texheaps_mb = heaps >> 20,
                    kept_mips_mb,
                    auto_drop = AUTO_DROP.load(Relaxed),
                    "card memory: OVER BUDGET (VRAM spilling to shared RAM)"
                );
            } else {
                tracing::info!(
                    local_mb = f.used >> 20,
                    budget_mb = f.budget >> 20,
                    target_mb = f.target() >> 20,
                    shared_mb = shared_used >> 20,
                    texheaps_mb = heaps >> 20,
                    kept_mips_mb,
                    auto_drop = AUTO_DROP.load(Relaxed),
                    "card memory: telemetry"
                );
            }
        }
    }
    (figures, heaps)
}

/// The card's memory as the layer goes by it this frame; `None`: the
/// system reports no figures.
pub(crate) fn figures() -> Option<Figures> {
    look().0
}

/// The texture detail the player asked for (`larp_game` `settings.rs`
/// `Target::TextureDetail`): how many levels below the title's choice every
/// streamed texture is asked for, 0 to 2. The title's own band choice is
/// replaced whole by one that takes this many bands off its answer
/// (`apps/larp` `hooks.rs` `stream_band`); the title then drops the
/// levels through its own jobs and sets its own views. Textures loaded
/// whole with their resource have no bands and keep every level.
static TEXTURE_DROP: AtomicU64 = AtomicU64::new(0);

/// Whether the title's band choice is the layer's (`stream_band` placed).
static TEXTURE_DROP_PLACED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The player's texture detail: `levels` below the title's choice.
pub fn ask_texture_drop(levels: u32) {
    let levels = levels.min(MOST_TEXTURE_DROP);
    if TEXTURE_DROP.swap(u64::from(levels), Relaxed) != u64::from(levels) {
        tracing::info!("card memory: streamed textures {levels} levels below the title's choice");
    }
}

/// The most levels [`ask_texture_drop`] takes: the bands are four, and the
/// coarsest stays.
const MOST_TEXTURE_DROP: u32 = 2;

/// Automatic VRAM overflow relief (`AETOS_VRAM_GUARD`, on by default; set to
/// `0` to disable). When local VRAM nears or exceeds DXGI budget (or shared
/// system RAM spill climbs past 2 GiB) for 2 seconds, temporarily steps
/// streamed textures down by 1 mip band and signals `crate::mips` to flush
/// kept-texture cache. Escalates to 2 bands after 4 seconds of sustained
/// pressure or immediately once usage exceeds budget by 128 MiB. Recovers
/// gradually (2 -> 1 -> 0) after 15 seconds comfortably below target per step.
static AUTO_DROP: AtomicU64 = AtomicU64::new(0);
static OVER_TARGET: AtomicBool = AtomicBool::new(false);
static EMERGENCY_TRIM: AtomicBool = AtomicBool::new(false);

const GUARD_MARGIN_BYTES: u64 = 512 << 20;
const GUARD_SEVERE_OVER_BYTES: u64 = 128 << 20;
const GUARD_SHARED_HIGH_BYTES: u64 = 2 << 30;
const GUARD_SHARED_LOW_BYTES: u64 = 1536 << 20;
const GUARD_RECOVER_HEADROOM: u64 = 768 << 20;
const GUARD_ENGAGE_SECS: Duration = Duration::from_secs(2);
/// Se o primeiro corte de um mip não tirar o uso da faixa de alerta, corta um segundo mip.
/// O log real ficou 27 minutos acima do orçamento com `AUTO_DROP=1`.
const GUARD_ESCALATE_SECS: Duration = Duration::from_secs(4);
const GUARD_RECOVER_SECS: Duration = Duration::from_secs(15);

#[derive(Debug, Default)]
struct VramGuard {
    active: bool,
    level: u32,
    high_since: Option<Instant>,
    escalate_since: Option<Instant>,
    low_since: Option<Instant>,
}

impl VramGuard {
    /// Returns `(changed, active, level)`; `level` é o número de bandas automáticas.
    fn update(&mut self, now: Instant, f: Figures, shared_used: u64) -> (bool, bool, u32) {
        if f.budget == 0 {
            return (false, self.active, self.level);
        }
        let high = f.used >= f.budget.saturating_sub(GUARD_MARGIN_BYTES)
            || shared_used >= GUARD_SHARED_HIGH_BYTES;
        let low = f.used <= f.target().saturating_sub(GUARD_RECOVER_HEADROOM)
            && shared_used < GUARD_SHARED_LOW_BYTES;

        if !self.active {
            self.low_since = None;
            self.escalate_since = None;
            let over_budget = f.used > f.budget || shared_used >= GUARD_SHARED_HIGH_BYTES;
            if high {
                let since = *self.high_since.get_or_insert(now);
                // Once the spill has begun every frame is read from host RAM.
                // Waiting another three seconds before the first cache flush /
                // mip step guarantees a long visible stall. A card still
                // *approaching* the budget keeps the three-second hysteresis so
                // a short allocation burst does not change streamed detail.
                if over_budget || now.duration_since(since) >= GUARD_ENGAGE_SECS {
                    self.active = true;
                    self.level = 1;
                    self.high_since = None;
                    return (true, true, 1);
                }
            } else {
                self.high_since = None;
            }
        } else {
            self.high_since = None;
            // O primeiro corte (flush + -1 banda) não é suficiente se o uso continuar
            // colado no orçamento. Só escala com pressão sustentada (ou estouro severo).
            if self.level < 2 {
                if high {
                    let severe_over =
                        f.used > f.budget.saturating_add(GUARD_SEVERE_OVER_BYTES);
                    let since = *self.escalate_since.get_or_insert(now);
                    if severe_over || now.duration_since(since) >= GUARD_ESCALATE_SECS {
                        self.level = 2;
                        self.escalate_since = None;
                        self.low_since = None;
                        return (true, true, self.level);
                    }
                } else {
                    self.escalate_since = None;
                }
            }
            if low {
                let since = *self.low_since.get_or_insert(now);
                if now.duration_since(since) >= GUARD_RECOVER_SECS {
                    self.low_since = None;
                    self.escalate_since = None;
                    if self.level > 1 {
                        self.level -= 1;
                        return (true, true, self.level);
                    }
                    self.active = false;
                    self.level = 0;
                    return (true, false, 0);
                }
            } else {
                self.low_since = None;
            }
        }
        (false, self.active, self.level)
    }
}

fn vram_guard_enabled() -> bool {
    static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        !matches!(
            std::env::var("AETOS_VRAM_GUARD").as_deref(),
            Ok("0" | "false" | "off")
        )
    });
    *ENABLED
}

fn vram_guard_tick(now: Instant, f: Figures, shared_used: u64) {
    if !vram_guard_enabled() {
        return;
    }
    static GUARD: Mutex<VramGuard> = Mutex::new(VramGuard {
        active: false,
        level: 0,
        high_since: None,
        escalate_since: None,
        low_since: None,
    });
    let (changed, active, level) = {
        let mut g = GUARD
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        g.update(now, f, shared_used)
    };
    if changed {
        if active {
            let prev = AUTO_DROP.swap(u64::from(level), Relaxed);
            if u64::from(level) > prev {
                EMERGENCY_TRIM.store(true, Relaxed);
                tracing::warn!(
                    local_mb = f.used >> 20,
                    budget_mb = f.budget >> 20,
                    shared_mb = shared_used >> 20,
                    auto_drop = level,
                    "card memory: VRAM guard relief (flushing mip cache + stepping streamed textures)"
                );
            } else {
                tracing::info!(
                    local_mb = f.used >> 20,
                    budget_mb = f.budget >> 20,
                    shared_mb = shared_used >> 20,
                    auto_drop = level,
                    "card memory: VRAM guard stepping down (restoring one mip band)"
                );
            }
        } else {
            AUTO_DROP.store(0, Relaxed);
            tracing::info!(
                local_mb = f.used >> 20,
                budget_mb = f.budget >> 20,
                shared_mb = shared_used >> 20,
                "card memory: VRAM guard recovered (restoring streamed texture detail)"
            );
        }
    }
}

/// Whether the automatic VRAM overflow guard is currently active.
pub fn vram_guard_active() -> bool {
    AUTO_DROP.load(Relaxed) > 0
}

/// Current automatic VRAM overflow guard level (0 = inactive, 1..=2 = mip bands dropped).
pub fn vram_guard_level() -> u32 {
    AUTO_DROP.load(Relaxed) as u32
}

/// Whether local card memory is currently at/above target or the VRAM guard is active.
pub(crate) fn under_pressure() -> bool {
    AUTO_DROP.load(Relaxed) > 0 || OVER_TARGET.load(Relaxed)
}

/// Returns true once when VRAM guard asks `crate::mips` to drop its kept cache.
pub(crate) fn take_emergency_trim() -> bool {
    EMERGENCY_TRIM.swap(false, Relaxed)
}

/// Peek whether an emergency trim is pending (lock-free fast check).
pub(crate) fn emergency_trim_pending() -> bool {
    EMERGENCY_TRIM.load(Relaxed)
}

/// The levels below the title's choice; read at every band the title
/// chooses. Combines user texture detail setting with automatic VRAM guard.
pub fn texture_drop() -> u32 {
    let base = TEXTURE_DROP.load(Relaxed) as u32;
    let auto = AUTO_DROP.load(Relaxed) as u32;
    base.saturating_add(auto).min(MOST_TEXTURE_DROP)
}

/// The title's band choice is the layer's: [`ask_texture_drop`] reaches it.
pub fn texture_drop_placed() {
    TEXTURE_DROP_PLACED.store(true, Relaxed);
}

/// The texture detail's line for the menu: empty when it takes effect.
pub fn texture_drop_status() -> String {
    if TEXTURE_DROP_PLACED.load(Relaxed) {
        String::new()
    } else {
        larp_core::i18n::text("status.texture_drop_inactive").to_owned()
    }
}

/// Whether the streamed textures' heaps may grow by `bytes`: the use, with
/// what those heaps grew by since the frame's look, stays at or under the
/// target. With no figures, they may.
pub(crate) fn may_grow(bytes: u64) -> bool {
    let (Some(f), at_look) = look() else {
        return true;
    };
    let grown = crate::texheap::bytes().map_or(0, |[heaps, _]| heaps.saturating_sub(at_look));
    f.used + grown + bytes <= f.target()
}

/// Whether a copy of title memory of `bytes` may be made in the card's
/// memory instead of the PC's (`crate::shadow`): with it the use stays
/// under four fifths of the budget. Copies are made as the world loads,
/// before its textures and targets are on the card: the fifth is theirs.
/// With no figures, it may. What was allowed since the frame's look is
/// counted with the use: a load makes many copies between two looks.
pub(crate) fn may_place(bytes: u64) -> bool {
    let Some(f) = figures() else { return true };
    reserve_placement(&PLACED_SINCE, f.used, f.budget / 10 * 8, bytes)
}

fn reserve_placement(placed: &AtomicU64, used: u64, limit: u64, bytes: u64) -> bool {
    placed
        .fetch_update(Relaxed, Relaxed, |current| {
            let next = current.checked_add(bytes)?;
            (next <= limit.checked_sub(used)?).then_some(next)
        })
        .is_ok()
}

/// Whether the host copies of the title's alias pool share memory as the
/// title's resources share pages (`crate::poolheap`): on a card whose
/// budget is under [`SHARE_UNDER`]. Sharing saves memory and nothing else,
/// so a card with room keeps a host copy of its own for each resource.
/// `LARP_ALIAS_SHARE=1` or `0` says it for the run, whatever the card.
pub(crate) fn share_pool() -> bool {
    static ASKED: std::sync::LazyLock<Option<bool>> =
        std::sync::LazyLock::new(|| match std::env::var("LARP_ALIAS_SHARE").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
    // By the first figures there are, and then for the run: the budget
    // moves while the title runs, and a pool laid out is not taken apart.
    static BY_BUDGET: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    ASKED.unwrap_or_else(|| match BY_BUDGET.get() {
        Some(&share) => share,
        None => figures().is_some_and(|f| *BY_BUDGET.get_or_init(|| f.budget < SHARE_UNDER)),
    })
}

/// The budget under which the alias pool's host copies share memory
/// ([`share_pool`]): as a Series S, with a host copy each, the layer held
/// 9.4 to 9.7 GB on the card. (The system's budget is under the card's
/// size: a card of 10 GB has about 9.)
const SHARE_UNDER: u64 = 10 << 30;

/// The bytes [`may_place`] allowed since the last look at the system.
static PLACED_SINCE: AtomicU64 = AtomicU64::new(0);

// What was given up and what went past the target, since the last line.
const LOOKS: usize = 0;
const LOOKS_OVER: usize = 1;
/// Kept textures dropped for the target, and their bytes.
pub(crate) const KEPT_DROPPED: usize = 2;
pub(crate) const KEPT_DROPPED_BYTES: usize = 3;
/// Textures placed in a heap made past the target (no room in the heaps
/// there were), and textures larger than a heap, given one of their own.
pub(crate) const PAST_TARGET: usize = 4;
pub(crate) const OWN_HEAP: usize = 5;
/// Streamed textures placed; those of them placed on 4 KiB, and the bytes
/// that took less than the default alignment would have
/// (`crate::texheap`).
pub(crate) const PLACED: usize = 6;
pub(crate) const PLACED_SMALL: usize = 7;
pub(crate) const PLACED_SMALL_SAVED: usize = 8;
const COUNTS: usize = 9;

static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

/// Counts `n` of `what` (one of the constants above).
pub(crate) fn add(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// The budget's part of the account's line (`crate::hostmem` `line`), with
/// `kept` bytes of kept textures and the account `a`; the counts are since
/// the last call.
pub(crate) fn line(a: &crate::hostmem::Account, kept: u64) -> String {
    let c: [u64; COUNTS] = std::array::from_fn(|i| COUNT[i].swap(0, Relaxed));
    let mb = |b: u64| b >> 20;
    let Some(f) = figures() else {
        return "; the card's budget: the system reports no figures, so nothing is bounded"
            .to_owned();
    };
    let mut by = [0u64; CLASSES.len()];
    for (pool, bytes) in a.largest(crate::hostmem::Place::Card) {
        by[class(pool) as usize] += bytes;
    }
    // The kept textures are the streamed pool's cache; the heaps' free
    // space is nobody's.
    let kept = kept.min(by[Class::TitleDemand as usize]);
    by[Class::TitleDemand as usize] -= kept;
    by[Class::Cache as usize] += kept + a.free[crate::hostmem::Place::Card as usize];
    let named: u64 = by.iter().sum();
    by[Class::Required as usize] += f.used.saturating_sub(named);
    let classes = CLASSES
        .iter()
        .map(|&(class, name)| format!("{name} {}", mb(by[class as usize])))
        .collect::<Vec<_>>()
        .join(", ");
    let heaps = crate::texheap::blocks().map_or(String::new(), |[blocks, pooled, all]| {
        format!(
            "; the streamed textures' heaps: {blocks} of {} MB, {} MB in heaps of one texture",
            mb(crate::texheap::block()),
            mb(all.saturating_sub(pooled))
        )
    });
    format!(
        "; the card's budget: target {} of a budget of {}{}, the use {} it by {}; by class: {classes} (what no pool names \
         is with the required){heaps}; since the last line: {} of {} looks over the target, {} kept textures dropped for \
         it ({} MB), {} textures placed in a heap made past it, {} given a heap of their own; of {} streamed textures \
         placed {} on 4 KiB, {} MB less than at 64 KiB",
        mb(f.target()),
        mb(f.budget),
        if f.budget < f.system {
            " (--card-budget)"
        } else {
            ""
        },
        if f.used > f.target() { "over" } else { "under" },
        mb(f.used.abs_diff(f.target())),
        c[LOOKS_OVER],
        c[LOOKS],
        c[KEPT_DROPPED],
        mb(c[KEPT_DROPPED_BYTES]),
        c[PAST_TARGET],
        c[OWN_HEAP],
        c[PLACED],
        c[PLACED_SMALL],
        mb(c[PLACED_SMALL_SAVED]),
    )
}

#[cfg(test)]
mod placement_budget_tests {
    use super::*;

    #[test]
    fn only_one_racing_request_can_take_the_last_bytes() {
        let placed = AtomicU64::new(0);
        let barrier = std::sync::Barrier::new(8);
        let winners = std::thread::scope(|s| {
            let workers: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        barrier.wait();
                        reserve_placement(&placed, 16, 24, 8)
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|w| usize::from(w.join().unwrap()))
                .sum::<usize>()
        });
        assert_eq!(winners, 1);
        assert_eq!(placed.load(Relaxed), 8);
        assert!(!reserve_placement(&placed, 25, 24, 0));
        assert!(!reserve_placement(&placed, 0, u64::MAX, u64::MAX));
        assert_eq!(placed.load(Relaxed), 8);
    }

    #[test]
    fn vram_guard_hysteresis_engages_and_recovers() {
        let t0 = Instant::now();
        let budget = 14 << 30; // 14 GiB DXGI budget
        let mut g = VramGuard::default();

        // Normal usage: stays inactive
        let ok = Figures {
            budget,
            system: budget,
            used: 10 << 30,
        };
        assert_eq!(g.update(t0, ok, 256 << 20), (false, false, 0));

        // Spike near budget (< 2s): does not engage prematurely
        let high = Figures {
            budget,
            system: budget,
            used: budget - (256 << 20),
        };
        assert_eq!(
            g.update(t0 + Duration::from_secs(1), high, 512 << 20),
            (false, false, 0)
        );
        assert_eq!(
            g.update(t0 + Duration::from_secs(2), high, 512 << 20),
            (false, false, 0)
        );

        // Sustained >= 2s: engages
        assert_eq!(
            g.update(t0 + Duration::from_secs(3), high, 512 << 20),
            (true, true, 1)
        );

        // Brief dip below target (< 15s): stays active (no flicker)
        let low = Figures {
            budget,
            system: budget,
            used: 10 << 30,
        };
        assert_eq!(
            g.update(t0 + Duration::from_secs(4), low, 512 << 20),
            (false, true, 1)
        );
        assert_eq!(
            g.update(t0 + Duration::from_secs(18), low, 512 << 20),
            (false, true, 1)
        );

        // Sustained low >= 15s: recovers cleanly
        assert_eq!(
            g.update(t0 + Duration::from_secs(19), low, 512 << 20),
            (true, false, 0)
        );
    }

    #[test]
    fn vram_guard_escalates_if_one_band_does_not_relieve_pressure() {
        let t0 = Instant::now();
        let budget = 12 << 30;
        let mut g = VramGuard::default();
        let high = Figures {
            budget,
            system: budget,
            used: 12_100 << 20,
        };
        assert_eq!(g.update(t0, high, 834 << 20), (false, false, 0));
        assert_eq!(
            g.update(t0 + Duration::from_secs(2), high, 834 << 20),
            (true, true, 1)
        );
        // Um segundo mip só depois de quatro segundos de pressão continuada.
        assert_eq!(
            g.update(t0 + Duration::from_secs(3), high, 834 << 20),
            (false, true, 1)
        );
        assert_eq!(
            g.update(t0 + Duration::from_secs(6), high, 834 << 20),
            (false, true, 1)
        );
        assert_eq!(
            g.update(t0 + Duration::from_secs(7), high, 834 << 20),
            (true, true, 2)
        );
        assert!(!g.update(t0 + Duration::from_secs(8), high, 834 << 20).0);
        // Uso elevado sem pressão de orçamento também não escala.
        let mut relaxed = VramGuard::default();
        assert_eq!(relaxed.update(t0, high, 834 << 20), (false, false, 0));
        assert_eq!(
            relaxed.update(t0 + Duration::from_secs(2), high, 834 << 20),
            (true, true, 1)
        );
        let below_high = Figures {
            used: budget - (768 << 20),
            ..high
        };
        for s in 3..20 {
            assert_eq!(
                relaxed
                    .update(t0 + Duration::from_secs(s), below_high, 834 << 20)
                    .2,
                1
            );
        }
    }

    #[test]
    fn vram_guard_relieves_same_tick_once_spill_starts() {
        let t0 = Instant::now();
        let budget = 12 << 30;
        let mut g = VramGuard::default();
        let over = Figures {
            budget,
            system: budget,
            used: budget + (16 << 20),
        };
        // No 2-second grace while the card is already reading from host RAM.
        assert_eq!(g.update(t0, over, 700 << 20), (true, true, 1));
        // Sustained mild over-budget still escalates only after the 4s hysteresis.
        assert_eq!(
            g.update(t0 + Duration::from_secs(3), over, 700 << 20),
            (false, true, 1)
        );
        assert_eq!(
            g.update(t0 + Duration::from_secs(4), over, 700 << 20),
            (false, true, 1)
        );
        assert_eq!(
            g.update(t0 + Duration::from_secs(7), over, 700 << 20),
            (true, true, 2)
        );
        // Severe over-budget (> budget + 128 MiB) escalates immediately to level 2.
        let mut severe = VramGuard::default();
        let way_over = Figures {
            used: budget + (200 << 20),
            ..over
        };
        assert_eq!(severe.update(t0, way_over, 700 << 20), (true, true, 1));
        assert_eq!(
            severe.update(t0 + Duration::from_millis(100), way_over, 700 << 20),
            (true, true, 2)
        );
        // Recovery steps down gradually (2 -> 1 -> 0), 15s per step.
        let low = Figures {
            used: 9 << 30,
            ..over
        };
        assert_eq!(
            severe.update(t0 + Duration::from_secs(1), low, 512 << 20),
            (false, true, 2)
        );
        assert_eq!(
            severe.update(t0 + Duration::from_secs(16), low, 512 << 20),
            (true, true, 1)
        );
        assert_eq!(
            severe.update(t0 + Duration::from_secs(17), low, 512 << 20),
            (false, true, 1)
        );
        assert_eq!(
            severe.update(t0 + Duration::from_secs(32), low, 512 << 20),
            (true, false, 0)
        );
        // Nearing, but not over, the budget keeps the short-spike filter.
        let mut near = VramGuard::default();
        let high_not_over = Figures {
            used: budget - (256 << 20),
            ..over
        };
        assert_eq!(near.update(t0, high_not_over, 700 << 20), (false, false, 0));
        assert_eq!(
            near.update(t0 + Duration::from_millis(500), high_not_over, 700 << 20),
            (false, false, 0)
        );
    }

    #[test]
    fn look_does_not_deadlock_with_mips_locked() {
        let _ = crate::mips::kept_bytes();
        let _ = super::figures();
        // Verify LOCK is free after figures() and calling mips::kept_bytes() works.
        let guard = super::LOOK.try_lock();
        assert!(guard.is_ok(), "LOOK mutex must not remain locked after figures()");
        drop(guard);
        let _ = crate::mips::kept_bytes();
    }
}
