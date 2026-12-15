#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Build the 20 effect GIF previews for the units inventory catalog.

Sources: the per-effect ``SC_UNITS`` body frames exported to
``game-assets/effects/<TOKEN>/sprites/frame_*.png`` with their geometry in
``sprite.json``. Frames are placed on a common canvas by their ``hotx``/``hoty``
hot spot (the same anchor the renderer uses), so an expanding explosion stays
centered. Output: ``game-assets/ui/units/i/anim/EFF.NNNN.gif``.

Timing: the oracle advances an effect frame every two 24 Hz game ticks
(``UnitsManager_ProgressExplosion``, ``units_manager.cpp``: ``moved & 0x01``),
about 83 ms per frame. GIF stores delays in 10 ms units, so the preview uses
80 ms per frame. The trails (``RKTSMOKE``, ``TRPBUBLE``) follow the same clock.

The animation is a transparent, exact-palette GIF (the sprites use 0/255 alpha
only and at most 86 opaque colors, so no dithering is needed; transparent index
0, opaque colors from index 1). Three decorations have a single source frame
(EFF.0006 SMLSLAB, EFF.0007 LRGCONES, EFF.0008 SMLCONES); their GIF repeats the
frame so every preview is an animated container with more than one frame.

Usage (from the repository root):
    python game-client/tools/gen_effect_gifs.py
"""

import csv
import json
from pathlib import Path

from PIL import Image

REPO = Path(__file__).resolve().parents[2]
EFFECTS = REPO / "game-assets" / "effects"
OUT = REPO / "game-assets" / "ui" / "units" / "i" / "anim"

# The oracle effect clock: one frame per two 24 Hz ticks (about 83 ms).
# 80 ms is the nearest value a GIF delay (centiseconds) can express.
FRAME_DELAY_MS = 80

# A single-frame decoration is held in two frames so that every GIF in the
# catalog is an animated container (the inventory gate asks for > 1 frame).
# Pillow merges identical consecutive frames, so the hold frame is appended to
# the GIF container after encoding (see append_hold_frames).
HOLD_FRAMES = 2


def iter_pixels(image):
    """Yield the pixels of an image (Pillow 12 renamed getdata)."""
    if hasattr(image, "get_flattened_data"):
        return image.get_flattened_data()
    return image.getdata()


def effect_ids():
    """Map each effect token to its EFF.NNNN id (UnitType order).

    The id is the ordinal of the effect among the 20 effect rows of the
    manifest, sorted by unit_type, as documented in the inventory README.
    """
    with (EFFECTS / "manifest.csv").open(newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    rows.sort(key=lambda row: int(row["unit_type"]))
    return [(f"EFF.{index:04d}", row["token"], int(row["unit_type"])) for index, row in enumerate(rows, 1)]


def load_frames(effect_dir):
    """Return the aligned RGBA frames and the canvas size for one effect."""
    meta = json.loads((effect_dir / "sprites" / "sprite.json").read_text(encoding="utf-8"))
    sources = []
    for entry in sorted(meta["frames"], key=lambda item: item["sheet_index"]):
        image = Image.open(effect_dir / entry["file"]).convert("RGBA")
        sources.append((image, int(entry["hotx"]), int(entry["hoty"])))

    if not sources:
        raise SystemExit(f"{effect_dir}: no frames")

    left = max(hotx for _, hotx, _ in sources)
    right = max(image.width - hotx for image, hotx, _ in sources)
    top = max(hoty for _, _, hoty in sources)
    bottom = max(image.height - hoty for image, _, hoty in sources)
    size = (left + right, top + bottom)

    frames = []
    for image, hotx, hoty in sources:
        canvas = Image.new("RGBA", size, (0, 0, 0, 0))
        canvas.alpha_composite(image, (left - hotx, top - hoty))
        frames.append(canvas)

    return frames, len(sources)


def build_palette(frames):
    """Build an exact global palette: index 0 transparent, indices 1..N opaque."""
    colors = set()
    for frame in frames:
        for red, green, blue, alpha in iter_pixels(frame):
            if alpha:
                colors.add((red, green, blue))
    ordered = sorted(colors)
    if len(ordered) > 255:
        raise SystemExit(f"too many opaque colors for an exact GIF palette: {len(ordered)}")
    lookup = {color: index + 1 for index, color in enumerate(ordered)}
    palette = [0, 0, 0]  # the transparent slot
    for red, green, blue in ordered:
        palette.extend((red, green, blue))
    palette.extend([0, 0, 0] * (256 - len(palette) // 3))
    return lookup, palette


def to_paletted(frame, lookup, palette):
    """Convert one RGBA frame to P mode with transparency index 0."""
    image = Image.new("P", frame.size, 0)
    image.putpalette(palette)
    pixels = []
    for red, green, blue, alpha in iter_pixels(frame):
        pixels.append(lookup[(red, green, blue)] if alpha else 0)
    image.putdata(pixels)
    return image


def append_hold_frames(path, extra_frames, delay_ms, transparent=0, disposal=2):
    """Append copies of the first encoded frame to a one-frame GIF.

    Pillow drops consecutive frames with identical pixels, so a decoration with
    one source frame would be written as a single-frame GIF. Append the image
    block again with its own graphic control extension: the preview holds the
    same picture and stays a multi-frame animation.
    """
    data = path.read_bytes()
    packed = data[10]
    pos = 13 + 3 * (1 << ((packed & 0x07) + 1))
    image_start = image_end = None
    while pos < len(data):
        marker = data[pos]
        if marker == 0x3B:
            break
        if marker == 0x21:
            pos += 2
            while True:
                size = data[pos]
                pos += 1
                if not size:
                    break
                pos += size
            continue
        if marker == 0x2C:
            image_start = pos
            pos += 10
            local_packed = data[image_start + 9]
            if local_packed & 0x80:
                pos += 3 * (1 << ((local_packed & 0x07) + 1))
            pos += 1  # LZW minimum code size
            while True:
                size = data[pos]
                pos += 1
                if not size:
                    break
                pos += size
            image_end = pos
            break
        raise SystemExit(f"{path}: unexpected GIF block 0x{marker:02x}")
    trailer = len(data) - 1
    if None in (image_start, image_end) or data[trailer] != 0x3B:
        raise SystemExit(f"{path}: no single-frame image data found")

    delay_cs = round(delay_ms / 10)
    control = bytes(
        (
            0x21,
            0xF9,
            0x04,
            (disposal << 2) | 1,
            delay_cs & 0xFF,
            delay_cs >> 8,
            transparent,
            0x00,
        )
    )
    block = data[image_start:image_end]
    appended = data[:trailer] + (control + block) * extra_frames + b"\x3B"
    path.write_bytes(appended)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    total_source = 0
    total_frames = 0
    total_bytes = 0

    for effect_id, token, unit_type in effect_ids():
        effect_dir = EFFECTS / token
        frames, source_count = load_frames(effect_dir)
        lookup, palette = build_palette(frames)
        paletted = [to_paletted(frame, lookup, palette) for frame in frames]
        path = OUT / f"{effect_id}.gif"
        paletted[0].save(
            path,
            save_all=True,
            append_images=paletted[1:],
            duration=FRAME_DELAY_MS,
            loop=0,
            transparency=0,
            background=0,
            disposal=2,
            optimize=False,
        )
        gif_frames = len(frames)
        if len(frames) == 1:
            append_hold_frames(path, HOLD_FRAMES - 1, FRAME_DELAY_MS)
            gif_frames = HOLD_FRAMES
        size = path.stat().st_size
        total_source += source_count
        total_frames += gif_frames
        total_bytes += size
        print(
            f"{effect_id} {token:<8} unit_type={unit_type:<3} "
            f"source={source_count:<2} gif={gif_frames:<2} "
            f"canvas={paletted[0].width}x{paletted[0].height} bytes={size}"
        )

    print(f"TOTAL: 20 GIFs, source frames={total_source}, gif frames={total_frames}, bytes={total_bytes}")


if __name__ == "__main__":
    main()
