"""Summarise the `art-bank stability` reports of the sweep into one table.

Every report is the markdown `art-bank stability` printed for one candidate; this
script only re-reads the two BOMBER rows (drift table and same-frame table) and
adds the candidate-level numbers the report needs. Nothing is recomputed, so the
summary cannot disagree with the gate that produced it.

Usage:
    python summarize_stability.py --stability-dir build/ai-experiment/sweep/stability \
                                  --candidates-json build/ai-experiment/sweep/candidate-report.json \
                                  --out build/ai-experiment/sweep/stability-summary.md
"""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path

ORDER = ["identity", "xbrz", "epx", "scalefx", "hqx", "realesrgan", "waifu2x"]

ROW = re.compile(r"^\| BOMBER \|")


def parse(path: Path) -> dict:
    rows = [line for line in path.read_text(encoding="utf-8").splitlines() if ROW.match(line)]
    cells = [[cell.strip() for cell in row.strip("|").split("|")] for row in rows]

    if len(cells) < 2:
        raise SystemExit(f"{path}: expected the drift and the same-frame BOMBER rows")

    drift, same = cells[0], cells[1]

    # | BOMBER | 16/16 | 15 | id max | id mean | ai max | ai mean | ratio | ratio | colour | gate |
    return {
        "gate": drift[-1],
        "pairs": int(drift[2]),
        "identity_max": float(drift[3]),
        "identity_mean": float(drift[4]),
        "ai_max": float(drift[5]),
        "ai_mean": float(drift[6]),
        "max_ratio": drift[7],
        "mean_ratio": drift[8],
        "same_frame_max": float(same[3]),
        "same_frame_mean": float(same[4]),
        "distinct_ref": same[1],
        "distinct_ai": same[2],
    }


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--stability-dir", type=Path, required=True)
    parser.add_argument("--candidates-json", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    arguments = parser.parse_args()

    candidates = json.loads(arguments.candidates_json.read_text(encoding="utf-8"))
    rows = []
    summary = {}

    for name in ORDER:
        report = parse(arguments.stability_dir / f"{name}.md")
        report.update(
            {
                "changed_fraction": candidates[name]["changed_fraction"],
                "png_bytes": candidates[name]["bytes"],
            }
        )
        summary[name] = report
        rows.append(
            "| {name} | {ai_max:.4f} | {ai_mean:.4f} | {identity_max:.4f} | "
            "{max_ratio} | {mean_ratio} | {same_frame_max:.4f} | {same_frame_mean:.4f} | "
            "{changed:.1%} | {gate} |".format(
                name=name,
                ai_max=report["ai_max"],
                ai_mean=report["ai_mean"],
                identity_max=report["identity_max"],
                max_ratio=report["max_ratio"],
                mean_ratio=report["mean_ratio"],
                same_frame_max=report["same_frame_max"],
                same_frame_mean=report["same_frame_mean"],
                changed=report["changed_fraction"],
                gate=report["gate"],
            )
        )

    header = [
        "| candidate | AI drift max | AI drift mean | identity max | max ratio | "
        "mean ratio | same-frame TV max | same-frame TV mean | changed painted | gate |",
        "|---|---:|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    text = "\n".join(header + rows) + "\n"

    arguments.out.write_text(text, encoding="utf-8")
    arguments.out.with_suffix(".json").write_text(
        json.dumps(summary, indent=2) + "\n", encoding="utf-8"
    )
    print(text)


if __name__ == "__main__":
    main()
