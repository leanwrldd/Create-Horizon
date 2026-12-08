"""Draw the registry icon: a brass cogwheel on a shaft, our own drawing (no Create art).

    python tools/make_icon.py [out.png]      (default: target/registry/icons/create.png)
"""
import math
import sys
from pathlib import Path

from PIL import Image, ImageDraw

SIZE = 256
SCALE = 4  # drawn large, then scaled down for smooth edges
ROOT = Path(__file__).resolve().parent.parent


def gear(cx, cy, outer, inner, teeth, phase=0.0):
    """The outline of a cog with `teeth` flat-topped teeth."""
    points = []
    step = 2 * math.pi / teeth
    for i in range(teeth):
        a = phase + i * step
        for frac, radius in ((-0.30, inner), (-0.18, outer), (0.18, outer), (0.30, inner)):
            angle = a + frac * step
            points.append((cx + radius * math.cos(angle), cy + radius * math.sin(angle)))
    return points


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "target" / "registry" / "icons" / "create.png"
    n = SIZE * SCALE
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    s = lambda v: v * SCALE  # noqa: E731

    # Rounded dark tile.
    d.rounded_rectangle((0, 0, n - 1, n - 1), radius=s(44), fill=(38, 34, 31, 255))
    # The shaft behind the cog, corner to corner.
    d.line((s(36), s(220), s(220), s(36)), fill=(120, 120, 124, 255), width=s(30))
    d.line((s(36), s(220), s(220), s(36)), fill=(160, 160, 165, 255), width=s(14))

    cx = cy = n / 2
    # Cog: dark rim, brass body, a lighter face, the hub.
    d.polygon(gear(cx, cy, s(104), s(82), 12, math.pi / 12), fill=(92, 60, 24, 255))
    d.polygon(gear(cx, cy, s(96), s(76), 12, math.pi / 12), fill=(201, 146, 62, 255))
    d.ellipse((cx - s(62), cy - s(62), cx + s(62), cy + s(62)), fill=(226, 178, 92, 255))
    d.ellipse((cx - s(40), cy - s(40), cx + s(40), cy + s(40)), fill=(150, 100, 40, 255))
    d.ellipse((cx - s(26), cy - s(26), cx + s(26), cy + s(26)), fill=(70, 70, 74, 255))
    # The shaft's square end through the hub.
    d.regular_polygon((cx, cy, s(15)), 4, rotation=45, fill=(170, 170, 176, 255))

    out.parent.mkdir(parents=True, exist_ok=True)
    img.resize((SIZE, SIZE), Image.LANCZOS).save(out, optimize=True)
    print(f"{out}: {out.stat().st_size} bytes")


if __name__ == "__main__":
    main()
