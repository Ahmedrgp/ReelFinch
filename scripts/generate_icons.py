#!/usr/bin/env python3
"""Deterministic single-source icon and NSIS bitmap generator for ReelFinch.

Sources:
  design/finch-mark.svg        (>= 64px, keeps the black play triangle)
  design/finch-mark-small.svg  (<= 48px and extension icons, winged bird silhouette without play triangle)

Usage:
  python scripts/generate_icons.py           # regenerate all tracked icons and NSIS BMPs
  python scripts/generate_icons.py --check   # verify every generated file matches sources byte-for-byte
"""

from __future__ import annotations

import argparse
import io
import pathlib
import struct
import sys
from PIL import Image, ImageDraw, ImageFont
from playwright.sync_api import sync_playwright

REPO = pathlib.Path(__file__).resolve().parent.parent
LARGE_SVG = REPO / "design" / "finch-mark.svg"
SMALL_SVG = REPO / "design" / "finch-mark-small.svg"

ICO_SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 64, 128, 256]
SMALL_MAX_SIZE = 48

CHROME_CANDIDATES = [
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
]


def find_browser_exe() -> str | None:
    for cand in CHROME_CANDIDATES:
        if pathlib.Path(cand).is_file():
            return cand
    return None


def encode_clean_png(img: Image.Image) -> bytes:
    """Save RGBA PNG deterministically with zero optional metadata chunks."""
    rgba = img.convert("RGBA")
    buf = io.BytesIO()
    rgba.save(buf, format="PNG", optimize=False, compress_level=9)
    return buf.getvalue()


def encode_ico_png_frames(frames: list[tuple[int, bytes]]) -> bytes:
    """Write a deterministic Windows ICO containing exact PNG frames in order."""
    header = struct.pack("<HHH", 0, 1, len(frames))
    entries = bytearray()
    blobs = bytearray()
    offset = 6 + 16 * len(frames)
    for size, png_bytes in frames:
        w = 0 if size >= 256 else size
        h = 0 if size >= 256 else size
        entries.extend(
            struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(png_bytes), offset)
        )
        blobs.extend(png_bytes)
        offset += len(png_bytes)
    return header + bytes(entries) + bytes(blobs)


def encode_bmp_24(img: Image.Image) -> bytes:
    rgb = img.convert("RGB")
    buf = io.BytesIO()
    rgb.save(buf, format="BMP")
    return buf.getvalue()


def render_svg_png(page, svg_text: str, size: int, pad_ratio: float = 0.0) -> Image.Image:
    page.set_viewport_size({"width": size, "height": size})
    pad = int(round(size * pad_ratio))
    inner = max(1, size - 2 * pad)
    html = (
        "<!doctype html><html><head><meta charset='utf-8'><style>"
        "html,body{margin:0;padding:0;width:100%;height:100%;background:transparent;overflow:hidden;}"
        f".wrap{{width:{size}px;height:{size}px;display:flex;align-items:center;justify-content:center;}}"
        f"svg{{width:{inner}px;height:{inner}px;display:block;shape-rendering:geometricPrecision;}}"
        f"</style></head><body><div class='wrap'>{svg_text}</div></body></html>"
    )
    page.set_content(html, wait_until="load")
    raw = page.screenshot(omit_background=True, clip={"x": 0, "y": 0, "width": size, "height": size})
    return Image.open(io.BytesIO(raw)).convert("RGBA")


def load_ui_font(size: int) -> ImageFont.ImageFont:
    for p in [
        REPO / "src" / "assets" / "fonts" / "plus-jakarta-sans-latin.woff2",
        pathlib.Path(r"C:\Windows\Fonts\segoeuib.ttf"),
        pathlib.Path(r"C:\Windows\Fonts\segoeui.ttf"),
        pathlib.Path(r"C:\Windows\Fonts\arialbd.ttf"),
    ]:
        if p.is_file() and p.suffix.lower() in {".ttf", ".otf"}:
            try:
                return ImageFont.truetype(str(p), size=size)
            except OSError:
                continue
    return ImageFont.load_default()


def build_sidebar_bmp(large_mark: Image.Image) -> bytes:
    """164x314 24-bit Dark Glass BMP with crisp folded-finch mark and Tangerine hairline."""
    w, h = 164, 314
    canvas = Image.new("RGB", (w, h), (21, 21, 21))
    draw = ImageDraw.Draw(canvas)

    # Subtle vertical tone shift and crisp right-edge Tangerine accent hairline
    for y in range(h):
        shade = 21 + int((y / h) * 8)
        draw.line([(0, y), (w - 1, y)], fill=(shade, shade, shade))

    # Faint warm panel behind bird mark (no blur halos, clean geometric contrast)
    draw.rounded_rectangle([18, 42, w - 18, 174], radius=16, fill=(31, 31, 31), outline=(58, 44, 34), width=1)
    draw.rectangle([w - 2, 0, w - 1, h - 1], fill=(255, 129, 45))
    draw.rectangle([0, h - 4, w - 1, h - 1], fill=(255, 129, 45))

    mark = large_mark.resize((96, 96), Image.Resampling.LANCZOS)
    canvas.paste(mark, ((w - 96) // 2, 60), mark)

    font_title = load_ui_font(22)
    font_sub = load_ui_font(12)
    title = "ReelFinch"
    tb = draw.textbbox((0, 0), title, font=font_title)
    draw.text(((w - (tb[2] - tb[0])) // 2, 198), title, fill=(255, 246, 235), font=font_title)

    sub = "Windows x64"
    sb = draw.textbbox((0, 0), sub, font=font_sub)
    draw.text(((w - (sb[2] - sb[0])) // 2, 230), sub, fill=(200, 188, 176), font=font_sub)

    return encode_bmp_24(canvas)


def build_header_bmp(small_mark: Image.Image) -> bytes:
    """64x57 24-bit Dark Glass BMP with crisp triangle-free small finch mark (divider drawn dynamically)."""
    w, h = 64, 57
    canvas = Image.new("RGB", (w, h), (21, 21, 21))
    mark = small_mark.resize((36, 36), Image.Resampling.LANCZOS)
    canvas.paste(mark, (14, 10), mark)
    return encode_bmp_24(canvas)


def generate_all() -> dict[pathlib.Path, bytes]:
    large_svg_text = LARGE_SVG.read_text(encoding="utf-8")
    small_svg_text = SMALL_SVG.read_text(encoding="utf-8")

    outputs: dict[pathlib.Path, bytes] = {}
    exe = find_browser_exe()

    with sync_playwright() as p:
        launch_kwargs = {"headless": True}
        if exe:
            launch_kwargs["executable_path"] = exe
        browser = p.chromium.launch(**launch_kwargs)
        try:
            page = browser.new_page(device_scale_factor=1)

            # Render small silhouette (NO play triangle) at exact sizes
            small_cache: dict[int, Image.Image] = {}
            for s in [16, 20, 24, 30, 32, 36, 40, 48, 128]:
                small_cache[s] = render_svg_png(page, small_svg_text, s, pad_ratio=0.02 if s <= 24 else 0.03)

            # Render large mark (WITH play triangle) at exact sizes
            large_cache: dict[int, Image.Image] = {}
            for s in [64, 128, 256]:
                large_cache[s] = render_svg_png(page, large_svg_text, s, pad_ratio=0.03)
        finally:
            browser.close()

    # Exact 11-frame icon.ico: 16..48 triangle-free, 64..256 with black play triangle
    ico_frames: list[tuple[int, bytes]] = []
    for s in ICO_SIZES:
        img = small_cache[s] if s <= SMALL_MAX_SIZE else large_cache[s]
        ico_frames.append((s, encode_clean_png(img)))
    outputs[REPO / "src-tauri" / "icons" / "icon.ico"] = encode_ico_png_frames(ico_frames)

    # App PNG icons
    outputs[REPO / "src-tauri" / "icons" / "32x32.png"] = encode_clean_png(small_cache[32])
    outputs[REPO / "src-tauri" / "icons" / "128x128.png"] = encode_clean_png(large_cache[128])
    outputs[REPO / "src-tauri" / "icons" / "256x256.png"] = encode_clean_png(large_cache[256])

    # Dedicated DPI-scaled System Tray PNGs (all triangle-free small silhouette)
    for s in [16, 24, 32, 48]:
        outputs[REPO / "src-tauri" / "icons" / f"tray-{s}.png"] = encode_clean_png(small_cache[s])

    # Browser extension icons (all triangle-free small silhouette)
    for s in [16, 32, 48, 128]:
        outputs[REPO / "browser_extension" / "icons" / f"icon{s}.png"] = encode_clean_png(small_cache[s])

    # Branded NSIS installer BMP bitmaps
    outputs[REPO / "src-tauri" / "nsis" / "sidebar.bmp"] = build_sidebar_bmp(large_cache[256])
    outputs[REPO / "src-tauri" / "nsis" / "header.bmp"] = build_header_bmp(small_cache[128])

    return outputs


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="Verify generated assets match SVG sources without writing")
    args = parser.parse_args()

    outputs = generate_all()
    if args.check:
        mismatches = []
        for path, expected in sorted(outputs.items()):
            if not path.is_file():
                mismatches.append(f"MISSING: {path.relative_to(REPO)}")
                continue
            actual = path.read_bytes()
            if actual != expected:
                mismatches.append(f"STALE: {path.relative_to(REPO)} (actual={len(actual)} expected={len(expected)})")
        if mismatches:
            print("ICON CHECK FAILED:")
            for m in mismatches:
                print(" ", m)
            return 1
        print(f"ICON CHECK PASSED: all {len(outputs)} generated files match SVG sources.")
        return 0

    for path, data in sorted(outputs.items()):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        print(f"WROTE {path.relative_to(REPO)} ({len(data)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
