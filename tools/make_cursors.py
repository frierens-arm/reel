#!/usr/bin/env python3
"""Generate Reel's coloured pointer: PNGs for Slint custom cursors and a
small XCursor theme fallback for fields and any system cursor request.

Everything is drawn from code so the assets stay small and licence-clean.
Usage: tools/make_cursors.py
"""
import math
import pathlib
import struct
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
UI_CURSORS = ROOT / "app/reel/ui/cursors"
ICONS = ROOT / "image/overlay/usr/share/icons"
SIZES = [24, 32, 40, 48]
ARROW = [(0.0, 0.0), (0.0, 17.2), (4.1, 13.4), (7.2, 20.2), (10.0, 19.0), (7.0, 12.3), (13.4, 12.3)]
IBEAM = [(7.5, 1.0), (12.5, 1.0), (12.5, 3.0), (11.0, 3.0), (11.0, 17.0), (12.5, 17.0), (12.5, 19.0), (7.5, 19.0), (7.5, 17.0), (9.0, 17.0), (9.0, 3.0), (7.5, 3.0)]


def dist_seg(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    l2 = vx * vx + vy * vy
    t = 0.0 if l2 == 0 else max(0.0, min(1.0, (wx * vx + wy * vy) / l2))
    cx, cy = ax + t * vx, ay + t * vy
    return math.hypot(px - cx, py - cy)


def inside(px, py, poly):
    c = False
    n = len(poly)
    j = n - 1
    for i in range(n):
        xi, yi = poly[i]
        xj, yj = poly[j]
        if ((yi > py) != (yj > py)) and (px < (xj - xi) * (py - yi) / (yj - yi) + xi):
            c = not c
        j = i
    return c


def sample(px, py, poly, scale, hc):
    """Return RGBA for one supersample point in source coordinates."""
    sx, sy = px / scale, py / scale
    if inside(sx, sy, poly):
        # Fill: high contrast is bright yellow; normal is Reel amber with a
        # slightly lighter core so it stays coloured over dark video.
        if hc:
            return (255, 228, 60, 255)
        # subtle warm highlight toward the top-left
        if sy < 9 and sx < 8:
            return (255, 198, 70, 255)
        return (255, 172, 16, 255)
    d = min(dist_seg(sx, sy, poly[i][0], poly[i][1], poly[(i + 1) % len(poly)][0], poly[(i + 1) % len(poly)][1]) for i in range(len(poly)))
    if d <= (1.25 if hc else 1.1):
        return (255, 255, 255, 255)
    if d <= (2.6 if hc else 2.4):
        return (6, 8, 12, 255)
    return (0, 0, 0, 0)


def raster(size, poly, hc, ss=4):
    # Polygons are authored on a 24-unit grid, with a 1.5-unit right/top margin.
    scale = size / 24.0
    px = bytearray(size * size * 4)
    for y in range(size):
        for x in range(size):
            r = g = b = a = 0.0
            for sy in range(ss):
                for sx in range(ss):
                    rx, ry = x + (sx + 0.5) / ss, y + (sy + 0.5) / ss
                    c = sample(rx, ry, poly, scale, hc)
                    r += c[0] * c[3]
                    g += c[1] * c[3]
                    b += c[2] * c[3]
                    a += c[3]
            n = ss * ss
            if a <= 0:
                continue
            i = (y * size + x) * 4
            px[i] = int(round(r / a))
            px[i + 1] = int(round(g / a))
            px[i + 2] = int(round(b / a))
            px[i + 3] = int(round(a / n))
    return bytes(px)


def png_bytes(size, rgba):
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        raw.extend(rgba[y * size * 4:(y + 1) * size * 4])

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)

    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def xcursor_bytes(size, rgba, hotspot):
    # Xcursor file with one image chunk. Pixels are little-endian ARGB.
    packets = []
    for i in range(0, len(rgba), 4):
        r, g, b, a = rgba[i:i + 4]
        packets.append(struct.pack("<I", (a << 24) | (r << 16) | (g << 8) | b))
    header = struct.pack("<4sIII", b"Xcur", 16, 0x10000, 1)
    toc = struct.pack("<III", 0xFFFD0002, 1, 28)
    pixels = b"".join(packets)
    chunk = struct.pack("<IIIIIIIII", 36, 0xFFFD0002, 1, 1, size, size, hotspot[0], hotspot[1], 0) + pixels
    return header + toc + chunk


def main():
    UI_CURSORS.mkdir(parents=True, exist_ok=True)
    # Pointers reach a little into the top-right/bottom-left margin at 24px.
    arrow = [(x + 1.0, y + 1.0) for x, y in ARROW]
    ibeam = IBEAM
    for hc, suffix in ((False, ""), (True, "-hc")):
        for size in SIZES:
            a = raster(size, arrow, hc)
            ib = raster(size, ibeam, hc)
            (UI_CURSORS / f"pointer{suffix}-{size}.png").write_bytes(png_bytes(size, a))
            if size in (24, 32, 40, 48):
                (UI_CURSORS / f"ibeam{suffix}-{size}.png").write_bytes(png_bytes(size, ib))
            theme = ICONS / ("reel-hc" if hc else "reel")
            cdir = theme / "cursors"
            cdir.mkdir(parents=True, exist_ok=True)
            hs = max(1, round(size / 24.0)) if size <= 32 else 1
            ah = (max(1, round(size / 24.0)), max(1, round(size / 24.0)))
            # Xcursor uses a list of sizes in one file; one 32px (or chosen
            # nominal 24px) image is enough because XCURSOR_SIZE selects it.
            (cdir / "_arrow").write_bytes(xcursor_bytes(size, a, ah))
            (cdir / "_ibeam").write_bytes(xcursor_bytes(size, ib, (size // 2, size // 2)))
            # We store every size in its own file, then choose at build time.
            if size == 48:
                pass
        # Build per-size themes: reel24, reel32, ... plus plain reel at 24.
        theme_root = ICONS / ("reel-hc" if hc else "reel")
        # Choose the 32px nominal image for the default theme (crisp at 1x and
        # scaled down cleanly for the 24px default); write 24px as default to
        # match the conventional size.
        chosen = 24
        (theme_root / "cursors" / "left_ptr").write_bytes(xcursor_bytes(chosen, raster(chosen, arrow, hc), (1, 1)))
        (theme_root / "cursors" / "default").write_bytes(xcursor_bytes(chosen, raster(chosen, arrow, hc), (1, 1)))
        # Write a multi-size file for each role so XCURSOR_SIZE can pick a
        # matching size. Concatenate chunks and update ntoc.
        def multi(poly, hot):
            chunks = []
            for size in SIZES:
                rgba = raster(size, poly, hc)
                packets = []
                for i in range(0, len(rgba), 4):
                    r, g, b, a = rgba[i:i + 4]
                    packets.append(struct.pack("<I", (a << 24) | (r << 16) | (g << 8) | b))
                s = max(1, round(size / 24.0))
                hp = hot(size, s)
                chunks.append(struct.pack("<IIIIIIIII", 36, 0xFFFD0002, 1, 1, size, size, hp[0], hp[1], 0) + b"".join(packets))
            header = struct.pack("<4sIII", b"Xcur", 16, 0x10000, len(chunks))
            offset = 16 + 12 * len(chunks)
            toc = b""
            for i, ch in enumerate(chunks):
                toc += struct.pack("<III", 0xFFFD0002, 1, offset)
                offset += len(ch)
            return header + toc + b"".join(chunks)

        arrow_hot = lambda size, s: (s, s)
        text_hot = lambda size, s: (size // 2, size // 2)
        arrow_names = ["left_ptr", "default", "arrow", "top_left_arrow", "pointer", "hand", "hand1", "hand2",
                       "pointing_hand", "context-menu", "openhand", "closedhand", "fleur", "move", "copy",
                       "alias", "crosshair", "cross", "wait", "watch", "progress", "left_ptr_watch",
                       "not-allowed", "no-drop", "help", "question_arrow", "sb_h_double_arrow", "sb_v_double_arrow",
                       "size_fdiag", "size_bdiag", "ew-resize", "ns-resize", "nwse-resize", "nesw-resize",
                       "col-resize", "row-resize", "grab", "grabbing"]
        for name in arrow_names:
            (theme_root / "cursors" / name).write_bytes(multi(arrow, arrow_hot))
        for name in ["text", "xterm", "ibeam", "vertical-text"]:
            (theme_root / "cursors" / name).write_bytes(multi(ibeam, text_hot))
        (theme_root / "cursor.theme").write_text("[Icon Theme]\nName=Reel Pointer\nInherits=default\n", encoding="utf-8")
        (theme_root / "index.theme").write_text("[Icon Theme]\nName=Reel Pointer\nComment=Reel coloured pointer\n", encoding="utf-8")
        # Clean internal helper names.
        for p in sorted((theme_root / "cursors").glob("_*")):
            p.unlink()
    print("cursors written:", UI_CURSORS, "and", ICONS / "reel")


if __name__ == "__main__":
    main()
