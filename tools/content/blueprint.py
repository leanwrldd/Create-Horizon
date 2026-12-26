"""The Crafting Blueprint: `create:crafting_blueprint` (a block here, an entity in Create).

Create `mc1.21.1/dev` at 4148fd8: `AllItems.CRAFTING_BLUEPRINT` (`BlueprintItem`, places a
`BlueprintEntity`), `recipe/crafting/appliances/crafting_blueprint`. Horizon has no mod entity type,
so thin one-block plates with block entities stand in, one for each cell (see
`mod/src/kinetics/src/rules/blueprint.rs` for the differences). `mod/src/machines/blueprint.rs` draws Create's own
models; the model here, with Create's item texture read from the jar, is only what its breaking looks like.
"""
from gen_content import block, facing_shapes

PLATE = facing_shapes([[0, 0, 0, 1, 1 / 16, 1]])["values"]


def _shapes():
    values = {}
    for facing in ("north", "south", "west", "east"):
        values[f"floor,{facing}"] = PLATE["up"]
        values[f"ceiling,{facing}"] = PLATE["down"]
        values[f"wall,{facing}"] = PLATE[facing]
    return {"properties": ["face", "facing"], "values": values, "default": values["floor,north"]}


# `Properties.of()`-like: a hanging picture breaks at once.
_plain = {"hardness": 0.0, "explosion_resistance": 0.0, "requires_tool": False,
          "sounds": "minecraft:oak_planks"}
_plate = block(
    {"face": {"type": "enum", "values": ["floor", "wall", "ceiling"]},
     "facing": {"type": "enum", "values": ["north", "south", "west", "east"]}},
    {"face": "floor", "facing": "north"}, _plain, 0, _shapes(), render_shape="ENTITYBLOCK_ANIMATED")
_plate["collision_shapes"] = {"default": []}

BLOCKS = {"crafting_blueprint": _plate}

# The same turns as the Placard's blockstate file: x for the face, y for the facing.
_TURNS = {"floor": 0, "wall": 90, "ceiling": 180}
_YAW = {"floor": {"north": 0, "east": 90, "south": 180, "west": 270},
        "ceiling": {"north": 180, "east": 270, "south": 0, "west": 90},
        "wall": {"north": 0, "east": 90, "south": 180, "west": 270}}
BLOCKSTATES = {"crafting_blueprint": {"variants": {
    f"face={face},facing={facing}": {"model": "create:block/crafting_blueprint",
                                     **({"x": _TURNS[face]} if _TURNS[face] else {}),
                                     **({"y": _YAW[face][facing]} if _YAW[face][facing] else {})}
    for face in _TURNS for facing in ("north", "south", "west", "east")}}}

FILES = {
    "assets/create/models/block/crafting_blueprint.json": {
        "textures": {"0": "create:item/crafting_blueprint", "particle": "create:item/crafting_blueprint"},
        "elements": [{
            "from": [0, 0, 0], "to": [16, 1, 16],
            "faces": {"up": {"uv": [0, 0, 16, 16], "texture": "#0"},
                      "down": {"uv": [0, 0, 16, 16], "texture": "#0"},
                      "north": {"uv": [0, 0, 16, 1], "texture": "#0"},
                      "south": {"uv": [0, 0, 16, 1], "texture": "#0"},
                      "west": {"uv": [0, 0, 16, 1], "texture": "#0"},
                      "east": {"uv": [0, 0, 16, 1], "texture": "#0"}},
        }],
    },
    # `AllMenuTypes.CRAFTING_BLUEPRINT`: the grid, the result and the second item (`mod/src/machines/blueprint_screen.rs`).
    "data/create/horizon/menu/crafting_blueprint.json": {"slots": 11, "data_slots": 0},
}

NAMES = {"block.create.crafting_blueprint": "Crafting Blueprint"}

RECIPES = {
    "crafting/appliances/crafting_blueprint": {
        "type": "minecraft:crafting_shapeless", "category": "misc",
        "ingredients": ["minecraft:painting", "minecraft:crafting_table"],
        "result": {"id": "create:crafting_blueprint"},
    },
}

TAB = ["crafting_blueprint"]
