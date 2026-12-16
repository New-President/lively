"""Summarize one completed, non-smoke web session without mixing old artifacts."""
import argparse
import collections
import html
import json
import math
import pathlib
import statistics


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def metric(rows, key):
    values = [row[key] for row in rows]
    if not all(isinstance(value, (int, float)) and math.isfinite(value) for value in values):
        raise ValueError(f"Missing/nonfinite {key}; inspect source results")
    return {"median": statistics.median(values), "min": min(values), "max": max(values)}


def summarize(path, allow_provisional=False):
    manifest = load(path)
    if manifest.get("smoke") or manifest.get("status") != "complete":
        raise ValueError("Only a complete, non-smoke session can be summarized")
    if len(manifest["results"]) != len(manifest["planned"]):
        raise ValueError("Session results do not match its planned run count")
    groups = collections.defaultdict(list)
    provisional = False
    upstream_running = False
    for result in manifest["results"]:
        row = load(pathlib.Path(result["file"]))
        if not result.get("valid") or not row.get("valid") or row.get("smoke"):
            raise ValueError(f"Invalid/smoke run: {result['label']}")
        row_provisional = row.get("comparisonStatus", "").startswith("provisional") or row.get("concurrentLivelyRunning", False)
        if (not row.get("performanceEligible") or row_provisional) and not allow_provisional:
            raise ValueError("Provisional comparison: pass --allow-provisional to report it explicitly")
        provisional |= not row.get("performanceEligible", False) or row_provisional
        upstream_running |= row.get("concurrentLivelyRunning", False)
        if row.get("mode") == "mirror" or row.get("treeChanged") or row.get("concurrentBuildRunning"):
            raise ValueError(f"Ineligible rendering/process context: {result['label']}")
        for field in ("binarySha256", "harnessSha256"):
            if row.get(field) != manifest[field]:
                raise ValueError(f"Mixed {field}: {result['label']}")
        groups[(row["mode"], row.get("fps"), row.get("flags", ""), row.get("hidden", False), row.get("paused", False))].append(row)
    output = []
    for (mode, fps, flags, hidden, paused), rows in groups.items():
        if len({row["repeat"] for row in rows}) != len(rows):
            raise ValueError("Duplicate repetition in a variant")
        output.append({
            "mode": mode, "fpsCap": fps, "flags": flags, "hidden": hidden, "paused": paused,
            "runs": len(rows), "cpuPercent": metric(rows, "cpuPercent"),
            "privateMiB": metric(rows, "privateMiB"), "gpuPercentMean": metric(rows, "gpuPercentMean"),
            "observedFps": [row.get("observedFps") for row in rows],
            "systemCpuPercent": [row.get("systemCpuPercent") for row in rows],
            "seconds": [row["seconds"] for row in rows],
            "sources": [result["file"] for result in manifest["results"] if result["label"] in {row["label"] for row in rows}],
        })
    return {
        "session": manifest["session"], "sourceManifest": str(path.resolve()),
        "binarySha256": manifest["binarySha256"], "harnessSha256": manifest["harnessSha256"],
        "scope": manifest["scope"],
        "status": "provisional-player-ranking-only" if provisional else "player-comparison",
        "concurrentLivelyRunning": upstream_running,
        "limits": "Synthetic inputs; excludes core/acquisition/watchdog. Separate means the Rust player with two browser environments. " + ("Installed upstream Lively remained active; " if upstream_running else "") + "this does not prove the whole-app 90% goal.",
        "variants": output,
    }


def name(row):
    cap = f"{row['fpsCap']} FPS cap" if row["fpsCap"] else "native FPS"
    environment = "Separate browser environments" if row["mode"] == "separate" else "Shared browser environment"
    return f"{environment}, {cap}"


def write_reports(summary, prefix):
    prefix.with_suffix(".json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    markdown = ["# Rust web-player comparison", "", summary["limits"], "",
                "Medians and observed ranges across repetitions. CPU is percent of the whole machine. GPU sums all process engines; private memory is end-of-run private working set.", "",
                "| Variant | Runs | CPU % (range) | Private MiB | GPU % |", "|---|---:|---:|---:|---:|"]
    chart = []
    maximum = max(row["cpuPercent"]["max"] for row in summary["variants"])
    for row in summary["variants"]:
        cpu, mem, gpu = row["cpuPercent"], row["privateMiB"], row["gpuPercentMean"]
        markdown.append(f"| {name(row)} | {row['runs']} | {cpu['median']:.3f} ({cpu['min']:.3f}–{cpu['max']:.3f}) | {mem['median']:.1f} | {gpu['median']:.3f} |")
        width = 100 * cpu["median"] / maximum if maximum else 0
        chart.append(f'<div class="variant"><div class="label">{html.escape(name(row))}</div><div class="track"><div class="bar" style="width:{width:.3f}%"></div></div><div class="value">{cpu["median"]:.3f}% CPU</div></div>')
    markdown.extend(["", f"Source manifest: `{summary['sourceManifest']}`", "", f"Binary SHA-256: `{summary['binarySha256']}`", ""])
    prefix.with_suffix(".md").write_text("\n".join(markdown), encoding="utf-8")
    document = '''<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><style>
body{font-family:var(--font-sans);color:var(--foreground);margin:0}p{line-height:1.5}.note{color:var(--muted-foreground);font-size:13px}.variant{display:grid;grid-template-columns:minmax(150px,1.2fr) 2fr 100px;gap:12px;align-items:center;margin:20px 0}.label,.value{font-size:13px}.track{height:20px;background:var(--secondary);border-radius:var(--radius);overflow:hidden}.bar{height:20px;background:var(--chart-1);border-radius:var(--radius)}.value{text-align:right;font-variant-numeric:tabular-nums}@media(max-width:480px){.variant{grid-template-columns:1fr 90px;gap:6px}.label{grid-column:1/-1}}
</style></head><body><p><strong>Rust web-player CPU, median of repetitions</strong></p><p class="note">Provisional player comparison. Synthetic inputs; original Lively kept running. Core, acquisition and watchdog costs are excluded. Frame caps change animation cadence.</p>'''
    if not summary["concurrentLivelyRunning"]:
        document = document.replace("original Lively kept running. ", "")
    document += "".join(chart)
    document += '<p class="note">Percent of the whole processor. Separate/shared refers to browser environments within the Rust player. This does not establish a 90% whole-app improvement.</p></body></html>'
    prefix.with_suffix(".html").write_text(document, encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=pathlib.Path)
    parser.add_argument("--allow-provisional", action="store_true")
    args = parser.parse_args()
    summary = summarize(args.manifest, args.allow_provisional)
    prefix = args.manifest.with_name("web-summary-" + summary["session"])
    write_reports(summary, prefix)
    print(prefix.with_suffix(".md"))
