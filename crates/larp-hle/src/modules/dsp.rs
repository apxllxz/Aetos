//! The console's audio DSP (`chad.dll`): streams that convolve blocks of
//! float samples with an impulse response (reverb), or run other block
//! transforms, on a coprocessor.
//!
//! A title connects once with a memory block for the DSP, activates
//! streams, and submits one command per block (gains, an input and an
//! output buffer). Activation hands back a status block whose second word is
//! the ticket of the last completed command and whose fourth is its result;
//! the title checks it one block later and treats a late command as an
//! overrun. Commands complete when submitted here.
//!
//! Mono 1024-sample convolution streams are computed on the CPU using
//! partitioned frequency-domain convolution with a 2048-point radix-2 FFT.
//! Unsupported stream kinds, channel counts, or block sizes output silence.
#![allow(non_snake_case)]
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::ffi::c_void;
use std::sync::atomic::{Ordering, fence};
use std::sync::{Mutex, OnceLock};

use super::xasync::E_INVALIDARG;
use super::xgameruntime::{HRESULT, S_OK};
use crate::{HleModule, hle_export};

const E_POINTER: HRESULT = 0x8000_4003_u32 as i32;
const E_OUTOFMEMORY: HRESULT = 0x8007_000E_u32 as i32;

const CONVOLUTION: u32 = 1;
/// Option bits that need a stereo stream, and one convolution refuses.
const STEREO_OPTIONS: u32 = 2 | 8;
const NOT_FOR_CONVOLUTION: u32 = 4;

const BLOCK_SIZE: usize = 1024;
const FFT_SIZE: usize = 2048;
const HALF_BINS: usize = 1024;
const FFT_LOG2: u32 = 11;
const IR_SENTINEL: u32 = 0xFFFF_ACE1;
const IFFT_SCALE: f32 = 2.0 / (FFT_SIZE as f32);

/// Whether mono convolutions are computed. `LARP_DSP_CONVOLVE=0` keeps the
/// speakers, TVs and phone calls audible by passing their dry input through
/// instead of computing the reverb (`LARP_DSP_BYPASS_GAIN` scales it).
fn convolve_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_DSP_CONVOLVE").is_none_or(|v| v != "0"))
}

/// Replace non-finite convolution input with silence (Victory Bogdy, upstream
/// #5132). One NaN or infinity would otherwise contaminate every FFT bin and
/// the convolution ring for the whole impulse response, cracking the audio.
/// `LARP_DSP_SANITIZE=0` restores the old path for A/B diagnosis only.
fn sanitize_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_DSP_SANITIZE")
            .ok()
            .is_none_or(|v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

/// What the computed convolutions are scaled by on top of the title's own gains
/// (`LARP_DSP_GAIN`, 0 to 4; default 1): below 1 for loud TVs and phone calls that clip.
fn dsp_gain() -> f32 {
    static GAIN: OnceLock<f32> = OnceLock::new();
    *GAIN.get_or_init(|| {
        std::env::var("LARP_DSP_GAIN")
            .ok()
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|g| g.is_finite())
            .map_or(1.0, |g| g.clamp(0.0, 4.0))
    })
}

/// Range of the automatic dry-bypass gain, read from the response level.
/// Victory Bogdy caps it at +12 dB because the bypass has no limiter after it.
const AUTO_GAIN_MIN: f32 = 0.0625;
const AUTO_GAIN_MAX: f32 = 3.981_071_7;

/// Gain for `LARP_DSP_CONVOLVE=0` dry bypass (`LARP_DSP_BYPASS_GAIN`):
/// unset/empty/`auto` follows the loaded response level; `off` is 1.0; a
/// number is decibels in -24..=24. Anything unreadable falls back to 1.0.
fn bypass_gain_for(spec: Option<&str>, response_level: f32) -> f32 {
    let spec = spec.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("auto");
    if spec.eq_ignore_ascii_case("off") {
        return 1.0;
    }
    if spec.eq_ignore_ascii_case("auto") {
        return if response_level.is_finite() && response_level > 0.0 {
            response_level.clamp(AUTO_GAIN_MIN, AUTO_GAIN_MAX)
        } else {
            1.0
        };
    }
    let number = spec.trim_end_matches(|c: char| c.eq_ignore_ascii_case(&'b') || c.eq_ignore_ascii_case(&'d'));
    match number.trim().parse::<f32>() {
        Ok(db) if db.is_finite() => 10f32.powf(db.clamp(-24.0, 24.0) / 20.0),
        _ => 1.0,
    }
}

fn bypass_gain(response_level: f32) -> f32 {
    static SPEC: OnceLock<Option<String>> = OnceLock::new();
    let spec = SPEC.get_or_init(|| std::env::var("LARP_DSP_BYPASS_GAIN").ok());
    bypass_gain_for(spec.as_deref(), response_level)
}

/// Simulated post-processing for the stable dry-bypass build.
///
/// The title's own impulse responses are kept for their frequency colouring
/// (telephone, radio, small rooms) but shortened to at most half a second and
/// renormalised to a conservative energy. This avoids both the dry-copy
/// doubling of `LARP_DSP_CONVOLVE=0` and the clipping/instability of replaying
/// the full responses. `LARP_DSP_SIM=0` restores the old dry passthrough.
fn simulate_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        !convolve_on()
            && std::env::var("LARP_DSP_SIM")
                .ok()
                .map_or(true, |v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
    })
}

/// Truncate and renormalise the title's partitioned response. Returns the new
/// packed half-spectrum and its partition count.
fn simulated_response(
    orig_re: &[f32],
    orig_im: &[f32],
    orig_partitions: usize,
    orig_level: f32,
) -> Option<(Vec<f32>, Vec<f32>, usize)> {
    let orig_len = orig_partitions.checked_mul(BLOCK_SIZE)?;
    let mut h = vec![0.0f32; orig_len];
    for p in 0..orig_partitions {
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        // Packed layout: bin 0's real slot is DC and its imaginary slot is
        // the real Nyquist coefficient. Bins 1..HALF_BINS-1 are ordinary
        // complex bins and the negative frequencies are their conjugates.
        re[0] = orig_re[p * HALF_BINS];
        im[0] = 0.0;
        re[HALF_BINS] = orig_im[p * HALF_BINS];
        im[HALF_BINS] = 0.0;
        for b in 1..HALF_BINS {
            re[b] = orig_re[p * HALF_BINS + b];
            im[b] = orig_im[p * HALF_BINS + b];
        }
        for b in 1..HALF_BINS {
            re[FFT_SIZE - b] = re[b];
            im[FFT_SIZE - b] = -im[b];
        }
        fft(&mut re, &mut im, true);
        let inv = 1.0 / FFT_SIZE as f32;
        for i in 0..BLOCK_SIZE {
            h[p * BLOCK_SIZE + i] = re[i] * inv;
        }
    }

    // Keep short responses intact; cap long halls at 512 ms so their tail
    // cannot build a wall of energy over a phone call.
    let max_taps = if orig_partitions <= 24 {
        orig_len
    } else {
        orig_len.min(24 * BLOCK_SIZE)
    };
    h.truncate(max_taps);
    let safe = h.iter().map(|&v| if v.is_finite() { v } else { 0.0 }).collect::<Vec<_>>();
    h = safe;

    // Remove DC and fade the final 20% to zero before re-FFT (no tail click).
    let mean = h.iter().sum::<f32>() / h.len().max(1) as f32;
    for v in &mut h {
        *v -= mean;
    }
    let fade_start = h.len() * 4 / 5;
    let fade_len = h.len().saturating_sub(fade_start).max(1) as f32;
    for i in fade_start..h.len() {
        let t = (i - fade_start) as f32 / fade_len;
        let window = 0.5 * (1.0 + (std::f32::consts::PI * t).cos());
        h[i] *= window;
    }

    // RMS gain for stationary input: sqrt(sum h^2). Short coloured responses
    // (phones, radios, close spaces) stay present; long rooms are a little
    // quieter. The built-in soft ceiling below is a second safety net.
    let energy = h.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>().sqrt();
    // Keep the simulated effect proportional to the title's original
    // response strength. Short responses (the phone/radio processing) were
    // intentionally much louder than the long ambient tails; flattening all
    // of them to the same RMS made phone calls almost inaudible. The caps
    // still leave enough headroom for the limiter in submit().
    let base_target = if orig_partitions <= 24 {
        (orig_level * 0.42).clamp(0.8, 4.0)
    } else if orig_partitions <= 64 {
        (orig_level * 0.35).clamp(0.5, 2.5)
    } else {
        (orig_level * 0.28).clamp(0.35, 1.2)
    };
    let user_target = std::env::var("LARP_DSP_SIM_GAIN")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(1.0)
        .clamp(0.1, 4.0);
    let target = base_target * user_target;
    let scale = if energy.is_finite() && energy > 1e-7 { (target as f64 / energy) as f32 } else { 0.0 };
    for v in &mut h {
        // The legacy processor applies IFFT_SCALE = 2/N while each real
        // partition is stored once, so its effective gain is 2x the taps.
        *v *= scale * 0.5;
    }
    if let Ok(dir) = std::env::var("LARP_DSP_DUMP_IR") {
        use std::io::Write as _;
        use std::sync::atomic::{AtomicU32, Ordering};
        static DUMP_SEQ: AtomicU32 = AtomicU32::new(0);
        let seq = DUMP_SEQ.fetch_add(1, Ordering::Relaxed);
        if seq < 12 {
            let prefix = format!("{dir}/sim-{seq:02}-p{orig_partitions}-l{orig_level:.2}");
            if let Ok(mut f) = std::fs::File::create(format!("{prefix}.h.f32")) {
                for v in &h {
                    let _ = f.write_all(&v.to_le_bytes());
                }
            }
            if let Ok(mut f) = std::fs::File::create(format!("{prefix}.spec.f32")) {
                for (&r, &i) in orig_re.iter().zip(orig_im.iter()) {
                    let _ = f.write_all(&r.to_le_bytes());
                    let _ = f.write_all(&i.to_le_bytes());
                }
            }
            tracing::info!(seq, prefix, "audio DSP: simulated impulse response dumped");
        }
    }
    let direct = h.first().copied().unwrap_or(0.0).abs();

    let parts = h.len().div_ceil(BLOCK_SIZE);
    let mut out_re = Vec::with_capacity(parts * HALF_BINS);
    let mut out_im = Vec::with_capacity(parts * HALF_BINS);
    for p in 0..parts {
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        let end = (p * BLOCK_SIZE + BLOCK_SIZE).min(h.len());
        let n = end - p * BLOCK_SIZE;
        // A partitioned convolution puts each response partition in the first
        // half of its zero-padded 2048-sample FFT; overlap-save supplies the
        // previous input block so the second half of the inverse is the
        // causal output. Putting the taps in the second half only worked for
        // the old anti-causal engine and smeared/crackled on multi-partition
        // responses.
        re[..n].copy_from_slice(&h[p * BLOCK_SIZE..end]);
        fft(&mut re, &mut im, false);
        let nyquist = re[HALF_BINS];
        out_re.extend_from_slice(&re[..HALF_BINS]);
        out_im.extend_from_slice(&im[..HALF_BINS]);
        // Repack the real Nyquist coefficient in bin 0's imaginary slot.
        *out_im.last_mut().unwrap() = nyquist;
    }
    tracing::info!(
        orig_partitions,
        orig_level,
        sim_partitions = parts,
        simulated_rms_gain = target,
        direct,
        "audio DSP: simulated post-processing response (LARP_DSP_SIM)"
    );
    Some((out_re, out_im, parts))
}

/// Dry bypass of a convolution stream, with the command's gain ramp. Returns
/// how many non-finite input samples were replaced with silence.
fn dry_passthrough(input: &[f32], output: &mut [f32], gains: [f32; 2]) -> u64 {
    let n = output.len().min(input.len());
    let step = (gains[1] - gains[0]) / n.max(1) as f32;
    let mut bad = 0u64;
    for i in 0..n {
        let sample = input[i];
        let value = if sample.is_finite() { sample } else { bad += 1; 0.0 } * (gains[0] + step * i as f32);
        output[i] = if value.is_finite() { value } else { bad += 1; 0.0 };
    }
    bad
}

struct FftPlan {
    bit_rev: [u16; FFT_SIZE],
    fwd_re: Vec<f32>,
    fwd_im: Vec<f32>,
    inv_re: Vec<f32>,
    inv_im: Vec<f32>,
}

static FFT_PLAN: OnceLock<FftPlan> = OnceLock::new();

fn fft_plan() -> &'static FftPlan {
    FFT_PLAN.get_or_init(|| {
        let mut bit_rev = [0u16; FFT_SIZE];
        let shift = u16::BITS - FFT_LOG2;
        for i in 0..FFT_SIZE {
            bit_rev[i] = (i as u16).reverse_bits() >> shift;
        }
        let mut fwd_re = Vec::with_capacity(FFT_SIZE - 1);
        let mut fwd_im = Vec::with_capacity(FFT_SIZE - 1);
        let mut inv_re = Vec::with_capacity(FFT_SIZE - 1);
        let mut inv_im = Vec::with_capacity(FFT_SIZE - 1);
        for stage in 0..FFT_LOG2 {
            let half = 1usize << stage;
            let len = (half << 1) as f64;
            for k in 0..half {
                let angle = 2.0 * std::f64::consts::PI * (k as f64) / len;
                let (sin, cos) = angle.sin_cos();
                let (c, s) = (cos as f32, sin as f32);
                fwd_re.push(c);
                fwd_im.push(-s);
                inv_re.push(c);
                inv_im.push(s);
            }
        }
        FftPlan {
            bit_rev,
            fwd_re,
            fwd_im,
            inv_re,
            inv_im,
        }
    })
}

#[inline(always)]
fn fft_butterfly_block(
    are: &mut [f32],
    aim: &mut [f32],
    bre: &mut [f32],
    bim: &mut [f32],
    wr: &[f32],
    wi: &[f32],
) {
    let len = are
        .len()
        .min(aim.len())
        .min(bre.len())
        .min(bim.len())
        .min(wr.len())
        .min(wi.len());
    let are = &mut are[..len];
    let aim = &mut aim[..len];
    let bre = &mut bre[..len];
    let bim = &mut bim[..len];
    let wr = &wr[..len];
    let wi = &wi[..len];
    for k in 0..len {
        let (ar, ai) = (are[k], aim[k]);
        let (br, bi) = (bre[k], bim[k]);
        let (cr, ci) = (wr[k], wi[k]);
        let tr = br * cr - bi * ci;
        let ti = br * ci + bi * cr;
        are[k] = ar + tr;
        aim[k] = ai + ti;
        bre[k] = ar - tr;
        bim[k] = ai - ti;
    }
}

/// In-place radix-2 DIT FFT over split real/imaginary arrays (unnormalized for
/// both forward and inverse) so butterfly stages auto-vectorize cleanly.
fn fft(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE], inverse: bool) {
    let plan = fft_plan();
    for i in 0..FFT_SIZE {
        let j = plan.bit_rev[i] as usize;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let (tw_re, tw_im) = if inverse {
        (plan.inv_re.as_slice(), plan.inv_im.as_slice())
    } else {
        (plan.fwd_re.as_slice(), plan.fwd_im.as_slice())
    };
    // Stage 0 (half = 1): twiddle is (1.0, 0.0).
    for (rc, ic) in re.chunks_exact_mut(2).zip(im.chunks_exact_mut(2)) {
        let (ar, br) = (rc[0], rc[1]);
        let (ai, bi) = (ic[0], ic[1]);
        rc[0] = ar + br;
        rc[1] = ar - br;
        ic[0] = ai + bi;
        ic[1] = ai - bi;
    }
    // Stage 1 (half = 2): two butterflies per 4-element block.
    let (c0r, c0i, c1r, c1i) = (tw_re[1], tw_im[1], tw_re[2], tw_im[2]);
    for (rc, ic) in re.chunks_exact_mut(4).zip(im.chunks_exact_mut(4)) {
        let (t0r, t0i) = (rc[2] * c0r - ic[2] * c0i, rc[2] * c0i + ic[2] * c0r);
        let (t1r, t1i) = (rc[3] * c1r - ic[3] * c1i, rc[3] * c1i + ic[3] * c1r);
        let (a0r, a0i, a1r, a1i) = (rc[0], ic[0], rc[1], ic[1]);
        rc[0] = a0r + t0r;
        ic[0] = a0i + t0i;
        rc[2] = a0r - t0r;
        ic[2] = a0i - t0i;
        rc[1] = a1r + t1r;
        ic[1] = a1i + t1i;
        rc[3] = a1r - t1r;
        ic[3] = a1i - t1i;
    }
    for stage in 2..FFT_LOG2 {
        let half = 1usize << stage;
        let step = half << 1;
        let wr = &tw_re[(half - 1)..(half - 1 + half)];
        let wi = &tw_im[(half - 1)..(half - 1 + half)];
        for (rc, ic) in re.chunks_exact_mut(step).zip(im.chunks_exact_mut(step)) {
            let (are, bre) = rc.split_at_mut(half);
            let (aim, bim) = ic.split_at_mut(half);
            fft_butterfly_block(are, aim, bre, bim, wr, wi);
        }
    }
}

struct ConvolutionState {
    ir_re: Vec<f32>,
    ir_im: Vec<f32>,
    /// The packed spectrum keeps Nyquist in bin 0's imaginary slot; it is a
    /// real value, so it is multiplied separately from the complex bins.
    ir_nyquist: Vec<f32>,
    num_partitions: usize,
    /// RMS level of the response, used by the dry-bypass automatic gain.
    level: f32,
    ring_re: Vec<f32>,
    ring_im: Vec<f32>,
    ring_nyquist: Vec<f32>,
    ring_head: usize,
    /// Previous input block for overlap-save.
    previous: Box<[f32; BLOCK_SIZE]>,
    fft_re: Box<[f32; FFT_SIZE]>,
    fft_im: Box<[f32; FFT_SIZE]>,
}

impl ConvolutionState {
    /// Parses a partitioned frequency-domain IR for mono 1024-sample convolution.
    fn from_desc(desc: &StreamDesc) -> Option<Self> {
        let (kind, frames, channels, ir_floats, ir) = (
            desc.kind,
            desc.frames,
            desc.channels,
            desc.ir_floats,
            desc.ir,
        );
        if kind != CONVOLUTION || channels != 1 || frames != BLOCK_SIZE as u32 || ir.is_null() {
            return None;
        }
        let mut num_partitions = (ir_floats as usize) / FFT_SIZE;
        if num_partitions == 0 {
            return None;
        }
        // SAFETY: `ir` is non-null and the title provides at least `ir_floats` f32 values.
        let ir_slice = unsafe { std::slice::from_raw_parts(ir, num_partitions * FFT_SIZE) };
        if ir_slice[(num_partitions - 1) * FFT_SIZE].to_bits() == IR_SENTINEL {
            num_partitions -= 1;
        }
        if num_partitions == 0 {
            return None;
        }
        let mut ir_re = Vec::with_capacity(num_partitions * HALF_BINS);
        let mut ir_im = Vec::with_capacity(num_partitions * HALF_BINS);
        let mut ir_bad = 0u64;
        for p in 0..num_partitions {
            let part = &ir_slice[p * FFT_SIZE..(p + 1) * FFT_SIZE];
            for b in 0..HALF_BINS {
                let re = part[2 * b];
                let im = part[2 * b + 1];
                if re.is_finite() && im.is_finite() {
                    ir_re.push(re);
                    ir_im.push(im);
                } else {
                    ir_re.push(0.0);
                    ir_im.push(0.0);
                    ir_bad += 1;
                }
            }
        }
        if ir_bad != 0 {
            tracing::warn!(
                ir_bad,
                "audio DSP: non-finite impulse response samples replaced with silence"
            );
        }
        // Same response level Victory Bogdy reads for its automatic bypass
        // gain: a unit impulse is stored as 0.5 in every bin.
        let energy: f64 = ir_re
            .iter()
            .chain(&ir_im)
            .map(|&v| f64::from(v) * f64::from(v))
            .sum::<f64>()
            / (BLOCK_SIZE / 4) as f64;
        let mut level = energy.sqrt() as f32;
        if simulate_on()
            && let Some((sim_re, sim_im, sim_parts)) =
                simulated_response(&ir_re, &ir_im, num_partitions, level)
        {
            ir_re = sim_re;
            ir_im = sim_im;
            num_partitions = sim_parts;
            let sim_energy: f64 = ir_re
                .iter()
                .chain(&ir_im)
                .map(|&v| f64::from(v) * f64::from(v))
                .sum::<f64>()
                / (BLOCK_SIZE / 4) as f64;
            level = sim_energy.sqrt() as f32;
        }
        // Bin 0's imaginary slot carries the real Nyquist coefficient in the
        // title's packed spectrum (upstream #5132). The common complex path
        // below expects a zero imaginary DC and handles Nyquist directly.
        let mut ir_nyquist = Vec::with_capacity(num_partitions);
        for p in 0..num_partitions {
            ir_nyquist.push(ir_im[p * HALF_BINS]);
            ir_im[p * HALF_BINS] = 0.0;
        }
        Some(Self {
            ir_re,
            ir_im,
            ir_nyquist,
            num_partitions,
            level: if level.is_finite() { level } else { 1.0 },
            ring_re: vec![0.0; num_partitions * HALF_BINS],
            ring_im: vec![0.0; num_partitions * HALF_BINS],
            ring_nyquist: vec![0.0; num_partitions],
            ring_head: 0,
            previous: Box::new([0.0; BLOCK_SIZE]),
            fft_re: Box::new([0.0; FFT_SIZE]),
            fft_im: Box::new([0.0; FFT_SIZE]),
        })
    }

    /// Convolves one block and returns how many non-finite samples were
    /// replaced with silence (input and output combined).
    fn process(&mut self, input: &[f32], output: &mut [f32], gains: [f32; 2]) -> u64 {
        let mut bad = 0u64;
        // Overlap-save: the first half is the previous (already sanitised)
        // block, the second half the current one. The circular convolution's
        // second half is then the linear causal response for this block.
        self.fft_re[..BLOCK_SIZE].copy_from_slice(&self.previous[..]);
        let sanitize = sanitize_on();
        for i in 0..BLOCK_SIZE {
            let raw = input[i];
            let clean = if raw.is_finite() {
                raw
            } else {
                bad += 1;
                0.0
            };
            let sample = if sanitize { clean } else { raw };
            self.fft_re[BLOCK_SIZE + i] = sample;
            self.previous[i] = sample;
        }
        self.fft_im.fill(0.0);

        fft(&mut self.fft_re, &mut self.fft_im, false);

        let head = self.ring_head;
        let head_offset = head * HALF_BINS;
        self.ring_re[head_offset..head_offset + HALF_BINS]
            .copy_from_slice(&self.fft_re[..HALF_BINS]);
        self.ring_im[head_offset..head_offset + HALF_BINS]
            .copy_from_slice(&self.fft_im[..HALF_BINS]);
        self.ring_im[head_offset] = 0.0;
        self.ring_nyquist[head] = self.fft_re[HALF_BINS];

        let acc_re = &mut self.fft_re[..HALF_BINS];
        let acc_im = &mut self.fft_im[..HALF_BINS];
        acc_re.fill(0.0);
        acc_im.fill(0.0);
        let mut acc_nyquist = 0.0f64;
        for k in 0..self.num_partitions {
            let slot = if head >= k { head - k } else { head + self.num_partitions - k };
            let ro = slot * HALF_BINS;
            let io = k * HALF_BINS;
            // DC is real; Nyquist lives in bin 0's imaginary slot and is real
            // as well, so neither takes part in the complex multiply.
            acc_re[0] += self.ring_re[ro] * self.ir_re[io];
            acc_nyquist += f64::from(self.ring_nyquist[slot]) * f64::from(self.ir_nyquist[k]);
            for b in 1..HALF_BINS {
                let (xr, xi) = (self.ring_re[ro + b], self.ring_im[ro + b]);
                let (ir_v, ii_v) = (self.ir_re[io + b], self.ir_im[io + b]);
                acc_re[b] += xr * ir_v - xi * ii_v;
                acc_im[b] += xr * ii_v + xi * ir_v;
            }
        }

        self.ring_head = if head + 1 == self.num_partitions {
            0
        } else {
            head + 1
        };

        self.fft_re[HALF_BINS] = acc_nyquist as f32;
        self.fft_im[HALF_BINS] = 0.0;
        self.fft_im[0] = 0.0;
        for b in 1..HALF_BINS {
            self.fft_re[FFT_SIZE - b] = self.fft_re[b];
            self.fft_im[FFT_SIZE - b] = -self.fft_im[b];
        }

        fft(&mut self.fft_re, &mut self.fft_im, true);

        let gain_start = gains[0];
        let gain_step = (gains[1] - gains[0]) / (BLOCK_SIZE as f32);
        for (i, (dst, &re)) in output[..BLOCK_SIZE]
            .iter_mut()
            .zip(&self.fft_re[BLOCK_SIZE..FFT_SIZE])
            .enumerate()
        {
            let gain = gain_start + gain_step * (i as f32);
            let value = re * IFFT_SCALE * gain;
            if value.is_finite() {
                *dst = value;
            } else {
                *dst = 0.0;
                bad += 1;
            }
        }
        bad
    }
}

pub struct Dsp {
    max_streams: u32,
    active: Mutex<u32>,
}

/// What activation describes.
#[repr(C, packed)]
pub struct StreamDesc {
    kind: u32,
    options: u32,
    frames: u32,
    channels: u32,
    ir_floats: u32,
    ir: *const f32,
}

/// The status block a stream's owner polls.
#[repr(C)]
pub struct Status {
    submitted: u32,
    completed: u32,
    reserved: u32,
    result: HRESULT,
}

pub struct Stream {
    dsp: *mut Dsp,
    frames: u32,
    channels: u32,
    status: Box<Status>,
    convolution: Option<ConvolutionState>,
}

/// One block of work.
#[repr(C)]
pub struct Command {
    gains: [f32; 2],
    input: *const f32,
    output: *mut f32,
    reserved: u64,
}

pub extern "system" fn XDspConnectWithMaximumStreamLimit(
    base: *mut c_void,
    base_length: u32,
    ir_seconds: u32,
    max_streams: u32,
    max_channels: u32,
    out: *mut *mut Dsp,
) -> HRESULT {
    if base.is_null()
        || !(0x1_0000..=0x1F40_0000).contains(&base_length)
        || ir_seconds > 0x80
        || max_streams > 0x100
        || max_channels > 2
    {
        return E_INVALIDARG;
    }
    if out.is_null() {
        return E_POINTER;
    }
    tracing::debug!(
        base_length,
        ir_seconds,
        max_streams,
        max_channels,
        "audio DSP: connected"
    );
    let dsp = Box::new(Dsp {
        max_streams,
        active: Mutex::new(0),
    });
    // SAFETY: checked non-null.
    unsafe { out.write(Box::into_raw(dsp)) };
    S_OK
}

pub extern "system" fn XDspDisconnect(dsp: *mut Dsp) -> HRESULT {
    if dsp.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: made by `XDspConnectWithMaximumStreamLimit`; disconnected
    // once, after its streams.
    drop(unsafe { Box::from_raw(dsp) });
    S_OK
}

fn valid(desc: &StreamDesc) -> bool {
    let (kind, options, frames, channels) = (desc.kind, desc.options, desc.frames, desc.channels);
    let shape = if kind == CONVOLUTION {
        (1..=2).contains(&channels)
            && matches!(frames, 0x200 | 0x400)
            && options & NOT_FOR_CONVOLUTION == 0
    } else {
        channels == 1 && matches!(frames, 0x200 | 0x400 | 0x800)
    };
    shape && (options & STEREO_OPTIONS == 0 || channels == 2)
}

pub extern "system" fn XDspActivate(
    dsp: *mut Dsp,
    desc: *const StreamDesc,
    status: *mut *const Status,
    stream: *mut *mut Stream,
) -> HRESULT {
    if status.is_null() || stream.is_null() {
        return E_POINTER;
    }
    if dsp.is_null() || desc.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: checked non-null; the title passes its description.
    let desc = unsafe { &*desc };
    if !valid(desc) {
        return E_INVALIDARG;
    }
    let (kind, options, frames, channels) = (desc.kind, desc.options, desc.frames, desc.channels);
    tracing::trace!(
        kind,
        options,
        frames,
        channels,
        "audio DSP stream: activated"
    );
    {
        // SAFETY: a connection from `XDspConnectWithMaximumStreamLimit`.
        let dsp = unsafe { &*dsp };
        let mut active = dsp.active.lock().unwrap_or_else(|e| e.into_inner());
        if *active >= dsp.max_streams {
            return E_OUTOFMEMORY;
        }
        *active += 1;
    }
    let new = Box::new(Stream {
        dsp,
        frames: desc.frames,
        channels: desc.channels,
        status: Box::new(Status {
            submitted: 0,
            completed: 0,
            reserved: 0,
            result: S_OK,
        }),
        convolution: ConvolutionState::from_desc(desc),
    });
    // SAFETY: checked non-null.
    unsafe {
        status.write(&*new.status);
        stream.write(Box::into_raw(new));
    }
    S_OK
}

pub extern "system" fn XDspDeactivate(stream: *mut Stream) -> HRESULT {
    if stream.is_null() {
        return E_INVALIDARG;
    }
    // SAFETY: made by `XDspActivate`; deactivated once.
    let stream = unsafe { Box::from_raw(stream) };
    // SAFETY: the connection outlives its streams.
    let dsp = unsafe { &*stream.dsp };
    *dsp.active.lock().unwrap_or_else(|e| e.into_inner()) -= 1;
    S_OK
}

/// Processes one block and publishes completion: mono 1024-sample convolution
/// runs on the CPU (or passes dry input through when bypassed); unsupported
/// modes write silence.
pub extern "system" fn XDspSubmitCommand(
    stream: *mut Stream,
    command: *const Command,
    ticket: *mut u32,
) -> HRESULT {
    super::audio::boost_mixer_thread();
    let diag_start = super::audio::diag_enabled().then(std::time::Instant::now);
    if stream.is_null() || command.is_null() {
        return E_INVALIDARG;
    }
    let mut convolved = false;
    let mut bypassed = false;
    let mut bad = 0u64;
    // SAFETY: a stream from `XDspActivate`, the title's command.
    let (stream, command) = unsafe { (&mut *stream, &*command) };
    if !command.output.is_null() {
        if let Some(conv) = stream.convolution.as_mut() && !command.input.is_null() {
            // SAFETY: mono 1024-sample convolution stream; title provides one
            // `BLOCK_SIZE` input block and one `BLOCK_SIZE` output block.
            let (input, output) = unsafe {
                (
                    std::slice::from_raw_parts(command.input, BLOCK_SIZE),
                    std::slice::from_raw_parts_mut(command.output, BLOCK_SIZE),
                )
            };
            if convolve_on() {
                let gain = dsp_gain();
                bad = conv.process(input, output, command.gains.map(|g| g * gain));
                convolved = true;
            } else if simulate_on() {
                // Simulated post-processing: the response was shortened and
                // renormalised in `from_desc`; apply the title's gain ramp and
                // a soft ceiling so a loud phone/ringing stream cannot clip.
                let gain = dsp_gain();
                bad = conv.process(input, output, command.gains.map(|g| g * gain));
                for sample in output.iter_mut() {
                    if sample.is_finite() {
                        *sample = sample.clamp(-0.95, 0.95);
                    } else {
                        *sample = 0.0;
                        bad += 1;
                    }
                }
                convolved = true;
            } else {
                // Real bypass: keep speakers/TVs/phone calls audible with the
                // dry signal and the command's gain ramp, scaled like Victory's
                // bypass (a zeroed output silenced calls entirely).
                let k = bypass_gain(conv.level);
                bad = dry_passthrough(input, output, command.gains.map(|g| g * k));
                bypassed = true;
            }
        } else {
            let samples = (stream.frames * stream.channels) as usize;
            // SAFETY: the title's output buffer holds one block of the stream.
            unsafe { std::ptr::write_bytes(command.output, 0, samples) };
        }
    }
    let status = &mut *stream.status;
    let next = status.submitted.wrapping_add(1);
    // SAFETY: the status block is read by title code on other threads; the
    // release fence ensures output samples are visible before `completed`.
    unsafe {
        std::ptr::write_volatile(&mut status.submitted, next);
        std::ptr::write_volatile(&mut status.result, S_OK);
        fence(Ordering::Release);
        std::ptr::write_volatile(&mut status.completed, next);
    }
    if !ticket.is_null() {
        // SAFETY: optional out parameter.
        unsafe { ticket.write(next) };
    }
    if let Some(t0) = diag_start {
        super::audio::diag_dsp(t0.elapsed().as_nanos() as u64, convolved, bypassed, bad);
    }
    S_OK
}

pub(crate) fn module() -> HleModule {
    HleModule {
        name: "dsp",
        dlls: &["chad.dll"],
        exports: vec![
            hle_export!(XDspConnectWithMaximumStreamLimit),
            hle_export!(XDspDisconnect),
            hle_export!(XDspActivate),
            hle_export!(XDspDeactivate),
            hle_export!(XDspSubmitCommand),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_desc(kind: u32, frames: u32, channels: u32, ir: &[f32]) -> StreamDesc {
        StreamDesc {
            kind,
            options: 0,
            frames,
            channels,
            ir_floats: ir.len() as u32,
            ir: if ir.is_empty() {
                std::ptr::null()
            } else {
                ir.as_ptr()
            },
        }
    }

    /// Builds a packed partitioned spectrum (including the Nyquist value in
    /// bin 0's imaginary slot) for the given causal FIR taps. The title's
    /// packed bins are half the ordinary FFT scale, matching the processor's
    /// 2/N inverse scale.
    fn packed_response(taps: &[f32]) -> Vec<f32> {
        let parts = taps.len().div_ceil(BLOCK_SIZE);
        let mut packed = vec![0.0f32; parts * FFT_SIZE];
        for p in 0..parts {
            let mut re = [0.0f32; FFT_SIZE];
            let mut im = [0.0f32; FFT_SIZE];
            let start = p * BLOCK_SIZE;
            let end = (start + BLOCK_SIZE).min(taps.len());
            if end > start {
                re[..end - start].copy_from_slice(&taps[start..end]);
            }
            fft(&mut re, &mut im, false);
            let off = p * FFT_SIZE;
            for b in 0..HALF_BINS {
                packed[off + 2 * b] = re[b] * 0.5;
                packed[off + 2 * b + 1] = im[b] * 0.5;
            }
            // Repack the real Nyquist coefficient in bin 0's imaginary slot.
            packed[off + 1] = re[HALF_BINS] * 0.5;
        }
        packed
    }

    #[test]
    fn convolution_bin_scale_and_gain_ramp() {
        let mut ir = vec![0.0f32; FFT_SIZE];
        ir[2 * 4] = 1.0;

        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &ir);
        let mut conv = ConvolutionState::from_desc(&desc).expect("mono 1024 convolution");

        let mut input = vec![0.0f32; BLOCK_SIZE];
        input[0] = 1.0;
        let mut output = vec![0.0f32; BLOCK_SIZE];

        conv.process(&input, &mut output, [0.25, 0.75]);

        for (i, &sample) in output.iter().enumerate() {
            let n = (BLOCK_SIZE + i) as f32;
            let gain = 0.25 + 0.5 * (i as f32 / BLOCK_SIZE as f32);
            let expected = 2.0
                * (2.0 * std::f32::consts::PI * 4.0 * n / FFT_SIZE as f32).cos()
                * IFFT_SCALE
                * gain;
            assert!(
                (sample - expected).abs() < 1e-5,
                "sample {i}: got {sample}, expected {expected}"
            );
        }
    }

    #[test]
    fn ir_sentinel_skips_final_partition() {
        let mut ir = vec![0.0f32; 2 * FFT_SIZE];
        ir[FFT_SIZE] = f32::from_bits(IR_SENTINEL);
        ir[FFT_SIZE + 2 * 4] = 1.0;

        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &ir);
        let mut conv = ConvolutionState::from_desc(&desc).expect("1 valid partition remains");
        assert_eq!(conv.num_partitions, 1);

        let mut impulse = vec![0.0f32; BLOCK_SIZE];
        impulse[0] = 1.0;
        let zeros = vec![0.0f32; BLOCK_SIZE];
        let mut output = vec![1.0f32; BLOCK_SIZE];

        conv.process(&impulse, &mut output, [1.0, 1.0]);
        assert!(output.iter().all(|&s| s.abs() < 1e-6));

        conv.process(&zeros, &mut output, [1.0, 1.0]);
        assert!(output.iter().all(|&s| s.abs() < 1e-6));

        let mut only_sentinel = vec![0.0f32; FFT_SIZE];
        only_sentinel[0] = f32::from_bits(IR_SENTINEL);
        let empty_desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &only_sentinel);
        assert!(ConvolutionState::from_desc(&empty_desc).is_none());
    }

    #[test]
    fn spectrum_ring_delays_by_partition() {
        let mut taps = vec![0.0f32; 2 * BLOCK_SIZE];
        taps[BLOCK_SIZE + 5] = 0.75;
        let ir = packed_response(&taps);

        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &ir);
        let mut conv = ConvolutionState::from_desc(&desc).expect("2-partition convolution");

        let mut impulse = vec![0.0f32; BLOCK_SIZE];
        impulse[0] = 1.0;
        let zeros = vec![0.0f32; BLOCK_SIZE];
        let mut output = vec![0.0f32; BLOCK_SIZE];

        conv.process(&impulse, &mut output, [1.0, 1.0]);
        assert!(output.iter().all(|&s| s.abs() < 1e-6));

        conv.process(&zeros, &mut output, [1.0, 1.0]);
        assert!((output[5] - 0.75).abs() < 1e-4, "delayed tap: {:?}", output[5]);
        assert!(output[0].abs() < 1e-5);
        assert!(output[6].abs() < 1e-5);

        conv.process(&zeros, &mut output, [1.0, 1.0]);
        assert!(output.iter().all(|&s| s.abs() < 1e-6));
    }

    #[test]
    fn unsupported_modes_output_silence_and_publish_completion() {
        let mut dsp_mem = vec![0u8; 0x1_0000];
        let mut dsp = std::ptr::null_mut();
        let hr = XDspConnectWithMaximumStreamLimit(
            dsp_mem.as_mut_ptr().cast(),
            dsp_mem.len() as u32,
            1,
            4,
            2,
            &mut dsp,
        );
        assert_eq!(hr, S_OK);
        assert!(!dsp.is_null());

        for (kind, channels) in [(CONVOLUTION, 2), (2, 1)] {
            let desc = make_desc(kind, BLOCK_SIZE as u32, channels, &[]);
            let mut status_ptr = std::ptr::null();
            let mut stream = std::ptr::null_mut();
            assert_eq!(XDspActivate(dsp, &desc, &mut status_ptr, &mut stream), S_OK);
            assert!(!status_ptr.is_null());
            assert!(!stream.is_null());

            let samples = BLOCK_SIZE * channels as usize;
            let input = vec![1.0f32; samples];
            let mut output = vec![1.0f32; samples];
            let cmd = Command {
                gains: [1.0, 1.0],
                input: input.as_ptr(),
                output: output.as_mut_ptr(),
                reserved: 0,
            };
            let mut ticket = 0u32;
            assert_eq!(XDspSubmitCommand(stream, &cmd, &mut ticket), S_OK);
            assert_eq!(ticket, 1);
            assert!(output.iter().all(|&s| s == 0.0));

            // SAFETY: `status_ptr` points to the stream's live status block until deactivation.
            let status = unsafe { &*status_ptr };
            assert_eq!(status.submitted, 1);
            assert_eq!(status.completed, 1);
            assert_eq!(status.result, S_OK);

            assert_eq!(XDspDeactivate(stream), S_OK);
        }

        assert_eq!(XDspDisconnect(dsp), S_OK);
    }

    #[test]
    fn fft_roundtrip_and_multi_partition_wrap_match_reference() {
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        let orig_re: [f32; FFT_SIZE] = std::array::from_fn(|i| ((i * 17) as f32 * 0.031).sin());
        let orig_im: [f32; FFT_SIZE] =
            std::array::from_fn(|i| ((i * 11) as f32 * 0.019).cos() * 0.5);
        re.copy_from_slice(&orig_re);
        im.copy_from_slice(&orig_im);

        fft(&mut re, &mut im, false);
        fft(&mut re, &mut im, true);
        let inv_n = 1.0 / (FFT_SIZE as f32);
        for i in 0..FFT_SIZE {
            let err_re = (re[i] * inv_n - orig_re[i]).abs();
            let err_im = (im[i] * inv_n - orig_im[i]).abs();
            assert!(
                err_re < 1e-4 && err_im < 1e-4,
                "roundtrip mismatch at {i}: {err_re}, {err_im}"
            );
        }

        // 3 partitions: process 5 blocks so ring_head wraps completely twice.
        // Compare every output sample against a direct time-domain FIR.
        let partitions = 3usize;
        let taps: Vec<f32> = (0..partitions * BLOCK_SIZE)
            .map(|i| ((i % 97) as f32 - 48.0) * 0.002)
            .collect();
        let ir = packed_response(&taps);
        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &ir);
        let mut conv = ConvolutionState::from_desc(&desc).expect("3-partition convolution");

        let mut all_input = Vec::new();
        let mut all_output = Vec::new();
        for step in 0..5usize {
            let input: Vec<f32> = (0..BLOCK_SIZE)
                .map(|i| (((step * BLOCK_SIZE + i) as f32) * 0.07).sin() * 0.5)
                .collect();
            let mut got = vec![0.0f32; BLOCK_SIZE];
            conv.process(&input, &mut got, [0.5, 1.0]);
            all_input.extend_from_slice(&input);
            all_output.extend_from_slice(&got);
        }
        let mut expected = vec![0.0f32; all_input.len()];
        for (tap_idx, &tap) in taps.iter().enumerate() {
            for (j, &input) in all_input.iter().enumerate() {
                if tap_idx + j < expected.len() {
                    expected[tap_idx + j] += tap * input;
                }
            }
        }
        for step in 0..5usize {
            for i in 0..BLOCK_SIZE {
                let gain = 0.5 + 0.5 * (i as f32 / BLOCK_SIZE as f32);
                let n = step * BLOCK_SIZE + i;
                let want = expected[n] * gain;
                let got = all_output[n];
                assert!(
                    (got - want).abs() < 2e-4,
                    "step {step} sample {i}: got {got}, expected {want}"
                );
            }
        }
    }

    #[test]
    fn non_finite_input_is_silenced_and_does_not_poison_the_ring() {
        let mut taps = vec![0.0f32; 2 * BLOCK_SIZE];
        taps[BLOCK_SIZE] = 0.5;
        let ir = packed_response(&taps);
        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &ir);
        let mut conv = ConvolutionState::from_desc(&desc).expect("2-partition convolution");

        let mut dirty = vec![0.0f32; BLOCK_SIZE];
        dirty[10] = 1.0;
        dirty[20] = f32::NAN;
        dirty[30] = f32::INFINITY;
        dirty[40] = f32::NEG_INFINITY;
        let zeros = vec![0.0f32; BLOCK_SIZE];
        let mut first = vec![f32::NAN; BLOCK_SIZE];
        let bad = conv.process(&dirty, &mut first, [1.0, 1.0]);
        assert_eq!(bad, 3, "the three non-finite input samples are replaced");
        assert!(first.iter().all(|s| s.is_finite()));

        // A single NaN in the block used to poison every FFT bin and all later
        // blocks. The finite impulse at sample 10 survives and reaches the
        // output in the next (second-partition) block, scaled by the 0.5 tap.
        let mut delayed = vec![0.0f32; BLOCK_SIZE];
        let bad = conv.process(&zeros, &mut delayed, [1.0, 1.0]);
        assert_eq!(bad, 0);
        assert!(delayed.iter().all(|s| s.is_finite()));
        assert!(
            delayed.iter().map(|s| s.abs()).fold(0.0f32, f32::max) > 1e-3,
            "the finite impulse in the same block still reaches the output"
        );
        assert!((delayed[10] - 0.5).abs() < 1e-4);

        let mut tail = vec![1.0f32; BLOCK_SIZE];
        conv.process(&zeros, &mut tail, [1.0, 1.0]);
        assert!(tail.iter().all(|&s| s.abs() < 1e-6), "ring is clean after the response");
    }

    #[test]
    fn non_finite_impulse_response_bins_are_silenced_at_load() {
        let mut ir = vec![0.0f32; FFT_SIZE];
        ir[2 * 3] = f32::NAN;
        ir[2 * 4] = f32::INFINITY;
        ir[2 * 5 + 1] = f32::NEG_INFINITY;
        ir[2 * 6] = 1.0;
        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &ir);
        let mut conv = ConvolutionState::from_desc(&desc).expect("convolution with finite bin");
        assert!(conv.level.is_finite());
        let mut impulse = vec![0.0f32; BLOCK_SIZE];
        impulse[0] = 1.0;
        let mut output = vec![f32::NAN; BLOCK_SIZE];
        let bad = conv.process(&impulse, &mut output, [1.0, 1.0]);
        assert_eq!(bad, 0, "the IR is cleaned before convolution, not per block");
        assert!(output.iter().all(|s| s.is_finite()));
        assert!(output.iter().any(|s| s.abs() > 1e-3));
    }

    #[test]
    fn dry_bypass_keeps_gain_ramp_and_silences_non_finite_input() {
        let input = [1.0f32, f32::NAN, 2.0, f32::INFINITY];
        let mut output = [0.0f32; 4];
        let bad = dry_passthrough(&input, &mut output, [0.0, 2.0]);
        assert_eq!(bad, 2);
        assert!(output.iter().all(|s| s.is_finite()));
        assert_eq!(output[0], 0.0);
        assert_eq!(output[1], 0.0);
        assert!((output[2] - 2.0).abs() < 1e-6);
        assert_eq!(output[3], 0.0);
    }

    #[test]
    fn bypass_gain_defaults_to_the_response_level_with_bounded_overrides() {
        assert_eq!(bypass_gain_for(None, 3.0), 3.0);
        assert_eq!(bypass_gain_for(Some("auto"), 0.01), AUTO_GAIN_MIN);
        assert_eq!(bypass_gain_for(Some("auto"), 1000.0), AUTO_GAIN_MAX);
        assert_eq!(bypass_gain_for(Some("auto"), f32::NAN), 1.0);
        assert_eq!(bypass_gain_for(Some("off"), 3.0), 1.0);
        assert!((bypass_gain_for(Some("6"), 1.0) - 1.9953).abs() < 1e-3);
        assert!((bypass_gain_for(Some("-6 dB"), 1.0) - 0.5012).abs() < 1e-3);
        assert!((bypass_gain_for(Some("100"), 1.0) - 15.8489).abs() < 1e-3);
        assert_eq!(bypass_gain_for(Some("nonsense"), 1.0), 1.0);
    }

    #[test]
    fn simulated_response_is_shorter_normalised_and_keeps_the_direct_sound() {
        // Original response: a direct impulse plus a delayed reflection.
        let mut time = vec![0.0f32; FFT_SIZE];
        time[0] = 1.0;
        time[200] = 0.5;
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];
        re[..BLOCK_SIZE].copy_from_slice(&time[..BLOCK_SIZE]);
        fft(&mut re, &mut im, false);
        let (sim_re, sim_im, parts) = simulated_response(&re[..HALF_BINS], &im[..HALF_BINS], 1, 1.0)
            .expect("simulated response");
        assert!(parts <= 24);
        let mut packed = vec![0.0f32; parts * FFT_SIZE];
        for p in 0..parts {
            for b in 0..HALF_BINS {
                packed[p * FFT_SIZE + 2 * b] = sim_re[p * HALF_BINS + b];
                packed[p * FFT_SIZE + 2 * b + 1] = sim_im[p * HALF_BINS + b];
            }
        }
        let desc = make_desc(CONVOLUTION, BLOCK_SIZE as u32, 1, &packed);
        let mut conv = ConvolutionState::from_desc(&desc).expect("convolution");
        let mut impulse = vec![0.0f32; BLOCK_SIZE];
        impulse[0] = 1.0;
        let mut output = vec![0.0f32; BLOCK_SIZE];
        conv.process(&impulse, &mut output, [1.0, 1.0]);
        assert!(output[0] > 0.2 && output[0] < 0.8, "direct sound survived: {}", output[0]);
        assert!(output[200] > 0.05, "reflection survived: {}", output[200]);
        assert!(output.iter().all(|s| s.is_finite()));
    }
}
