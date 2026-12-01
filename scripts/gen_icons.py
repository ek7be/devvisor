#!/usr/bin/env python3
"""Generate Devvisor icons without third-party Python packages.

Usage: python3 scripts/gen_icons.py
Produces src-tauri/icons/*.png, icon.icns (via iconutil) and icon.ico.
"""

import math
import os
import struct
import subprocess
import tempfile
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICON_DIR = os.path.join(ROOT, "src-tauri", "icons")
BG = (79, 70, 229, 255)      # indigo
ACCENT = (255, 255, 255, 255)


# macOS app icons need a transparent margin: artwork that fills the canvas
# renders noticeably larger than other apps in the Dock and Cmd+Tab. Apple's
# template reserves 50px of padding on a 512px canvas.
APP_PADDING = 50.0
APP_CORNER_RADIUS = 91.0    # ~22% of the 412px shape -- iOS-style rounded square
GRADIENT_TOP = (112, 101, 248)
GRADIENT_BOTTOM = (67, 54, 175)
APP_RIM_WIDTH = 3.0         # inner highlight width, in 512-unit space
APP_RIM_ALPHA = 0.30        # strongest at the top, fading toward the bottom


def _tile_sdf(x, y, cx, cy, half, radius):
    """Signed distance to a rounded square (negative inside)."""
    qx = abs(x - cx) - (half - radius)
    qy = abs(y - cy) - (half - radius)
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - radius


# Geometry for the menu-bar eye, in an 18-unit canvas. The outline is the
# intersection of two circles -- the same lens construction SF Symbols uses.
EYE_CENTRE_X = 9.0
EYE_CENTRE_Y = 9.0
EYE_OFFSET = 5.03
EYE_RADIUS = 9.03          # gives a 15-unit-wide, 8-unit-tall lens
STROKE_HALF = 0.75         # 1.5pt stroke at 18pt
TIP_RADIUS = 0.9           # rounds the two corners of the lens
BADGE_X, BADGE_Y = 14.2, 4.2
BADGE_RADIUS = 1.7
BADGE_GAP = 0.5            # transparent ring so the badge never fuses with the eye
SUPERSAMPLE = 4

# The app/bundle icon reuses the eye glyph, drawn in white on the gradient tile.
# The 18-unit eye is centred in a 24-unit square so it has some breathing room.
APP_EYE_CANVAS = 24.0
APP_EYE_STATE = "active"   # full iris, no attention badge
APP_EYE_IRIS = 2.4


def render_app_icon(size):
    """iOS-style app icon: gradient rounded square with the white eye.

    The artwork is inset on a transparent canvas so it matches the visual size
    of other macOS app icons in Cmd+Tab and the Dock. 4x supersampled.
    """
    scale = size / 512.0
    centre = 256.0
    half = (512.0 - 2 * APP_PADDING) / 2.0
    shape = half * 2.0
    eye_unit = shape / APP_EYE_CANVAS  # 512-space units per eye-canvas unit
    sub = SUPERSAMPLE
    step = 1.0 / sub
    rows = bytearray()
    for py in range(size):
        row = bytearray()
        for px in range(size):
            acc = [0.0, 0.0, 0.0]
            covered = 0
            for sy in range(sub):
                for sx in range(sub):
                    fx = px + (sx + 0.5) * step
                    fy = py + (sy + 0.5) * step
                    sx512, sy512 = fx / scale, fy / scale
                    sdf = _tile_sdf(
                        sx512, sy512, centre, centre, half, APP_CORNER_RADIUS
                    )
                    if sdf > 0.0:
                        continue
                    covered += 1
                    t = min(max((sy512 - (centre - half)) / shape, 0.0), 1.0)
                    color = [a + (b - a) * t for a, b in zip(GRADIENT_TOP, GRADIENT_BOTTOM)]
                    # Subtle glass-like inner rim, brighter along the top edge.
                    if sdf > -APP_RIM_WIDTH:
                        strength = 1.0 + sdf / APP_RIM_WIDTH
                        rim = APP_RIM_ALPHA * strength * (1.0 - 0.75 * t)
                        color = [
                            c + (white - c) * rim for c, white in zip(color, ACCENT[:3])
                        ]
                    # The same eye glyph the menu bar uses, in white.
                    ex = (sx512 - centre) / eye_unit + EYE_CENTRE_X
                    ey = (sy512 - centre) / eye_unit + EYE_CENTRE_Y
                    if (
                        0.0 <= ex <= 18.0
                        and 3.0 <= ey <= 15.0
                        and _eye_sample(ex, ey, APP_EYE_STATE, APP_EYE_IRIS)
                    ):
                        color = [float(v) for v in ACCENT[:3]]
                    for i in range(3):
                        acc[i] += color[i]
            if not covered:
                row.extend((0, 0, 0, 0))
                continue
            alpha = round(255 * covered / (sub * sub))
            color = tuple(round(v / covered) for v in acc)
            row.extend((*color, alpha))
        rows.append(0)  # PNG filter type: None
        rows.extend(row)
    return bytes(rows)


def _eye_sample(x, y, state, iris_radius):
    """Return True when a subpixel falls inside the filled glyph."""
    # Signed distance to the lens boundary (negative inside the lens).
    fa = math.hypot(x - EYE_CENTRE_X, y - (EYE_CENTRE_Y - EYE_OFFSET)) - EYE_RADIUS
    fb = math.hypot(x - EYE_CENTRE_X, y - (EYE_CENTRE_Y + EYE_OFFSET)) - EYE_RADIUS
    inside = abs(max(fa, fb)) <= STROKE_HALF
    if not inside:
        inside = (
            math.hypot(x - 1.5, y - EYE_CENTRE_Y) <= TIP_RADIUS
            or math.hypot(x - 16.5, y - EYE_CENTRE_Y) <= TIP_RADIUS
        )

    badge_dist = math.hypot(x - BADGE_X, y - BADGE_Y) if state == "attention" else None
    badge = badge_dist is not None and badge_dist <= BADGE_RADIUS
    if badge_dist is not None and badge_dist <= BADGE_RADIUS + BADGE_GAP:
        inside = False  # knock the outline out from under the badge

    iris = math.hypot(x - EYE_CENTRE_X, y - EYE_CENTRE_Y) <= iris_radius
    return inside or iris or badge


def render_tray_eye(size, state):
    """Draw an SF Symbols-style eye with 4x supersampled antialiasing.

    macOS treats a template icon's alpha channel as a mask, so the glyph is
    drawn in the brand indigo: invisible to macOS (which applies its own tint)
    but still legible on platforms where template mode does not apply.
    """
    subpixels = size * SUPERSAMPLE
    step = 18.0 / subpixels
    iris_radius = 1.3 if state == "idle" else 2.4
    rows = bytearray()
    for py in range(size):
        row = bytearray()
        for px in range(size):
            hits = 0
            for sy in range(SUPERSAMPLE):
                for sx in range(SUPERSAMPLE):
                    x = (px * SUPERSAMPLE + sx + 0.5) * step
                    y = (py * SUPERSAMPLE + sy + 0.5) * step
                    if _eye_sample(x, y, state, iris_radius):
                        hits += 1
            row.extend((*BG[:3], round(255 * hits / (SUPERSAMPLE ** 2))))
        rows.append(0)  # PNG filter type: None
        rows.extend(row)
    return bytes(rows)


def render_tray_divider(size):
    """Draw the menu-bar boundary marker: a slim vertical rule with rounded
    ends. Like the eye it is a template mask, so macOS applies its own tint.
    """
    subpixels = size * SUPERSAMPLE
    step = 18.0 / subpixels
    rows = bytearray()
    for py in range(size):
        row = bytearray()
        for px in range(size):
            hits = 0
            for sy in range(SUPERSAMPLE):
                for sx in range(SUPERSAMPLE):
                    x = (px * SUPERSAMPLE + sx + 0.5) * step
                    y = (py * SUPERSAMPLE + sy + 0.5) * step
                    if abs(x - 9.0) <= 0.85 and 4.2 <= y <= 13.8:
                        hits += 1
            row.extend((*BG[:3], round(255 * hits / (SUPERSAMPLE ** 2))))
        rows.append(0)  # PNG filter type: None
        rows.extend(row)
    return bytes(rows)


def png_chunk(kind, data):
    return (
        struct.pack(">I", len(data))
        + kind
        + data
        + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
    )


def _png_bytes(size, raw):
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", zlib.compress(raw, 9))
        + png_chunk(b"IEND", b"")
    )


def write_png_data(path, size, raw):
    data = _png_bytes(size, raw)
    with open(path, "wb") as handle:
        handle.write(data)
    return data


def write_png(path, size):
    return write_png_data(path, size, render_app_icon(size))


def write_ico(path, entries):
    """entries: list of (size, png_bytes)."""
    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    directory = b""
    images = b""
    for size, data in entries:
        directory += struct.pack(
            "<BBBBHHII",
            size if size < 256 else 0,
            size if size < 256 else 0,
            0, 0, 1, 32, len(data), offset,
        )
        images += data
        offset += len(data)
    with open(path, "wb") as handle:
        handle.write(header + directory + images)


def main():
    os.makedirs(ICON_DIR, exist_ok=True)
    sizes = {
        "32x32.png": 32,
        "128x128.png": 128,
        "128x128@2x.png": 256,
        "icon.png": 512,
    }
    for name, size in sizes.items():
        write_png(os.path.join(ICON_DIR, name), size)

    tray_dir = os.path.join(ICON_DIR, "tray")
    os.makedirs(tray_dir, exist_ok=True)
    for state in ("idle", "active", "attention"):
        for suffix, size in (("", 18), ("@2x", 36)):
            write_png_data(
                os.path.join(tray_dir, f"eye-{state}{suffix}.png"),
                size,
                render_tray_eye(size, state),
            )
    for suffix, size in (("", 18), ("@2x", 36)):
        write_png_data(
            os.path.join(tray_dir, f"divider{suffix}.png"),
            size,
            render_tray_divider(size),
        )

    ico_entries = []
    for size in (16, 32, 48, 256):
        ico_entries.append((size, render_png_bytes(size)))
    write_ico(os.path.join(ICON_DIR, "icon.ico"), ico_entries)

    if subprocess.run(["which", "iconutil"], capture_output=True).returncode == 0:
        with tempfile.TemporaryDirectory() as tmp:
            iconset = os.path.join(tmp, "devvisor.iconset")
            os.makedirs(iconset)
            for name, size in [
                ("icon_16x16.png", 16),
                ("icon_16x16@2x.png", 32),
                ("icon_32x32.png", 32),
                ("icon_32x32@2x.png", 64),
                ("icon_128x128.png", 128),
                ("icon_128x128@2x.png", 256),
                ("icon_256x256.png", 256),
                ("icon_256x256@2x.png", 512),
                ("icon_512x512.png", 512),
            ]:
                write_png(os.path.join(iconset, name), size)
            subprocess.run(
                ["iconutil", "-c", "icns", iconset, "-o", os.path.join(ICON_DIR, "icon.icns")],
                check=True,
            )
    print("icons written to", ICON_DIR)


def render_png_bytes(size):
    return _png_bytes(size, render_app_icon(size))


if __name__ == "__main__":
    main()
