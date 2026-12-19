//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// The display flip event: the one that paces the present and can wait for
/// the swap chain's frame-latency object.
const DISPLAY_FLIP: u32 = 2;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);
/// When the last frame began, for even pacing ([`even_pacing`]).
static LAST_BEGIN: Mutex<Option<Instant>> = Mutex::new(None);

/// `LARP_EVEN_PACING=1`: frames begin at least one interval apart, never
/// sooner to catch up (see [`wait`]). Off unless set. (Zelbrad/VIda-LARP 6426a77.)
fn even_pacing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = std::env::var("LARP_EVEN_PACING").is_ok_and(|v| v.trim() == "1");
        if on {
            tracing::info!("frame pacing: even (a frame begins at least one interval after the last, never sooner to catch up)");
        }
        on
    })
}

/// `LARP_FRAME_SPIN_US=<0..=2000>`: spin for this tail of a frame wait instead
/// of sleeping through it (0 turns it off). This borrows PengVIN's
/// `SPIN_TAIL_NS` idea. It trades CPU and power for a tighter wakeup, so it
/// is opt-in and applies only to the flip wait.
fn spin_tail() -> Duration {
    static TAIL: OnceLock<Duration> = OnceLock::new();
    *TAIL.get_or_init(|| {
        let raw = std::env::var("LARP_FRAME_SPIN_US").ok();
        match parse_spin_us(raw.as_deref()) {
            Some(us) => {
                tracing::info!(
                    spin_us = us,
                    "frame pacing: spinning before a flip wait's deadline (LARP_FRAME_SPIN_US)"
                );
                Duration::from_micros(u64::from(us))
            }
            None => Duration::ZERO,
        }
    })
}

fn parse_spin_us(raw: Option<&str>) -> Option<u32> {
    let value = raw?.trim().parse::<u32>().ok()?;
    if value <= 2000 {
        Some(value)
    } else {
        tracing::warn!(
            value,
            "frame pacing: LARP_FRAME_SPIN_US must be 0 to 2000; disabled"
        );
        None
    }
}

/// One high-resolution timer per frame-waiting thread. `std::thread::sleep`
/// can wake at the system timer tick, which would make a small spin tail
/// ineffective; the Win32 timer has the sub-millisecond resolution PengVIN
/// uses for its own frame pacing. A thread that never waits never creates one.
struct FrameWaitTimer(windows::Win32::Foundation::HANDLE);

impl Drop for FrameWaitTimer {
    fn drop(&mut self) {
        // SAFETY: this is the handle returned by CreateWaitableTimerExW and
        // it is owned only by this wrapper.
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

thread_local! {
    static FRAME_WAIT_TIMER: std::cell::OnceCell<Option<FrameWaitTimer>> =
        const { std::cell::OnceCell::new() };
}

/// Arms the thread's high-resolution timer for `bulk`. Returns `false` when
/// the timer is unavailable so the caller can keep the old coarse sleep.
fn sleep_high_resolution(bulk: Duration) -> bool {
    use windows::Win32::System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, SetWaitableTimer,
        TIMER_ALL_ACCESS, WaitForSingleObject,
    };

    FRAME_WAIT_TIMER.with(|slot| {
        let timer = slot.get_or_init(|| {
            // SAFETY: no name or completion routine; the returned handle is
            // owned by FrameWaitTimer (or is null when creation fails).
            // Win10 2004+/Win11 provides the high-resolution flag.
            unsafe {
                CreateWaitableTimerExW(
                    None,
                    None,
                    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                    TIMER_ALL_ACCESS.0,
                )
            }
            .ok()
            .map(FrameWaitTimer)
        });
        let Some(timer) = timer else {
            return false;
        };
        // SetWaitableTimer uses relative time in 100 ns units; negative means
        // relative. Clamp instead of overflowing on an absurd call timeout.
        let due = i64::try_from(bulk.as_nanos().saturating_add(99) / 100)
            .unwrap_or(i64::MAX)
            .max(1)
            .saturating_neg();
        // SAFETY: timer stays alive for the wait; no APC routine is passed.
        if unsafe { SetWaitableTimer(timer.0, &due, 0, None, None, false) }.is_err() {
            return false;
        }
        // SAFETY: the current thread's timer was armed above. The caller's
        // remaining spin bounds a premature wakeup; a late one returns late.
        unsafe {
            let _ = WaitForSingleObject(timer.0, u32::MAX);
        }
        true
    })
}

/// Sleeps for the bulk of `wait` with the high-resolution timer, then spins
/// out its tail. Falling back to the old coarse sleep keeps this safe on
/// systems where the high-resolution timer cannot be created or armed.
fn sleep_for(wait: Duration) {
    let tail = spin_tail().min(wait);
    if tail.is_zero() {
        std::thread::sleep(wait);
        return;
    }
    let begin = Instant::now();
    if let Some(bulk) = wait.checked_sub(tail)
        && !bulk.is_zero()
    {
        // A successful timer wait is followed by the remaining spin loop:
        // even a premature wakeup cannot return before `wait`; a late one
        // spins not at all.
        if !sleep_high_resolution(bulk) {
            std::thread::sleep(bulk);
        }
    }
    while begin.elapsed() < wait {
        std::hint::spin_loop();
    }
}

fn consume_elapsed(wait: &mut Duration, limit: &mut Duration, elapsed: Duration) {
    *wait = wait.saturating_sub(elapsed);
    *limit = limit.saturating_sub(elapsed);
}

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = match length {
        0 => SIXTIETH,
        us => Duration::from_micros(u64::from(us)),
    };
    tracing::info!(?interval, "frame interval: asked by the title");
    // A new interval starts from now, after the last tick handed out.
    let first = LAST
        .iter()
        .map(|t| t.load(Ordering::Relaxed))
        .max()
        .unwrap_or(0);
    *clock() = Some(Clock {
        start: Instant::now(),
        interval,
        first,
    });
    S_OK
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().as_ref().map_or(SIXTIETH, |c| c.interval)
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: SIXTIETH,
        first: 0,
    });
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval.as_nanos().max(1);
    let tick =
        (c.first + (elapsed / interval + 1) as u64).max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - c.first) * interval;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
    )
}

/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let wait_began = Instant::now();
    let origin = kind == ORIGIN;
    let (mut tick, mut wait) = next_tick(kind);
    let mut limit = Duration::from_millis(u64::from(timeout_ms));
    let original_limit = limit;
    let planned_wait = wait.min(limit);
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < clock_interval() {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // The flip event waits for the title's paced present. With the swap
    // chain's waitable object armed, wait for one presented frame after the
    // GPU has finished with it. This is the Windows presentation-throttle
    // counterpart of PengVIN's flip wait: do not queue more work behind a
    // busy GPU. The title's timeout still bounds the wait, and an unavailable
    // object leaves the old pacing untouched.
    if kind == DISPLAY_FLIP && original_limit >= clock_interval() {
        let remaining = if timeout_ms == u32::MAX {
            u32::MAX
        } else {
            timeout_ms.saturating_sub(
                u32::try_from(wait_began.elapsed().as_millis().min(u128::from(u32::MAX)))
                    .unwrap_or(u32::MAX),
            )
        };
        if crate::host::wait_frame_latency(remaining) == crate::host::LatencyWait::TimedOut {
            tracing::trace!(kind, timeout_ms, "frame wait: frame-latency wait timed out");
            return TIMEOUT;
        }
    }
    // The optional latency wait is part of the title's wait budget, not an
    // extra sleep in front of it. The original wait could be a full 60 Hz
    // tick; keeping it unchanged here would wait once for the GPU and then
    // sleep another tick before the title could render.
    consume_elapsed(&mut wait, &mut limit, wait_began.elapsed());
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    let even = origin && even_pacing() && limit >= clock_interval();
    if even {
        // Even pacing (`LARP_EVEN_PACING=1`): a frame begins one interval after the last one
        // began, or at once if it is late, but never sooner. On the grid a late frame is
        // followed by one begun at once to catch up (presents 14 ms apart after 45 ms ones at a
        // 33 ms cap), which frame generation shows as a judder.
        let begun = *LAST_BEGIN.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        wait = begun.map_or(Duration::ZERO, |b| {
            (b + clock_interval()).saturating_duration_since(now)
        });
    } else if limit >= wait && tick > last(kind).load(Ordering::Relaxed) + 1 {
        tick -= 1;
        wait = Duration::ZERO;
    }
    crate::framewaits::slept(planned_wait.as_micros() as u64);
    let hr = if wait > limit {
        std::thread::sleep(limit);
        TIMEOUT
    } else {
        // Only a blocking flip wait opts into the high-resolution timer and
        // spin tail. Origin waits and polls keep the original coarse sleep
        // even when the spin option is set.
        if kind == DISPLAY_FLIP && original_limit >= clock_interval() {
            sleep_for(wait);
        } else {
            std::thread::sleep(wait);
        }
        last(kind).fetch_max(tick, Ordering::Relaxed);
        if even {
            // The begin kept on the even schedule when on time (the sleep's few hundred
            // microseconds over do not add up), moved to now when late.
            let now = Instant::now();
            let mut begun = LAST_BEGIN.lock().unwrap_or_else(|e| e.into_inner());
            let target = begun.map_or(now, |b| b + clock_interval());
            *begun = Some(
                if now.saturating_duration_since(target) < Duration::from_millis(2) {
                    target
                } else {
                    now
                },
            );
        }
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept, so none are returned.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_OK
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{consume_elapsed, parse_spin_us};

    #[test]
    fn spin_tail_is_opt_in_and_bounded() {
        assert_eq!(parse_spin_us(None), None);
        assert_eq!(parse_spin_us(Some("0")), Some(0));
        assert_eq!(parse_spin_us(Some(" 250 ")), Some(250));
        assert_eq!(parse_spin_us(Some("2000")), Some(2000));
        assert_eq!(parse_spin_us(Some("2001")), None);
        assert_eq!(parse_spin_us(Some("fast")), None);
    }

    #[test]
    fn a_latency_wait_consumes_the_original_sleep_budget() {
        let mut tick_wait = Duration::from_micros(16_666);
        let mut timeout = Duration::from_millis(16);
        consume_elapsed(&mut tick_wait, &mut timeout, Duration::from_millis(10));
        assert_eq!(tick_wait, Duration::from_micros(6_666));
        assert_eq!(timeout, Duration::from_millis(6));
        consume_elapsed(&mut tick_wait, &mut timeout, Duration::from_millis(20));
        assert_eq!(tick_wait, Duration::ZERO);
        assert_eq!(timeout, Duration::ZERO);
    }
}
