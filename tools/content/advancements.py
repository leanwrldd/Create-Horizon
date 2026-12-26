"""Create's advancements (`AllAdvancements`). A machine or an act awards most of them through the code
(`machines/advancements.rs`), so their one criterion is `impossible`; the rest are won by holding an item. Titles and
descriptions are in Create's own language file, which the player's Create jar brings."""

# id, parent, icon, kind, what to hold. Kinds are `CreateAdvancement.TaskType`: (frame, toast, told in chat, hidden).
KINDS = {
    "silent": ("task", False, False, False),
    "plain": ("task", True, False, False),
    "announced": ("task", True, True, False),
    "goal": ("goal", True, True, False),
    "hidden": ("goal", True, True, True),
}

ADVANCEMENTS = [
    ("root", "", "brass_hand", "silent", ["anything"]),
    ("andesite_alloy", "root", "andesite_alloy", "plain", ["andesite_alloy"]),
    ("andesite_casing", "andesite_alloy", "andesite_casing", "announced", []),
    ("mechanical_press", "andesite_casing", "mechanical_press", "announced", []),
    ("encased_fan", "mechanical_press", "encased_fan", "plain", []),
    ("fan_processing", "encased_fan", "propeller", "plain", []),
    ("saw_processing", "fan_processing", "mechanical_saw", "plain", []),
    ("compacting", "saw_processing", "minecraft:iron_block", "plain", []),
    ("belt", "compacting", "belt_connector", "plain", []),
    ("funnel", "belt", "andesite_funnel", "plain", []),
    ("chute", "funnel", "chute", "plain", []),
    ("mechanical_mixer", "chute", "mechanical_mixer", "plain", []),
    ("belt_funnel_kiss", "mechanical_mixer", "brass_funnel", "hidden", []),
    ("burner", "mechanical_mixer", "blaze_burner", "plain", ["blaze_burner"]),
    ("copper", "burner", "minecraft:copper_ingot", "silent", ["minecraft:copper_ingot"]),
    ("copper_casing", "copper", "copper_casing", "plain", []),
    ("spout", "copper_casing", "spout", "plain", []),
    ("drain", "spout", "item_drain", "plain", []),
    ("steam_engine", "drain", "steam_engine", "plain", []),
    ("steam_whistle", "steam_engine", "steam_whistle", "plain", []),
    ("backtank", "steam_whistle", "copper_backtank", "plain", []),
    ("chained_drain", "backtank", "item_drain", "hidden", []),
    ("cross_streams", "backtank", "minecraft:cobblestone", "hidden", []),
    ("diving_suit", "backtank", "copper_diving_helmet", "plain", []),
    ("brass", "diving_suit", "brass_ingot", "plain", ["brass_ingot"]),
    ("brass_casing", "brass", "brass_casing", "announced", []),
    ("rose_quartz", "brass_casing", "polished_rose_quartz", "plain", ["polished_rose_quartz"]),
    ("deployer", "rose_quartz", "deployer", "plain", []),
    ("precision_mechanism", "deployer", "precision_mechanism", "announced", ["precision_mechanism"]),
    ("speed_controller", "precision_mechanism", "rotation_speed_controller", "plain", []),
    ("mechanical_arm", "speed_controller", "mechanical_arm", "announced", []),
    ("mechanical_crafter", "mechanical_arm", "mechanical_crafter", "plain", []),
    ("crafter_lazy_000", "mechanical_crafter", "mechanical_crafter", "hidden", []),
    ("crushing_wheel", "mechanical_crafter", "crushing_wheel", "announced", []),
    ("sturdy_sheet", "crushing_wheel", "sturdy_sheet", "plain", ["sturdy_sheet"]),
    ("track_0", "sturdy_sheet", "track", "plain", ["#tracks"]),
    ("train_whistle", "track_0", "steam_whistle", "plain", []),
    ("train_portal", "train_whistle", "minecraft:amethyst_block", "announced", []),
    ("track_crafting_factory", "sturdy_sheet", "mechanical_press", "goal", []),
    ("long_train", "track_crafting_factory", "minecraft:minecart", "goal", []),
    ("long_travel", "long_train", "green_seat", "goal", []),
    ("train_casing_00", "sturdy_sheet", "railway_casing", "plain", []),
    ("train", "train_casing_00", "track_station", "announced", []),
    ("conductor", "train", "schedule", "plain", []),
    ("track_signal", "conductor", "track_signal", "plain", []),
    ("display_board_0", "track_signal", "display_board", "announced", []),
    ("red_signal", "track_signal", "track_signal", "hidden", []),
    ("train_crash", "track_signal", "incomplete_track", "hidden", []),
    ("train_crash_backwards", "track_signal", "incomplete_track", "hidden", []),
    ("train_roadkill", "track_signal", "minecraft:diamond_sword", "hidden", []),
    ("extendo_grip_dual", "mechanical_crafter", "extendo_grip", "hidden", []),
    ("fist_bump", "mechanical_crafter", "deployer", "hidden", []),
    ("musical_arm", "mechanical_crafter", "minecraft:jukebox", "hidden", []),
    ("crusher_maxed_0000", "brass", "crushing_wheel", "goal", []),
    ("arm_many_targets", "crusher_maxed_0000", "mechanical_arm", "goal", []),
    ("potato_cannon_collide", "arm_many_targets", "minecraft:carrot", "goal", []),
    ("self_deploying", "potato_cannon_collide", "minecraft:rail", "goal", []),
    ("haunted_bell", "brass", "haunted_bell", "announced", []),
    ("clockwork_bearing", "haunted_bell", "clockwork_bearing", "announced", []),
    ("display_link", "clockwork_bearing", "display_link", "plain", []),
    ("potato_cannon", "display_link", "potato_cannon", "announced", []),
    ("extendo_grip", "potato_cannon", "extendo_grip", "plain", []),
    ("linked_controller", "extendo_grip", "linked_controller", "plain", []),
    ("arm_blaze_burner", "linked_controller", "blaze_burner", "plain", []),
    ("pipe_organ", "backtank", "steam_whistle", "hidden", []),
    ("hose_pulley_lava", "copper", "hose_pulley", "goal", []),
    ("steam_engine_maxed", "hose_pulley_lava", "steam_engine", "goal", []),
    ("foods", "steam_engine_maxed", "chocolate_glazed_berries", "goal", []),
    ("diving_suit_lava", "foods", "netherite_diving_helmet", "goal", []),
    ("mechanical_pump_0", "copper", "mechanical_pump", "plain", []),
    ("glass_pipe", "mechanical_pump_0", "fluid_pipe", "plain", []),
    ("water_supply", "glass_pipe", "minecraft:water_bucket", "plain", []),
    ("hose_pulley", "water_supply", "hose_pulley", "plain", []),
    ("chocolate_bucket", "hose_pulley", "chocolate_bucket", "plain", ["chocolate_bucket"]),
    ("honey_drain", "chocolate_bucket", "minecraft:beehive", "plain", []),
    ("cardboard", "mechanical_mixer", "cardboard", "plain", ["cardboard"]),
    ("packager", "cardboard", "packager", "plain", []),
    ("stock_ticker", "packager", "stock_ticker", "announced", []),
    ("frogport", "stock_ticker", "package_frogport", "announced", []),
    ("table_cloth_shop", "frogport", "red_table_cloth", "announced", []),
    ("factory_gauge", "table_cloth_shop", "factory_gauge", "announced", []),
    ("cardboard_armor", "factory_gauge", "cardboard_chestplate", "plain", []),
    ("cardboard_armor_trim", "cardboard_armor", "cardboard_chestplate", "hidden", []),
    ("package_chute_throw", "cardboard_armor", "cardboard_package_12x12", "hidden", []),
    ("hand_crank_000", "mechanical_mixer", "hand_crank", "hidden", []),
    ("lava_wheel_00000", "mechanical_mixer", "water_wheel", "hidden", []),
    ("stressometer_maxed", "mechanical_mixer", "stressometer", "hidden", []),
    ("water_wheel", "andesite_alloy", "water_wheel", "plain", []),
    ("windmill", "water_wheel", "sail_frame", "plain", []),
    ("shifting_gears", "windmill", "cogwheel", "plain", []),
    ("millstone", "shifting_gears", "millstone", "plain", []),
    ("super_glue", "millstone", "super_glue", "plain", []),
    ("contraption_actors", "super_glue", "mechanical_harvester", "plain", []),
    ("portable_storage_interface", "contraption_actors", "portable_storage_interface", "plain", []),
    ("wrench_goggles", "portable_storage_interface", "wrench", "plain", ["wrench", "goggles"]),
    ("stressometer", "wrench_goggles", "stressometer", "plain", []),
    ("cuckoo_clock", "stressometer", "cuckoo_clock", "announced", []),
    ("windmill_maxed", "andesite_alloy", "white_sail", "goal", []),
    ("ejector_maxed", "windmill_maxed", "weighted_ejector", "goal", []),
    ("pulley_maxed", "ejector_maxed", "rope_pulley", "goal", []),
    ("cart_pickup", "pulley_maxed", "chest_minecart_contraption", "goal", []),
    ("anvil_plough", "cart_pickup", "minecraft:chipped_anvil", "goal", []),
]


def full(name):
    if name.startswith("#"):
        return "#" + full(name[1:])
    return name if ":" in name else f"create:{name}"


def advancement(name, parent, icon, kind, hold):
    frame, toast, chat, hidden = KINDS[kind]
    display = {
        "icon": {"id": full(icon)},
        "title": {"translate": f"advancement.create.{name}"},
        "description": {"translate": f"advancement.create.{name}.desc", "color": "#DBA213"},
        "frame": frame, "show_toast": toast, "announce_to_chat": chat, "hidden": hidden,
    }
    if name == "root":
        display["background"] = "create:gui/advancements"
    if name == "cardboard_armor_trim":
        display["icon"]["components"] = {"minecraft:trim": {"material": "minecraft:diamond", "pattern": "minecraft:sentry"}}
    criteria = {"0": {"trigger": "minecraft:impossible"}}
    if hold == ["anything"]:
        criteria = {"0": {"trigger": "minecraft:inventory_changed"}}
    elif hold:
        criteria = {str(i): {"trigger": "minecraft:inventory_changed", "conditions": {"items": [{"items": full(item)}]}}
                    for i, item in enumerate(hold)}
    out = {"display": display, "criteria": criteria, "requirements": [[key] for key in criteria]}
    if parent:
        out["parent"] = full(parent)
    return out


FILES = {f"data/create/advancement/{row[0]}.json": advancement(*row) for row in ADVANCEMENTS}
