//! Native Aetos achievement tracking, persistence, audio cues, playtime logging,
//! and D3D12 glassmorphism unlock notifications.
//!
//! Achievement catalog, Gamerscore values, and `progressUpdate` JSON schema
//! adapted from Meritline (`https://github.com/iamdopamine/Meritline`, MIT License,
//! Copyright (c) 2026 SumoNoir).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const COUNT: usize = 54;
pub const TOTAL_SCORE: u32 = 1000;

const CATALOG_EN: &str = include_str!("../../../assets/achievements/catalog_en.tsv");
const CATALOG_PT_BR: &str = include_str!("../../../assets/achievements/catalog_pt-BR.tsv");

const GAMERSCORE: [u32; COUNT] = [
    5, 20, 20, 20, 20, 50, 10, 25, 15, 15, 25, 25, 100, 40, 20, 40, 15, 20, 10, 10, 15, 15, 15, 30,
    20, 15, 10, 15, 30, 30, 5, 20, 20, 20, 10, 10, 10, 10, 40, 10, 20, 20, 5, 5, 5, 5, 5, 5, 5, 5,
    20, 15, 15, 15,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub pct: u8,
    pub unlocked_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AchievementView {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub score: u32,
    pub pct: u8,
    pub unlocked_at: u64,
}

#[derive(Clone, Debug)]
struct CatalogRow {
    name: &'static str,
    description: &'static str,
}

fn parse_catalog(tsv: &'static str) -> Vec<CatalogRow> {
    let mut rows = vec![
        CatalogRow {
            name: "Achievement",
            description: ""
        };
        COUNT
    ];
    for line in tsv.lines() {
        let mut parts = line.split('\t');
        let (Some(id_s), Some(name), Some(desc)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if let Ok(id) = id_s.trim().parse::<usize>()
            && (1..=COUNT).contains(&id)
        {
            rows[id - 1] = CatalogRow {
                name: name.trim(),
                description: desc.trim(),
            };
        }
    }
    rows
}

fn catalog(pt_br: bool) -> &'static [CatalogRow] {
    static EN: OnceLock<Vec<CatalogRow>> = OnceLock::new();
    static PT: OnceLock<Vec<CatalogRow>> = OnceLock::new();
    if pt_br {
        PT.get_or_init(|| parse_catalog(CATALOG_PT_BR))
    } else {
        EN.get_or_init(|| parse_catalog(CATALOG_EN))
    }
}

#[derive(Clone)]
pub struct Progress {
    pub items: [Entry; COUNT],
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            items: [Entry::default(); COUNT],
        }
    }
}

fn idx(id: u64) -> Option<usize> {
    if (1..=COUNT as u64).contains(&id) {
        Some((id - 1) as usize)
    } else {
        None
    }
}

impl Progress {
    pub fn apply(&mut self, id: u32, pct: u32, now: u64) -> bool {
        let Some(pos) = idx(u64::from(id)) else {
            return false;
        };
        if pct > 100 {
            return false;
        }
        let prev = self.items[pos];
        let first_unlock = pct == 100 && prev.unlocked_at == 0;
        self.items[pos] = Entry {
            pct: prev.pct.max(pct as u8),
            unlocked_at: if first_unlock {
                now.max(1)
            } else {
                prev.unlocked_at
            },
        };
        first_unlock
    }

    pub fn merge_from(&mut self, other: &Progress) {
        for (dst, src) in self.items.iter_mut().zip(&other.items) {
            dst.pct = dst.pct.max(src.pct);
            if src.unlocked_at != 0 {
                dst.unlocked_at = if dst.unlocked_at == 0 {
                    src.unlocked_at
                } else {
                    dst.unlocked_at.min(src.unlocked_at)
                };
            }
        }
    }

    pub fn unlocked_stats(&self) -> (usize, u32) {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, e)| e.unlocked_at != 0)
            .fold((0, 0), |(n, g), (i, _)| (n + 1, g + GAMERSCORE[i]))
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from("# id percent unlocked_unix\n");
        for (id, e) in (1..=COUNT).zip(&self.items) {
            if *e != Entry::default() {
                let _ = writeln!(out, "{id} {} {}", e.pct, e.unlocked_at);
            }
        }
        out
    }

    pub fn from_text(text: &str) -> Self {
        let mut p = Self::default();
        for line in text.lines() {
            let mut cols = line.split_ascii_whitespace();
            let (Some(id), Some(pct), Some(at), None) =
                (cols.next(), cols.next(), cols.next(), cols.next())
            else {
                continue;
            };
            let (Ok(id), Ok(pct), Ok(at)) =
                (id.parse::<u64>(), pct.parse::<u64>(), at.parse::<u64>())
            else {
                continue;
            };
            if let Some(pos) = idx(id) {
                let e = &mut p.items[pos];
                e.pct = e.pct.max(pct.min(100) as u8);
                if at != 0 {
                    e.unlocked_at = if e.unlocked_at == 0 {
                        at
                    } else {
                        e.unlocked_at.min(at)
                    };
                }
            }
        }
        p
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("LARP_DATA_DIR")
        && !p.is_empty()
    {
        return PathBuf::from(p);
    }
    PathBuf::from("data")
}

fn primary_progress_path() -> PathBuf {
    data_dir().join("achievements").join("progress.txt")
}

fn legacy_meritline_path() -> Option<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA")?;
    if root.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(root)
            .join("victory")
            .join("Achievements")
            .join("progress.txt"),
    )
}

fn write_atomic(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("txt.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, path);
    } else {
        let _ = std::fs::write(path, text);
    }
}

struct ToastEvent {
    id: u32,
    name: String,
    description: String,
    score: u32,
}

static STATE: OnceLock<Mutex<Progress>> = OnceLock::new();
static TOAST_TX: OnceLock<Mutex<Sender<ToastEvent>>> = OnceLock::new();
static STARTED: OnceLock<()> = OnceLock::new();

fn state_lock() -> &'static Mutex<Progress> {
    STATE.get_or_init(|| {
        let primary = primary_progress_path();
        let mut p = std::fs::read_to_string(&primary)
            .map(|t| Progress::from_text(&t))
            .unwrap_or_default();
        if let Some(legacy) = legacy_meritline_path()
            && let Ok(text) = std::fs::read_to_string(&legacy)
        {
            let before = p.to_text();
            p.merge_from(&Progress::from_text(&text));
            let after = p.to_text();
            if after != before || !primary.is_file() {
                write_atomic(&primary, &after);
                tracing::info!(
                    from = %legacy.display(),
                    to = %primary.display(),
                    "achievements: imported existing Meritline progress"
                );
            }
        }
        Mutex::new(p)
    })
}

/// Initializes native achievement persistence, Meritline auto-import, unlock toast worker,
/// and daily playtime tracking (`data/playtime.txt`). Safe to call multiple times.
pub fn init() {
    let _ = state_lock();
    STARTED.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<ToastEvent>();
        let _ = TOAST_TX.set(Mutex::new(tx));

        // Toast worker: plays sound cue and shows Aetos D3D12 glassmorphism toast sequentially.
        let _ = std::thread::Builder::new()
            .name("aetos-achievements-toast".into())
            .spawn(move || {
                while let Ok(ev) = rx.recv() {
                    play_unlock_sound(ev.score >= 30);
                    larp_gpu::overlay::show_toast(larp_gpu::overlay::ToastView {
                        icon: larp_gpu::overlay::ToastIcon::Trophy,
                        icon_id: Some(ev.id),
                        kicker: Some(format!("ACHIEVEMENT UNLOCKED  ·  +{} G", ev.score)),
                        title: ev.name,
                        subtitle: ev.description,
                    });
                    std::thread::sleep(Duration::from_secs(5));
                    larp_gpu::overlay::hide_top();
                    std::thread::sleep(Duration::from_millis(350));
                }
            });

        // Playtime tracker: records active session seconds per UTC day to `data/playtime.txt`.
        let _ = std::thread::Builder::new()
            .name("aetos-playtime".into())
            .spawn(|| {
                let path = data_dir().join("playtime.txt");
                loop {
                    std::thread::sleep(Duration::from_secs(60));
                    record_playtime_seconds(&path, 60);
                }
            });

        let (unlocked, score) = state_lock()
            .lock()
            .map(|g| g.unlocked_stats())
            .unwrap_or((0, 0));
        tracing::info!(
            unlocked,
            total = COUNT,
            gamerscore = score,
            "achievements: native engine ready"
        );
    });
}

fn use_pt_br() -> bool {
    let lang = larp_core::i18n::language();
    lang.eq_ignore_ascii_case("pt-br") || lang.eq_ignore_ascii_case("pt")
}

/// Returns all 54 achievements with live progress and localized names/descriptions.
pub fn list() -> Vec<AchievementView> {
    let pt = use_pt_br();
    let cat = catalog(pt);
    let prog = state_lock().lock().map(|g| g.clone()).unwrap_or_default();
    (0..COUNT)
        .map(|i| AchievementView {
            id: (i + 1) as u32,
            name: cat[i].name.to_owned(),
            description: cat[i].description.to_owned(),
            score: GAMERSCORE[i],
            pct: prog.items[i].pct,
            unlocked_at: prog.items[i].unlocked_at,
        })
        .collect()
}

/// Returns `(unlocked_count, total_count, unlocked_score, total_score)`.
pub fn summary() -> (usize, usize, u32, u32) {
    let (n, g) = state_lock()
        .lock()
        .map(|s| s.unlocked_stats())
        .unwrap_or((0, 0));
    (n, COUNT, g, TOTAL_SCORE)
}

/// Called by the `libHttpClient.GDK.dll` IAT hook on every outgoing HTTP request body.
/// Fast-rejects non-achievement payloads in nanoseconds.
pub fn on_http_body(body: &[u8]) {
    if body.len() > 64 * 1024 || !body.windows(14).any(|w| w == b"progressUpdate") {
        return;
    }
    let Ok(text) = std::str::from_utf8(body) else {
        return;
    };
    let updates = parse_update(text);
    if updates.is_empty() {
        return;
    }
    let now = now_unix();
    let mut newly_unlocked = Vec::new();
    let mut changed = false;
    if let Ok(mut guard) = state_lock().lock() {
        for (id, pct) in updates {
            let Some(pos) = idx(u64::from(id)) else {
                continue;
            };
            let prev = guard.items[pos];
            let first = guard.apply(id, pct, now);
            if guard.items[pos] != prev {
                changed = true;
            }
            if first {
                newly_unlocked.push(id);
            }
        }
        if changed {
            write_atomic(&primary_progress_path(), &guard.to_text());
        }
    }
    if !newly_unlocked.is_empty() {
        let cat = catalog(use_pt_br());
        for id in newly_unlocked {
            let i = (id - 1) as usize;
            let name = cat[i].name.to_owned();
            let desc = cat[i].description.to_owned();
            let score = GAMERSCORE[i];
            tracing::info!(id, name = %name, score, "achievements: unlocked!");
            if let Some(tx) = TOAST_TX.get()
                && let Ok(sender) = tx.lock()
            {
                let _ = sender.send(ToastEvent {
                    id,
                    name,
                    description: desc,
                    score,
                });
            }
        }
    }
}

#[cfg(windows)]
fn play_unlock_sound(rare: bool) {
    use core::ffi::c_void;
    type FnPlaySoundW = unsafe extern "system" fn(*const u16, *mut c_void, u32) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryA(name: *const u8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *const c_void;
    }
    static PLAY_FN: OnceLock<Option<FnPlaySoundW>> = OnceLock::new();
    let Some(play_sound) = *PLAY_FN.get_or_init(|| unsafe {
        let h = LoadLibraryA(b"winmm.dll\0".as_ptr());
        if h.is_null() {
            return None;
        }
        let p = GetProcAddress(h, b"PlaySoundW\0".as_ptr());
        if p.is_null() {
            None
        } else {
            Some(std::mem::transmute(p))
        }
    }) else {
        return;
    };

    const SND_ASYNC: u32 = 0x0001;
    const SND_NODEFAULT: u32 = 0x0002;
    const SND_FILENAME: u32 = 0x0002_0000;

    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(bin) = exe.parent() else { return };
    let file = bin.join("achievements").join(if rare {
        "unlock-rare.wav"
    } else {
        "unlock.wav"
    });
    if !file.is_file() {
        return;
    }
    let wide: Vec<u16> = file
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: valid NUL-terminated UTF-16 path; asynchronous playback.
    unsafe {
        let _ = play_sound(
            wide.as_ptr(),
            std::ptr::null_mut(),
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
fn play_unlock_sound(_rare: bool) {}

fn today_ymd() -> String {
    // Civil date from Unix timestamp (Howard Hinnant's algorithm, UTC).
    let days = (now_unix() / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn record_playtime_seconds(path: &Path, add_secs: u64) {
    let mut map: BTreeMap<String, u64> = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(path) {
        for line in text.lines() {
            let mut cols = line.split_ascii_whitespace();
            if let (Some(day), Some(secs)) = (cols.next(), cols.next())
                && let Ok(s) = secs.parse::<u64>()
            {
                *map.entry(day.to_owned()).or_insert(0) += s;
            }
        }
    }
    *map.entry(today_ymd()).or_insert(0) += add_secs;
    let mut out = String::from("# date_utc seconds\n");
    for (day, secs) in &map {
        let _ = writeln!(out, "{day} {secs}");
    }
    write_atomic(path, &out);
}

// ---- Bounded structural JSON decoder for Xbox Live `progressUpdate` payloads ----

struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    fn peek(&mut self) -> Option<u8> {
        while self
            .text
            .as_bytes()
            .get(self.pos)
            .is_some_and(|&c| matches!(c, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.pos += 1;
        }
        self.text.as_bytes().get(self.pos).copied()
    }

    fn take(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn string(&mut self) -> Option<&'a str> {
        if !self.take(b'"') {
            return None;
        }
        let start = self.pos;
        while let Some(&c) = self.text.as_bytes().get(self.pos) {
            self.pos += 1;
            match c {
                b'"' => return self.text.get(start..self.pos - 1),
                b'\\' => {
                    let esc = *self.text.as_bytes().get(self.pos)?;
                    self.pos += 1;
                    if esc == b'u' {
                        for _ in 0..4 {
                            if !self.text.as_bytes().get(self.pos)?.is_ascii_hexdigit() {
                                return None;
                            }
                            self.pos += 1;
                        }
                    } else if !matches!(esc, b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't')
                    {
                        return None;
                    }
                }
                0..=31 => return None,
                _ => {}
            }
        }
        None
    }

    fn skip_value(&mut self, depth: usize) -> Option<()> {
        if depth > 24 {
            return None;
        }
        match self.peek()? {
            b'"' => {
                self.string()?;
            }
            b'{' => {
                self.pos += 1;
                if !self.take(b'}') {
                    loop {
                        self.string()?;
                        if !self.take(b':') {
                            return None;
                        }
                        self.skip_value(depth + 1)?;
                        if self.take(b'}') {
                            break;
                        }
                        if !self.take(b',') {
                            return None;
                        }
                    }
                }
            }
            b'[' => {
                self.pos += 1;
                if !self.take(b']') {
                    loop {
                        self.skip_value(depth + 1)?;
                        if self.take(b']') {
                            break;
                        }
                        if !self.take(b',') {
                            return None;
                        }
                    }
                }
            }
            _ => {
                let start = self.pos;
                while let Some(&c) = self.text.as_bytes().get(self.pos) {
                    if matches!(c, b',' | b'}' | b']' | b' ' | b'\t' | b'\r' | b'\n') {
                        break;
                    }
                    self.pos += 1;
                }
                if self.pos == start {
                    return None;
                }
            }
        }
        Some(())
    }

    fn uint(&mut self) -> Option<u32> {
        let quoted = self.peek() == Some(b'"');
        if quoted {
            self.string()?.parse::<u32>().ok()
        } else {
            let start = self.pos;
            while self
                .text
                .as_bytes()
                .get(self.pos)
                .is_some_and(|c| c.is_ascii_digit())
            {
                self.pos += 1;
            }
            self.text.get(start..self.pos)?.parse::<u32>().ok()
        }
    }
}

/// Decodes Xbox Live achievement progress JSON payloads (`progressUpdate` arrays or objects).
pub fn parse_update(json: &str) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    let mut c = Cursor::new(json);
    if !c.take(b'{') {
        return out;
    }
    if c.take(b'}') {
        return out;
    }
    loop {
        let Some(key) = c.string() else { return out };
        if !c.take(b':') {
            return out;
        }
        if key == "achievements" || key == "progressUpdate" {
            if c.take(b'[') {
                if !c.take(b']') {
                    loop {
                        parse_item(&mut c, &mut out);
                        if c.take(b']') {
                            break;
                        }
                        if !c.take(b',') {
                            return out;
                        }
                    }
                }
            } else if c.peek() == Some(b'{') {
                parse_item(&mut c, &mut out);
            } else if c.skip_value(0).is_none() {
                return out;
            }
        } else if c.skip_value(0).is_none() {
            return out;
        }
        if c.take(b'}') {
            break;
        }
        if !c.take(b',') {
            return out;
        }
    }
    out
}

fn parse_item(c: &mut Cursor<'_>, out: &mut Vec<(u32, u32)>) {
    if !c.take(b'{') {
        let _ = c.skip_value(0);
        return;
    }
    if c.take(b'}') {
        return;
    }
    let mut id: Option<u32> = None;
    let mut pct: Option<u32> = None;
    loop {
        let Some(k) = c.string() else { return };
        if !c.take(b':') {
            return;
        }
        match k {
            "id" => id = c.uint(),
            "percentComplete" => pct = c.uint(),
            _ => {
                if c.skip_value(0).is_none() {
                    return;
                }
            }
        }
        if c.take(b'}') {
            break;
        }
        if !c.take(b',') {
            return;
        }
    }
    if let (Some(i), Some(p)) = (id, pct)
        && (1..=COUNT as u32).contains(&i)
        && p <= 100
    {
        out.push((i, p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogs_have_all_54_entries_and_1000_gamerscore() {
        assert_eq!(GAMERSCORE.iter().sum::<u32>(), 1000);
        assert_eq!(catalog(false).len(), 54);
        assert_eq!(catalog(true).len(), 54);
        assert_eq!(catalog(false)[0].name, "Like paradise");
        assert_eq!(catalog(true)[0].name, "Como no paraíso");
    }

    #[test]
    fn parse_update_decodes_xbox_live_progress_payloads() {
        let body = r#"{"action":"progressUpdate","serviceConfigId":"0000","titleId":2035456122,"achievements":[{"id":"13","percentComplete":46},{"id":1,"percentComplete":100}]}"#;
        assert_eq!(parse_update(body), vec![(13, 46), (1, 100)]);
    }

    #[test]
    fn progress_merge_and_roundtrip_preserve_earliest_unlock_and_max_pct() {
        let mut a = Progress::default();
        assert!(a.apply(1, 100, 5000));
        assert!(!a.apply(1, 100, 9000)); // second unlock is not first_unlock
        assert!(!a.apply(13, 46, 5000));
        let text = a.to_text();
        let b = Progress::from_text(&text);
        assert_eq!(
            b.items[0],
            Entry {
                pct: 100,
                unlocked_at: 5000
            }
        );
        assert_eq!(
            b.items[12],
            Entry {
                pct: 46,
                unlocked_at: 0
            }
        );
        assert_eq!(b.unlocked_stats(), (1, 5));
    }
}
