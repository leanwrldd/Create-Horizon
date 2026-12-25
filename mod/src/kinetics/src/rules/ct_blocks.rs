//! Which of Create's blocks have connected textures, and which tile of which sheet each of their
//! faces shows. No game types: [`pick`] asks a [`Near`] for the names and the state properties of
//! the blocks around the face's own, and the glue (`connected_textures.rs` of the package) hands the
//! answer to Horizon's chunk mesher.
//!
//! Ported from Create `AllSpriteShifts`, `AllBlocks`, `AllPaletteBlocks`, `BuilderTransformers`,
//! `WindowGen`, `PaletteBlockPattern.CTs`, `CopperBlockSet` (which block has which behaviour) and
//! the behaviours: `EncasedCTBehaviour` with `CasingConnectivity`, `EncasedCogCTBehaviour`,
//! `HorizontalCTBehaviour`, `SimpleCTBehaviour`, `GlassPaneCTBehaviour`, `TrapdoorCTBehaviour`,
//! `WeatheredIronWindow(Pane)CTBehaviour`, `RotatedPillarCTBehaviour`, `MetalScaffoldingCTBehaviour`,
//! `RoofBlockCTBehaviour`, `GirderCTBehaviour`, `ChassisCTBehaviour`, `CrafterCTBehaviour`,
//! `BrassTunnelCTBehaviour` and `FluidTankCTBehaviour`. The tile arithmetic is `connected_textures`.
//!
//! Known differences from Create:
//! - A picker sees blocks, not block entities. What Create reads from a block entity is in the block's
//!   state here: `joined_*` of the fluid tanks ([`TANK_SIDES`]) and of the Mechanical Crafter
//!   ([`CRAFTER_SIDES`]), `joined` of the Brass Tunnel ([`TunnelJoin`]).
//! - A copycat never joins its neighbours (`getAppearance`).
//! - A copper roof asks its neighbours' collision shape and sound; [`top`] and [`copper`] tell them
//!   from the block's name.
//! - The weathered iron window picks one of its four sheets from the position and the face, not
//!   from Minecraft's own random sequence.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::connected_textures::{Context, CtType, Frame, build_context_with, default_frame, default_right, default_up};
use crate::belt::clockwise;
use crate::{Axis, Dir, Pos};

/// The blocks around the face's own, by their offset from it (`[0, 0, 0]` is the block itself).
pub trait Near {
    /// The block's id (`create:andesite_casing`).
    fn id(&self, at: Pos) -> &str;
    /// Whether the state there has `key` with this value.
    fn is(&self, at: Pos, key: &str, value: &str) -> bool;
    /// The block's position in the world.
    fn world(&self) -> Pos;
}

/// A sprite, as an index in [`Table::sprites`].
pub type Sprite = u32;

/// `CTSpriteShiftEntry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    pub ty: CtType,
    pub original: Sprite,
    pub target: Sprite,
}

/// The casings that join each other (`CasingConnectivity`'s entries, by their sprite shift).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Casing {
    Andesite,
    Brass,
    Copper,
    ShadowSteel,
    RefinedRadiance,
}

/// Which faces of a block with a casing show it (`CasingConnectivity.Entry.isSideValid`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CasingSides {
    /// `makeCasing`.
    All,
    /// An encased shaft: the faces its shaft doesn't leave by.
    NotAxis,
    /// The gearbox: the two faces without a shaft.
    Axis,
    /// An encased cogwheel: the end faces without a shaft.
    CogEnds,
    /// The encased fluid pipe: the faces it doesn't open to.
    ClosedPipe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Behaviour {
    /// `EncasedCTBehaviour`.
    Encased(Shift),
    /// `EncasedCogCTBehaviour`; the side shifts are the small cogwheel's.
    Cog { casing: Shift, sides: Option<(Shift, Shift)> },
    /// `SimpleCTBehaviour` and `HorizontalCTBehaviour`: a shift for the sides, one for top and bottom.
    Plain { side: Option<Shift>, top: Option<Shift> },
    /// `GlassPaneCTBehaviour`.
    Pane(Shift),
    /// `WeatheredIronWindowCTBehaviour`, and its pane's.
    Weathered { shifts: [Shift; 4], pane: bool },
    /// `TrapdoorCTBehaviour`.
    Trapdoor(Shift),
    /// `RotatedPillarCTBehaviour`.
    Pillar { side: Shift, cap: Shift },
    /// `MetalScaffoldingCTBehaviour`.
    Scaffold { outside: Shift, inside: Shift, top: Shift },
    /// `RoofBlockCTBehaviour`.
    Roof(Shift),
    /// `GirderCTBehaviour`.
    Girder(Shift),
    /// `ChassisCTBehaviour`.
    Chassis { side: Shift, end: Shift, sticky: Shift },
    /// `CrafterCTBehaviour`.
    Crafter { front: Shift, side: Shift, other: Shift },
    /// `BrassTunnelCTBehaviour`.
    Tunnel(Shift),
    /// `FluidTankCTBehaviour`.
    Tank { side: Shift, top: Shift, inner: Shift },
}

/// A block with connected textures.
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    behaviour: Behaviour,
    /// `CasingConnectivity`: what the block joins as a casing.
    casing: Option<(Casing, CasingSides)>,
}

/// Every block with connected textures, and the sprites their faces and sheets name.
#[derive(Default)]
pub struct Table {
    pub blocks: HashMap<String, Entry>,
    pub sprites: Vec<String>,
}

/// The table, made once.
pub static TABLE: LazyLock<Table> = LazyLock::new(Table::create);

/// The eleven woods Create makes windows of (`AllSpriteShifts.populateMaps`).
const WOODS: [&str; 11] = [
    "oak", "spruce", "birch", "acacia", "jungle", "dark_oak", "mangrove", "crimson", "warped", "cherry", "bamboo",
];
/// `AllPaletteStoneTypes`.
const STONES: [&str; 14] = [
    "granite", "diorite", "andesite", "calcite", "dripstone", "deepslate", "tuff", "asurine", "crimsite", "limestone",
    "ochrum", "scoria", "scorchia", "veridium",
];
/// The scaffolding's metals.
const METALS: [&str; 3] = ["andesite", "brass", "copper"];

/// The state properties of a fluid tank that say which sides belong to the same tank.
pub const TANK_SIDES: [(Dir, &str); 4] = [
    (Dir::North, "joined_north"),
    (Dir::South, "joined_south"),
    (Dir::West, "joined_west"),
    (Dir::East, "joined_east"),
];
/// The state properties of a Mechanical Crafter that say which neighbours in its plane are joined to
/// it: above, below, and the ones clockwise and counterclockwise (seen from above) of its facing.
pub const CRAFTER_SIDES: [&str; 4] = ["joined_up", "joined_down", "joined_cw", "joined_ccw"];

/// The Brass Tunnel's `joined` property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TunnelJoin {
    /// `hasDistributionBehaviour` is false: the plain top.
    None,
    /// It distributes on its own.
    Alone,
    Left,
    Right,
    Both,
}

impl TunnelJoin {
    pub const NAMES: [&str; 5] = ["none", "alone", "left", "right", "both"];

    pub fn of(distributes: bool, left: bool, right: bool) -> Self {
        match (left, right) {
            (true, true) => Self::Both,
            (true, false) => Self::Left,
            (false, true) => Self::Right,
            (false, false) if distributes => Self::Alone,
            _ => Self::None,
        }
    }

    pub const fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// The property of `side` for a crafter facing `facing`; `None` for its front and back.
pub fn crafter_side(facing: Dir, side: Dir) -> Option<&'static str> {
    match side {
        Dir::Up => Some(CRAFTER_SIDES[0]),
        Dir::Down => Some(CRAFTER_SIDES[1]),
        _ if side == clockwise(facing) => Some(CRAFTER_SIDES[2]),
        _ if side.opposite() == clockwise(facing) => Some(CRAFTER_SIDES[3]),
        _ => None,
    }
}

impl Table {
    fn sprite(&mut self, name: String) -> Sprite {
        let name = format!("create:block/{name}");
        let at = self.sprites.iter().position(|s| *s == name).unwrap_or_else(|| {
            self.sprites.push(name);
            self.sprites.len() - 1
        });
        at as Sprite
    }

    /// `AllSpriteShifts.getCT(type, original, connected)`.
    fn shift(&mut self, ty: CtType, original: &str, connected: &str) -> Shift {
        Shift { ty, original: self.sprite(original.to_owned()), target: self.sprite(format!("{connected}_connected")) }
    }

    fn own(&mut self, ty: CtType, name: &str) -> Shift {
        self.shift(ty, name, name)
    }

    fn add(&mut self, id: &str, behaviour: Behaviour) {
        self.blocks.insert(format!("create:{id}"), Entry { behaviour, casing: None });
    }

    fn add_cased(&mut self, id: &str, behaviour: Behaviour, casing: Casing, sides: CasingSides) {
        self.blocks.insert(format!("create:{id}"), Entry { behaviour, casing: Some((casing, sides)) });
    }

    fn create() -> Self {
        use CtType::{Horizontal, HorizontalKryppers, Omnidirectional as Omni, Rectangle, Roof, Vertical};
        let mut t = Table::default();

        // The casings and what is encased in them.
        let andesite = t.own(Omni, "andesite_casing");
        let brass = t.own(Omni, "brass_casing");
        let copper = t.own(Omni, "copper_casing");
        for (id, shift, casing) in [
            ("andesite_casing", andesite, Casing::Andesite),
            ("brass_casing", brass, Casing::Brass),
            ("copper_casing", copper, Casing::Copper),
        ] {
            t.add_cased(id, Behaviour::Encased(shift), casing, CasingSides::All);
        }
        let shadow = t.own(Omni, "shadow_steel_casing");
        t.add_cased("shadow_steel_casing", Behaviour::Encased(shadow), Casing::ShadowSteel, CasingSides::All);
        let radiance = t.own(Omni, "refined_radiance_casing");
        t.add_cased("refined_radiance_casing", Behaviour::Encased(radiance), Casing::RefinedRadiance, CasingSides::All);
        for (metal, casing_shift, casing) in
            [("andesite", andesite, Casing::Andesite), ("brass", brass, Casing::Brass)]
        {
            t.add_cased(
                &format!("{metal}_encased_shaft"),
                Behaviour::Encased(casing_shift),
                casing,
                CasingSides::NotAxis,
            );
            let name = format!("{metal}_encased_cogwheel_side");
            let sides = (t.own(Vertical, &name), t.own(Horizontal, &name));
            t.add_cased(
                &format!("{metal}_encased_cogwheel"),
                Behaviour::Cog { casing: casing_shift, sides: Some(sides) },
                casing,
                CasingSides::CogEnds,
            );
            t.add_cased(
                &format!("{metal}_encased_large_cogwheel"),
                Behaviour::Cog { casing: casing_shift, sides: None },
                casing,
                CasingSides::CogEnds,
            );
        }
        t.add_cased("gearbox", Behaviour::Encased(andesite), Casing::Andesite, CasingSides::Axis);
        t.add_cased("encased_fluid_pipe", Behaviour::Encased(copper), Casing::Copper, CasingSides::ClosedPipe);
        let side = t.own(Omni, "railway_casing_side");
        let top = t.own(Omni, "railway_casing");
        t.add("railway_casing", Behaviour::Plain { side: Some(side), top: Some(top) });

        // Glass and windows.
        let framed = t.own(Omni, "palettes/framed_glass");
        let across = t.shift(HorizontalKryppers, "palettes/framed_glass", "palettes/horizontal_framed_glass");
        let upright = t.shift(Vertical, "palettes/framed_glass", "palettes/vertical_framed_glass");
        t.add("framed_glass", Behaviour::Plain { side: Some(framed), top: Some(framed) });
        t.add("horizontal_framed_glass", Behaviour::Plain { side: Some(across), top: Some(framed) });
        t.add("vertical_framed_glass", Behaviour::Plain { side: Some(upright), top: None });
        t.add("framed_glass_pane", Behaviour::Pane(framed));
        t.add("horizontal_framed_glass_pane", Behaviour::Pane(across));
        t.add("vertical_framed_glass_pane", Behaviour::Pane(upright));
        t.add("framed_glass_trapdoor", Behaviour::Trapdoor(framed));
        for (name, ty) in WOODS.map(|wood| (format!("{wood}_window"), Vertical)).into_iter().chain([
            ("ornate_iron_window".to_owned(), Vertical),
            ("industrial_iron_window".to_owned(), Rectangle),
        ]) {
            let shift = t.own(ty, &format!("palettes/{name}"));
            t.add(&name, Behaviour::Plain { side: Some(shift), top: None });
            t.add(&format!("{name}_pane"), Behaviour::Pane(shift));
        }
        let shifts = [1, 2, 3, 4].map(|n| {
            t.shift(Rectangle, "palettes/weathered_iron_window", &format!("palettes/weathered_iron_window_{n}"))
        });
        t.add("weathered_iron_window", Behaviour::Weathered { shifts, pane: false });
        t.add("weathered_iron_window_pane", Behaviour::Weathered { shifts, pane: true });

        // Palette stones.
        for stone in STONES {
            let mut stone_shift = |ty, kind: &str| t.own(ty, &format!("palettes/stone_types/{kind}/{stone}_cut_{kind}"));
            let cap = stone_shift(Omni, "cap");
            let layered = stone_shift(HorizontalKryppers, "layered");
            let pillar = stone_shift(Rectangle, "pillar");
            t.add(&format!("layered_{stone}"), Behaviour::Plain { side: Some(layered), top: Some(cap) });
            t.add(&format!("{stone}_pillar"), Behaviour::Pillar { side: pillar, cap });
        }

        // Scaffolding, roofs, girders.
        for (metal, top) in METALS.into_iter().zip([andesite, brass, copper]) {
            let outside = t.own(Horizontal, &format!("scaffold/{metal}_scaffold"));
            let inside = t.own(Horizontal, &format!("scaffold/{metal}_scaffold_inside"));
            t.add(&format!("{metal}_scaffolding"), Behaviour::Scaffold { outside, inside, top });
        }
        for stage in ["", "exposed_", "weathered_", "oxidized_"] {
            for (kind, single) in [("shingles", "shingle"), ("tiles", "tile")] {
                let shift = t.shift(
                    Roof,
                    &format!("copper/{stage}copper_roof_top"),
                    &format!("copper/{stage}copper_{kind}_top"),
                );
                for wax in ["", "waxed_"] {
                    for shape in [kind.to_owned(), format!("{single}_slab"), format!("{single}_stairs")] {
                        t.add(&format!("{wax}{stage}copper_{shape}"), Behaviour::Roof(shift));
                    }
                }
            }
        }
        let pole = t.own(Vertical, "girder_pole_side");
        t.add("metal_girder", Behaviour::Girder(pole));

        // Machines.
        let end = t.own(Omni, "linear_chassis_end");
        let sticky = t.own(Omni, "linear_chassis_end_sticky");
        for id in ["linear_chassis", "secondary_linear_chassis"] {
            let side = t.own(Omni, &format!("{id}_side"));
            t.add(id, Behaviour::Chassis { side, end, sticky });
        }
        let side = t.own(Vertical, "crafter_side");
        let other = t.own(Horizontal, "crafter_side");
        t.add("mechanical_crafter", Behaviour::Crafter { front: brass, side, other });
        let tunnel = t.own(Vertical, "tunnel/brass_tunnel_top");
        t.add("brass_tunnel", Behaviour::Tunnel(tunnel));
        let side = t.own(Rectangle, "fluid_tank");
        let top = t.own(Rectangle, "fluid_tank_top");
        let inner = t.own(Rectangle, "fluid_tank_inner");
        t.add("fluid_tank", Behaviour::Tank { side, top, inner });
        let side = t.own(Rectangle, "creative_fluid_tank");
        let casing = t.own(Rectangle, "creative_casing");
        t.add("creative_fluid_tank", Behaviour::Tank { side, top: casing, inner: casing });
        t
    }

    fn entry(&self, near: &dyn Near, at: Pos) -> Option<&Entry> {
        self.blocks.get(near.id(at))
    }
}

const HERE: Pos = [0, 0, 0];

fn plus(a: Pos, d: Dir) -> Pos {
    let n = d.normal();
    [a[0] + n[0], a[1] + n[1], a[2] + n[2]]
}

fn axis_at(near: &dyn Near, at: Pos) -> Option<Axis> {
    Axis::from_name(["x", "y", "z"].into_iter().find(|name| near.is(at, "axis", name))?)
}

fn dir_at(near: &dyn Near, at: Pos, key: &str) -> Option<Dir> {
    Dir::ALL.into_iter().find(|d| near.is(at, key, d.name()))
}

fn yes(near: &dyn Near, at: Pos, key: &str) -> bool {
    near.is(at, key, "true")
}

fn same(near: &dyn Near, at: Pos) -> bool {
    near.id(at) == near.id(HERE)
}

/// `ConnectedTextureBehaviour.connectsTo` of a full block: the same block, and not another of the
/// same standing on the face there (`isBeingBlocked`).
fn plain_connects(near: &dyn Near, at: Pos, face: Dir) -> bool {
    same(near, at) && !same(near, plus(at, face))
}

/// `CasingConnectivity.Entry.isSideValid` of the block at `at`.
fn side_valid(near: &dyn Near, at: Pos, sides: CasingSides, face: Dir) -> bool {
    match sides {
        CasingSides::All => true,
        CasingSides::NotAxis => axis_at(near, at).is_some_and(|axis| axis != face.axis()),
        CasingSides::Axis => axis_at(near, at).is_some_and(|axis| axis == face.axis()),
        CasingSides::CogEnds => axis_at(near, at).is_some_and(|axis| axis == face.axis()) && !cog_shaft(near, at, face),
        CasingSides::ClosedPipe => !yes(near, at, face.name()),
    }
}

/// Whether an encased cogwheel's shaft leaves by `face`, one of its ends.
fn cog_shaft(near: &dyn Near, at: Pos, face: Dir) -> bool {
    yes(near, at, if face.sign() > 0 { "top_shaft" } else { "bottom_shaft" })
}

/// Both blocks show the same casing on `face`.
fn same_casing(table: &Table, near: &dyn Near, at: Pos, face: Dir) -> bool {
    let casing = |at: Pos| {
        let (casing, sides) = table.entry(near, at)?.casing?;
        side_valid(near, at, sides, face).then_some(casing)
    };
    casing(HERE).is_some_and(|own| casing(at) == Some(own))
}

/// `EncasedCTBehaviour.connectsTo`. Of the blocks with a casing only the full ones hide a face
/// (`isBeingBlocked`), and all of them are full.
fn encased_connects(table: &Table, near: &dyn Near, at: Pos, face: Dir) -> bool {
    same_casing(table, near, at, face) && !same_casing(table, near, plus(at, face), face)
}

/// `ICogWheel.isLargeCog`, with the rotation axis.
fn large_cog_axis(near: &dyn Near, at: Pos) -> Option<Axis> {
    let id = near.id(at);
    if id == "create:large_cogwheel" || id.ends_with("_encased_large_cogwheel") { axis_at(near, at) } else { None }
}

/// `EncasedCogCTBehaviour`'s `reverseUVs*`.
fn cog_frame(axis: Axis, large: bool, face: Dir) -> Frame {
    let both = axis != Axis::Y && face.axis() != Axis::Y && face.sign() > 0;
    let mut frame = Frame { flip_h: both, flip_v: both, ..default_frame(face) };
    if !large {
        if axis == Axis::X && face.axis() == Axis::Z {
            frame.flip_v = face != Dir::South;
        }
        if axis == Axis::Y && face.axis() != Axis::Y || axis == Axis::Z && face == Dir::Down {
            frame.flip_h = true;
        }
    }
    frame
}

/// `ChassisCTBehaviour`'s directions and reversals.
fn chassis_frame(axis: Axis, face: Dir) -> Frame {
    let end = face.axis() == axis;
    let flat = axis != Axis::Y;
    let both = if end { flat && face.sign() > 0 } else { flat && face == Dir::Down };
    Frame {
        up: if end { default_up(face) } else { positive(axis) },
        right: match (end, flat) {
            (false, true) if face.axis() != Axis::Y => Dir::Down,
            (false, true) if axis == Axis::X => Dir::North,
            (false, true) => Dir::East,
            _ => default_right(face),
        },
        flip_h: both || (!end && axis == Axis::X && face.axis() != Axis::Y),
        flip_v: both,
    }
}

const fn positive(axis: Axis) -> Dir {
    match axis {
        Axis::X => Dir::East,
        Axis::Y => Dir::Up,
        Axis::Z => Dir::South,
    }
}

/// `CrafterCTBehaviour.reverseUVs`.
fn crafter_reversed(facing: Dir, face: Dir) -> bool {
    if face.axis() != Axis::Y {
        return false;
    }
    let negative = facing.sign() < 0;
    if face == Dir::Down && facing.axis() == Axis::Z { !negative } else { negative }
}

/// `RotatedPillarCTBehaviour`'s directions and reversals.
fn pillar_frame(axis: Axis, face: Dir) -> Frame {
    let vertical = face.axis() == Axis::Y;
    let reversed = match axis {
        Axis::X => face.sign() < 0 && face.axis() != Axis::X,
        Axis::Z => face != Dir::North && face.sign() < 0,
        Axis::Y => false,
    };
    let flip_v = reversed && !(axis == Axis::X && face == Dir::North) && !(axis == Axis::Z && face == Dir::West);
    let (up, right) = if axis == Axis::X && vertical {
        (clockwise(default_up(face)), clockwise(default_right(face)))
    } else if axis == Axis::Y || vertical || face.axis() == axis {
        (default_up(face), default_right(face))
    } else {
        (if axis == Axis::X { Dir::East } else { Dir::North }, if face.sign() > 0 { Dir::Up } else { Dir::Down })
    };
    Frame { up, right, flip_h: reversed, flip_v }
}

/// `ConnectedPillarBlock.connection`: the property that says whether a pillar along `axis` joins its
/// neighbour on `side`; `None` along the axis.
pub fn pillar_side(axis: Axis, side: Dir) -> Option<&'static str> {
    Some(match (axis, side) {
        (Axis::X, Dir::Up) | (Axis::Y, Dir::East) | (Axis::Z, Dir::Down) => "east",
        (Axis::X, Dir::Down) | (Axis::Y, Dir::West) | (Axis::Z, Dir::Up) => "west",
        (Axis::X | Axis::Y, Dir::North) | (Axis::Z, Dir::East) => "north",
        (Axis::X | Axis::Y, Dir::South) | (Axis::Z, Dir::West) => "south",
        _ => return None,
    })
}

/// `RotatedPillarCTBehaviour.connectsTo`.
fn pillar_connects(near: &dyn Near, at: Pos, axis: Axis, face: Dir, sides: [Option<Dir>; 2]) -> bool {
    let alike = |at: Pos| same(near, at) && axis_at(near, at) == Some(axis);
    if !alike(at) || (axis == face.axis() && alike(plus(at, face))) {
        return false;
    }
    let joined = |at: Pos, side: Dir| pillar_side(axis, side).is_some_and(|key| yes(near, at, key));
    let [primary, secondary] = sides.map(|side| side.filter(|side| side.axis() != axis));
    primary.is_none_or(|side| joined(HERE, side))
        && secondary.is_none_or(|side| joined(HERE, side) && joined(at, side.opposite()))
}

/// `TrainTrapdoorBlock.isConnected`, for two of the same trapdoor.
fn trapdoors_connect(near: &dyn Near, at: Pos, towards: Dir) -> bool {
    let open = yes(near, HERE, "open");
    if open != yes(near, at, "open") {
        return false;
    }
    if !open {
        let same_half = near.is(HERE, "half", "top") == near.is(at, "half", "top");
        return same_half == (towards.axis() != Axis::Y);
    }
    let (Some(facing), Some(other)) = (dir_at(near, HERE, "facing"), dir_at(near, at, "facing")) else {
        return false;
    };
    let along = towards.axis() == facing.axis();
    (other == facing.opposite() && along) || (other == facing && !along)
}

/// Whether something can walk through the block: no collision shape (`getCollisionShape().isEmpty()`),
/// told by its name.
fn passable(id: &str) -> bool {
    let name = id.split_once(':').map_or(id, |(_, name)| name);
    const NAMES: [&str; 22] = [
        "air", "cave_air", "void_air", "water", "lava", "light", "structure_void", "fire", "soul_fire", "vine",
        "short_grass", "tall_grass", "fern", "large_fern", "dead_bush", "redstone_wire", "lever", "tripwire",
        "tripwire_hook", "glow_lichen", "cobweb", "snow",
    ];
    const ENDS: [&str; 10] = [
        "_torch", "_button", "_sign", "_banner", "_sapling", "_rail", "_pressure_plate", "_flower", "_scaffolding",
        "_tulip",
    ];
    NAMES.contains(&name) || name == "torch" || name == "rail" || ENDS.iter().any(|end| name.ends_with(end))
}

/// The top of the block's collision shape, in blocks.
fn top(near: &dyn Near, at: Pos) -> f32 {
    let id = near.id(at);
    if passable(id) {
        0.0
    } else if id.ends_with("_slab") && near.is(at, "type", "bottom") {
        0.5
    } else if id.ends_with("_carpet") {
        0.0625
    } else if id.ends_with("_fence") || id.ends_with("_wall") || id.ends_with("_fence_gate") {
        1.5
    } else {
        1.0
    }
}

/// `SoundType.COPPER`.
fn copper(id: &str) -> bool {
    id == "create:fluid_tank" || (id.contains("copper") && !id.ends_with("_ore") && !id.contains("raw_"))
}

/// `RoofBlockCTBehaviour.connects`.
fn roof_level(near: &dyn Near, at: Pos) -> bool {
    copper(near.id(at)) && top(near, at) == top(near, HERE)
}

/// `RoofBlockCTBehaviour.connectsHigh`: the roof goes on upwards there.
fn roof_higher(near: &dyn Near, at: Pos) -> bool {
    let slab = |at: Pos| near.id(at).ends_with("_slab");
    let bottom = |at: Pos| slab(at) && near.is(at, "type", "bottom");
    if bottom(HERE) {
        return (slab(at) && !bottom(at)) || top(near, at) > top(near, HERE);
    }
    top(near, plus(at, Dir::Up)) > 0.0
}

/// `RoofBlockCTBehaviour.connectsTo`.
fn roof_connects(near: &dyn Near, at: Pos, sides: [Option<Dir>; 2]) -> bool {
    if roof_level(near, at) || roof_higher(near, at) {
        return true;
    }
    let ((Some(offset), None) | (None, Some(offset))) = (sides[0], sides[1]) else {
        return false;
    };
    let across = clockwise(offset);
    roof_higher(near, plus(HERE, across)) || roof_higher(near, plus(HERE, across.opposite()))
}

/// `RoofBlockCTBehaviour.getStairMapping`: a stair's tile from its shape and facing alone.
fn stair_context(near: &dyn Near) -> Context {
    let shape = |name: &str| near.is(HERE, "shape", name);
    let mut facing = dir_at(near, HERE, "facing").unwrap_or(Dir::North);
    if shape("outer_left") || shape("inner_left") {
        facing = clockwise(facing).opposite();
    }
    let kind = if shape("inner_left") || shape("inner_right") {
        1
    } else if shape("outer_left") || shape("outer_right") {
        2
    } else {
        0
    };
    // `Direction.get2DDataValue`.
    let rot = match facing {
        Dir::West => 1,
        Dir::North => 2,
        Dir::East => 3,
        _ => 0,
    };
    Context { up: kind == 2, right: kind == 1, left: rot >= 2, down: rot % 2 == 1, ..Context::default() }
}

/// Which of the four weathered window sheets a face takes.
fn weathered_sheet(pos: Pos, face: Dir) -> usize {
    let mut h = 0x9E37_79B9_u32;
    for part in [pos[0], pos[1], pos[2], face.normal()[0] + 3 * face.normal()[1] + 9 * face.normal()[2]] {
        h = (h ^ part as u32).wrapping_mul(0x0100_0193);
        h ^= h >> 15;
    }
    (h >> 7) as usize % 4
}

/// Two crafters are joined (`CrafterHelper.areCraftersConnected`), for a neighbour beside `HERE` or
/// diagonal to it: a grid's crafters all share their controller, so a diagonal one belongs when it is
/// joined to a neighbour that does.
fn crafters_connect(near: &dyn Near, facing: Dir, at: Pos, sides: [Option<Dir>; 2]) -> bool {
    let joined = |at: Pos, side: Dir| crafter_side(facing, side).is_some_and(|key| yes(near, at, key));
    if !same(near, at) || !near.is(at, "facing", facing.name()) {
        return false;
    }
    match sides {
        [Some(side), None] | [None, Some(side)] => joined(HERE, side),
        [Some(a), Some(b)] => (joined(HERE, a) && joined(plus(HERE, a), b)) || (joined(HERE, b) && joined(plus(HERE, b), a)),
        [None, None] => false,
    }
}

/// `FluidTankCTBehaviour.connectsTo`: the block on `side` belongs to the same tank.
fn tanks_connect(near: &dyn Near, at: Pos, side: Dir) -> bool {
    same(near, at)
        && match side {
            Dir::Up => near.is(HERE, "top", "false"),
            Dir::Down => near.is(HERE, "bottom", "false"),
            _ => TANK_SIDES.iter().any(|(dir, key)| *dir == side && yes(near, HERE, key)),
        }
}

/// What a face of the block at the middle of `near` shows: the sheet and the rectangle of it (u0, v0,
/// u1, v1, each 0 to 1). `face` is the side it looks to, `sprite` the one its model gives it. `None`
/// leaves the face as it is.
pub fn pick(table: &Table, near: &dyn Near, face: Dir, sprite: Sprite) -> Option<(Sprite, [f32; 4])> {
    let entry = table.entry(near, HERE)?;
    let vertical = face.axis() == Axis::Y;
    let mut frame = default_frame(face);
    // `getShift`, and the frame where it isn't the default one.
    let shift = match entry.behaviour {
        Behaviour::Encased(shift) => shift,
        Behaviour::Cog { casing, sides } => {
            let axis = axis_at(near, HERE)?;
            frame = cog_frame(axis, sides.is_none(), face);
            match sides {
                _ if axis == face.axis() && cog_shaft(near, HERE, face) => return None,
                Some((upright, flat)) if axis != face.axis() => {
                    if axis == Axis::X || axis == Axis::Z && face.axis() == Axis::X { upright } else { flat }
                }
                _ => casing,
            }
        }
        Behaviour::Plain { side, top } => {
            if vertical {
                top?
            } else {
                side?
            }
        }
        Behaviour::Pane(shift) => {
            frame.flip_h = face.sign() < 0;
            shift
        }
        Behaviour::Weathered { shifts, pane } => {
            if vertical {
                return None;
            }
            frame.flip_h = pane && face.sign() < 0;
            shifts[weathered_sheet(near.world(), face)]
        }
        Behaviour::Trapdoor(shift) => shift,
        Behaviour::Pillar { side, cap } => {
            let axis = axis_at(near, HERE)?;
            frame = pillar_frame(axis, face);
            if face.axis() == axis { cap } else { side }
        }
        Behaviour::Scaffold { outside, inside, top } => {
            if vertical {
                top
            } else if sprite == inside.original {
                inside
            } else {
                outside
            }
        }
        Behaviour::Roof(shift) => {
            if face != Dir::Up {
                return None;
            }
            shift
        }
        Behaviour::Girder(shift) => {
            if vertical || yes(near, HERE, "x") || yes(near, HERE, "z") {
                return None;
            }
            shift
        }
        Behaviour::Chassis { side, end, sticky } => {
            let axis = axis_at(near, HERE)?;
            frame = chassis_frame(axis, face);
            if face.axis() != axis {
                side
            } else if yes(near, HERE, if face.sign() > 0 { "sticky_top" } else { "sticky_bottom" }) {
                sticky
            } else {
                end
            }
        }
        Behaviour::Crafter { front, side, other } => {
            let facing = dir_at(near, HERE, "facing")?;
            if facing.axis() == face.axis() {
                front
            } else {
                let reversed = crafter_reversed(facing, face);
                (frame.flip_h, frame.flip_v) = (reversed, reversed);
                if vertical && facing.axis() != Axis::X { other } else { side }
            }
        }
        Behaviour::Tunnel(shift) => {
            if face != Dir::Up || near.is(HERE, "joined", "none") {
                return None;
            }
            (frame.flip_h, frame.flip_v) = (true, true);
            shift
        }
        Behaviour::Tank { side, top, inner } => {
            if !vertical {
                side
            } else if sprite == inner.original {
                inner
            } else {
                top
            }
        }
    };
    if sprite != shift.original {
        return None;
    }

    // `getDataType` and `buildContext`.
    if matches!(entry.behaviour, Behaviour::Roof(_)) && dir_at(near, HERE, "facing").is_some() && near.is(HERE, "half", "bottom")
    {
        let ty = CtType::RoofStair;
        return Some((shift.target, unit(ty.tile(ty.texture_index(&stair_context(near))))));
    }
    let context = build_context_with(face, frame, shift.ty.requirement(), |at, sides| {
        let towards = sides[0].or(sides[1]).unwrap_or(face);
        match entry.behaviour {
            Behaviour::Encased(_) => encased_connects(table, near, at, face),
            Behaviour::Cog { sides, .. } => {
                let axis = axis_at(near, HERE);
                if sides.is_none() || axis == Some(face.axis()) {
                    return encased_connects(table, near, at, face);
                }
                (same(near, at) && axis_at(near, at) == axis)
                    || axis.is_some() && large_cog_axis(near, plus(at, face)) == axis
            }
            Behaviour::Plain { .. } | Behaviour::Weathered { pane: false, .. } => plain_connects(near, at, face),
            Behaviour::Pane(_) | Behaviour::Weathered { .. } => same(near, at),
            Behaviour::Trapdoor(_) => same(near, at) && trapdoors_connect(near, at, towards),
            Behaviour::Pillar { .. } => {
                axis_at(near, HERE).is_some_and(|axis| pillar_connects(near, at, axis, face, sides))
            }
            Behaviour::Scaffold { .. } => {
                // The blocks here are only half high (`bottom`), so one above hides nothing but a top.
                same(near, at)
                    && yes(near, HERE, "bottom")
                    && yes(near, at, "bottom")
                    && !(face == Dir::Down && same(near, plus(at, face)))
            }
            Behaviour::Roof(_) => roof_connects(near, at, sides),
            Behaviour::Girder(_) => same(near, at) && !yes(near, at, "x") && !yes(near, at, "z"),
            Behaviour::Chassis { .. } => {
                let axis = axis_at(near, HERE);
                let kind = if axis == Some(face.axis()) {
                    // The one in front hides it only when it is a chassis along the same axis.
                    same(near, at) && !(same(near, plus(at, face)) && axis_at(near, plus(at, face)) == axis)
                } else {
                    same(near, at)
                };
                kind && axis_at(near, at) == axis
            }
            Behaviour::Crafter { .. } => {
                dir_at(near, HERE, "facing").is_some_and(|facing| crafters_connect(near, facing, at, sides))
            }
            Behaviour::Tunnel(_) => {
                let side = if at[2] > 0 { "left" } else { "right" };
                near.is(HERE, "joined", side) || near.is(HERE, "joined", "both")
            }
            Behaviour::Tank { .. } => tanks_connect(near, at, towards),
        }
    });
    Some((shift.target, unit(shift.ty.tile(shift.ty.texture_index(&context)))))
}

/// A rectangle in texels as parts of the sheet.
fn unit(tile: [f32; 4]) -> [f32; 4] {
    tile.map(|c| c / 16.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A few blocks, written `create:block[key=value,...]`; anything else is air.
    struct Blocks(Vec<(Pos, String, Vec<(String, String)>)>);

    impl Blocks {
        fn of(blocks: &[(Pos, &str)]) -> Self {
            Self(
                blocks
                    .iter()
                    .map(|(at, text)| {
                        let (id, rest) = text.split_once('[').unwrap_or((text, ""));
                        let properties = rest
                            .trim_end_matches(']')
                            .split(',')
                            .filter_map(|p| p.split_once('='))
                            .map(|(k, v)| (k.to_owned(), v.to_owned()))
                            .collect();
                        (*at, format!("create:{id}"), properties)
                    })
                    .collect(),
            )
        }
    }

    impl Near for Blocks {
        fn id(&self, at: Pos) -> &str {
            self.0.iter().find(|b| b.0 == at).map_or("minecraft:air", |b| &b.1)
        }
        fn is(&self, at: Pos, key: &str, value: &str) -> bool {
            self.0.iter().find(|b| b.0 == at).is_some_and(|b| b.2.iter().any(|(k, v)| k == key && v == value))
        }
        fn world(&self) -> Pos {
            [10, 64, -3]
        }
    }

    fn sprite(name: &str) -> Sprite {
        let name = format!("create:block/{name}");
        TABLE.sprites.iter().position(|s| *s == name).unwrap_or_else(|| panic!("no sprite {name}")) as Sprite
    }

    /// The sheet and the tile's column and row.
    fn tile(blocks: &[(Pos, &str)], face: Dir, original: &str) -> Option<(&'static str, i32, i32)> {
        let (target, uv) = pick(&TABLE, &Blocks::of(blocks), face, sprite(original))?;
        let size = 1.0 / (uv[2] - uv[0]);
        let name = TABLE.sprites[target as usize].strip_prefix("create:block/").unwrap();
        Some((name, (uv[0] * size).round() as i32, (uv[1] * size).round() as i32))
    }

    const CASING: &str = "andesite_casing";
    const SHEET: &str = "andesite_casing_connected";

    #[test]
    fn a_lone_casing_shows_the_sheets_first_tile() {
        for face in Dir::ALL {
            assert_eq!(tile(&[(HERE, CASING)], face, CASING), Some((SHEET, 0, 0)));
        }
    }

    #[test]
    fn casings_join_beside_each_other_but_not_other_casings() {
        let above = |other| tile(&[(HERE, CASING), ([0, 1, 0], other)], Dir::North, CASING);
        assert_eq!(above(CASING), Some((SHEET, 1, 0)));
        assert_eq!(above("brass_casing"), Some((SHEET, 0, 0)));
        assert_eq!(above("stone"), Some((SHEET, 0, 0)));
    }

    #[test]
    fn a_casing_in_front_of_the_neighbour_hides_it() {
        let blocks = [(HERE, CASING), ([0, 1, 0], CASING), ([0, 1, -1], CASING)];
        assert_eq!(tile(&blocks, Dir::North, CASING), Some((SHEET, 0, 0)));
        assert_eq!(tile(&blocks, Dir::South, CASING), Some((SHEET, 1, 0)));
    }

    #[test]
    fn a_wall_of_casings_has_no_border_in_its_middle() {
        let mut blocks = Vec::new();
        for x in -1..=1 {
            for y in -1..=1 {
                blocks.push(([x, y, 0], CASING));
            }
        }
        // All four sides and corners: x = 1 + 2 + 1 + 2, y = 1 + 2 + 2 + 1.
        assert_eq!(tile(&blocks, Dir::South, CASING), Some((SHEET, 6, 6)));
        assert_eq!(tile(&blocks, Dir::North, CASING), Some((SHEET, 6, 6)));
    }

    #[test]
    fn an_encased_shaft_joins_casings_on_the_faces_its_shaft_does_not_leave_by() {
        let blocks = |axis: &str| [(HERE, CASING.to_owned()), ([1, 0, 0], format!("andesite_encased_shaft[axis={axis}]"))];
        let up = |axis: &str| {
            let blocks = blocks(axis);
            tile(&blocks.each_ref().map(|(at, b)| (*at, b.as_str())), Dir::Up, CASING)
        };
        assert_ne!(up("x"), Some((SHEET, 0, 0)));
        assert_eq!(up("y"), Some((SHEET, 0, 0)));
        // And its own face asks the same of itself.
        let own = [(HERE, "andesite_encased_shaft[axis=y]"), ([1, 0, 0], CASING)];
        assert_eq!(tile(&own, Dir::Up, CASING), Some((SHEET, 0, 0)));
        assert_ne!(tile(&own, Dir::North, CASING), Some((SHEET, 0, 0)));
    }

    #[test]
    fn a_pipe_joins_where_it_is_closed() {
        let other = |open| {
            let pipe = format!("encased_fluid_pipe[up={open}]");
            tile(&[(HERE, "copper_casing"), ([1, 0, 0], &pipe)], Dir::Up, "copper_casing").map(|t| (t.1, t.2))
        };
        assert_eq!(other(true), Some((0, 0)));
        assert_ne!(other(false), Some((0, 0)));
    }

    #[test]
    fn an_encased_cogwheels_open_end_keeps_its_own_look() {
        let cog = "andesite_encased_cogwheel[axis=y,top_shaft=true,bottom_shaft=false]";
        assert_eq!(tile(&[(HERE, cog)], Dir::Up, CASING), None);
        assert_eq!(tile(&[(HERE, cog)], Dir::Down, CASING), Some((SHEET, 0, 0)));
        let side = "andesite_encased_cogwheel_side";
        assert_eq!(tile(&[(HERE, cog)], Dir::North, side), Some(("andesite_encased_cogwheel_side_connected", 0, 0)));
        // A large cogwheel in front of a neighbour on the side opens the side towards it.
        let with = [(HERE, cog), ([1, 0, -1], "large_cogwheel[axis=y]")];
        assert_ne!(tile(&with, Dir::North, side), tile(&[(HERE, cog)], Dir::North, side));
    }

    #[test]
    fn windows_join_upwards_and_leave_their_ends_alone() {
        let blocks = [(HERE, "oak_window"), ([0, 1, 0], "oak_window"), ([1, 0, 0], "oak_window")];
        let sheet = "palettes/oak_window_connected";
        assert_eq!(tile(&blocks, Dir::North, "palettes/oak_window"), Some((sheet, 1, 0)));
        assert_eq!(tile(&blocks, Dir::Up, "palettes/oak_window"), None);
    }

    #[test]
    fn a_pane_is_mirrored_on_its_far_side() {
        let blocks = [(HERE, "framed_glass_pane"), ([1, 0, 0], "framed_glass_pane")];
        // The neighbour is to the right from the south and to the left from the north; the pane's
        // two faces share one texture, so both take the same tile.
        let [north, south] = [Dir::North, Dir::South].map(|face| tile(&blocks, face, "palettes/framed_glass"));
        assert_eq!(north, south);
        let glass = [(HERE, "framed_glass"), ([1, 0, 0], "framed_glass")];
        let [north, south] = [Dir::North, Dir::South].map(|face| tile(&glass, face, "palettes/framed_glass"));
        assert_ne!(north, south);
    }

    #[test]
    fn weathered_windows_use_all_four_sheets() {
        let mut seen = std::collections::BTreeSet::new();
        for x in 0..32 {
            seen.insert(weathered_sheet([x, 70, 5], Dir::North));
        }
        assert_eq!(seen.len(), 4);
    }

    #[test]
    fn trapdoors_join_in_their_own_plane() {
        let at = |here: &str, there: &str, towards: Dir| {
            let [here, there] = [here, there].map(|s| format!("framed_glass_trapdoor[{s}]"));
            trapdoors_connect(&Blocks::of(&[(HERE, &here), (towards.normal(), &there)]), towards.normal(), towards)
        };
        let shut = "open=false,half=top,facing=north";
        assert!(at(shut, "open=false,half=top,facing=east", Dir::West));
        assert!(!at(shut, "open=false,half=bottom,facing=north", Dir::West));
        assert!(at(shut, "open=false,half=bottom,facing=north", Dir::Up));
        let open = "open=true,half=top,facing=north";
        assert!(at(open, open, Dir::West));
        assert!(!at(open, open, Dir::North));
        assert!(at(open, "open=true,half=top,facing=south", Dir::North));
        assert!(!at(open, shut, Dir::West));
    }

    #[test]
    fn a_chassis_joins_along_its_axis_only_with_its_own_kind() {
        let long = [(HERE, "linear_chassis[axis=y]"), ([0, 1, 0], "linear_chassis[axis=y]")];
        assert_ne!(tile(&long, Dir::North, "linear_chassis_side"), Some(("linear_chassis_side_connected", 0, 0)));
        let turned = [(HERE, "linear_chassis[axis=y]"), ([0, 1, 0], "linear_chassis[axis=x]")];
        assert_eq!(tile(&turned, Dir::North, "linear_chassis_side"), Some(("linear_chassis_side_connected", 0, 0)));
        let sticky = [(HERE, "linear_chassis[axis=y,sticky_top=true]")];
        assert_eq!(
            tile(&sticky, Dir::Up, "linear_chassis_end_sticky"),
            Some(("linear_chassis_end_sticky_connected", 0, 0))
        );
        assert_eq!(tile(&sticky, Dir::Up, "linear_chassis_end"), None);
    }

    #[test]
    fn a_chassis_side_shows_the_same_tile_whichever_way_it_lies() {
        // Two in a row: the one towards the axis's positive end is "up" on every side face.
        for (axis, name) in [(Axis::X, "x"), (Axis::Y, "y"), (Axis::Z, "z")] {
            let chassis = format!("linear_chassis[axis={name}]");
            let blocks = [(HERE, chassis.as_str()), (positive(axis).normal(), chassis.as_str())];
            for face in Dir::ALL.into_iter().filter(|face| face.axis() != axis) {
                let (_, col, row) = tile(&blocks, face, "linear_chassis_side").unwrap();
                assert_eq!(row, 0, "{axis:?} {face:?}");
                assert!(col == 1 || col == 2, "{axis:?} {face:?} {col}");
            }
        }
    }

    #[test]
    fn joined_crafters_share_a_front() {
        let crafter = |joined: &str| format!("mechanical_crafter[facing=north,pointing=up{joined}]");
        let (alone, up) = (crafter(""), crafter(",joined_up=true"));
        let front = |here: &str| tile(&[(HERE, here), ([0, 1, 0], &alone)], Dir::North, "brass_casing");
        assert_eq!(front(&alone), Some(("brass_casing_connected", 0, 0)));
        assert_eq!(front(&up), Some(("brass_casing_connected", 1, 0)));
        assert_eq!(crafter_side(Dir::North, Dir::East), Some("joined_cw"));
        assert_eq!(crafter_side(Dir::North, Dir::West), Some("joined_ccw"));
        assert_eq!(crafter_side(Dir::North, Dir::South), None);
    }

    #[test]
    fn a_square_of_crafters_joins_its_corner() {
        let c = |joined: &str| format!("mechanical_crafter[facing=north,pointing=up,{joined}]");
        let (a, b, d, e) = (
            c("joined_up=true,joined_cw=true"),
            c("joined_down=true,joined_cw=true"),
            c("joined_up=true,joined_ccw=true"),
            c("joined_down=true,joined_ccw=true"),
        );
        let whole = [(HERE, a.as_str()), ([0, 1, 0], &b), ([1, 0, 0], &d), ([1, 1, 0], &e)];
        let without = &whole[..3];
        assert_ne!(tile(&whole, Dir::North, "brass_casing"), tile(without, Dir::North, "brass_casing"));
    }

    #[test]
    fn a_tunnel_that_does_not_distribute_keeps_its_top() {
        let top = |joined: &str| {
            let tunnel = format!("brass_tunnel[axis=x,joined={joined}]");
            tile(&[(HERE, &tunnel)], Dir::Up, "tunnel/brass_tunnel_top").map(|t| (t.1, t.2))
        };
        assert_eq!(top("none"), None);
        assert_eq!(top("alone"), Some((0, 0)));
        // Up is north with both ways reversed: the left tunnel (south) is "up".
        assert_eq!(top("left"), Some((1, 0)));
        assert_eq!(top("right"), Some((0, 1)));
        assert_eq!(top("both"), Some((1, 1)));
        assert_eq!(TunnelJoin::of(false, false, false).name(), "none");
        assert_eq!(TunnelJoin::of(true, false, false).name(), "alone");
        assert_eq!(TunnelJoin::of(true, false, true).name(), "right");
    }

    #[test]
    fn a_tank_joins_only_its_own_blocks() {
        let lone = "fluid_tank[top=true,bottom=true]";
        let beside = [(HERE, lone), ([1, 0, 0], lone)];
        assert_eq!(tile(&beside, Dir::North, "fluid_tank"), Some(("fluid_tank_connected", 0, 3)));
        let tall = [(HERE, "fluid_tank[top=false,bottom=true]"), ([0, 1, 0], "fluid_tank[top=true,bottom=false]")];
        assert_eq!(tile(&tall, Dir::North, "fluid_tank"), Some(("fluid_tank_connected", 0, 2)));
        let wide = [(HERE, "fluid_tank[top=true,bottom=true,joined_east=true]"), ([1, 0, 0], lone)];
        assert_ne!(tile(&wide, Dir::Up, "fluid_tank_top"), tile(&beside, Dir::Up, "fluid_tank_top"));
        assert_ne!(tile(&wide, Dir::Up, "fluid_tank_inner"), None);
    }

    #[test]
    fn a_girder_pole_joins_only_poles() {
        let pole = "metal_girder[x=false,z=false]";
        let sheet = "girder_pole_side_connected";
        assert_eq!(tile(&[(HERE, pole), ([0, 1, 0], pole)], Dir::West, "girder_pole_side"), Some((sheet, 1, 0)));
        let beam = [(HERE, pole), ([0, 1, 0], "metal_girder[x=true,z=false]")];
        assert_eq!(tile(&beam, Dir::West, "girder_pole_side"), Some((sheet, 0, 0)));
    }

    #[test]
    fn a_roof_slopes_towards_its_open_side() {
        let roof = "copper_shingles";
        let sheet = "copper/copper_shingles_top_connected";
        let original = "copper/copper_roof_top";
        assert_eq!(tile(&[(HERE, roof)], Dir::Up, original), Some((sheet, 1, 1)));
        assert_eq!(tile(&[(HERE, roof)], Dir::North, original), None);
        // A row along x with one more row behind it (south): the edge is on the north.
        let edge: Vec<_> = (-1..=1).flat_map(|x| [([x, 0, 0], roof), ([x, 0, 1], roof)]).collect();
        assert_eq!(tile(&edge, Dir::Up, original), Some((sheet, 1, 0)));
        // A stair's tile comes from its facing alone.
        let stair = |facing: &str| {
            let stair = format!("copper_shingle_stairs[half=bottom,shape=straight,facing={facing}]");
            tile(&[(HERE, &stair)], Dir::Up, original).unwrap()
        };
        assert_eq!(["south", "west", "north", "east"].map(stair).map(|t| t.1 + 4 * t.2), [1, 6, 9, 4]);
    }

    #[test]
    fn a_pillar_joins_the_columns_its_state_names() {
        let sheet = "palettes/stone_types/pillar/andesite_cut_pillar_connected";
        let original = "palettes/stone_types/pillar/andesite_cut_pillar";
        let (apart, joined) = ("andesite_pillar[axis=y]", "andesite_pillar[axis=y,east=true]");
        let two = |here: &'static str| tile(&[(HERE, here), ([1, 0, 0], "andesite_pillar[axis=y,west=true]")], Dir::North, original);
        assert_eq!(two(apart), Some((sheet, 0, 3)));
        assert_ne!(two(joined), Some((sheet, 0, 3)));
        let tall = [(HERE, apart), ([0, 1, 0], apart)];
        assert_eq!(tile(&tall, Dir::North, original), Some((sheet, 0, 2)));
    }

    #[test]
    fn a_pillars_sides_are_named_as_create_names_them() {
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            let mut names: Vec<_> = Dir::ALL.into_iter().filter_map(|side| pillar_side(axis, side)).collect();
            names.sort_unstable();
            assert_eq!(names, ["east", "north", "south", "west"]);
        }
    }

    #[test]
    fn every_shift_names_two_sprites_of_the_table() {
        assert!(TABLE.sprites.iter().all(|s| s.starts_with("create:block/")));
        let sheets = TABLE.sprites.iter().filter(|s| s.ends_with("_connected")).count();
        assert!(sheets > 60, "{sheets}");
        assert!(TABLE.blocks.len() > 120, "{}", TABLE.blocks.len());
    }

    /// `cargo test -- --ignored print_the_table --nocapture`: the names, to compare with Create's jar.
    #[test]
    #[ignore]
    fn print_the_table() {
        for sprite in &TABLE.sprites {
            println!("sprite {sprite}");
        }
        for block in TABLE.blocks.keys() {
            println!("block {block}");
        }
    }
}
