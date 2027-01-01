//! The keys of `AllKeys` the port uses, listed under the mod's name on Options > Controls and bound anew there. Their names
//! are Create's own (`create.keyinfo.*`, from the player's jar).

use crate::compat::{Hooks, Host, MOD_ID};

/// `AllKeys.TOOL_MENU`: the Schematic's tool belt.
pub(super) const TOOLMENU: &str = "toolmenu";
/// `AllKeys.TOOLBELT`: the Toolbox's menu.
pub(super) const TOOLBELT: &str = "toolbelt";
/// `AllKeys.ROTATE_MENU`: the Wrench's menu; bound to nothing until the player does.
pub(super) const ROTATE_MENU: &str = "rotate_menu";
/// `AllKeys.ctrlDown()`.
pub(super) const CTRL: &str = "ctrl_modifier";

const DEFAULTS: [(&str, &str); 4] = [
    (TOOLMENU, "key.keyboard.left.alt"),
    (TOOLBELT, "key.keyboard.left.alt"),
    (ROTATE_MENU, "key.keyboard.unknown"),
    (CTRL, "key.keyboard.left.control"),
];

struct Keys;

impl Hooks for Keys {}

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(Keys)
}

pub(crate) fn register(r: &mut dyn mod_api::Registrar) {
    for (id, key) in DEFAULTS {
        r.register_key_mapping(mod_api::KeyRegistration::new(id, key).label(&format!("create.keyinfo.{id}")));
    }
}

/// Whether the key `id` is bound to is held, a screen open or not (`KeyMapping.isDown` is false behind a screen).
pub(super) fn held(client: &dyn mod_api::ClientHost, id: &str) -> bool {
    if client.is_down(MOD_ID, id) {
        return true;
    }
    client.mod_key(MOD_ID, id).is_some_and(|(key, with)| {
        client.is_key_down(&key) && client.modifiers().bits & with.bits == with.bits
    })
}

/// [`held`] for a module on the old host; nothing is held on a server.
pub(super) fn held_on(host: &dyn Host, id: &str) -> bool {
    host.new_client().is_some_and(|client| held(client, id))
}

/// The name of the key `id` is bound to, as Controls shows it.
pub(super) fn name(client: &dyn mod_api::ClientHost, id: &str) -> String {
    let Some((key, _)) = client.mod_key(MOD_ID, id) else { return String::new() };
    client.translate(&key).unwrap_or_else(|| key.trim_start_matches("key.keyboard.").replace('.', " "))
}
