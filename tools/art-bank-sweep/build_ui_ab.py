"""Build the identity-vs-AI A/B sheets for the interface pictures.

Inputs are the artifacts of the art-bank UI experiment:

* `--preview`   `target/ai-ui/preview/sources_x4/chrome_<RES>_x4.png` — identity
  RGBA at the SOURCE size, flattened onto magenta (the AI input);
* `--ai`        `target/ai-ui/ai-x4/chrome_<RES>_x4.png` — Real-ESRGAN `x4plus`
  output, `xS` of the source;
* `--quantized` `target/art-bank-ui-quantized/sources_x4/chrome_<RES>_x4.png` —
  the same AI picture mapped back to the picture's own palette, coverage from the
  original (cut-outs stay `A = 0`, so they are flattened onto magenta for display);
* `--report`    `ui-quantize-report.json` — per-picture numbers printed on the sheet.

The left panel is the identity picture at `xS` (exact nearest), the right panel is
the AI result; both are flattened onto the same magenta field, so a cut-out looks
the same on both sides. Sheets are written to `--out`; a `_contact.png` summarises
the whole selection. This is a review artifact, not a bank step.
"""

import argparse
import json
import os

from PIL import Image, ImageDraw, ImageFont

# 15 representatives: menu backgrounds, panels, dialogs, buttons and fields.
REPRESENTATIVES = [
    "FRAMEPIC",
    "MAINPIC",
    "PLANETSE",
    "MULTGAME",
    "PREFSPIC",
    "ENDGAME1",
    "PANELTOP",
    "PANELBTM",
    "ALLOCFRM",
    "BLANK_UP",
    "MNUBTN1U",
    "SBLNK_UP",
    "ACTVT_ON",
    "BLDONE_U",
    "BARFUEL",
]

MAGENTA = (255, 0, 255, 255)
BACKGROUND = (28, 30, 34, 255)
TEXT = (220, 224, 230, 255)
ACCENT = (120, 200, 255, 255)


def load_rgba(path):
    return Image.open(path).convert("RGBA")


def flatten_magenta(image):
    """Composite an RGBA picture onto opaque magenta (the sprite-review rule)."""
    base = Image.new("RGBA", image.size, MAGENTA)
    base.alpha_composite(image)
    return base


def nearest_upscale(image, factor):
    return image.resize((image.width * factor, image.height * factor), Image.NEAREST)


def fit(image, max_width, max_height):
    """Scale an image down to the box (never up: small buttons stay readable)."""
    scale = min(max_width / image.width, max_height / image.height, 1.0)
    size = (max(1, round(image.width * scale)), max(1, round(image.height * scale)))

    return image.resize(size, Image.LANCZOS)


def label_font(size):
    for name in ("arial.ttf", "segoeui.ttf"):
        path = os.path.join(os.environ.get("WINDIR", r"C:\Windows"), "Fonts", name)

        if os.path.exists(path):
            return ImageFont.truetype(path, size)

    return ImageFont.load_default()


def draw_label(draw, xy, text, font, color=TEXT):
    draw.text(xy, text, font=font, fill=color)


def stats_for(report, name):
    for line in report.get("details", []):
        if line.get("name") == name:
            return line

    return None


def build_sheet(name, identity, ai, stats, out_path, max_width, max_height):
    identity = fit(identity, max_width, max_height)
    ai = fit(ai, max_width, max_height)
    width = max(identity.width + ai.width + 3 * 12, 700)
    height = max(identity.height, ai.height) + 70
    sheet = Image.new("RGBA", (width, height), BACKGROUND)
    draw = ImageDraw.Draw(sheet)
    title_font = label_font(18)
    label = label_font(14)
    small = label_font(13)

    draw_label(draw, (12, 8), f"chrome_{name}", title_font, ACCENT)

    if stats:
        detail = (
            f"exact {stats['exact'] * 100.0 / max(1, stats['covered']):.2f} %   "
            f"mean d {stats['sum_delta'] / max(1, stats['covered'] * 3):.2f}   "
            f"max d {stats['max_delta']}   "
            f"palette {stats['source_indices']} -> {stats['result_indices']}   "
            f"mask mismatches {stats['coverage_mismatch']}   escapes {stats['palette_escapes']}"
        )
        draw_label(draw, (12, 32), detail, small)

    left = 12
    top = 54
    sheet.alpha_composite(identity, (left, top))
    sheet.alpha_composite(ai, (left + identity.width + 12, top))
    draw.rectangle(
        [left - 1, top - 1, left + identity.width, top + identity.height],
        outline=(90, 95, 105, 255),
    )
    draw.rectangle(
        [
            left + identity.width + 11,
            top - 1,
            left + identity.width + 12 + ai.width,
            top + ai.height,
        ],
        outline=(90, 95, 105, 255),
    )
    draw_label(draw, (left, top + identity.height + 2), "identity x4 (nearest)", label)
    draw_label(
        draw,
        (left + identity.width + 12, top + ai.height + 2),
        "AI x4 -> own palette",
        label,
    )

    sheet.save(out_path)
    return sheet


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--preview", required=True)
    parser.add_argument("--ai", required=True)
    parser.add_argument("--quantized", required=True)
    parser.add_argument("--report", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--names", default=",".join(REPRESENTATIVES))
    parser.add_argument("--max-width", type=int, default=620)
    parser.add_argument("--max-height", type=int, default=460)
    args = parser.parse_args()

    os.makedirs(args.out, exist_ok=True)
    report = json.load(open(args.report, encoding="utf-8"))
    names = [name.strip() for name in args.names.split(",") if name.strip()]
    sheets = []
    missing = []

    for index, name in enumerate(names, start=1):
        tag = f"chrome_{name}_x4"

        try:
            identity_source = load_rgba(os.path.join(args.preview, tag + ".png"))
            quantized = load_rgba(os.path.join(args.quantized, tag + ".png"))
        except FileNotFoundError:
            missing.append(name)

            continue

        identity = nearest_upscale(identity_source, 4)
        ai = flatten_magenta(quantized)
        out_path = os.path.join(args.out, f"{index:02d}_{name}.png")
        sheet = build_sheet(
            name,
            identity,
            ai,
            stats_for(report, name),
            out_path,
            args.max_width,
            args.max_height,
        )
        sheets.append((name, sheet))

    # A contact sheet: one row per representative, the two-panel sheet scaled down.
    if sheets:
        row_height = 96
        thumb_height = 84
        contact = Image.new("RGBA", (1100, row_height * len(sheets) + 40), BACKGROUND)
        draw = ImageDraw.Draw(contact)
        font = label_font(13)
        title_font = label_font(16)

        draw_label(draw, (10, 6), "UI AI experiment — identity (left) vs AI (right)", title_font, ACCENT)

        for row, (name, sheet) in enumerate(sheets):
            y = 34 + row * row_height
            draw_label(draw, (10, y + 30), f"chrome_{name}", font)

            thumb = sheet.resize(
                (int(sheet.width * thumb_height / sheet.height), thumb_height), Image.LANCZOS
            )
            contact.alpha_composite(thumb, (230, y))

        contact_path = os.path.join(args.out, "_contact.png")
        contact.save(contact_path)

    print(f"sheets: {len(sheets)} -> {args.out}")

    if missing:
        print("missing:", ", ".join(missing))


if __name__ == "__main__":
    main()
