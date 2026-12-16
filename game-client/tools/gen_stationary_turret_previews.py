#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Build the composite turret previews for the units inventory catalog.

The four stationary turrets (GUNTURRT, ANTIAIR, ARTYTRRT, ANTIMSSL) share one
empty hull frame in ``sprites/frame_000.png``: the mounting socket only. The
gun is a separate 8-frame turret sheet (``turret/frame_001.png`` onward),
selected by ``turret_image_base`` + ``turret_angle``. Copying the body frame
alone therefore produced four identical previews with no gun at all.

The SCANNER (``UNT.0011``) is another composite unit: its body frame 0 is the
hull without the spinning radar dish, which lives in the 16-frame turret sheet
(``turret/frame_008.png`` onward, ``SPINNING_TURRET``). The body-only preview
had no radar at all.

This tool composes the canonical angle-0 preview the way the renderer draws
it (``game-client/crates/max_app/src/render/sprites.rs``): the body and the
turret are placed by their own hot spots around the same anchor, the turret
anchor shifted by ``angle_offsets[0]``, and the turret is drawn over the hull.
The canvas is the union of the two frame rectangles, so a barrel or a radar
dish that reaches beyond the hull is kept rather than clipped.

Output: ``game-assets/ui/units/i/sprite/BLD.0027.png`` .. ``BLD.0030.png`` and
``UNT.0011.png``.

Usage (from the repository root):
    python game-client/tools/gen_stationary_turret_previews.py
"""

import hashlib
import json
from pathlib import Path

from PIL import Image

REPO = Path(__file__).resolve().parents[2]
UNITS = REPO / "game-assets" / "units"
OUT = REPO / "game-assets" / "ui" / "units" / "i" / "sprite"

# Inventory id -> SC_UNITS token (see game-assets/ui/units/README.md).
TURRETS = (
    ("BLD.0027", "GUNTURRT"),
    ("BLD.0028", "ANTIAIR"),
    ("BLD.0029", "ARTYTRRT"),
    ("BLD.0030", "ANTIMSSL"),
    ("UNT.0011", "SCANNER"),
)


def frame_entry(meta, index):
    """Return the sprite.json entry whose sheet_index is `index`."""
    for entry in meta["frames"]:
        if int(entry["sheet_index"]) == index:
            return entry
    raise SystemExit(f"sprite.json has no frame with sheet_index={index}")


def compose(unit_dir):
    """Draw the hull frame 0 and the angle-0 turret at their hot spots; return RGBA."""
    meta = json.loads((unit_dir / "sprites" / "sprite.json").read_text(encoding="utf-8"))
    if int(meta["image_count"]) < 1:
        raise SystemExit(f"{unit_dir}: no hull frames")
    if int(meta["turret_image_count"]) < 1:
        raise SystemExit(f"{unit_dir}: no turret frames")

    body_entry = frame_entry(meta, 0)
    turret_entry = frame_entry(meta, int(meta["turret_image_base"]))
    offset_x, offset_y = (int(value) for value in meta["angle_offsets"][0])

    body = Image.open(unit_dir / body_entry["file"]).convert("RGBA")
    turret = Image.open(unit_dir / turret_entry["file"]).convert("RGBA")

    # Renderer geometry: a frame is drawn at anchor - hot spot; the turret
    # anchor is the hull anchor shifted by angle_offsets[body_angle].
    body_ul = (-int(body_entry["hotx"]), -int(body_entry["hoty"]))
    turret_ul = (
        offset_x - int(turret_entry["hotx"]),
        offset_y - int(turret_entry["hoty"]),
    )

    left = min(body_ul[0], turret_ul[0])
    top = min(body_ul[1], turret_ul[1])
    right = max(body_ul[0] + body.width, turret_ul[0] + turret.width)
    bottom = max(body_ul[1] + body.height, turret_ul[1] + turret.height)

    canvas = Image.new("RGBA", (right - left, bottom - top), (0, 0, 0, 0))
    canvas.alpha_composite(body, (body_ul[0] - left, body_ul[1] - top))
    canvas.alpha_composite(turret, (turret_ul[0] - left, turret_ul[1] - top))
    return canvas


def main():
    seen = {}
    for preview_id, token in TURRETS:
        image = compose(UNITS / token)
        path = OUT / f"{preview_id}.png"
        image.save(path)
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        if digest in seen:
            raise SystemExit(f"{preview_id}.png duplicates {seen[digest]}.png")
        seen[digest] = preview_id
        print(f"{preview_id} {token:<9} canvas={image.width}x{image.height} sha256={digest}")

    print(f"TOTAL: {len(seen)} distinct turret previews")


if __name__ == "__main__":
    main()
