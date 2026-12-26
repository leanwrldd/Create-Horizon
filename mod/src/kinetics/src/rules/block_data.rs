//! The data of a block a schematic prints or a structure sets down: what of it a printed block keeps
//! (`BlockHelper.prepareBlockEntityData`: `PartialSafeNBT.writeSafe` and the behaviours whose `isSafeNBT` is true), what it adds to
//! the block's cost (`ItemRequirement.of(state, be)`), and where the positions and sides in it go when the block is turned or
//! mirrored (`TransformableBlockEntity.transform`). No game types.
//!
//! Known differences from Create, for the README:
//! - What is kept is named here key by key. A block of `create:safe_nbt` (levers, pistons, bearings, gearshifts...) keeps its settings
//!   and not the rest of its data, so nothing that was running or assembled is copied.
//! - A Chain Conveyor's chains are printed and cost chains, half at each end (Create has that written and turned off).
//! - A Brass Tunnel's filters turn with it (Create leaves them on the old sides), and a tank turned keeps its windows setting.
//! - A clipboard is printed with its text for any clipboard, and a banner without its patterns.

use std::collections::BTreeMap;

use crate::rules::chain_conveyor::chain_cost;
use crate::rules::contraption::State;
use crate::rules::schematic_nbt::Nbt;
use crate::rules::schematic_structure::Pos;
use crate::rules::trains::bezier::BezierConnection;
use crate::rules::trains::track_shape::TrackShape;
use crate::{Axis, Dir};

/// The settings many blocks have: filters, value boxes, link frequencies, brackets, the logistics network.
const COMMON: [&str; 9] = [
    "Filter",
    "FilterAmount",
    "UpTo",
    "Filters",
    "ScrollValue",
    "FrequencyFirst",
    "FrequencyLast",
    "Bracket",
    "Freq",
];

/// The rest of what a track target keeps. Its `Id` stays behind: the new block is another station (`transform` gives it a new one).
const TARGET: [&str; 6] = ["TargetTrack", "Ortho", "TargetDirection", "RotatedAxis", "PrevAxis", "Bezier"];

/// `FactoryPanelBehaviour.writeSafe`.
const PANEL: [&str; 4] = ["Filter", "UpTo", "FilterAmount", "RecipeAddress"];
const PANELS: [&str; 4] = ["top_left", "top_right", "bottom_left", "bottom_right"];

/// Create's Iron Chain (`Items.CHAIN`).
const CHAIN: &str = "minecraft:iron_chain";

fn own_keys(path: &str) -> &'static [&'static str] {
    match path {
        "analog_lever" => &["State"],
        "belt" => &["Casing"],
        "placard" => &["Item"],
        "clipboard" => &["Content"],
        "creative_motor" => &["GeneratedSpeed"],
        "sequenced_gearshift" => &["Instructions"],
        "fluid_tank" => &["Window"],
        "creative_fluid_tank" => &["Window", "TankContent"],
        "chain_conveyor" => &["Connections"],
        "mechanical_crafter" => &["ConnectedInput"],
        "deployer" => &["Mode"],
        "mechanical_arm" => &["InteractionPoints"],
        "water_wheel" | "large_water_wheel" => &["Material"],
        "weighted_ejector" => &["HorizontalDistance", "VerticalDistance"],
        "stockpile_switch" => &["OnAboveAmount", "OffBelowAmount", "Inverted", "InStacks"],
        "redstone_requester" => &["AllowPartial", "EncodedAddress", "EncodedRequest"],
        "display_link" => &["TargetOffset", "TargetLine", "Source"],
        "lectern_controller" => &["ControllerData"],
        "track" => &["Connections", "Smoothing"],
        "track_station" | "track_signal" | "track_observer" => &TARGET,
        _ if path.starts_with("copycat_") => &["Material", "Item"],
        _ if path.ends_with("table_cloth") => &["Facing"],
        _ => &[],
    }
}

fn is_sign(state: &State) -> bool {
    state.name.starts_with("minecraft:") && state.path().ends_with("_sign")
}

/// `BlockHelper.prepareBlockEntityData`: the saved data of a block entity that is safe to copy, or none.
pub fn safe(state: &State, nbt: &Nbt) -> Option<Nbt> {
    if is_sign(state) {
        let mut data = nbt.clone();
        for key in ["x", "y", "z"] {
            data.remove(key);
        }
        return Some(data);
    }
    let path = state.name.strip_prefix("create:")?;
    let mut data = Nbt::compound();
    let mut any = false;
    let mut keep = |key: &str, value: Nbt| {
        data.put(key, value);
        any = true;
    };
    if path == "factory_gauge" {
        for slot in PANELS {
            let Some(panel) = nbt.get(slot).filter(|panel| panel.get("Freq").is_some()) else { continue };
            let mut kept = Nbt::compound();
            for key in PANEL.into_iter().chain(["Freq"]) {
                if let Some(value) = panel.get(key) {
                    kept.put(key, value.clone());
                }
            }
            kept.put("PromiseClearingInterval", Nbt::Int(-1));
            kept.put("RecipeOutput", Nbt::Int(1));
            keep(slot, kept);
        }
        return any.then_some(data);
    }
    // Only a tank's controller has a tank's settings.
    let part = path.ends_with("fluid_tank") && nbt.get("Controller").is_some();
    for key in COMMON.iter().chain(own_keys(path)) {
        if part {
            break;
        }
        if let Some(value) = nbt.get(key) {
            let mut value = value.clone();
            // `ItemStack` without its components.
            if *key == "Item" && path.starts_with("copycat_") {
                value.remove("components");
            }
            if *key == "Casing" {
                value = Nbt::Int(belt_casing(nbt));
            }
            keep(key, value);
        }
    }
    any.then_some(data)
}

/// `BeltBlockEntity.CasingType` in a belt block's data, by its place in the enum (Create saves its name).
pub fn belt_casing(nbt: &Nbt) -> i32 {
    match nbt.get("Casing") {
        Some(Nbt::String(name)) => ["NONE", "ANDESITE", "BRASS"].iter().position(|n| n == name).unwrap_or(0) as i32,
        Some(casing) => casing.as_int().filter(|kind| (0..3).contains(kind)).unwrap_or(0),
        None => 0,
    }
}

/// `FilteringBehaviour.getRequiredItems`: a filter item set in a filter slot is consumed.
fn filter_cost(filter: Option<&Nbt>, out: &mut Vec<(String, u32)>) {
    if let Some(id) = filter.and_then(|filter| filter.get("id")).and_then(Nbt::as_str)
        && matches!(id, "create:filter" | "create:attribute_filter" | "create:package_filter")
    {
        out.push((id.to_owned(), 1));
    }
}

fn stack_cost(stack: Option<&Nbt>, out: &mut Vec<(String, u32)>) {
    let Some(id) = stack.and_then(|stack| stack.get("id")).and_then(Nbt::as_str) else { return };
    let count = stack.and_then(|stack| stack.get("count")).and_then(Nbt::as_int).unwrap_or(1);
    if id != "minecraft:air" && count > 0 {
        out.push((id.to_owned(), count as u32));
    }
}

/// What a block's data adds to the items the block itself costs.
pub fn cost(state: &State, nbt: &Nbt) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let Some(path) = state.name.strip_prefix("create:") else { return out };
    if path == "factory_gauge" {
        let panels = PANELS.into_iter().filter_map(|slot| nbt.get(slot)).filter(|panel| panel.get("Freq").is_some());
        for panel in panels {
            out.push(("create:factory_gauge".to_owned(), 1));
            filter_cost(panel.get("Filter"), &mut out);
        }
        return out;
    }
    filter_cost(nbt.get("Filter"), &mut out);
    if let Some(Nbt::Compound(sides)) = nbt.get("Filters") {
        sides.values().for_each(|filter| filter_cost(Some(filter), &mut out));
    }
    if let Some(bracket) = nbt.get("Bracket").and_then(|bracket| bracket.get("Name")).and_then(Nbt::as_str) {
        out.push((bracket.to_owned(), 1));
    }
    match path {
        "placard" => stack_cost(nbt.get("Item"), &mut out),
        _ if path.starts_with("copycat_") => stack_cost(nbt.get("Item"), &mut out),
        "chain_conveyor" => {
            let total: i32 = list(nbt.get("Connections")).iter().filter_map(pos_of).map(chain_cost).sum();
            if total > 0 {
                out.push((CHAIN.to_owned(), (total as u32).div_ceil(2)));
            }
        }
        "track" => {
            let (mut tracks, mut girders) = (0, 0);
            for curve in list(nbt.get("Connections")).iter().filter_map(curve_of).filter(|curve| curve.primary) {
                tracks += curve.track_item_cost() as u32;
                girders += curve.girder_item_cost() as u32;
            }
            for (item, count) in [("create:track", tracks), ("create:metal_girder", girders)] {
                if count > 0 {
                    out.push((item.to_owned(), count));
                }
            }
        }
        _ => {}
    }
    out
}

// --- turning --------------------------------------------------------------------------------------

fn turned<T: Copy + Default + std::ops::Mul<Output = T> + std::ops::AddAssign>(
    v: [T; 3],
    to: &dyn Fn(Dir) -> Dir,
    whole: &dyn Fn(i32) -> T,
) -> [T; 3] {
    let mut out = [T::default(); 3];
    for (value, dir) in v.into_iter().zip([Dir::East, Dir::Up, Dir::South]) {
        for (sum, n) in out.iter_mut().zip(to(dir).normal()) {
            *sum += value * whole(n);
        }
    }
    out
}

fn turned_pos(pos: Pos, to: &dyn Fn(Dir) -> Dir) -> Pos {
    turned(pos, to, &|n| n)
}

fn turned_vec(v: [f64; 3], to: &dyn Fn(Dir) -> Dir) -> [f64; 3] {
    // Adding 0 turns -0 into 0.
    turned(v, to, &f64::from).map(|v| v + 0.0)
}

fn list(tag: Option<&Nbt>) -> &[Nbt] {
    tag.and_then(Nbt::as_list).unwrap_or(&[])
}

fn pos_of(tag: &Nbt) -> Option<Pos> {
    match tag {
        Nbt::IntArray(v) => v.as_slice().try_into().ok(),
        Nbt::List(v) => v.iter().filter_map(Nbt::as_int).collect::<Vec<_>>().try_into().ok(),
        _ => None,
    }
}

fn int_array<const N: usize>(values: [i32; N]) -> Nbt {
    Nbt::IntArray(values.to_vec())
}

fn vec_of(tag: &Nbt) -> Option<[f64; 3]> {
    if let Some(list) = tag.as_list() {
        let v: Vec<f64> = list.iter().filter_map(Nbt::as_f64).collect();
        return v.as_slice().try_into().ok();
    }
    Some([tag.get("X")?.as_f64()?, tag.get("Y")?.as_f64()?, tag.get("Z")?.as_f64()?])
}

/// The value at `path` in `tag`, to change.
fn at<'a>(tag: &'a mut Nbt, path: &[&str]) -> Option<&'a mut Nbt> {
    path.iter().try_fold(tag, |tag, key| match tag {
        Nbt::Compound(map) => map.get_mut(*key),
        _ => None,
    })
}

fn each(tag: Option<&mut Nbt>, change: &mut dyn FnMut(&mut Nbt)) {
    if let Some(Nbt::List(items)) = tag {
        items.iter_mut().for_each(change);
    }
}

fn turn_pos(tag: Option<&mut Nbt>, to: &dyn Fn(Dir) -> Dir) {
    if let Some(tag) = tag
        && let Some(pos) = pos_of(tag)
    {
        *tag = int_array(turned_pos(pos, to));
    }
}

/// Turns a vector about `middle`, and writes it as it was written.
fn turn_vec(tag: &mut Nbt, middle: f64, to: &dyn Fn(Dir) -> Dir) {
    let Some(v) = vec_of(tag) else { return };
    let v = turned_vec(v.map(|v| v - middle), to).map(|v| v + middle);
    if tag.as_list().is_some() {
        *tag = Nbt::doubles(&v);
    } else {
        for (key, value) in ["X", "Y", "Z"].into_iter().zip(v) {
            tag.put(key, Nbt::Double(value));
        }
    }
}

/// A block state as `NbtUtils.writeBlockState` keeps it.
fn turn_state(tag: Option<&mut Nbt>, turn: &dyn Fn(&State) -> State) {
    let Some(tag) = tag else { return };
    let Some(name) = tag.get("Name").and_then(Nbt::as_str) else { return };
    let mut state = State::new(name);
    let Some(Nbt::Compound(properties)) = tag.get("Properties") else { return };
    for (key, value) in properties {
        if let Some(value) = value.as_str() {
            state.set(key, value);
        }
    }
    let state = turn(&state);
    let properties: BTreeMap<String, Nbt> =
        state.props.iter().map(|(key, value)| (key.clone(), Nbt::string(value))).collect();
    tag.put("Properties", Nbt::Compound(properties));
}

/// Whether [`turn`] may have something to do for a block of this name.
pub fn turns(name: &str) -> bool {
    name.strip_prefix("create:").is_some_and(|path| {
        matches!(
            path,
            "mechanical_arm"
                | "display_link"
                | "mechanical_crafter"
                | "chain_conveyor"
                | "track"
                | "track_station"
                | "track_signal"
                | "track_observer"
                | "brass_tunnel"
                | "shaft"
                | "cogwheel"
                | "large_cogwheel"
                | "fluid_pipe"
        ) || path.starts_with("copycat_")
            || path.ends_with("table_cloth")
    })
}

/// `TransformableBlockEntity.transform`: `state` is the block before it was turned, `to` where each direction goes and `turn_block`
/// what the same turn does to a block.
pub fn turn(state: &State, data: &mut Nbt, to: &dyn Fn(Dir) -> Dir, turn_block: &dyn Fn(&State) -> State) {
    let Some(path) = state.name.strip_prefix("create:") else { return };
    turn_state(at(data, &["Bracket"]), turn_block);
    match path {
        "mechanical_arm" => {
            each(at(data, &["InteractionPoints"]), &mut |point| turn_pos(at(point, &["Pos"]), to));
        }
        "display_link" => turn_pos(at(data, &["TargetOffset"]), to),
        "mechanical_crafter" => each(at(data, &["ConnectedInput", "Data"]), &mut |entry| {
            let part = |key: &str| entry.get(key).and_then(Nbt::as_int).unwrap_or(0);
            let now = turned_pos([part("X"), part("Y"), part("Z")], to);
            for (key, value) in ["X", "Y", "Z"].into_iter().zip(now) {
                entry.put(key, Nbt::Int(value));
            }
        }),
        "chain_conveyor" => {
            each(at(data, &["Connections"]), &mut |to_other| turn_pos(Some(to_other), to));
            each(at(data, &["TravellingPackages"]), &mut |entry| turn_pos(at(entry, &["Target"]), to));
        }
        "track" => turn_curves(state, data, to),
        "track_station" | "track_signal" | "track_observer" => {
            turn_pos(at(data, &["TargetTrack"]), to);
            turn_pos(at(data, &["Bezier", "Key"]), to);
            if let Some(mut axis) = data.get("PrevAxis").cloned() {
                turn_vec(&mut axis, 0.0, to);
                data.put("RotatedAxis", axis);
            }
        }
        "brass_tunnel" => {
            if let Some(Nbt::Compound(sides)) = at(data, &["Filters"]) {
                *sides = std::mem::take(sides)
                    .into_iter()
                    .map(|(side, filter)| (Dir::from_name(&side).map_or(side, |dir| to(dir).name().to_owned()), filter))
                    .collect();
            }
        }
        _ if path.starts_with("copycat_") => turn_state(at(data, &["Material"]), turn_block),
        _ if path.ends_with("table_cloth") => {
            // `Direction.get2DDataValue`.
            const FACINGS: [Dir; 4] = [Dir::South, Dir::West, Dir::North, Dir::East];
            if let Some(facing) = data.get("Facing").and_then(Nbt::as_int) {
                let now = to(FACINGS[facing.rem_euclid(4) as usize]);
                if let Some(facing) = FACINGS.iter().position(|dir| *dir == now) {
                    data.put("Facing", Nbt::Int(facing as i32));
                }
            }
        }
        _ => {}
    }
}

fn curve_of(tag: &Nbt) -> Option<BezierConnection> {
    let pair = |key: &str| -> Option<[[f64; 3]; 2]> {
        let list = tag.get(key)?.as_list()?;
        Some([vec_of(list.first()?)?, vec_of(list.get(1)?)?])
    };
    let positions = tag.get("Positions")?.as_list()?;
    let position = |i: usize| pos_of(positions.get(i)?.get("Pos")?);
    let flag = |key: &str| tag.get(key).and_then(Nbt::as_int).unwrap_or(0) != 0;
    let material = tag.get("Material").and_then(Nbt::as_str).unwrap_or("create:andesite");
    Some(BezierConnection::new(
        [position(0)?, position(1)?],
        pair("Starts")?,
        pair("Axes")?,
        pair("Normals")?,
        flag("Primary"),
        flag("Girder"),
        material,
    ))
}

/// `TrackBlockEntity.transform`: the curves, held relative to the block, about its middle; and the tilt of a block between two of
/// them, which counts along the shape's axis.
fn turn_curves(state: &State, data: &mut Nbt, to: &dyn Fn(Dir) -> Dir) {
    if to(Dir::Up) != Dir::Up {
        return;
    }
    each(at(data, &["Connections"]), &mut |curve| {
        each(at(curve, &["Positions"]), &mut |end| turn_pos(at(end, &["Pos"]), to));
        each(at(curve, &["Starts"]), &mut |v| turn_vec(v, 0.5, to));
        for key in ["Axes", "Normals"] {
            each(at(curve, &[key]), &mut |v| turn_vec(v, 0.0, to));
        }
    });
    let axis = |state: &State| {
        let shape = state.get("shape")?;
        TrackShape::ALL.into_iter().find(|s| s.serialized_name() == shape)?.axes().first().copied()
    };
    if let Some(angle) = data.get("Smoothing").and_then(Nbt::as_f64)
        && let Some(old) = axis(state)
    {
        let mut after = state.clone();
        crate::rules::block_transform::finish(state, &mut after, to);
        let (moved, new) = (turned_vec(old, to), axis(&after).unwrap_or(old));
        if (0..3).map(|i| moved[i] * new[i]).sum::<f64>() < 0.0 {
            data.put("Smoothing", Nbt::Double(-angle));
        }
    }
}

/// `SchematicHandler.fixControllerBlockEntities` for what a tank keeps: a tank more than one block wide has its settings in its
/// smallest corner, which is another block of it once it is turned. `blocks` are the tank blocks' positions, where they go, and
/// their data.
pub fn settle_tanks(blocks: &mut [(Pos, Pos, &mut Nbt)]) {
    let mut groups: BTreeMap<Vec<i32>, Vec<usize>> = BTreeMap::new();
    for (i, (_, _, data)) in blocks.iter().enumerate() {
        if let Some(Nbt::IntArray(controller)) = data.get("Controller") {
            groups.entry(controller.clone()).or_default().push(i);
        }
    }
    for mut members in groups.into_values() {
        let low: Pos = std::array::from_fn(|axis| members.iter().map(|i| blocks[*i].0[axis]).min().unwrap_or(0));
        let corners = [low, [low[0], low[1] - 1, low[2]]];
        let Some(old) = (0..blocks.len())
            .find(|i| corners.contains(&blocks[*i].0) && blocks[*i].2.get("Controller").is_none())
        else {
            continue;
        };
        members.push(old);
        let Some(new) = members.into_iter().min_by_key(|i| {
            let [x, y, z] = blocks[*i].1;
            (y, x, z)
        }) else {
            continue;
        };
        if new != old {
            let (kept, other) = (blocks[old].2.clone(), blocks[new].2.clone());
            *blocks[new].2 = kept;
            *blocks[old].2 = other;
        }
    }
}

/// The other ends of the chains and curves in a block's data, relative to it.
fn links(state: &State, data: &Nbt) -> Vec<Pos> {
    let list = list(data.get("Connections"));
    match state.name.as_str() {
        "create:chain_conveyor" => list.iter().filter_map(pos_of).collect(),
        "create:track" => list.iter().filter_map(curve_of).map(|curve| curve.key()).collect(),
        _ => Vec::new(),
    }
}

/// Drops the chains and curves of the block at `pos` whose other end isn't there to hold them (`linked` says so for one at a
/// position): `ChainConveyorBlockEntity.removeInvalidConnections`, `TrackBlockEntity.validateConnections`. A track left with none
/// is a plain one again.
pub fn drop_loose_links(pos: Pos, state: &mut State, data: &mut Nbt, linked: &dyn Fn(Pos) -> bool) {
    let track = state.name == "create:track";
    if !track && state.name != "create:chain_conveyor" {
        return;
    }
    let holds = |tag: &Nbt| {
        let other = if track { curve_of(tag).map(|curve| curve.key()) } else { pos_of(tag) };
        other.is_some_and(|other| linked(std::array::from_fn(|i| pos[i] + other[i])))
    };
    let Some(Nbt::List(list)) = at(data, &["Connections"]) else { return };
    let before = list.len();
    list.retain(holds);
    if !track || !list.is_empty() || before == 0 {
        return;
    }
    data.remove("Smoothing");
    let shape = state.get("shape").and_then(|shape| TrackShape::ALL.into_iter().find(|s| s.serialized_name() == shape));
    if shape.is_some_and(|shape| crate::rules::trains::track_block::drops_block_entity(0, shape)) {
        state.set("turn", "false");
    }
}

/// Whether the block at `pos` has a chain or curve to the one at `other`.
pub fn links_to(pos: Pos, state: &State, data: &Nbt, other: Pos) -> bool {
    links(state, data).iter().any(|link| (0..3).all(|i| pos[i] + link[i] == other[i]))
}

/// Where a direction goes when the block is turned `quarters` quarter turns about `axis`.
pub fn by(axis: Axis, quarters: i32) -> impl Fn(Dir) -> Dir {
    move |dir| crate::rules::contraption::rotate_dir(dir, axis, quarters)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound(entries: &[(&str, Nbt)]) -> Nbt {
        let mut tag = Nbt::compound();
        for (key, value) in entries {
            tag.put(key, value.clone());
        }
        tag
    }

    fn stack(id: &str, count: i32) -> Nbt {
        compound(&[("id", Nbt::string(id)), ("count", Nbt::Int(count))])
    }

    fn block(name: &str) -> State {
        State::parse(name)
    }

    /// Clockwise from above, as `Rotation.CLOCKWISE_90`: east goes south.
    fn clockwise(block: &str, data: &mut Nbt) {
        let state = State::parse(block);
        turn(&state, data, &by(Axis::Y, 3), &|state| crate::rules::contraption::rotate_state(state, Axis::Y, 3));
    }

    #[test]
    fn a_printed_block_keeps_its_settings_and_nothing_else() {
        let data = compound(&[
            ("Filter", stack("minecraft:stone", 1)),
            ("Items", Nbt::List(vec![stack("minecraft:diamond", 64)])),
            ("Speed", Nbt::Float(64.0)),
            ("Mode", Nbt::string("PUNCH")),
        ]);
        let kept = safe(&block("create:deployer[facing=up]"), &data).unwrap();
        assert!(kept.get("Filter").is_some() && kept.get("Mode").is_some());
        assert!(kept.get("Items").is_none() && kept.get("Speed").is_none());
        // A saw has no mode.
        assert!(safe(&block("create:mechanical_saw"), &data).unwrap().get("Mode").is_none());
        assert!(safe(&block("minecraft:chest"), &data).is_none());
        assert!(safe(&block("minecraft:oak_wall_sign"), &data).is_some());
        assert!(safe(&block("create:millstone"), &Nbt::compound()).is_none());
        // Another station, not the same one twice.
        let station = compound(&[("Id", int_array([1, 2, 3, 4])), ("TargetTrack", int_array([1, 0, 0]))]);
        assert!(safe(&block("create:track_station"), &station).unwrap().get("Id").is_none());
    }

    #[test]
    fn what_is_in_a_block_is_paid_for() {
        let shaft = compound(&[("Bracket", compound(&[("Name", Nbt::string("create:metal_bracket"))]))]);
        assert_eq!(cost(&block("create:shaft"), &shaft), [("create:metal_bracket".to_owned(), 1)]);
        let step = compound(&[("Item", stack("minecraft:oak_planks", 2))]);
        assert_eq!(cost(&block("create:copycat_step"), &step), [("minecraft:oak_planks".to_owned(), 2)]);
        let funnel = |id: &str| compound(&[("Filter", stack(id, 1))]);
        assert!(cost(&block("create:brass_funnel"), &funnel("minecraft:stone")).is_empty());
        assert_eq!(cost(&block("create:brass_funnel"), &funnel("create:attribute_filter")).len(), 1);
        let panel = compound(&[("Freq", int_array([0, 0, 0, 1]))]);
        let gauge = compound(&[("top_left", panel.clone()), ("bottom_right", panel), ("top_right", Nbt::compound())]);
        assert_eq!(cost(&block("create:factory_gauge"), &gauge).len(), 2);
        // Ten blocks of chain cost four, two at each end.
        let conveyor = compound(&[("Connections", Nbt::List(vec![int_array([10, 0, 0])]))]);
        assert_eq!(cost(&block("create:chain_conveyor"), &conveyor), [(CHAIN.to_owned(), 2)]);
    }

    #[test]
    fn targets_turn_with_their_block() {
        let mut arm = compound(&[("InteractionPoints", Nbt::List(vec![compound(&[("Pos", int_array([3, 1, 0]))])]))]);
        clockwise("create:mechanical_arm", &mut arm);
        assert_eq!(arm.get("InteractionPoints").unwrap().as_list().unwrap()[0].get("Pos"), Some(&int_array([0, 1, 3])));
        let mut link = compound(&[("TargetOffset", int_array([0, -2, 5]))]);
        clockwise("create:display_link[facing=up]", &mut link);
        assert_eq!(link.get("TargetOffset"), Some(&int_array([-5, -2, 0])));
        let entry = compound(&[("X", Nbt::Int(1)), ("Y", Nbt::Int(2)), ("Z", Nbt::Int(0))]);
        let mut crafter = compound(&[("ConnectedInput", compound(&[("Data", Nbt::List(vec![entry]))]))]);
        clockwise("create:mechanical_crafter[facing=north]", &mut crafter);
        let data = crafter.get("ConnectedInput").unwrap().get("Data").unwrap().as_list().unwrap()[0].clone();
        assert_eq!(["X", "Y", "Z"].map(|key| data.get(key).unwrap().as_int().unwrap()), [0, 2, 1]);
        let mut cloth = compound(&[("Facing", Nbt::Int(0))]);
        clockwise("create:red_table_cloth", &mut cloth);
        assert_eq!(cloth.get("Facing"), Some(&Nbt::Int(1)));
        let mut tunnel = compound(&[("Filters", compound(&[("north", stack("minecraft:stone", 1))]))]);
        clockwise("create:brass_tunnel", &mut tunnel);
        assert!(tunnel.get("Filters").unwrap().get("east").is_some());
        let properties = compound(&[("facing", Nbt::string("north")), ("axis_along_first", Nbt::string("true"))]);
        let mut shaft = compound(&[(
            "Bracket",
            compound(&[("Name", Nbt::string("create:metal_bracket")), ("Properties", properties)]),
        )]);
        clockwise("create:shaft[axis=y]", &mut shaft);
        let now = shaft.get("Bracket").unwrap().get("Properties").unwrap();
        assert_eq!((now.get("facing"), now.get("axis_along_first")), (Some(&Nbt::string("east")), Some(&Nbt::string("false"))));
    }

    #[test]
    fn a_curve_turns_about_its_block_and_is_paid_for_once() {
        let v = |v: [f64; 3]| compound(&[("X", Nbt::Double(v[0])), ("Y", Nbt::Double(v[1])), ("Z", Nbt::Double(v[2]))]);
        let end = |pos: Pos| compound(&[("Pos", int_array(pos))]);
        let curve = |primary: i8| {
            compound(&[
                ("Positions", Nbt::List(vec![end([0, 0, 0]), end([10, 0, 10])])),
                ("Starts", Nbt::List(vec![v([1.0, 0.0, 0.5]), v([10.5, 0.0, 10.0])])),
                ("Axes", Nbt::List(vec![v([1.0, 0.0, 0.0]), v([0.0, 0.0, -1.0])])),
                ("Normals", Nbt::List(vec![v([0.0, 1.0, 0.0]), v([0.0, 1.0, 0.0])])),
                ("Primary", Nbt::Byte(primary)),
                ("Girder", Nbt::Byte(0)),
            ])
        };
        let mut data = compound(&[("Connections", Nbt::List(vec![curve(1)])), ("Smoothing", Nbt::Double(7.0))]);
        let paid = cost(&block("create:track[shape=xo]"), &data);
        assert_eq!(paid.len(), 1);
        assert!(paid[0].1 > 5, "{paid:?}");
        assert!(cost(&block("create:track[shape=xo]"), &compound(&[("Connections", Nbt::List(vec![curve(0)]))])).is_empty());
        clockwise("create:track[shape=xo]", &mut data);
        let now = curve_of(&data.get("Connections").unwrap().as_list().unwrap()[0]).unwrap();
        assert_eq!(now.be_positions, [[0, 0, 0], [-10, 0, 10]]);
        assert_eq!(now.starts, [[0.5, 0.0, 1.0], [-9.0, 0.0, 10.5]]);
        assert_eq!(now.axes, [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0]]);
        assert_eq!(data.get("Smoothing"), Some(&Nbt::Double(7.0)));
        // Along z a clockwise turn points the other way along x.
        clockwise("create:track[shape=zo]", &mut data);
        assert_eq!(data.get("Smoothing"), Some(&Nbt::Double(-7.0)));
    }

    #[test]
    fn a_turned_tank_keeps_its_settings_in_its_new_corner() {
        let member = compound(&[("Controller", int_array([100, 64, 100]))]);
        let mut tags = vec![compound(&[("Window", Nbt::Byte(0))]), member.clone(), member.clone(), member];
        let from = [[2, 0, 2], [3, 0, 2], [2, 0, 3], [3, 0, 3]];
        let mut blocks: Vec<(Pos, Pos, &mut Nbt)> = from
            .into_iter()
            .zip(tags.iter_mut())
            .map(|(pos, tag)| (pos, turned_pos(pos, &by(Axis::Y, 2)), tag))
            .collect();
        settle_tanks(&mut blocks);
        assert_eq!(tags.iter().map(|tag| tag.get("Window").is_some()).collect::<Vec<_>>(), [false, false, false, true]);
        assert!(safe(&block("create:fluid_tank"), &tags[0]).is_none());
        assert!(safe(&block("create:fluid_tank"), &tags[3]).is_some());
    }
}
