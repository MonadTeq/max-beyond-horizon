"""Compose the BOMBER candidate A/B sheets of the art-bank sweep.

The script is deliberately dumb: it only lays out PNG files that `art-bank
render` already produced (one directory per candidate, one file per frame) and
adds labels. No pixel arithmetic beyond a nearest-neighbour zoom, so a sheet can
never hide a difference the candidates do not have.

Usage:
    python compose_sheets.py --render-dir build/ai-experiment/sweep/render \
                             --out build/ai-experiment/sweep/sheets
"""

from __future__ import annotations

import argparse
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

# Candidate order of the sweep: the bank reference first, then the deterministic
# algorithms, then the two trained networks.
CANDIDATES = [
    ("identity", "identity (bank)"),
    ("xbrz", "xBRZ 1.8"),
    ("epx", "EPX / Scale2x (Scale4x)"),
    ("scalefx", "ScaleFX chamfer"),
    ("hqx", "HQx (hq4x)"),
    ("realesrgan", "Real-ESRGAN x4plus"),
    ("waifu2x", "waifu2x anime_style_art_rgb"),
]

# The four frames the owner asked to compare side by side.
REVIEW_FRAMES = ["000", "003", "008", "010"]
ALL_FRAMES = [f"{index:03d}" for index in range(16)]

BACKGROUND = (24, 24, 28)
LABEL = (236, 236, 240)
SUB_LABEL = (150, 150, 160)
GAP = 10
MARGIN = 12
LABEL_HEIGHT = 44


def font(size: int) -> ImageFont.ImageFont:
    return ImageFont.load_default(size=size)


def frame_path(render_dir: Path, candidate: str, frame: str) -> Path:
    return render_dir / candidate / f"unit_sprite_BOMBER_{frame}_x4.png"


def load_frame(render_dir: Path, candidate: str, frame: str) -> Image.Image:
    path = frame_path(render_dir, candidate, frame)

    if not path.is_file():
        raise SystemExit(f"missing render: {path}")

    return Image.open(path).convert("RGBA")


def paste_rgba(canvas: Image.Image, image: Image.Image, at: tuple[int, int]) -> None:
    """Paste an RGBA picture on the opaque canvas (the renders are on magenta)."""
    canvas.paste(image, at, image)


def row_sheet(
    render_dir: Path,
    out_path: Path,
    frame: str,
    candidates: list[tuple[str, str]],
    zoom: int,
    title: str,
) -> None:
    """One frame of every candidate in a row, with a label above each column."""
    pictures = []
    for name, label in candidates:
        image = load_frame(render_dir, name, frame)
        if zoom != 1:
            image = image.resize(
                (image.width * zoom, image.height * zoom), Image.Resampling.NEAREST
            )
        pictures.append((label, image))

    label_font = font(16)
    title_font = font(20)
    measure = ImageDraw.Draw(Image.new("RGB", (1, 1)))
    column_widths = [
        max(image.width, int(measure.textlength(label, font=label_font)) + 4) + GAP
        for label, image in pictures
    ]
    width = MARGIN * 2 + sum(column_widths) - GAP
    height = MARGIN * 2 + LABEL_HEIGHT + max(image.height for _, image in pictures) + 24

    canvas = Image.new("RGB", (width, height), BACKGROUND)
    draw = ImageDraw.Draw(canvas)
    draw.text((MARGIN, MARGIN), title, fill=LABEL, font=title_font)

    x = MARGIN
    top = MARGIN + LABEL_HEIGHT
    for (label, image), column_width in zip(pictures, column_widths):
        draw.text((x, MARGIN + 24), label, fill=SUB_LABEL, font=label_font)
        paste_rgba(canvas, image, (x, top))
        x += column_width

    canvas.save(out_path, optimize=True)


def grid_sheet(
    render_dir: Path,
    out_path: Path,
    frames: list[str],
    candidates: list[tuple[str, str]],
) -> None:
    """Frames down the rows, candidates across the columns."""
    pictures = {
        (frame, name): load_frame(render_dir, name, frame)
        for frame in frames
        for name, _ in candidates
    }
    label_font = font(15)
    title_font = font(20)

    measure = ImageDraw.Draw(Image.new("RGB", (1, 1)))
    column_widths = [
        max(
            max(pictures[(frame, name)].width for frame in frames),
            int(measure.textlength(label, font=label_font)) + 4,
        )
        + GAP
        for name, label in candidates
    ]
    row_heights = [
        max(pictures[(frame, name)].height for name, _ in candidates) + GAP
        for frame in frames
    ]
    left = MARGIN + 74
    width = left + sum(column_widths) + MARGIN
    height = MARGIN + LABEL_HEIGHT + sum(row_heights) + MARGIN

    canvas = Image.new("RGB", (width, height), BACKGROUND)
    draw = ImageDraw.Draw(canvas)
    draw.text(
        (MARGIN, MARGIN),
        "BOMBER x4 - identity / xBRZ / EPX / ScaleFX / HQx / Real-ESRGAN / waifu2x",
        fill=LABEL,
        font=title_font,
    )

    x = left
    for (name, label), column_width in zip(candidates, column_widths):
        draw.text((x, MARGIN + 26), label, fill=SUB_LABEL, font=label_font)
        x += column_width

    y = MARGIN + LABEL_HEIGHT
    for frame, row_height in zip(frames, row_heights):
        draw.text((MARGIN, y + row_height // 2 - 8), frame, fill=LABEL, font=label_font)
        x = left
        for (name, _), column_width in zip(candidates, column_widths):
            paste_rgba(canvas, pictures[(frame, name)], (x, y))
            x += column_width
        y += row_height

    canvas.save(out_path, optimize=True)


def strip_sheet(
    render_dir: Path,
    out_path: Path,
    candidate: str,
    label: str,
) -> None:
    """All 16 frames of one candidate in a single row (animation review)."""
    pictures = [load_frame(render_dir, candidate, frame) for frame in ALL_FRAMES]
    label_font = font(16)
    width = MARGIN * 2 + sum(image.width + GAP for image in pictures) - GAP
    height = MARGIN * 2 + LABEL_HEIGHT + max(image.height for image in pictures)

    canvas = Image.new("RGB", (width, height), BACKGROUND)
    draw = ImageDraw.Draw(canvas)
    draw.text((MARGIN, MARGIN), f"BOMBER x4 - {label}: 16 frames", fill=LABEL, font=label_font)

    x = MARGIN
    top = MARGIN + LABEL_HEIGHT
    for image in pictures:
        paste_rgba(canvas, image, (x, top))
        x += image.width + GAP

    canvas.save(out_path, optimize=True)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--render-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    arguments = parser.parse_args()

    arguments.out.mkdir(parents=True, exist_ok=True)

    for frame in REVIEW_FRAMES:
        row_sheet(
            arguments.render_dir,
            arguments.out / f"overview-{frame}.png",
            frame,
            CANDIDATES,
            1,
            f"BOMBER frame {frame} x4 - all candidates in a row",
        )
        row_sheet(
            arguments.render_dir,
            arguments.out / f"zoom-{frame}.png",
            frame,
            CANDIDATES,
            2,
            f"BOMBER frame {frame} x4 - 200% nearest zoom (edge detail)",
        )

    grid_sheet(
        arguments.render_dir,
        arguments.out / "overview-all.png",
        REVIEW_FRAMES,
        CANDIDATES,
    )

    for name, label in CANDIDATES:
        strip_sheet(arguments.render_dir, arguments.out / f"strip-{name}.png", name, label)

    print(f"sheets: {len(list(arguments.out.glob('*.png')))} PNG in {arguments.out}")


if __name__ == "__main__":
    main()
