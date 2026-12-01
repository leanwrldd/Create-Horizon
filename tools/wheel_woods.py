"""The woods a Water Wheel can be made of (`WaterWheelRenderer.generateModel`): the sprites Create swaps the oak template for.

`mod/src/kinetics/src/rules/wheel_material.rs` lists the same woods (`tools/test_ponder.py` checks it): the content build writes one
model of each wheel for every wood but spruce, whose sprites the wheel's own models already name.
"""

# (wood, planks sprite, log sprite, log top sprite): the nether woods have stems, bamboo a block.
WHEEL_WOODS = [
    (wood, f"block/{wood}_planks", f"block/{wood}_log", f"block/{wood}_log_top")
    for wood in ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak"]
] + [
    ("bamboo", "block/bamboo_planks", "block/bamboo_block", "block/bamboo_block_top"),
    ("crimson", "block/crimson_planks", "block/crimson_stem", "block/crimson_stem_top"),
    ("warped", "block/warped_planks", "block/warped_stem", "block/warped_stem_top"),
]


def textures(wood, large):
    """The `textures` a wheel model of this wood names: the small wheel has no `log_top`."""
    _, planks, log, top = next(row for row in WHEEL_WOODS if row[0] == wood)
    return {"log": log, "planks": planks, **({"log_top": top} if large else {})}
