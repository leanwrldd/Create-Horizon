//! `ItemCopyingRecipe`: a written Clipboard, filter or Schedule and blank ones in the crafting grid make copies of it. The
//! rule is `create_kinetics::rules::item_copying`; the recipe itself is `crafting/curiosities/item_copying`.

use mod_api::{CraftingGrid, CraftingRecipeCodec, CraftingRecipeKind};

use create_kinetics::rules::item_copying::{self as rules, Cell};

use crate::compat::Hooks;

struct ItemCopying;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(ItemCopying)
}

impl Hooks for ItemCopying {}

struct Kind {
    items: [mod_api::ItemKey; rules::COPIED.len()],
}

/// Item keys are issued at registration only.
pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    let items = rules::COPIED.map(|(id, _)| r.item_key(id));
    r.register_crafting_recipe_serializer(rules::ID, Kind { items });
}

impl Kind {
    fn cell(&self, stack: Option<&mod_api::ItemStack>) -> Cell {
        let Some(stack) = stack else { return Cell::Empty };
        let Some(item) = self.items.iter().position(|key| *key == stack.item()) else { return Cell::Other };
        let written = stack.components().is_some_and(|patch| patch.as_nbt().contains_key(&rules::COPIED[item].1.into()));
        Cell::Copied { item, written }
    }

    fn copy(&self, grid: &CraftingGrid) -> Option<(usize, u32)> {
        let cells: Vec<Cell> = grid.cells.iter().map(|cell| self.cell(cell.as_ref())).collect();
        rules::copy(&cells)
    }
}

impl CraftingRecipeKind for Kind {
    /// The recipe has nothing to say.
    type Value = u8;

    fn codec(&self) -> Option<CraftingRecipeCodec<u8>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _: &str) -> Result<u8, String> {
        Ok(0)
    }

    fn write(&self, _: &u8) -> Result<String, String> {
        Ok(r#"{"category":"misc"}"#.to_owned())
    }

    fn matches(&self, _: &u8, grid: CraftingGrid) -> bool {
        self.copy(&grid).is_some()
    }

    fn assemble(&self, _: &u8, grid: CraftingGrid) -> Option<mod_api::ItemStack> {
        let (source, count) = self.copy(&grid)?;
        let mut copies = grid.cells.get(source)?.clone()?;
        copies.set_count(count).ok()?;
        if let Some(patch) = copies.components() {
            let mut patch = patch.as_nbt().clone();
            for id in rules::NOT_COPIED {
                patch.remove(&id.into());
            }
            copies.set_components(patch).ok()?;
        }
        Some(copies)
    }
}
