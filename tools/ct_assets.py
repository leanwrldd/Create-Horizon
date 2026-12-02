"""Copy Create's connected-texture sheets from the player's own jar into the staged package.

A block drawn with Create's connected textures (the Item Vault, `mod/src/machines/item_vault.rs`) shows on each face one
tile of a larger sheet (`assets/create/textures/block/vault/vault_<face>_medium.png` and `_large.png`), picked by
`mod/src/kinetics/src/rules/connected_textures.rs`. No model names these sheets, so the content build doesn't import them:
they are copied here, at staging, and are never committed (Create's art). The blocks atlas lists every
`textures/block/**` file, so a staged sheet is a sprite (`create:block/vault/vault_top_medium`) a block entity can draw.

`SHEETS` must be the rules' `SHEETS` (`tools/test_ct_assets.py` checks it).
"""

from zipfile import ZipFile

SHEETS = (
    "create:block/vault/vault_top_medium",
    "create:block/vault/vault_top_large",
    "create:block/vault/vault_front_medium",
    "create:block/vault/vault_front_large",
    "create:block/vault/vault_side_medium",
    "create:block/vault/vault_side_large",
    "create:block/vault/vault_bottom_medium",
    "create:block/vault/vault_bottom_large",
)


def texture_path(sprite):
    """`create:block/x` -> `assets/create/textures/block/x.png`."""
    namespace, path = sprite.split(":", 1)
    return f"assets/{namespace}/textures/{path}.png"


def import_ct(jar: ZipFile, dest):
    """Writes each sheet to its place under `dest`; returns the sprites copied."""
    copied = []
    for sprite in SHEETS:
        name = texture_path(sprite)
        out = dest / name
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(jar.read(name))
        copied.append(sprite)
    return copied
