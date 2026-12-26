"""The flat models value boxes are drawn with (`mod/src/kinetics/src/rules/value_box_face.rs`).

Horizon draws no textured quads in the world, only copies of models, so each icon of Create's `icons` sheet and each glyph
of the game's font that a box can show is a model of one flat square. They name the sheets, which come from the player's
own Create jar and game: nothing of either is copied here. The square is one block wide, reads along +x and +y (a box's
own frame is turned over, as a font's is) and has both faces, since a box can be looked at from behind.
"""

# `AllIcons` cells `(column, row)`: the two outlines, then the options (`icon_of` in the rule file).
OUTLINES = [(2, 8), (3, 8)]
OPTIONS = (
    [(c, 3) for c in range(4, 11)]  # Brass Tunnel
    + [(4, 4), (5, 4), (6, 4)]  # Mechanical Arm
    + [(12, 1), (13, 1), (14, 1)]  # Cart Assembler
    + [(9, 4), (10, 4), (11, 4)]  # Mechanical Roller
    + [(3, 1), (4, 5)]  # Windmill Bearing, Steam Engine
    + [(5, 5), (6, 5), (7, 5)]  # Clockwork Bearing
    + [(c, 1) for c in range(6, 12)]  # the bearing's, piston's and pulley's movement modes
)
# Each glyph with its cell in `font/ascii.png` (16 by 16 cells); the degree sign isn't at its own code there.
GLYPHS = {c: (ord(c) % 16, ord(c) // 16) for c in "0123456789*-tsm/?"} | {"\u00b0": (8, 15)}


def flat(texture, cell):
    c, r = cell
    return {
        "ambientocclusion": False,
        "textures": {"sheet": texture, "particle": texture},
        "elements": [{
            "from": [0, 0, 0],
            "to": [16, 16, 0],
            "shade": False,
            # Turned over: the picture's top is at y 0.
            "faces": {
                "south": {"uv": [c, r + 1, c + 1, r], "texture": "#sheet"},
                "north": {"uv": [c + 1, r + 1, c, r], "texture": "#sheet"},
            },
        }],
    }


# The marks of a Factory Gauge's box, which the game writes in its other fonts: drawn here, pixels per row from the glyph's top,
# `size` of them to the eight of a cell.
DRAWN = {
    "\u25a4": (16, 6, ["1111111", "1.....1", "1111111", "1.....1", "1111111", "1.....1", "1111111"]),
    "\u23f6": (16, 6, [".....1", "....111", "...11111", "..1111111", ".111111111", "11111111111"]),
    "\u221e": (8, 2, [".11.11.", "1..1..1", "1..1..1", ".11.11."]),
}


def drawn(size, top, rows):
    """The runs of `rows` as squares of the font sheet's full block."""
    texel = 16 / size
    white = {"uv": [11.25, 13.25, 11.75, 13.75], "texture": "#sheet"}
    elements = []
    for y, row in enumerate(rows, top):
        x = 0
        while x < len(row):
            end = x
            while end < len(row) and row[end] == "1":
                end += 1
            if end > x:
                elements.append({
                    "from": [x * texel, y * texel, 0],
                    "to": [end * texel, (y + 1) * texel, 0],
                    "shade": False,
                    "faces": {"south": white, "north": white},
                })
            x = end + 1
    texture = "minecraft:font/ascii"
    return {"ambientocclusion": False, "textures": {"sheet": texture, "particle": texture}, "elements": elements}


FILES = {
    f"assets/create/models/block/value_box/icon_{c}_{r}.json": flat("create:gui/icons", (c, r))
    for c, r in OUTLINES + OPTIONS
} | {
    f"assets/create/models/block/value_box/glyph_{ord(g):x}.json": flat("minecraft:font/ascii", cell)
    for g, cell in GLYPHS.items()
} | {
    f"assets/create/models/block/value_box/glyph_{ord(g):x}.json": drawn(*look)
    for g, look in DRAWN.items()
}
