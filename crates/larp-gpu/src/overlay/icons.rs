//! Cached achievement PNG icon loader (via Windows GDI+, zero extra Cargo deps)
//! and lightweight synthesized glass-UI audio cues for the in-game F10 overlay.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Decoded straight-alpha RGBA bitmap for an achievement icon.
pub(super) struct IconBitmap {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) rgba: Vec<u8>,
}

/// Subtle haptic-style UI sound cue for F10 menu interactions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiSound {
    Hover,
    Click,
    Tab,
}

static ICON_CACHE: OnceLock<Mutex<HashMap<u32, Option<Arc<IconBitmap>>>>> = OnceLock::new();

/// Loads and caches `bin/achievements/icons/<id>.png` as straight-alpha RGBA.
pub(super) fn achievement_icon(id: u32) -> Option<Arc<IconBitmap>> {
    if id == 0 {
        return None;
    }
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock()
        && let Some(entry) = guard.get(&id)
    {
        return entry.clone();
    }
    let loaded = load_icon_from_disk(id).map(Arc::new);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(id, loaded.clone());
    }
    loaded
}

#[cfg(windows)]
fn load_icon_from_disk(id: u32) -> Option<IconBitmap> {
    let exe = std::env::current_exe().ok()?;
    let bin = exe.parent()?;
    let path = bin.join("achievements").join("icons").join(format!("{id}.png"));
    if !path.is_file() {
        return None;
    }
    decode_png_gdiplus(&path)
}

#[cfg(not(windows))]
fn load_icon_from_disk(_id: u32) -> Option<IconBitmap> {
    None
}

#[cfg(windows)]
fn decode_png_gdiplus(path: &std::path::Path) -> Option<IconBitmap> {
    use core::ffi::c_void;

    #[repr(C)]
    struct GdiplusStartupInput {
        version: u32,
        debug_event_callback: *const c_void,
        suppress_background_thread: i32,
        suppress_external_codecs: i32,
    }

    #[repr(C)]
    struct RectI {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }

    #[repr(C)]
    struct BitmapData {
        width: u32,
        height: u32,
        stride: i32,
        pixel_format: i32,
        scan0: *mut u8,
        reserved: usize,
    }

    #[link(name = "gdiplus")]
    unsafe extern "system" {
        fn GdiplusStartup(token: *mut usize, input: *const GdiplusStartupInput, output: *mut c_void) -> i32;
        fn GdipCreateBitmapFromFile(filename: *const u16, bitmap: *mut *mut c_void) -> i32;
        fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
        fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
        fn GdipBitmapLockBits(
            bitmap: *mut c_void,
            rect: *const RectI,
            flags: u32,
            format: i32,
            locked: *mut BitmapData,
        ) -> i32;
        fn GdipBitmapUnlockBits(bitmap: *mut c_void, locked: *mut BitmapData) -> i32;
        fn GdipDisposeImage(image: *mut c_void) -> i32;
    }

    const IMAGE_LOCK_MODE_READ: u32 = 1;
    const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

    static GDIP_OK: OnceLock<bool> = OnceLock::new();
    let started = *GDIP_OK.get_or_init(|| {
        let mut token: usize = 0;
        let input = GdiplusStartupInput {
            version: 1,
            debug_event_callback: std::ptr::null(),
            suppress_background_thread: 0,
            suppress_external_codecs: 0,
        };
        // SAFETY: valid struct pointer; GDI+ stays initialized for process lifetime.
        unsafe { GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == 0 }
    });
    if !started {
        return None;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut bmp: *mut c_void = std::ptr::null_mut();
    // SAFETY: valid NUL-terminated UTF-16 path.
    if unsafe { GdipCreateBitmapFromFile(wide.as_ptr(), &mut bmp) } != 0 || bmp.is_null() {
        return None;
    }

    let mut width = 0u32;
    let mut height = 0u32;
    let ok = unsafe {
        GdipGetImageWidth(bmp, &mut width) == 0 && GdipGetImageHeight(bmp, &mut height) == 0
    };
    if !ok || width == 0 || height == 0 || width > 1024 || height > 1024 {
        unsafe {
            let _ = GdipDisposeImage(bmp);
        }
        return None;
    }

    let rect = RectI { x: 0, y: 0, w: width as i32, h: height as i32 };
    let mut data = BitmapData {
        width: 0,
        height: 0,
        stride: 0,
        pixel_format: 0,
        scan0: std::ptr::null_mut(),
        reserved: 0,
    };
    let locked = unsafe {
        GdipBitmapLockBits(bmp, &rect, IMAGE_LOCK_MODE_READ, PIXEL_FORMAT_32BPP_ARGB, &mut data) == 0
    };
    if !locked || data.scan0.is_null() {
        unsafe {
            let _ = GdipDisposeImage(bmp);
        }
        return None;
    }

    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    for y in 0..height as usize {
        // SAFETY: scan0 points to locked GDI+ BGRA rows with signed `stride`.
        let src_row = unsafe { data.scan0.offset((y as isize) * (data.stride as isize)) };
        let dst_row = &mut rgba[y * (width as usize) * 4..(y + 1) * (width as usize) * 4];
        for x in 0..width as usize {
            let o = x * 4;
            let b = unsafe { *src_row.add(o) };
            let g = unsafe { *src_row.add(o + 1) };
            let r = unsafe { *src_row.add(o + 2) };
            let a = unsafe { *src_row.add(o + 3) };
            dst_row[o] = r;
            dst_row[o + 1] = g;
            dst_row[o + 2] = b;
            dst_row[o + 3] = a;
        }
    }

    unsafe {
        let _ = GdipBitmapUnlockBits(bmp, &mut data);
        let _ = GdipDisposeImage(bmp);
    }

    Some(IconBitmap { width, height, rgba })
}

// ---------------------------------------------------------------------------
// Subtle Studio Glass UI Audio Cues (in-memory synthesized WAV, zero disk I/O)
// ---------------------------------------------------------------------------

fn ui_sounds_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        !matches!(std::env::var("AETOS_UI_SOUNDS").as_deref(), Ok("0" | "false" | "off"))
    })
}

fn synth_wav(freq_hz: f32, freq_end_hz: f32, duration_ms: u32, gain: f32) -> Vec<u8> {
    let sample_rate: u32 = 44_100;
    let count = (sample_rate * duration_ms / 1000).max(1) as usize;
    let data_bytes = (count * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let mut phase = 0.0f32;
    for i in 0..count {
        let t = i as f32 / count as f32;
        // Fast attack (2ms) + smooth exponential decay for crisp glass-tick feel.
        let attack = (i as f32 / 80.0).min(1.0);
        let decay = (-t * 6.5).exp();
        let env = attack * decay * gain;
        let f = freq_hz + (freq_end_hz - freq_hz) * t;
        phase += std::f32::consts::TAU * f / sample_rate as f32;
        let sample = (phase.sin() * 0.78 + (phase * 2.0).sin() * 0.22) * env;
        let s16 = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
        wav.extend_from_slice(&s16.to_le_bytes());
    }
    wav
}

/// Plays a subtle, non-blocking synthesized UI cue (`AETOS_UI_SOUNDS=0` to mute).
#[cfg(windows)]
pub fn play_ui_sound(kind: UiSound) {
    if !ui_sounds_enabled() {
        return;
    }
    static HOVER_WAV: OnceLock<Vec<u8>> = OnceLock::new();
    static CLICK_WAV: OnceLock<Vec<u8>> = OnceLock::new();
    static TAB_WAV: OnceLock<Vec<u8>> = OnceLock::new();

    let buf = match kind {
        UiSound::Hover => HOVER_WAV.get_or_init(|| synth_wav(980.0, 1220.0, 18, 0.055)),
        UiSound::Click => CLICK_WAV.get_or_init(|| synth_wav(680.0, 960.0, 32, 0.11)),
        UiSound::Tab => TAB_WAV.get_or_init(|| synth_wav(520.0, 780.0, 38, 0.095)),
    };

    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(psz_sound: *const u8, hmod: *mut core::ffi::c_void, fdw_sound: u32) -> i32;
    }
    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_MEMORY: u32 = 0x0004;
    const SND_NOSTOP: u32 = 0x0010;

    // SAFETY: `buf` lives in a `'static` `OnceLock` for the entire process lifetime.
    // `SND_NOSTOP` ensures we never interrupt a Trophy Unlock fanfare!
    unsafe {
        let _ = PlaySoundW(
            buf.as_ptr(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT | SND_NOSTOP,
        );
    }
}

#[cfg(not(windows))]
pub fn play_ui_sound(_kind: UiSound) {}
