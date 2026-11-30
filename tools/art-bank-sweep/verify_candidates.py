"""Independent checks of the BOMBER sweep candidates.

The `art-bank stability` gate already compares the candidates with the identity
bank, but it reads only histograms. This script re-reads the PNGs and asserts the
structural contract of the index-domain bank instead, per candidate and per
texel:

* the candidate is exactly the x4 size of its identity reference;
* `A` is the identity coverage (the exact nearest upscale of the source
  silhouette) - nothing outside the sprite was painted;
* every painted texel has `G = B = 0` and `R` inside the identity frame's own
  index set (gate G2: no invented palette index);
* it counts the painted texels whose index differs from the identity map, i.e.
  how much of the sprite the scaler actually changed.

The identity candidate is the bank itself (byte-identical to
`max-brh-assets/hd/sources_x4`), so it is the right reference for all of this.

Usage:
    python verify_candidates.py --candidates build/ai-experiment/sweep/candidates \
                                --out build/ai-experiment/sweep/candidate-report.json
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

from PIL import Image

FRAMES = [f"{index:03d}" for index in range(16)]


def tag(frame: str) -> str:
    return f"unit_sprite_BOMBER_{frame}_x4"


def load(path: Path) -> tuple[int, int, list[tuple[int, int, int, int]]]:
    image = Image.open(path).convert("RGBA")
    raw = image.tobytes()

    return image.width, image.height, [
        (raw[at], raw[at + 1], raw[at + 2], raw[at + 3]) for at in range(0, len(raw), 4)
    ]


def verify_candidate(candidate_dir: Path, identity_dir: Path) -> dict:
    report = {
        "frames": 0,
        "texels": 0,
        "painted": 0,
        "alpha_mismatch": 0,
        "index_escapes": 0,
        "payload_dirty": 0,
        "changed_texels": 0,
        "distinct_indices_min": 255,
        "distinct_indices_max": 0,
        "sizes": [],
        "bytes": 0,
    }

    for frame in FRAMES:
        reference_path = identity_dir / f"{tag(frame)}.png"
        candidate_path = candidate_dir / f"{tag(frame)}.png"

        if not candidate_path.is_file():
            raise SystemExit(f"missing candidate frame: {candidate_path}")

        reference_width, reference_height, reference = load(reference_path)
        width, height, candidate = load(candidate_path)
        report["frames"] += 1
        report["bytes"] += candidate_path.stat().st_size
        report["sizes"].append(f"{width}x{height}")

        if (width, height) != (reference_width, reference_height):
            raise SystemExit(
                f"{candidate_path.name}: {width}x{height} is not the reference "
                f"{reference_width}x{reference_height}"
            )

        present = {texel[0] for texel in reference if texel[3] != 0}
        used = set()

        for reference_texel, texel in zip(reference, candidate):
            report["texels"] += 1

            if texel[3] != reference_texel[3]:
                report["alpha_mismatch"] += 1

            if texel[3] == 0:
                continue

            report["painted"] += 1

            if texel[1] != 0 or texel[2] != 0:
                report["payload_dirty"] += 1

            if texel[0] not in present:
                report["index_escapes"] += 1

            used.add(texel[0])

            if texel[0] != reference_texel[0]:
                report["changed_texels"] += 1

        report["distinct_indices_min"] = min(report["distinct_indices_min"], len(used))
        report["distinct_indices_max"] = max(report["distinct_indices_max"], len(used))

    report["distinct_indices_min"] = (
        0 if report["frames"] == 0 else report["distinct_indices_min"]
    )
    report["changed_fraction"] = (
        report["changed_texels"] / report["painted"] if report["painted"] else 0.0
    )
    report["sizes"] = sorted(set(report["sizes"]))

    return report


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--candidates", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    arguments = parser.parse_args()

    identity_dir = arguments.candidates / "identity" / "sources_x4"
    reports = {}

    for candidate in sorted(path.name for path in arguments.candidates.iterdir() if path.is_dir()):
        directory = arguments.candidates / candidate / "sources_x4"
        reports[candidate] = verify_candidate(directory, identity_dir)

    arguments.out.parent.mkdir(parents=True, exist_ok=True)
    arguments.out.write_text(json.dumps(reports, indent=2) + "\n", encoding="utf-8")

    print("| candidate | frames | texels | painted | alpha mismatch | index escapes | "
          "dirty payload | changed painted | indices | PNG bytes |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for name, report in reports.items():
        print(
            f"| {name} | {report['frames']} | {report['texels']} | {report['painted']} | "
            f"{report['alpha_mismatch']} | {report['index_escapes']} | "
            f"{report['payload_dirty']} | {report['changed_fraction']:.1%} | "
            f"{report['distinct_indices_min']}-{report['distinct_indices_max']} | "
            f"{report['bytes']} |"
        )
    print(f"\njson: {arguments.out}")


if __name__ == "__main__":
    main()
