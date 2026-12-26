"""The one-face model connected textures are drawn with on a moving structure (`rules/ct_faces.rs`, `UNIT_FACE`): a
square a block wide in x and y, facing south, that the port lays on each face and gives the sheet's own sprite."""

FILES = {
    "assets/create/models/block/unit_face.json": {
        "textures": {"all": "minecraft:block/stone", "particle": "minecraft:block/stone"},
        "elements": [{
            "from": [0, 0, 0],
            "to": [16, 16, 0],
            "faces": {"south": {"uv": [0, 0, 16, 16], "texture": "#all"}},
        }],
    },
}
