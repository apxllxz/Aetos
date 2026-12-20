#!/usr/bin/env python3
r"""Summarize XeSS Frame Generation pacing telemetry from Aetos play.log files.

Only the Python standard library is used.  The parser understands both the
pre-1.9.11 pacer lines (without the cushion fields) and the 1.9.11 lines.

Example:
    python tools/analyze-xefg-log.py C:\Aetos\logs\play.log
    python tools/analyze-xefg-log.py before.log after.log --json report.json

`late_firsts_delta`, `hitches_delta` and the rates below are derived from the
cumulative counters.  A counter that goes backwards is treated as a reset.
`late_firsts_per_1k_outputs` normalizes missed first outputs by the estimated
number of presented outputs (sum of outputs/s * sample interval), so a build
cannot look better merely because it presents fewer frames.
"""
from __future__ import annotations

import argparse
import json
import math
import re
import statistics
import sys
from datetime import datetime
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
PACER = re.compile(
    r"XeMFG flip queue pacer:\s*"
    r"(?P<outputs>[0-9.]+) outputs/s \((?P<multiplier>\d+)x\),\s*"
    r"target slot (?P<target_ms>[0-9.]+) ms;\s*"
    r"(?:cushion target (?P<cushion_target_ms>[0-9.]+) ms "
    r"\(late boost (?P<late_boost_ms>[0-9.]+) ms\);\s*)?"
    r"flip gap median (?P<median_ms>[0-9.]+) ms,\s*"
    r"p95 (?P<p95_ms>[0-9.]+) ms,\s*"
    r"max (?P<max_ms>[0-9.]+) ms;\s*"
    r"late_firsts=(?P<late_firsts>\d+),\s*hitches=(?P<hitches>\d+)"
)
XESS_ACTIVE = re.compile(
    r"XeSS frame generation:.*?multiplier=(?P<multiplier>\d+)"
    r".*?flip_queue_pacer=(?P<pacer>\w+)"
)
TIMESTAMP = re.compile(r"^(\d{4}-\d\d-\d\dT[0-9:.]+Z)")
GUARD_RELIEF = "card memory: VRAM guard relief"
GUARD_OVER = "card memory: OVER BUDGET"


def parse_timestamp(line: str) -> datetime | None:
    match = TIMESTAMP.match(line)
    if not match:
        return None
    return datetime.fromisoformat(match.group(1).replace("Z", "+00:00"))


def percentile(values: list[float], fraction: float) -> float | None:
    """Nearest-rank percentile (no interpolation); robust for tiny samples."""
    if not values:
        return None
    ordered = sorted(values)
    rank = max(1, math.ceil(fraction * len(ordered)))
    return ordered[min(rank, len(ordered)) - 1]


def rounded(value: float | None, digits: int = 2) -> float | None:
    return None if value is None else round(value, digits)


def summarize_distribution(values: list[float]) -> dict[str, float | int | None]:
    return {
        "n": len(values),
        "mean": rounded(statistics.fmean(values)) if values else None,
        "median": rounded(statistics.median(values)) if values else None,
        "p10": rounded(percentile(values, 0.10)),
        "p90": rounded(percentile(values, 0.90)),
        "p95": rounded(percentile(values, 0.95)),
        "max": rounded(max(values)) if values else None,
    }


def count_increments(values: list[int]) -> tuple[int, int]:
    """Return (increments, resets) from an in-order cumulative counter."""
    total = 0
    resets = 0
    previous: int | None = None
    for value in values:
        if previous is None:
            total += value
        elif value >= previous:
            total += value - previous
        else:
            resets += 1
            total += value
        previous = value
    return total, resets


def increment_series(values: list[int]) -> tuple[list[int], int]:
    """Per-window increments; a decreasing cumulative counter is a reset."""
    increments: list[int] = []
    resets = 0
    previous: int | None = None
    for value in values:
        if previous is None:
            increments.append(value)
        elif value >= previous:
            increments.append(value - previous)
        else:
            resets += 1
            increments.append(value)
        previous = value
    return increments, resets


def parse_text(text: str, skip_warmup_seconds: float = 0.0) -> dict:
    samples: list[dict] = []
    xess_active: list[dict] = []
    guard_over: list[str] = []
    guard_relief: list[str] = []
    xma_tuning: list[str] = []

    for original in text.splitlines():
        line = ANSI.sub("", original).strip()
        if not line:
            continue
        stamp = parse_timestamp(line)
        m = PACER.search(line)
        if m:
            fields = m.groupdict()
            sample: dict[str, object] = {
                "timestamp": stamp.isoformat() if stamp else None,
                "outputs_per_s": float(fields["outputs"]),
                "multiplier": int(fields["multiplier"]),
                "target_slot_ms": float(fields["target_ms"]),
                "median_ms": float(fields["median_ms"]),
                "p95_ms": float(fields["p95_ms"]),
                "max_ms": float(fields["max_ms"]),
                "late_firsts": int(fields["late_firsts"]),
                "hitches": int(fields["hitches"]),
            }
            if fields["late_boost_ms"] is not None:
                sample["late_boost_ms"] = float(fields["late_boost_ms"])
                sample["cushion_target_ms"] = float(fields["cushion_target_ms"])
            samples.append(sample)
            continue
        m = XESS_ACTIVE.search(line)
        if m:
            xess_active.append(
                {"multiplier": int(m.group("multiplier")), "pacer": m.group("pacer")}
            )
        if GUARD_OVER in line:
            guard_over.append(line)
        elif GUARD_RELIEF in line:
            guard_relief.append(line)
        if "XMA audio tuning" in line:
            xma_tuning.append(line)

    valid_times = [
        datetime.fromisoformat(s["timestamp"])
        for s in samples
        if isinstance(s["timestamp"], str)
    ]
    span_s = (
        (valid_times[-1] - valid_times[0]).total_seconds() if len(valid_times) > 1 else 0.0
    )
    outputs = [float(s["outputs_per_s"]) for s in samples]
    late_delta, late_resets = count_increments(
        [int(s["late_firsts"]) for s in samples]
    )
    hitch_delta, hitch_resets = count_increments([int(s["hitches"]) for s in samples])

    # The meter publishes a window every ~5 s.  Use its actual timestamp spacing
    # to estimate the number of presented outputs represented by the samples.
    estimated_outputs = 0.0
    window_outputs: list[float] = []
    for index, sample in enumerate(samples):
        if index == 0 or not valid_times[index - 1 : index + 1]:
            window_outputs.append(0.0)
            continue
        left = datetime.fromisoformat(sample["timestamp"])
        right = datetime.fromisoformat(samples[index - 1]["timestamp"])
        dt = (left - right).total_seconds()
        if 0.0 < dt <= 10.0:
            estimated = float(sample["outputs_per_s"]) * dt
            estimated_outputs += estimated
            window_outputs.append(estimated)
        else:
            window_outputs.append(0.0)

    boosts = [float(s["late_boost_ms"]) for s in samples if "late_boost_ms" in s]
    cushions = [float(s["cushion_target_ms"]) for s in samples if "cushion_target_ms" in s]
    nonzero_rates = [v for v in outputs if v > 0.0]
    report: dict[str, object] = {
        "pacer_samples": len(samples),
        "pacer_first": samples[0]["timestamp"] if samples else None,
        "pacer_last": samples[-1]["timestamp"] if samples else None,
        "pacer_span_s": round(span_s, 2),
        "xess_active": xess_active,
        "outputs_per_s": summarize_distribution(nonzero_rates),
        "target_slot_ms": summarize_distribution(
            [float(s["target_slot_ms"]) for s in samples if float(s["target_slot_ms"]) > 0]
        ),
        "flip_gap_p95_ms": summarize_distribution(
            [float(s["p95_ms"]) for s in samples if float(s["p95_ms"]) > 0]
        ),
        "flip_gap_median_ms": summarize_distribution(
            [float(s["median_ms"]) for s in samples if float(s["median_ms"]) > 0]
        ),
        "late_firsts_delta": late_delta,
        "late_firsts_counter_resets": late_resets,
        "hitches_delta": hitch_delta,
        "hitches_counter_resets": hitch_resets,
        "late_firsts_per_min": rounded(late_delta * 60.0 / span_s) if span_s > 0 else None,
        "hitches_per_min": rounded(hitch_delta * 60.0 / span_s) if span_s > 0 else None,
        "estimated_outputs": round(estimated_outputs),
        "late_firsts_per_1k_outputs": rounded(late_delta * 1000.0 / estimated_outputs)
        if estimated_outputs > 0
        else None,
        "late_boost_ms": summarize_distribution(boosts) if boosts else None,
        "cushion_target_ms": summarize_distribution(cushions) if cushions else None,
        "guard_over_budget_events": len(guard_over),
        "guard_relief_events": len(guard_relief),
        "guard_event_lines": guard_over + guard_relief,
        "xma_tuning_lines": xma_tuning,
    }
    if skip_warmup_seconds > 0 and len(valid_times) == len(samples) and valid_times:
        # The game spawns workers and loads its shaders at startup.  Those
        # one-off hitches must not hide or inflate the steady-state comparison.
        late_steps, _ = increment_series([int(s["late_firsts"]) for s in samples])
        hitch_steps, _ = increment_series([int(s["hitches"]) for s in samples])
        cutoff = valid_times[0].timestamp() + skip_warmup_seconds
        selected = [i for i, stamp in enumerate(valid_times) if stamp.timestamp() >= cutoff]
        if len(selected) >= 2:
            steady_span = valid_times[selected[-1]].timestamp() - cutoff
            steady_late = sum(late_steps[i] for i in selected)
            steady_hitches = sum(hitch_steps[i] for i in selected)
            steady_outputs = sum(window_outputs[i] for i in selected)
            steady_rates = [outputs[i] for i in selected if outputs[i] > 0.0]
            report["steady_state"] = {
                "skip_warmup_seconds": skip_warmup_seconds,
                "pacer_samples": len(selected),
                "covered_seconds": round(steady_span, 2),
                "outputs_per_s": summarize_distribution(steady_rates),
                "late_firsts_delta": steady_late,
                "hitches_delta": steady_hitches,
                "late_firsts_per_min": rounded(steady_late * 60.0 / steady_span)
                if steady_span > 0
                else None,
                "hitches_per_min": rounded(steady_hitches * 60.0 / steady_span)
                if steady_span > 0
                else None,
                "estimated_outputs": round(steady_outputs),
                "late_firsts_per_1k_outputs": rounded(
                    steady_late * 1000.0 / steady_outputs
                )
                if steady_outputs > 0
                else None,
                "windows_with_late_first": sum(late_steps[i] > 0 for i in selected),
                "windows_with_hitch": sum(hitch_steps[i] > 0 for i in selected),
                "windows_late_but_no_hitch": sum(
                    late_steps[i] > 0 and hitch_steps[i] == 0 for i in selected
                ),
                "windows_without_late_first": sum(late_steps[i] == 0 for i in selected),
            }
    return report


def fmt(value: object, suffix: str = "") -> str:
    if value is None:
        return "—"
    if isinstance(value, float):
        return f"{value:.2f}{suffix}"
    return f"{value}{suffix}"


def to_markdown(reports: list[tuple[str, dict]]) -> str:
    rows: list[str] = []
    rows.append("| Métrica | " + " | ".join(name for name, _ in reports) + " |")
    rows.append("|---|" + "---:|" * len(reports))
    def add(label: str, getter) -> None:
        rows.append("| " + label + " | " + " | ".join(getter(r) for _, r in reports) + " |")
    add("Amostras do pacer", lambda r: str(r["pacer_samples"]))
    add("Intervalo coberto", lambda r: fmt(r["pacer_span_s"], " s"))
    add("Multiplicador XeSS (log)", lambda r: ", ".join(str(x["multiplier"]) + "x" for x in r["xess_active"]) or "—")
    add("Saídas/s — mediana", lambda r: fmt(r["outputs_per_s"]["median"]))
    add("Saídas/s — p10", lambda r: fmt(r["outputs_per_s"]["p10"]))
    add("Saídas/s — média", lambda r: fmt(r["outputs_per_s"]["mean"]))
    add("Gap flip mediano — mediana das janelas", lambda r: fmt(r["flip_gap_median_ms"]["median"], " ms"))
    add("Gap flip p95 — mediana das janelas", lambda r: fmt(r["flip_gap_p95_ms"]["median"], " ms"))
    add("Primeiros atrasados (Δ)", lambda r: str(r["late_firsts_delta"]))
    add("Hitches (Δ, inclui pausas)", lambda r: str(r["hitches_delta"]))
    add("Primeiros atrasados/min", lambda r: fmt(r["late_firsts_per_min"]))
    add("Hitches/min", lambda r: fmt(r["hitches_per_min"]))
    add("Primeiros atrasados/1000 saídas", lambda r: fmt(r["late_firsts_per_1k_outputs"]))
    add("late boost — mediana", lambda r: fmt(r["late_boost_ms"]["median"] if r["late_boost_ms"] else None, " ms"))
    add("late boost — máximo", lambda r: fmt(r["late_boost_ms"]["max"] if r["late_boost_ms"] else None, " ms"))
    add("cushion target — mediana", lambda r: fmt(r["cushion_target_ms"]["median"] if r["cushion_target_ms"] else None, " ms"))
    add("Eventos OVER BUDGET", lambda r: str(r["guard_over_budget_events"]))
    add("Eventos de alívio do guard", lambda r: str(r["guard_relief_events"]))
    if any("steady_state" in r for _, r in reports):
        add(
            "Após aquecimento — amostras",
            lambda r: str(r["steady_state"]["pacer_samples"]) if "steady_state" in r else "—",
        )
        add(
            "Após aquecimento — saídas/s (mediana)",
            lambda r: fmt(r["steady_state"]["outputs_per_s"]["median"])
            if "steady_state" in r
            else "—",
        )
        add(
            "Após aquecimento — primeiros atrasados/min",
            lambda r: fmt(r["steady_state"]["late_firsts_per_min"])
            if "steady_state" in r
            else "—",
        )
        add(
            "Após aquecimento — hitches/min",
            lambda r: fmt(r["steady_state"]["hitches_per_min"])
            if "steady_state" in r
            else "—",
        )
        add(
            "Após aquecimento — primeiros atrasados/1000 saídas",
            lambda r: fmt(r["steady_state"]["late_firsts_per_1k_outputs"])
            if "steady_state" in r
            else "—",
        )
        add(
            "Após aquecimento — janelas com atraso, sem hitch",
            lambda r: f"{r['steady_state']['windows_late_but_no_hitch']} / {r['steady_state']['pacer_samples']}"
            if "steady_state" in r
            else "—",
        )
    return "\n".join(rows)


def self_test() -> None:
    sample = "\n".join(
        [
            "\x1b[32m2026-12-20T16:07:04.000000Z INFO larp_gpu::xefg::pacer: "
            "XeMFG flip queue pacer: 0.0 outputs/s (4x), target slot 0.00 ms; flip gap median 0.00 ms, p95 0.00 ms, max 0.00 ms; late_firsts=0, hitches=0\x1b[0m",
            "2026-12-20T16:07:09.000000Z INFO larp_gpu::xefg::pacer: "
            "XeMFG flip queue pacer: 100.0 outputs/s (4x), target slot 9.00 ms; flip gap median 9.20 ms, p95 17.80 ms, max 346.98 ms; late_firsts=9, hitches=4",
            "2026-12-20T16:07:14.000000Z INFO larp_gpu::xefg::pacer: "
            "XeMFG flip queue pacer: 120.0 outputs/s (4x), target slot 10.00 ms; cushion target 12.50 ms (late boost 2.50 ms); flip gap median 9.20 ms, p95 10.00 ms, max 25.00 ms; late_firsts=11, hitches=6",
            "2026-12-20T16:07:19.000000Z INFO larp_gpu::xefg::pacer: "
            "XeMFG flip queue pacer: 119.0 outputs/s (4x), target slot 10.00 ms; cushion target 11.60 ms (late boost 1.60 ms); flip gap median 9.10 ms, p95 10.20 ms, max 26.00 ms; late_firsts=2, hitches=0",
            "2026-12-20T16:07:19.000000Z INFO larp_gpu::xefg: XeSS frame generation: its swap chain presents version=\"1.3.1\" asked=4 most=6 multiplier=4 unlocked=true flip_queue_pacer=true",
            "2026-12-20T16:07:19.000000Z WARN larp_gpu::cardmem: card memory: OVER BUDGET (VRAM spilling to shared RAM) local_mb=11951 budget_mb=11924",
        ]
    )
    report = parse_text(sample)
    assert report["pacer_samples"] == 4
    assert report["xess_active"] == [{"multiplier": 4, "pacer": "true"}]
    assert report["late_firsts_delta"] == 13  # 9 + 2 + reset to 2
    assert report["late_firsts_counter_resets"] == 1
    assert report["hitches_delta"] == 6
    assert report["late_boost_ms"]["max"] == 2.5
    assert report["guard_over_budget_events"] == 1
    assert len(report["guard_event_lines"]) == 1
    assert report["estimated_outputs"] == 100 * 5 + 120 * 5 + 119 * 5
    assert "late boost" in to_markdown([("sintético", report)])
    steady = parse_text(sample, skip_warmup_seconds=10)
    values = steady["steady_state"]
    assert values["pacer_samples"] == 2
    assert values["late_firsts_delta"] == 4  # reset delta 2, then unchanged
    assert values["hitches_delta"] == 2  # reset delta 0, then +6-4
    assert values["estimated_outputs"] == 120 * 5 + 119 * 5
    assert values["windows_without_late_first"] == 0
    assert values["windows_late_but_no_hitch"] == 1
    assert "Após aquecimento" in to_markdown([("sintético", steady)])
    print("self-test: OK")


def main() -> int:
    # O relatório usa acentos e o símbolo Δ; não dependa da code page do console.
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("logs", nargs="*", type=Path)
    parser.add_argument("--json", type=Path, help="grava também um relatório JSON")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument(
        "--skip-warmup-seconds",
        type=float,
        default=0.0,
        help="também mostra as métricas do trecho após N segundos (ex.: 120)",
    )
    args = parser.parse_args()
    if args.skip_warmup_seconds < 0:
        parser.error("--skip-warmup-seconds não pode ser negativo")
    if args.self_test:
        self_test()
        return 0
    if not args.logs:
        parser.error("informe ao menos um play.log (ou use --self-test)")
    reports: list[tuple[str, dict]] = []
    for path in args.logs:
        reports.append(
            (
                path.name,
                parse_text(
                    path.read_text(encoding="utf-8", errors="replace"),
                    args.skip_warmup_seconds,
                ),
            )
        )
    print(to_markdown(reports))
    for name, report in reports:
        if not report["pacer_samples"]:
            print(f"AVISO: nenhuma amostra do pacer XeSS em {name}", file=sys.stderr)
    if args.json:
        payload = {name: report for name, report in reports}
        args.json.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
        print(f"\nJSON: {args.json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
