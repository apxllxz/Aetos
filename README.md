<p align="center">
  <img src="assets/aetos-banner.svg" alt="Aetos — Windows D3D12_XS Xbox Series Compatibility Layer" width="100%">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011%20x64-0078D6?style=flat&logo=windows&logoColor=white" alt="Platform">
  <img src="https://img.shields.io/badge/GPU-AMD%20RDNA%202%20(Tested)%20%7C%20NVIDIA%20%7C%20Intel-ED1C24?style=flat&logo=amd&logoColor=white" alt="GPU">
  <img src="https://img.shields.io/github/v/release/apxllxz/Aetos?label=Release&color=38BDF8&style=flat" alt="Latest Release">
  <img src="https://img.shields.io/badge/License-GPL--3.0-F97316?style=flat" alt="License">
  <img src="https://img.shields.io/github/stars/apxllxz/Aetos?style=social" alt="GitHub Stars">
</p>

Independent **Xbox Series X|S (Scarlett) GDK & `D3D12_XS` Windows compatibility layer for GTA VI**, derived from [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd) (`amd-4.6.1`), with frame-pacing, DirectStorage, and mod-loader improvements ported from [larpcity/larp](https://github.com/larpcity/larp), audio fixes from `skuza-oss/vodka`, and a redesigned D3D12 glassmorphism overlay.

This repository contains no game files, binaries, or assets. You must supply your own copy of the title. Not affiliated with or endorsed by the title's developer or publisher.

## Tested Hardware & Performance

Aetos is tuned and tested **only** on the following system (other AMD, NVIDIA, and Intel GPUs work via standard D3D12/DLSS/FSR/XeSS paths, but are not regularly benchmarked here):

| Component | Specification |
|---|---|
| **CPU** | AMD Ryzen 7 5700X (8C / 16T, Zen 3) |
| **GPU** | AMD Radeon RX 6800 XT 16 GB (RDNA 2) |
| **RAM** | 32 GB DDR4 |
| **OS** | Windows 11 x64 |
| **Build** | `aetos-1.7` (`x86-64-v3`, Xbox Series X profile) |

### Measured Results (`aetos-1.7`, Open World)

| Resolution & Upscaler | Ray Tracing | Frame Gen | Native FPS (FG OFF) | Displayed FPS | 1% Low | VRAM Used |
|---|---|---|---|---|---|---|
| **3840×2160** (1440p → 4K, **FSR 3.1.6 Quality**, 18 min session) | **On** | **Off** | **30.1 avg** (28.1 med, p10–p90: 23.5–36.0) | — | **21.5 fps** (46.5 ms) | ~12.3 GB |
| **3840×2160** (1440p → 4K, FSR 4.1.2 Quality, `aetos-1.6`) | **On** | **Off** | 25–29 fps (~26 avg) | — | 14–17 fps | 11.7–12.1 GB |
| **2560×1440** (FSR Balanced) | **On** | **Off** | **~30–35 fps** | — | ~20–24 fps | ~11.8 GB |
| **2560×1440** (FSR Balanced) | **On** | **XeSS MFG 4x** | ~30 fps base | **100–120 fps** | — | ~12.0 GB |

> Native FPS (Frame Generation **OFF**) is always reported separately from Frame Generation output. The 4K FSR Quality RT-On rows follow the PortWatch Lab 4K test standard (`2560×1440 → 3840×2160`, FG Off, 0 errors).

## Subsystem Status

| Subsystem | Status | Notes |
|---|---|---|
| PE32+ loader & HLE (`KernelX`, `XGameRuntime`, `XMem`) | ✅ Working | Boots `game_scarlett_master.exe` on Windows 10/11 x64 |
| `D3D12_XS` → D3D12 translation & command list submission | ✅ Working | Direct descriptor heap, stripe-locked `heapfeed`, `WaitOnAddress` fence wait |
| RDNA 2 / DXIL / HLSL shader translation & replacement | ✅ Working | Foreground/background pipeline compiler workers, wave32 translation |
| DirectStorage & `BCPack` / texture tiling streaming | ✅ Working | 4-class priority scheduler, USB BOT/UASP limiter, early background mip creation |
| `XMA2` / Opus audio & Bink video | ✅ Working | MXCSR FTZ+DAZ denormal flush, MMCSS Pro Audio, 60 ms XMA lead buffer |
| Gameplay, upscaling & frame generation | ✅ Playable | In-game GTA VI story mode playable with FSR / DLSS / XeSS (2x–6x) & native controller/KB+M input |
| Render engine: **Native PC — Sistema 3 (Tequila)** | 🧪 Beta | Optional `engine = native` in the launcher; Tequila v0.7.1 D3D12 native renderer with an AMD/RDNA 2 shared-memory patch. Prepares shaders/pipelines on first use (long); Classic stays the default. See [docs/sistema-3-native-pc.md](docs/sistema-3-native-pc.md) |

## Changes Over Upstream

- **Sistema 3 — Native PC renderer (Tequila v0.7.1, beta) — 1.9.26**
  - New **Render engine** selector in the launcher (Home → Profile & recommendations): `Classic (Aetos)` (default, `bin\larp.exe`) or `Native PC - System 3 (beta)` (Tequila D3D12 native host in `bin\tequila.exe` + `bin\native\`). Saved as `engine = classic|native` in `options.ini`.
  - Bundled Tequila v0.7.1 runtime built from commit `2dc21589`, plus the AMD/RDNA 2 patch ([docs/patches/tequila-amd-rdna2.patch](docs/patches/tequila-amd-rdna2.patch)): the shared-memory fallback that Tequila already had behind `LARP_PC_RENDER_SHARED=1` is now automatic on AMD when Windows/driver in-place memory is unavailable (on this RX 6800 XT the bundled `tequila.exe native-card` already passes with the Agility runtime present; without it the error is the missing `D3D12\D3D12Core.dll`). No hardware-check bypass; `LARP_PC_RENDER_SHARED=0` restores upstream behaviour.
  - `launch.ps1` preflights the native host (`native-card`), maps the launcher's game folder, saves/data, cache, upscaler paths and logs to this Aetos install, and falls back to Classic when the preflight fails. First native launch prepares `native\render.pack` and `cache\pipelines\pc` (long; progress window; do not close). Generated files are never shipped.
  - Native mode keeps the **Aetos identity**: `bin\aetos-companion.ps1` runs alongside the native host, renames the game window to `Americas · AETOS Native PC — System 3` with the Aetos icon, holds global **F10** (shows/hides the real Aetos Launcher as the control centre, with **Voltar ao jogo (F10)**) and **F9** (Aetos Compact/Expand HUD fed from the native log). The Tequila in-renderer F9/F10 do not open while the companion owns those hotkeys. `launch.ps1` also maps frame cap / mouse mode and syncs the 20 pad bindings from `bindings.ini` to `bin\native\bindings.ini`.
  - Validation, first-run timings, cache/disk notes and rebuild steps: [docs/sistema-3-native-pc.md](docs/sistema-3-native-pc.md).
- **Frame pacing & CPU submission overhead**
  - Replaced global `heapfeed` lock contention with 256 x 4 KiB stripe locks for direct mapped VRAM writes.
  - Replaced busy-spin GPU fence wait (`+0x4FB0AD0`) with a short spin followed by Win32 `WaitOnAddress` / `WakeByAddressAll` (opt-out: `LARP_OPT_FENCE_WAIT=0`).
  - Cached published `heap_buffers` spans, eliminated redundant slot rebuilds, and moved `WHOLE` dirty tracking per shadow copy.
  - Raised `descriptor/stage` and `ENDED_LOG` capacities to 262,144 entries to avoid full-scan fallback stalls during heavy streaming.
  - Added leaf x86-64 SSE2 fast path for small `safecopy` reads (`<= 1 KiB`) with VEH fault handling.
  - Separated foreground (4 dedicated workers) and background (1 worker) pipeline compilation threads; raised `DRAWN_CAP` to 12,000 (`LARP_DRAWN_CAP` override) and `DRAWN_AGE` to 20.
  - Sliced descriptor staging sweeps across frames, raised the resource reaper budget to 256 MiB, and removed per-draw COM/clone overhead in `draw.rs` and `host.rs`.
  - Merged 8-row macro-tile texture detile/tile fast path while preserving 3D thick mip chains.
  - Padded `descriptor/stage` `SHARED` shards to 64-byte cache lines (`Apart`) with bitmask indexing and added a lock-free thread-local `HEAP_RUNS_TLS` fast path in `take_placed` so placed textures and non-heap buffer views skip locking `MINE`.
  - Live **FSR version selector (`auto / 3.1 / 4`)** in F10, `settings.ini`, and Launcher: `auto` picks **FSR 3.1** on AMD RDNA 2 (RX 6000) to avoid ~6–9 ms/frame ML shader emulation overhead at 4K (+5–8 FPS native) and FSR 4 on RDNA 3/4, with live switching in F10.
- **Fast texture streaming & mip responsiveness**
  - DirectStorage 4-class priority scheduling (`Low / Normal / High / Realtime`, weights `1000 / 100 / 10 / 1`, port of `larpcity #4014`) with a 64 MiB default staging floor on 24+ GiB RAM systems (`LARP_DSTORAGE_STAGING_MB` override) and `THREAD_PRIORITY_BELOW_NORMAL` workers (`LARP_DSTORAGE_PRIORITY` override) so streaming never steals CPU time from title threads.
  - Auto-detects USB storage (`IOCTL_STORAGE_QUERY_PROPERTY`) and applies a priority-aware concurrent read limiter (`2` reads on USB BOT without UASP/NCQ, `4` on USB UASP, uncapped on internal NVMe/SATA; `LARP_DSTORAGE_FILE_READS` override) so urgent `Realtime`/`High` reads never pile up behind 12 FIFO USB seeks (~10x lower p95 latency on USB enclosures).
  - Pre-creates streamed mip host textures ahead of `Host::mips_send` on a dedicated `larp-mips-textures` thread (`EARLY_MOST = 512`, `64 MiB` cap, port of `larpcity #3092`), gates `mips::submission()` once per frame (`larpcity #3035`), and replaces `Host::mips_send`'s `O(N)` scan and per-op barriers with `O(1)` `FastMap` + wave-batched `ResourceBarrier` (`larpcity #4404`).
  - Lowered `kept_limit()`'s tight 128-512 MiB ceiling threshold from 14 GiB to 11 GiB so Windows 11 DXGI budget dips on 16 GB GPUs (~13.2-15.5 GiB) no longer wipe the kept-mip cache mid-drive.
- **Audio crackling fixes (GIMZZY / vodka suite)**
  - `x86_64` MXCSR `FTZ+DAZ` denormal flushing on title and audio worker threads (`LARP_DENORMALS=keep` opt-out) to eliminate subnormal stalls in the mixer, DSP reverb, and XMA/Opus decoders.
  - 2 partitioned XMA decoder workers elevated to `THREAD_PRIORITY_TIME_CRITICAL` + MMCSS `"Pro Audio"` (`LARP_AUDIO_PRIORITY=0` opt-out).
  - 120 ms XMA decoded-ahead lead buffer (`LARP_AUDIO_BUFFER_MS`), pooled voice buffers (zero allocator jitter on the mixer thread), non-blocking `try_lock` refill on `advance_read`, and 50 ms dry-hold (`LARP_XMA_HOLD_MS`) while preserving `VXO2` overlap carry.
- **Intel XeSS Multi-Frame Generation (XeMFG 2x-6x on AMD/NVIDIA/Intel)**
  - Verified in-memory XeMFG unlock for Intel XeSS SDK 3.0.2 (`libxess_fg.dll` 1.3.1.78 / `libxell.dll` 1.3.2.10, adapted from [dashdogy/MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker), MIT): unlocks 2x-6x on AMD/NVIDIA/Intel using Intel's built-in universal DX12 shader model (`AETOS_XEFG_UNLOCK=0` opt-out), disables 100-350 ms pipeline re-init on live multiplier switches, expands the generated output ring to 2 slots, and bypasses the 45.6-deg camera-turn false scene-cut detector (`AETOS_XEFG_SCENE_CUT=1` opt-out).
  - **GPU-gated Flip-Queue Pacer (`AETOS_XEFG_FLIP_QUEUE=0` opt-out):** raises XeFG's swap chain to 8 backbuffers with dynamic `SetMaximumFrameLatency`, skips Intel's single-frame CPU `Pace()`, and paces every output (`Gen 0..k` + `Real`) on XeFG's D3D12 presentation queue via a `THREAD_PRIORITY_TIME_CRITICAL` `JitterBufferClock` meter thread (`first_at_readiness`) for even 3x-6x cadence without burst judder, plus accurate XeLL simulation markers.
  - Full F10 menu and launcher integration: `Frame generator = xess` and live `off / 2x / 3x / 4x / 5x / 6x` multiplier switching synced across `settings.ini`, F10, and the F9 HUD.
- **Native Achievements & Playtime Tracking (no external mod required)**
  - Native in-process `libHttpClient.GDK.dll` IAT hook tracking all **54 achievements (1,000 G)** in real time, including partial progress bars and automatic import of existing Meritline (`progress.txt`) unlocks (opt-out: `AETOS_ACHIEVEMENTS=0`).
  - D3D12 smoked frosted-glass trophy unlock toasts with Xbox-style audio cues (`unlock.wav` / `unlock-rare.wav` for 30+ G), plus a live **F10 → Achievements** tab.
  - Built-in daily playtime tracker (`data\playtime.txt`) powering the Hydra Neo 7-day activity bar chart in the launcher.
- **D3D12 Glassmorphism overlays & Hydra Neo launcher**
  - Hardware-accelerated monochrome frosted-glass backdrop blur behind the F9 telemetry HUD, F10 settings menu (with live **Mods** and **Achievements** tabs), and F12 screenshot / trophy toasts (opt-out: `AETOS_OVERLAY_GLASS=0`).
  - Reworked WPF Acrylic Glassmorphism launcher ([tools/launcher.ps1](tools/launcher.ps1)) inspired by Hydra Neo: hero overview with playtime graph & recent trophies, dedicated **Achievements** tab (all 54 PNG icons, PT-BR/EN toggle, search, filter, sort, progress bars), **Mods** manager, and built-in GitHub auto-updater.
- **Mod support (`mods\` + `mods.ini`)**
  - Ported `larpcity/larp` native `.dll`/`.asi` loader improvements: `ViceHook.dll` `.asi` delegation, `LARP_HOST_NAME` main-module spoofing while loading mods, and delay-loaded `winmm.dll` proxy support.
  - Priority load ordering and per-mod enable/disable persisted in `mods.ini`, compatible with native DLL plugins such as [Meritline](https://github.com/iamdopamine/Meritline) (`Achievements.dll`).
  - Conflict checks across `<root>\mods`, `bin\mods`, and `%LOCALAPPDATA%\larp\mods` (duplicate filenames, same-stem collisions, 32-bit x86 binaries, host delegation warnings, and overlapping subfolder files).
- **Quality of life**
  - Discord Rich Presence over local IPC (`[discord]` in `settings.ini` and live F10 page), including live status (`Compiling shaders`, `Loading`, `In menus`, `Away`).
  - `F12` (or `View + Y` on controller) saves full-resolution PNG screenshots without overlays to `screenshots\`.
  - Full Xbox and PlayStation controller navigation in the `F10` settings menu.

## Setup & Usage

Aetos is distributed as a **self-contained, standalone Windows package** — no separate base archive is required.

**First-time setup:**

1. Download the latest `Aetos-*-win64.zip` from [GitHub Releases](https://github.com/apxllxz/Aetos/releases) and extract it to a folder of your choice.
2. Run `launcher.cmd`, select your game folder (`game_scarlett_master.exe`), choose your settings/mods, and click **Start game**.
3. On systems with 16 GB RAM, `launch.ps1` automatically caps `compile_threads = max` to `4` workers to prevent shader-compile commit-limit exhaustion.

**Optional: Native PC renderer (Sistema 3 — beta).** In the launcher's **Home** page, set **Render engine** to `Native PC - System 3 (beta)`, click **Save**, then **Start Game**. The first native launch prepares shaders and D3D12 pipelines on this machine (a "Tequila" progress window; tens of minutes, ~1.3 GB `render.pack` plus a pipeline cache) before the game opens; later launches reuse that cache. In native mode the Aetos companion runs alongside the host: press **F10** for the real Aetos Launcher (all six tabs, Save and backup; the buttons read "Voltar ao jogo (F10)"), and **F9** for the Aetos Compact/Expand telemetry HUD. Choose `Classic (Aetos)` to go back to the classic `larp.exe` renderer. On AMD RDNA 2 the bundled patch enables Tequila's shared-memory fallback by default; on a card that still fails `native-card`, the launcher stays on Classic for that launch. Native is opt-in and was validated only on the RX 6800 XT / driver listed above — details and current companion limits (WPF overlay on top of the game; launcher mods not yet passed to the native mod loader) in [docs/sistema-3-native-pc.md](docs/sistema-3-native-pc.md).

**Updating an existing installation:**

1. Open `launcher.cmd` — when a new release is available on GitHub, an update prompt lets you download and install it automatically in-place (preserving `data\`, `cache\`, `mods\`, `options.ini`, `settings.ini`, and `mods.ini`). You can also trigger a check manually via **Check for updates**.
2. Or manually extract the new `Aetos-*-win64.zip` over your Aetos folder (or replace `bin\larp.exe`), keeping your existing `options.ini`, `settings.ini`, `mods.ini`, `cache\`, and `data\` folders intact.
3. Avoid external RAM-trimming utilities while running; aggressive working-set trimming causes severe hitching.

**Hotkeys:**

| Key / Pad | Action |
|---|---|
| `F9` | Toggle telemetry overlay |
| `F10` / `View + Menu` | Open settings menu |
| `F12` / `View + Y` | Save PNG screenshot (without overlays) |
| `F7` | Toggle first-person view |

## Building from Source

Requires Windows 10/11 x64, Rust (`stable`, MSVC toolchain), Visual Studio 2022 C++ Build Tools, and the Windows SDK (`dxc.exe`).

```powershell
# Portable x64 release build
$env:RUSTFLAGS = "-C target-cpu=x86-64-v3"
cargo build --release -p larp

# Run unit tests
cargo test -p larp-gpu --lib overlay
cargo test -p larp-hle --lib -- dstorage:: discord::payload
```

Output binary: `target\release\larp.exe`.

The optional Native PC host (`bin\tequila.exe`, `bin\native\*`) is built separately from [recompdev/tequila](https://github.com/recompdev/tequila) v0.7.1 + `docs/patches/tequila-amd-rdna2.patch`; see [docs/sistema-3-native-pc.md](docs/sistema-3-native-pc.md) for the exact commands and file layout.

## Credits & License

- [iceboerg00/larp-amd](https://github.com/iceboerg00/larp-amd) — upstream AMD fork and base (`amd-4.6.1`)
- [larpcity/larp](https://github.com/larpcity/larp) — upstream reference for CPU/submission optimizations and mod loader
- [skuza-oss/vodka](https://github.com/skuza-oss/vodka) & GIMZZY (`GimzzyLarpSrcV3.0.0`, GPL-3.0-or-later) — audio crackling fix suite
- [dashdogy/MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker) (MIT) — verified XeSS 3.0.2 host-unlock architecture for XeMFG
- [iamdopamine/Meritline](https://github.com/iamdopamine/Meritline) (MIT, Copyright (c) 2026 SumoNoir) — achievement catalog (EN / PT-BR), Gamerscore table, 54 icons, audio cues, and `progressUpdate` schema
- [Marvisak/VIctory](https://github.com/Marvisak/VIctory) — original compatibility layer
- [recompdev/tequila](https://github.com/recompdev/tequila) (v0.7.1, commit `2dc21589`) — Native PC D3D12 renderer ("Sistema 3"); licenses and third-party attributions are bundled under `licenses\tequila\`

Licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE).
