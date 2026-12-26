"""The faces of Create's outlines (module `outliner`): one model for each texture (`AllSpecialTextures`), a flat square of a
block that `rules/outliner.rs` turns and tints. The models are this mod's own and only name Create's pictures, which the game
reads from the player's Create.
"""

TEXTURES = {"glue": "glue", "checkered": "checkerboard", "highlight_checkered": "highlighted_checkerboard"}

FILES = {
    f"assets/create/models/block/outline/{name}.json": {
        "ambientocclusion": False,
        "textures": {"0": f"create:special/{picture}", "particle": "#0"},
        "elements": [{"from": [0, 0, 0], "to": [16, 0, 16], "shade": False,
                      "faces": {face: {"uv": [0, 0, 16, 16], "texture": "#0"} for face in ("up", "down")}}],
    }
    for name, picture in TEXTURES.items()
}
