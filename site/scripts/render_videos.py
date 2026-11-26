#!/usr/bin/env python3
"""Render all-intra WebM (VP9) and MP4 (H.264) keynote motion videos for meraki-cli/site."""

import math
import os
import subprocess
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
MEDIA_DIR = ROOT / "media"
MEDIA_DIR.mkdir(parents=True, exist_ok=True)

W, H = 1280, 720
FPS = 30

FONT_SANS_BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
FONT_SANS = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
FONT_MONO_BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf"
FONT_MONO = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"


def font(path: str, size: int) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(path, size)


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return max(lo, min(hi, v))


def ease_out(t: float) -> float:
    t = clamp(t)
    return 1.0 - (1.0 - t) ** 3


def ease_in_out(t: float) -> float:
    t = clamp(t)
    return 3 * t * t - 2 * t * t * t


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * clamp(t)


def lerp_rgb(c1, c2, t: float):
    t = clamp(t)
    return tuple(int(c1[i] + (c2[i] - c1[i]) * t) for i in range(3))


def seg(p: float, start: float, end: float) -> float:
    if end <= start:
        return 1.0 if p >= end else 0.0
    return clamp((p - start) / (end - start))


def encode_stream(name: str, total_frames: int, draw_fn):
    webm_path = MEDIA_DIR / f"{name}.webm"
    mp4_path = MEDIA_DIR / f"{name}.mp4"
    poster_path = MEDIA_DIR / f"{name}-poster.png"

    # Pipe raw RGB24 directly to two ffmpeg processes (VP9 WebM + H.264 MP4) with -g 1 all-intra keyframes
    cmd_mp4 = [
        "ffmpeg", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
        "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-c:v", "libx264", "-pix_fmt", "yuv420p",
        "-g", "1", "-keyint_min", "1", "-crf", "20", "-preset", "medium",
        "-movflags", "+faststart",
        str(mp4_path),
    ]
    cmd_webm = [
        "ffmpeg", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
        "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-c:v", "libvpx-vp9", "-pix_fmt", "yuv420p",
        "-g", "1", "-keyint_min", "1", "-crf", "30", "-b:v", "0",
        "-row-mt", "1", "-deadline", "good", "-cpu-used", "3",
        str(webm_path),
    ]

    p_mp4 = subprocess.Popen(cmd_mp4, stdin=subprocess.PIPE, stderr=subprocess.PIPE)
    p_webm = subprocess.Popen(cmd_webm, stdin=subprocess.PIPE, stderr=subprocess.PIPE)

    poster_idx = int(total_frames * 0.48)
    for idx in range(total_frames):
        p = idx / max(1, total_frames - 1)
        img = draw_fn(p)
        if idx == poster_idx:
            img.save(poster_path, optimize=True)
        raw = img.tobytes()
        p_mp4.stdin.write(raw)
        p_webm.stdin.write(raw)

    p_mp4.stdin.close()
    p_webm.stdin.close()
    _, err_mp4 = p_mp4.communicate()
    _, err_webm = p_webm.communicate()
    if p_mp4.returncode != 0:
        raise RuntimeError(f"mp4 failed: {err_mp4.decode()}")
    if p_webm.returncode != 0:
        raise RuntimeError(f"webm failed: {err_webm.decode()}")
    print(f"Rendered {name}: webm={webm_path.stat().st_size}B mp4={mp4_path.stat().st_size}B")


def draw_silicon_r1(p: float) -> Image.Image:
    img = Image.new("RGB", (W, H), (0, 0, 0))
    d = ImageDraw.Draw(img)

    # Subtle Apple studio grid / radial glow behind die
    cx, cy = W // 2, H // 2
    glow_strength = 0.6 + 0.4 * math.sin(p * math.pi)
    for r in range(320, 40, -28):
        t = (1.0 - r / 320.0) * 0.32 * glow_strength
        col = lerp_rgb((0, 0, 0), (41, 151, 255), t)
        d.ellipse([cx - r * 1.35, cy - r * 0.85, cx + r * 1.35, cy + r * 0.85], fill=col)

    # Phase 1 & 2: Die zoom + explode (0.0 -> 0.72), fade out slightly for Phase 3 (0.72 -> 1.0)
    die_zoom = lerp(0.76, 1.04, ease_out(seg(p, 0.0, 0.34)))
    die_fade = 1.0 - ease_in_out(seg(p, 0.68, 0.82))

    if die_fade > 0.01:
        spread = ease_in_out(seg(p, 0.30, 0.62))
        die_w = int(288 * die_zoom)
        die_h = int(288 * die_zoom)
        die_x0 = cx - die_w // 2
        die_y0 = cy - die_h // 2

        # Outer trace buses radiating out when spread > 0
        if spread > 0.02:
            cards = [
                (-370, -145, "TOKIO ASYNC", "Single-flight refresh lock", (41, 151, 255)),
                (170, -145, "RATATUI 60FPS", "Mouse + Vim keymap", (74, 222, 128)),
                (-370, 55, "ARGON2ID + KEYRING", "0600 encrypted store", (255, 121, 27)),
                (170, 55, "SEROVAL + POSTGREST", "57014 timeout ladder", (41, 151, 255)),
            ]
            f_tag = font(FONT_MONO_BOLD, 16)
            f_sub = font(FONT_SANS, 14)
            for ox, oy, title, sub, accent in cards:
                tx = cx + int(ox * spread) - (100 if ox < 0 else -10)
                ty = cy + int(oy * spread)
                cw, ch = 260, 88
                line_col = lerp_rgb((0, 0, 0), accent, spread * die_fade * 0.8)
                d.line([(cx, cy), (tx + cw // 2, ty + ch // 2)], fill=line_col, width=2)
                # Pulse dot traveling along trace
                pulse_t = (p * 4.0) % 1.0
                px = int(lerp(cx, tx + cw // 2, pulse_t))
                py = int(lerp(cy, ty + ch // 2, pulse_t))
                d.ellipse([px - 4, py - 4, px + 4, py + 4], fill=lerp_rgb((0, 0, 0), (255, 255, 255), die_fade))

                fill_c = lerp_rgb((0, 0, 0), (22, 22, 23), spread * die_fade)
                edge_c = lerp_rgb((0, 0, 0), (66, 66, 69), spread * die_fade)
                d.rounded_rectangle([tx, ty, tx + cw, ty + ch], radius=16, fill=fill_c, outline=edge_c, width=2)
                d.text((tx + 18, ty + 18), title, font=f_tag, fill=lerp_rgb((0, 0, 0), accent, spread * die_fade))
                d.text((tx + 18, ty + 46), sub, font=f_sub, fill=lerp_rgb((0, 0, 0), (210, 210, 215), spread * die_fade))

        # Silicon die package
        pkg_pad = int(26 * die_zoom)
        pkg_fill = lerp_rgb((0, 0, 0), (22, 22, 23), die_fade)
        pkg_edge = lerp_rgb((0, 0, 0), (96, 96, 102), die_fade)
        d.rounded_rectangle(
            [die_x0 - pkg_pad, die_y0 - pkg_pad, die_x0 + die_w + pkg_pad, die_y0 + die_h + pkg_pad],
            radius=28,
            fill=pkg_fill,
            outline=pkg_edge,
            width=2,
        )

        # Pins around die
        pin_c = lerp_rgb((0, 0, 0), (66, 66, 69), die_fade)
        for i in range(9):
            off = int((i - 4) * 26 * die_zoom)
            d.rectangle([cx + off - 4, die_y0 - pkg_pad - 8, cx + off + 4, die_y0 - pkg_pad], fill=pin_c)
            d.rectangle([cx + off - 4, die_y0 + die_h + pkg_pad, cx + off + 4, die_y0 + die_h + pkg_pad + 8], fill=pin_c)
            d.rectangle([die_x0 - pkg_pad - 8, cy + off - 4, die_x0 - pkg_pad, cy + off + 4], fill=pin_c)
            d.rectangle([die_x0 + die_w + pkg_pad, cy + off - 4, die_x0 + die_w + pkg_pad + 8, cy + off + 4], fill=pin_c)

        # Inner obsidian die + specular sweep
        die_fill = lerp_rgb((0, 0, 0), (14, 15, 19), die_fade)
        die_rim = lerp_rgb((0, 0, 0), (41, 151, 255), die_fade * 0.9)
        d.rounded_rectangle([die_x0, die_y0, die_x0 + die_w, die_y0 + die_h], radius=20, fill=die_fill, outline=die_rim, width=2)

        sweep_x = lerp(die_x0 - 120, die_x0 + die_w + 120, seg(p, 0.05, 0.60))
        for k in range(-28, 29, 4):
            sx = int(sweep_x + k)
            if die_x0 + 6 < sx < die_x0 + die_w - 6:
                alpha = (1.0 - abs(k) / 28.0) * 0.25 * die_fade
                sc = lerp_rgb((14, 15, 19), (255, 255, 255), alpha)
                d.line([(sx, die_y0 + 10), (sx - 24, die_y0 + die_h - 10)], fill=sc, width=3)

        # Etched typography
        f_r1 = font(FONT_SANS_BOLD, int(74 * die_zoom))
        f_chip = font(FONT_MONO_BOLD, max(12, int(15 * die_zoom)))
        f_sub = font(FONT_MONO, max(11, int(13 * die_zoom)))
        d.text((cx - int(54 * die_zoom), cy - int(58 * die_zoom)), "R1", font=f_r1, fill=lerp_rgb((0, 0, 0), (245, 245, 247), die_fade))
        d.text((cx - int(96 * die_zoom), cy + int(32 * die_zoom)), "RUST · ZERO CHROMIUM", font=f_chip, fill=lerp_rgb((0, 0, 0), (41, 151, 255), die_fade))
        d.text((cx - int(74 * die_zoom), cy + int(58 * die_zoom)), "MERAKI SILICON", font=f_sub, fill=lerp_rgb((0, 0, 0), (134, 134, 139), die_fade))

    # Phase 3: Memory Benchmark Keynote Bars (0.68 -> 1.0)
    bar_t = ease_out(seg(p, 0.70, 0.94))
    if bar_t > 0.01:
        fade_in = ease_out(seg(p, 0.68, 0.78))
        bx0, bw = 200, 880
        f_head = font(FONT_SANS_BOLD, 44)
        f_lbl = font(FONT_SANS_BOLD, 22)
        f_val = font(FONT_MONO_BOLD, 24)
        f_sub = font(FONT_SANS, 20)

        d.text((bx0, 155), "Up to 100x less memory.", font=f_head, fill=lerp_rgb((0, 0, 0), (255, 255, 255), fade_in))
        d.text((bx0, 214), "Idle resident memory on Meraki student dashboard", font=f_sub, fill=lerp_rgb((0, 0, 0), (161, 161, 166), fade_in))

        # Chromium bar
        y1 = 305
        d.text((bx0, y1 - 36), "Chromium + Web Portal", font=f_lbl, fill=lerp_rgb((0, 0, 0), (210, 210, 215), fade_in))
        d.rounded_rectangle([bx0, y1, bx0 + bw, y1 + 48], radius=12, fill=(28, 28, 30))
        w_chr = int(bw * 0.94 * bar_t)
        if w_chr > 12:
            d.rounded_rectangle([bx0, y1, bx0 + w_chr, y1 + 48], radius=12, fill=lerp_rgb((0, 0, 0), (99, 102, 108), fade_in))
        d.text((bx0 + bw + 20, y1 + 10), f"{int(1420 * bar_t)} MB", font=f_val, fill=lerp_rgb((0, 0, 0), (161, 161, 166), fade_in))

        # Meraki CLI bar
        y2 = 445
        d.text((bx0, y2 - 36), "meraki-cli (Rust native)", font=f_lbl, fill=lerp_rgb((0, 0, 0), (255, 255, 255), fade_in))
        d.rounded_rectangle([bx0, y2, bx0 + bw, y2 + 48], radius=12, fill=(28, 28, 30))
        w_cli = max(24, int(bw * 0.045 * bar_t))
        d.rounded_rectangle([bx0, y2, bx0 + w_cli, y2 + 48], radius=12, fill=lerp_rgb((0, 0, 0), (41, 151, 255), fade_in))
        d.text((bx0 + w_cli + 20, y2 + 10), f"{max(1, int(14 * bar_t))} MB  ·  0 helper processes", font=f_val, fill=lerp_rgb((0, 0, 0), (41, 151, 255), fade_in))

    return img


def draw_tui_keynote(p: float) -> Image.Image:
    img = Image.new("RGB", (W, H), (22, 22, 23))
    d = ImageDraw.Draw(img)

    # Studio scale-in
    scale = lerp(0.88, 1.0, ease_out(seg(p, 0.0, 0.22)))
    tw = int(1060 * scale)
    th = int(580 * scale)
    tx0 = (W - tw) // 2
    ty0 = (H - th) // 2

    # Subtle blue rim glow behind terminal
    d.rounded_rectangle([tx0 - 4, ty0 - 4, tx0 + tw + 4, ty0 + th + 4], radius=22, fill=(28, 34, 48))
    d.rounded_rectangle([tx0, ty0, tx0 + tw, ty0 + th], radius=18, fill=(14, 15, 20), outline=(68, 72, 88), width=2)

    # Window chrome
    d.line([(tx0, ty0 + 40), (tx0 + tw, ty0 + 40)], fill=(45, 48, 60), width=1)
    for i, col in enumerate([(255, 95, 87), (254, 188, 46), (40, 200, 64)]):
        cx = tx0 + 22 + i * 20
        cy = ty0 + 20
        d.ellipse([cx - 6, cy - 6, cx + 6, cy + 6], fill=col)

    f_title = font(FONT_MONO, max(11, int(13 * scale)))
    f_ui = font(FONT_MONO, max(12, int(15 * scale)))
    f_ui_b = font(FONT_MONO_BOLD, max(12, int(15 * scale)))
    f_big = font(FONT_SANS_BOLD, max(18, int(26 * scale)))

    d.text((tx0 + tw // 2 - 90, ty0 + 12), "meraki — 120×34", font=f_title, fill=(148, 155, 174))

    # Top bar inside TUI
    bx = tx0 + 18
    by = ty0 + 52
    d.rounded_rectangle([bx, by, bx + 78, by + 24], radius=5, fill=(129, 140, 248))
    d.text((bx + 10, by + 4), "meraki", font=f_ui_b, fill=(17, 19, 26))
    d.text((bx + 94, by + 4), "Joshua W.  ·  93.4% A (3.88 GPA)  ·  2 unread", font=f_ui, fill=(226, 228, 236))

    # Panes
    px0 = bx
    py0 = by + 36
    ph = th - 140
    sw = int(tw * 0.21)
    lw = int(tw * 0.36)
    dw = tw - 36 - sw - lw - 24

    active_tab = 2 if p < 0.56 else 3
    if p >= 0.78:
        active_tab = 2

    # Sidebar
    d.rounded_rectangle([px0, py0, px0 + sw, py0 + ph], radius=12, outline=(58, 62, 76), width=2)
    tabs = ["1 Overview", "2 Classes", "3 Assignments", "4 Grades", "5 Calendar", "7 Messages"]
    for i, label in enumerate(tabs):
        ry = py0 + 20 + i * 34
        is_sel = i == active_tab
        if is_sel:
            d.rounded_rectangle([px0 + 8, ry - 4, px0 + sw - 8, ry + 24], radius=6, fill=(28, 30, 38))
            d.text((px0 + 14, ry), f"▎ {label}", font=f_ui_b, fill=(242, 244, 248))
        else:
            d.text((px0 + 14, ry), f"  {label}", font=f_ui, fill=(148, 155, 174))

    # List pane
    lx0 = px0 + sw + 12
    d.rounded_rectangle([lx0, py0, lx0 + lw, py0 + ph], radius=12, outline=(129, 140, 248), width=2)
    rows = [
        ("Problem Set 4: Related Rates", "draft", (251, 191, 36)),
        ("Lab 3: Momentum Conservation", "todo", (148, 155, 174)),
        ("Unit 4 Synthesis Draft", "submitted", (74, 222, 128)),
        ("Worksheet 2: Chain Rule", "returned", (129, 140, 248)),
    ]
    sel_row = 0 if p < 0.28 else (1 if p < 0.52 else 0)
    for i, (title, badge, bcol) in enumerate(rows):
        ry = py0 + 22 + i * 44
        if i == sel_row:
            d.rounded_rectangle([lx0 + 8, ry - 6, lx0 + lw - 8, ry + 26], radius=6, fill=(28, 30, 38))
            d.text((lx0 + 14, ry), f"▎ {title[:22]}", font=f_ui_b, fill=(242, 244, 248))
        else:
            d.text((lx0 + 14, ry), f"  {title[:22]}", font=f_ui, fill=(148, 155, 174))
        d.text((lx0 + lw - 92, ry), badge, font=f_title, fill=bcol)

    # Detail / What-If pane
    dx0 = lx0 + lw + 12
    d.rounded_rectangle([dx0, py0, dx0 + dw, py0 + ph], radius=12, outline=(58, 62, 76), width=2)
    if 0.52 <= p < 0.78:
        t_sim = ease_out(seg(p, 0.58, 0.74))
        sim_pct = lerp(91.8, 94.6, t_sim)
        d.text((dx0 + 20, py0 + 22), "What-If Simulator", font=f_ui_b, fill=(129, 140, 248))
        d.text((dx0 + 20, py0 + 62), f"AP Calculus BC:  {sim_pct:.1f}%", font=f_big, fill=(74, 222, 128))
        d.rounded_rectangle([dx0 + 20, py0 + 115, dx0 + dw - 24, py0 + 131], radius=8, fill=(28, 30, 38))
        fill_w = int((dw - 44) * (sim_pct / 100.0))
        d.rounded_rectangle([dx0 + 20, py0 + 115, dx0 + 20 + fill_w, py0 + 131], radius=8, fill=(74, 222, 128))
        d.text((dx0 + 20, py0 + 158), "Problem Set 4 -> 20 / 20", font=f_ui, fill=(226, 228, 236))
    else:
        cur = rows[sel_row]
        d.text((dx0 + 20, py0 + 22), cur[0][:28], font=f_ui_b, fill=(242, 244, 248))
        d.text((dx0 + 20, py0 + 54), f"Status: {cur[1]}", font=f_ui, fill=cur[2])
        d.text((dx0 + 20, py0 + 96), "Press `s` to turn in via $EDITOR", font=f_title, fill=(148, 155, 174))
        d.text((dx0 + 20, py0 + 124), "Press `Ctrl+P` for Command Palette", font=f_title, fill=(148, 155, 174))

    # Command Palette overlay (0.36 -> 0.54)
    if 0.36 <= p < 0.54:
        pal_t = ease_out(seg(p, 0.36, 0.43))
        pw, ph_box = int(520 * scale), int(210 * scale)
        px = tx0 + (tw - pw) // 2
        py = ty0 + int(lerp(130, 110, pal_t))
        d.rounded_rectangle([px, py, px + pw, py + ph_box], radius=12, fill=(16, 17, 22), outline=(129, 140, 248), width=2)
        typed = "gtc"[: max(1, int(seg(p, 0.40, 0.50) * 3.5))]
        d.text((px + 18, py + 16), f"> {typed}_", font=f_ui_b, fill=(129, 140, 248))
        d.rounded_rectangle([px + 12, py + 54, px + pw - 12, py + 86], radius=6, fill=(28, 30, 38))
        d.text((px + 20, py + 62), "▎ Go to    Go to Classes", font=f_ui_b, fill=(242, 244, 248))
        d.text((px + 20, py + 100), "  Action   Open What-If grade simulator", font=f_ui, fill=(148, 155, 174))

    # Bottom :q REPL bar + clean exit flash (0.78 -> 1.0)
    fy = ty0 + th - 36
    if p >= 0.78:
        q_chars = 1 if p < 0.85 else 2
        cmd_text = ":q"[:q_chars]
        d.text((bx, fy), f"{cmd_text}_", font=f_ui_b, fill=(129, 140, 248))
        if p >= 0.90:
            ex_t = ease_out(seg(p, 0.90, 0.96))
            ow, oh = int(480 * scale), int(110 * scale)
            ox, oy = tx0 + (tw - ow) // 2, ty0 + (th - oh) // 2
            d.rounded_rectangle([ox, oy, ox + ow, oy + oh], radius=14, fill=(16, 17, 22), outline=(74, 222, 128), width=2)
            d.text((ox + 28, oy + 26), "✓ Exited cleanly via :q", font=f_big, fill=lerp_rgb((16, 17, 22), (74, 222, 128), ex_t))
            d.text((ox + 28, oy + 66), "0.00s teardown · 0 Chromium processes remaining", font=f_title, fill=(180, 184, 196))
    else:
        d.text((bx, fy), "Ctrl+P palette · : repl · / filter · n new · s submit · w what-if · q quit", font=f_title, fill=(96, 102, 120))

    return img


def main():
    encode_stream("silicon-r1", 135, draw_silicon_r1)
    encode_stream("tui-keynote", 150, draw_tui_keynote)


if __name__ == "__main__":
    main()
