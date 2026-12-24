# Benchmarking Protocol (Shakedown VI)

**Shakedown VI** (`Scene Benchmark | Quick`) is the official, repeatable benchmark method used to measure FPS, frame pacing (1% / 0.1% lows), slow frames/min, and regressions across Aetos builds.

## Results Directory

All Shakedown VI result archives and reports are stored at:

```text
C:\Users\Apollo\Documents\ShakedownVI\results
```

## Reference Machine

- **GPU:** AMD Radeon RX 6800 XT (16 GB VRAM, RDNA 2)
- **CPU:** AMD Ryzen 7 5700X (8C / 16T)
- **RAM:** 32 GB
- **OS:** Windows 11 Pro
- **Settings:** Xbox Series X, 2560x1440 Borderless, FSR 4 Quality (`0.8` sharpening), XeSS FG 4x, Anti-Lag 2 On, `draw_scale = 90%`, `crowd_density = 85%`, `traffic_density = 85%`.

## Recorded Runs

| Date | Build | Mode | Avg FPS | 1% Low | 0.1% Low | Slow frames/min | Score | Notes |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| 2026-12-23 11:31 | Aetos 1.9.22 (baseline) | Scene Benchmark \| Quick (VALID) | 24.8 | 15.2 | 12.6 | 16.8 | 2106 | 1 spike > 97 ms (`ShakedownVI-20261223-112530-scenes.zip`) |
| 2026-12-23 11:58 | Aetos 1.9.23-dev1 (`gpu_debug=on`, `AMD_NIGHT_BARRIER=on`) | Scene Benchmark \| Quick (VALID) | 23.5 | 13.5 | 9.0 | 15.9 | 1963 | Regression caused by `gpu_debug=on` (DRED per-draw `SetMarker`), `AMD_NIGHT_BARRIER` global stalls, and 14 GiB `kept_mips` cliff (`ShakedownVI-20261223-115241-scenes.zip`) |
| 2026-12-23 12:12 | Aetos 1.9.23-dev2 (`gpu_debug=off`, Phase 1 partial) | Scene Benchmark \| Quick (VALID) | 24.7 | 15.3 | 14.1 | 15.7 | 2102 | 0 spikes > 97 ms; 0.1% low +1.5 FPS vs baseline |
| 2026-12-23 12:56 | **Aetos 1.9.23** (`shader-replace-amd` 87 + `dstorage` 256MB FIFO + `world_lod` restore + `heaps` 10s) | Scene Benchmark \| Quick (VALID) | **25.7** | 15.1 | 10.9 | 20.3 | **2165** | +0.9 Avg FPS, +59 Score, p99 60.7→59.2 ms, Open roads +2.5 FPS, Night rain 1% low 14.2→16.6; 1 first-boot compile hitch (`ShakedownVI-20261223-125114-scenes.zip`) |
