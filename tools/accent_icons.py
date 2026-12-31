"""Generates TinyTube app icons (squircle PNG + multi-size ICO) in every accent colour.

    python tools/accent_icons.py

Writes:
  - assets/logo.png (256x256 default brand icon)
  - assets/tinytube.ico (default multi-size Windows icon)
  - assets/accent/<rrggbb>.ico (Windows window, taskbar, shortcuts)
  - assets/accent/<rrggbb>.png (Linux menu icon)

Geometry matches assets/logo.svg (bold geometric 't' flush-joined with a rounded Play triangle),
centered inside a dark #18181B squircle with ~19% safe-area padding per logo.md.
"""
import math
import os
from PIL import Image, ImageDraw

ACCENTS = [0xFF0033, 0xF0307E, 0xAB47BC, 0x3EA6FF, 0x00BFA5, 0x2BA640, 0xFFA000]
DEFAULT_PLAY = 0xFF0000
ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), ".."))
OUT = os.path.join(ROOT, "assets", "accent")
S = 1024  # supersampled canvas, downscaled with LANCZOS for crisp anti-aliasing


def rgb(c):
    return ((c >> 16) & 255, (c >> 8) & 255, c & 255, 255)


def sample_arc(cx, cy, r, a0_deg, a1_deg, steps=48):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        ang = math.radians(a0_deg + (a1_deg - a0_deg) * t)
        pts.append((cx + r * math.cos(ang), cy + r * math.sin(ang)))
    return pts


def sample_quad(p0, p1, p2, steps=32):
    pts = []
    for i in range(steps + 1):
        t = i / steps
        mt = 1.0 - t
        x = mt * mt * p0[0] + 2 * mt * t * p1[0] + t * t * p2[0]
        y = mt * mt * p0[1] + 2 * mt * t * p1[1] + t * t * p2[1]
        pts.append((x, y))
    return pts


def t_polygon_64():
    """Exact polygon sampling of the 't' <path> in assets/logo.svg (64x64 viewBox)."""
    pts = []
    pts += sample_arc(18.0, 10.5, 2.5, 180, 270, 16)
    pts += sample_arc(22.5, 10.5, 2.5, 270, 360, 16)
    pts.append((25.0, 17.5))
    pts += sample_arc(29.5, 20.0, 2.5, 270, 360, 16)
    pts += sample_arc(29.5, 23.0, 2.5, 0, 90, 16)
    pts.append((25.0, 25.5))
    pts += sample_arc(29.5, 42.0, 4.5, 180, 90, 24)
    pts.append((34.0, 46.5))
    pts.append((34.0, 56.0))
    pts += sample_arc(29.5, 42.0, 14.0, 90, 180, 48)
    pts.append((15.5, 25.5))
    pts += sample_arc(11.0, 23.0, 2.5, 90, 180, 16)
    pts += sample_arc(11.0, 20.0, 2.5, 180, 270, 16)
    pts.append((15.5, 17.5))
    return pts


def play_polygon_64():
    """Exact polygon sampling of the Play <path> in assets/logo.svg (64x64 viewBox)."""
    pts = []
    pts += sample_quad((33.5, 30.5), (33.5, 26.8), (36.66, 28.72), 24)
    pts += sample_quad((54.15, 39.38), (57.5, 41.4), (54.15, 43.42), 24)
    pts.append((33.5, 56.0))
    return pts


def map_points(pts, scale, ox, oy):
    return [(x * scale + ox, y * scale + oy) for (x, y) in pts]


def render_app_icon(play_color, dark_bg=True):
    """Renders a 1024x1024 squircle app icon with ~19% safe-area padding."""
    out = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(out)

    k = S / 64.0
    bg_fill = (24, 24, 27, 255) if dark_bg else (255, 255, 255, 255)
    rim_fill = (48, 48, 54, 255) if dark_bg else (228, 228, 231, 255)
    t_fill = (255, 255, 255, 255) if dark_bg else (24, 24, 27, 255)

    # Squircle background with crisp 1px subtle rim
    d.rounded_rectangle([2 * k, 2 * k, 62 * k, 62 * k], radius=16 * k, fill=bg_fill, outline=rim_fill, width=max(1, int(1.2 * k)))

    # Place the 48x48 active glyph (x in [8,56], y in [8,56]) inside ~19% padding each side
    # Target glyph box inside squircle [2..62]: size = 38.4/64 -> scale = 0.80 * k, centered at (32*k, 32*k)
    scale = 0.78 * k
    ox = (32.0 - 32.0 * 0.78 + 0.6) * k
    oy = (32.0 - 32.0 * 0.78) * k

    d.polygon(map_points(t_polygon_64(), scale, ox, oy), fill=t_fill)
    d.polygon(map_points(play_polygon_64(), scale, ox, oy), fill=rgb(play_color))
    return out


def save_ico(img, path):
    img.resize((256, 256), Image.LANCZOS).save(
        path,
        sizes=[(16, 16), (20, 20), (24, 24), (32, 32), (40, 40), (48, 48), (64, 64), (128, 128), (256, 256)],
    )


def main():
    os.makedirs(OUT, exist_ok=True)
    # Default brand icon (dark squircle + white 't' + pure #FF0000 Play)
    default_icon = render_app_icon(DEFAULT_PLAY, dark_bg=True)
    default_icon.resize((256, 256), Image.LANCZOS).save(os.path.join(ROOT, "assets", "logo.png"))
    save_ico(default_icon, os.path.join(ROOT, "assets", "tinytube.ico"))
    print("wrote assets/logo.png & assets/tinytube.ico")

    for a in ACCENTS:
        # For the red accent (0xFF0033), use pure #FF0000 per logo.md
        play_col = DEFAULT_PLAY if a == 0xFF0033 else a
        img = render_app_icon(play_col, dark_bg=True)
        name = f"{a:06x}"
        img.resize((256, 256), Image.LANCZOS).save(os.path.join(OUT, name + ".png"))
        save_ico(img, os.path.join(OUT, name + ".ico"))
        print("wrote accent", name)


if __name__ == "__main__":
    main()
