"""The one-face model connected textures are drawn with on a moving structure (`rules/ct_faces.rs`, `UNIT_FACE`) and a
Copycat's material with: a square a block wide in x and y, facing south, that the port lays on each face and gives the
sheet's own sprite. The second one is for what is coloured and seen through."""


def unit_face(**more):
    return {
        **more,
        "textures": {"all": "minecraft:block/stone", "particle": "minecraft:block/stone"},
        "elements": [{
            "from": [0, 0, 0],
            "to": [16, 16, 0],
            "faces": {"south": {"uv": [0, 0, 16, 16], "texture": "#all", "tintindex": 0}},
        }],
    }


FILES = {
    "assets/create/models/block/unit_face.json": unit_face(),
    "assets/create/models/block/unit_face_translucent.json": unit_face(render_type="minecraft:translucent"),
}
