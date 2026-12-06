#!/usr/bin/env python3
"""Render a macOS (Big Sur+) .icns for MotlySCL from desktop/assets/icon.png.

The macOS icon grid expects a 1024x1024 canvas with the artwork inset by 100px
on every side (an 824x824 content box) and a 22.37% corner radius superellipse.
The source artwork is a 256x256 square, so it is upscaled, masked to that shape,
given the soft drop shadow Finder/Dock expect and exported as an .iconset.

Usage:
    python3 scripts/make-macos-icon.py [--source FILE] [--out DIR] [--keep-iconset]
"""
from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

CANVAS = 1024
MARGIN = 100
CONTENT = CANVAS - 2 * MARGIN          # 824
RADIUS = round(CONTENT * 0.2237)       # Apple's 22.37% corner radius
SUPERSAMPLE = 4

ICONSET_SIZES = [
    (16, "icon_16x16.png"),
    (32, "icon_16x16@2x.png"),
    (32, "icon_32x32.png"),
    (64, "icon_32x32@2x.png"),
    (128, "icon_128x128.png"),
    (256, "icon_128x128@2x.png"),
    (256, "icon_256x256.png"),
    (512, "icon_256x256@2x.png"),
    (512, "icon_512x512.png"),
    (1024, "icon_512x512@2x.png"),
]


def rounded_mask(size: int, radius: int) -> Image.Image:
    """Anti-aliased rounded-square mask rendered at 4x and downsampled."""
    big = size * SUPERSAMPLE
    mask = Image.new("L", (big, big), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (0, 0, big - 1, big - 1), radius=radius * SUPERSAMPLE, fill=255
    )
    return mask.resize((size, size), Image.LANCZOS)


def build_icon(source: Path) -> Image.Image:
    art = Image.open(source).convert("RGBA")
    art = art.resize((CONTENT, CONTENT), Image.LANCZOS)

    mask = rounded_mask(CONTENT, RADIUS)
    body = Image.new("RGBA", (CONTENT, CONTENT), (0, 0, 0, 0))
    body.paste(art, (0, 0), mask)

    # The bundled artwork already carries its own soft edge highlight, so the
    # squircle mask is applied directly instead of drawing a second rim (which
    # shows up as a hairline offset from the anti-aliased mask edge).
    # Baked drop shadow (Finder and .dmg windows do not add one).
    shadow = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    shadow_shape = Image.new("L", (CANVAS, CANVAS), 0)
    shadow_shape.paste(mask, (MARGIN, MARGIN))
    shadow_shape = shadow_shape.filter(ImageFilter.GaussianBlur(12))
    shadow_layer = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    shadow_layer.putalpha(shadow_shape.point(lambda a: int(a * 0.34)))
    shadow.alpha_composite(shadow_layer, (0, 14))

    canvas = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    canvas.alpha_composite(shadow)
    canvas.alpha_composite(body, (MARGIN, MARGIN))
    return canvas


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", default=str(root / "desktop/assets/icon.png"))
    parser.add_argument("--out", default=str(root / "packaging/macos"))
    parser.add_argument("--keep-iconset", action="store_true")
    args = parser.parse_args()

    source = Path(args.source)
    if not source.is_file():
        print(f"source artwork not found: {source}", file=sys.stderr)
        return 1
    if shutil.which("iconutil") is None:
        print("iconutil is required (macOS command line tools)", file=sys.stderr)
        return 1

    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    iconset = out_dir / "AppIcon.iconset"
    shutil.rmtree(iconset, ignore_errors=True)
    iconset.mkdir()

    canvas = build_icon(source)
    canvas.save(out_dir / "AppIcon-1024.png")

    for size, name in ICONSET_SIZES:
        canvas.resize((size, size), Image.LANCZOS).save(iconset / name)

    icns = out_dir / "AppIcon.icns"
    subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(icns)], check=True)
    if not args.keep_iconset:
        shutil.rmtree(iconset, ignore_errors=True)

    print(f"wrote {icns} ({icns.stat().st_size // 1024} KiB)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
