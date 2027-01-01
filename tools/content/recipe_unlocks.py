"""What puts Create's recipes into the recipe book: one advancement per recipe (`data/create/advancement/recipes/`), won by
holding an ingredient, as Create's own data has them. `tools/recipe_unlocks.json` lists them by the book's category and by
"<criterion> <item or tag>". Left out are the 43 whose recipe needs another mod. The Toolbox's dyeing has none, as in Create,
where it is a special recipe the book never shows.

The game's condition names the recipe under `recipes`; Create's 1.21.1 files say `recipe`."""
import json
from pathlib import Path

UNLOCKS = json.loads((Path(__file__).resolve().parents[1] / "recipe_unlocks.json").read_text(encoding="utf-8"))


def unlock(recipe, criterion, item):
    return {
        "parent": "minecraft:recipes/root",
        "criteria": {
            criterion: {"trigger": "minecraft:inventory_changed", "conditions": {"items": [{"items": item}]}},
            "has_the_recipe": {"trigger": "minecraft:recipe_unlocked", "conditions": {"recipes": f"create:{recipe}"}},
        },
        "requirements": [["has_the_recipe", criterion]],
        "rewards": {"recipes": [f"create:{recipe}"]},
    }


FILES = {
    f"data/create/advancement/recipes/{category}/{recipe}.json": unlock(recipe, *held.split(" "))
    for category, groups in UNLOCKS.items() for held, recipes in groups.items() for recipe in recipes
}
