//! How Create's tools look when they are held: the parts its item renderers draw over the item's own model, where they stand
//! this moment, and the poses of the hand that holds them (`ExtendoGripItemRenderer`, `PotatoCannonItemRenderer`,
//! `SymmetryWandItemRenderer`, `WorldshaperItemRenderer`, `LinkedControllerItemRenderer`, `ExtendoGripRenderHandler`,
//! `ShootableGadgetRenderHandler` with its two gadgets).
//!
//! [`parts`] serves both views: every place an item is drawn in (a slot, the ground, another player's hand) asks with no
//! [`InHand`], the first-person hand with one. All poses are lists of [`Op`]s, applied in order as a pose stack's steps.
//!
//! Known differences from Create:
//! - Away from the first-person hand the lit parts (the wand's and the Worldshaper's cores) are lit as the item is: the game
//!   gives such a part no light of its own.
//! - The Worldshaper's core pulses in every slot; Create's follows the shot in the slot of the one in the hand.
//! - Whether a block's item is 3D (`isGui3d`) can't be asked of the game: [`flat_block_item`] goes by the name.

use super::sandpaper_hand::Op;
use crate::Dir;

const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];
const Z: [f32; 3] = [0.0, 0.0, 1.0];
const TEXEL: f32 = 1.0 / 16.0;

/// The tools Create draws in parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    ExtendoGrip,
    PotatoCannon,
    SymmetryWand,
    Worldshaper,
    LinkedController,
}

impl Tool {
    pub const ALL: [Tool; 5] =
        [Tool::ExtendoGrip, Tool::PotatoCannon, Tool::SymmetryWand, Tool::Worldshaper, Tool::LinkedController];

    pub fn id(self) -> &'static str {
        match self {
            Tool::ExtendoGrip => "create:extendo_grip",
            Tool::PotatoCannon => "create:potato_cannon",
            Tool::SymmetryWand => "create:wand_of_symmetry",
            Tool::Worldshaper => "create:handheld_worldshaper",
            Tool::LinkedController => "create:linked_controller",
        }
    }

    pub fn of(id: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|tool| tool.id() == id)
    }

    /// Whether the hand handler of the shooting gadgets draws it (`ShootableGadgetRenderHandler.appliesTo`).
    pub fn shoots(self) -> bool {
        matches!(self, Tool::PotatoCannon | Tool::Worldshaper)
    }
}

/// The light a part is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    /// The hand's own.
    World,
    /// Block and sky light, 0 to 15, with no shading by direction.
    Glow { block: u8, sky: u8 },
    /// Block and sky light, 0 to 15, shaded.
    Level { block: u8, sky: u8 },
}

const FULL: Light = Light::Glow { block: 15, sky: 15 };

/// One model of a tool, moved by `ops` about the item's centre.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub model: &'static str,
    pub ops: Vec<Op>,
    pub light: Light,
}

/// What only the first-person hand shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct InHand {
    /// How far the grip is out, or the gadget's shot has gone, before the renderer's own curve.
    pub animation: f32,
    /// The grip holds a block (`DEPLOYER_HAND_HOLDING`).
    pub holds_block: bool,
    pub controller: Controller,
}

/// The Linked Controller in the hand while it is in use.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controller {
    /// `MODE != IDLE`.
    pub active: bool,
    /// `MODE == BIND`: the buttons' light goes up and down.
    pub binding: bool,
    /// How far each button is in, 0 to 1.
    pub pressed: [f32; 6],
}

pub const HAND_POINTING: &str = "create:block/deployer/hand_pointing";
pub const HAND_PUNCHING: &str = "create:block/deployer/hand_punching";
pub const HAND_HOLDING: &str = "create:block/deployer/hand_holding";

const GRIP: &str = "create:item/extendo_grip/item";
const GRIP_COG: &str = "create:item/extendo_grip/cog";
const THIN_SHORT: &str = "create:item/extendo_grip/thin_short";
const WIDE_SHORT: &str = "create:item/extendo_grip/wide_short";
const THIN_LONG: &str = "create:item/extendo_grip/thin_long";
const WIDE_LONG: &str = "create:item/extendo_grip/wide_long";
const CANNON: &str = "create:item/potato_cannon/item";
const CANNON_COG: &str = "create:item/potato_cannon/cog";
const WAND: &str = "create:item/wand_of_symmetry/item";
const WAND_CORE: &str = "create:item/wand_of_symmetry/core";
const WAND_GLOW: &str = "create:item/wand_of_symmetry/core_glow";
const WAND_BITS: &str = "create:item/wand_of_symmetry/bits";
const SHAPER: &str = "create:item/handheld_worldshaper/item";
const SHAPER_CORE: &str = "create:item/handheld_worldshaper/core";
const SHAPER_GLOW: &str = "create:item/handheld_worldshaper/core_glow";
const SHAPER_ACCELERATOR: &str = "create:item/handheld_worldshaper/accelerator";
const CONTROLLER: &str = "create:item/linked_controller/item";
const CONTROLLER_POWERED: &str = "create:item/linked_controller/powered";
const CONTROLLER_BUTTON: &str = "create:item/linked_controller/button";

/// Every model [`parts`] can name.
pub const MODELS: [&str; 22] = [
    HAND_POINTING, HAND_PUNCHING, HAND_HOLDING, GRIP, GRIP_COG, THIN_SHORT, WIDE_SHORT, THIN_LONG, WIDE_LONG, CANNON,
    CANNON_COG, WAND, WAND_CORE, WAND_GLOW, WAND_BITS, SHAPER, SHAPER_CORE, SHAPER_GLOW, SHAPER_ACCELERATOR, CONTROLLER,
    CONTROLLER_POWERED, CONTROLLER_BUTTON,
];

/// A pose stack that remembers its steps; `clone` is `pushPose`.
#[derive(Clone, Default)]
struct Pose(Vec<Op>);

impl Pose {
    fn moved(&mut self, by: [f32; 3]) -> &mut Self {
        self.0.push(Op::Translate(by));
        self
    }

    fn turned(&mut self, axis: [f32; 3], degrees: f32) -> &mut Self {
        self.0.push(Op::Rotate(axis, degrees));
        self
    }

    fn scaled(&mut self, by: [f32; 3]) -> &mut Self {
        self.0.push(Op::Scale(by));
        self
    }

    fn part(&self, model: &'static str, light: Light) -> Part {
        Part { model, ops: self.0.clone(), light }
    }
}

/// The parts of `tool` at `time` (the client's clock in ticks, `AnimationTickHolder.getRenderTime`), in the space of the
/// item's model about its centre.
pub fn parts(tool: Tool, time: f32, hand: Option<&InHand>) -> Vec<Part> {
    match tool {
        Tool::ExtendoGrip => grip(time, hand),
        Tool::PotatoCannon => {
            // The cog turns with time, and once more with a shot.
            let shot = hand.map_or(0.0, |hand| shot(hand.animation));
            let mut cog = Pose::default();
            let up = 0.5 * TEXEL;
            cog.moved([0.0, up, 0.0]).turned(Z, (time * -2.5 + 360.0 * shot) % 360.0).moved([0.0, -up, 0.0]);
            vec![Pose::default().part(CANNON, Light::World), cog.part(CANNON_COG, Light::World)]
        }
        Tool::SymmetryWand => {
            let seconds = time / 20.0;
            let mut bits = Pose::default();
            bits.moved([0.0, seconds.sin() * 0.05, 0.0]).turned(Y, seconds * -10.0 % 360.0);
            let still = Pose::default();
            vec![still.part(WAND, Light::World), still.part(WAND_CORE, FULL), still.part(WAND_GLOW, FULL), bits.part(WAND_BITS, FULL)]
        }
        Tool::Worldshaper => {
            let seconds = time / 20.0;
            let (pulse, shot) = match hand {
                Some(hand) => (shot(hand.animation), shot(hand.animation)),
                None => ((seconds * 5.0).sin(), 0.0),
            };
            let bright = (15.0 * pulse.clamp(0.0, 1.0)) as u8;
            let glow = Light::Glow { block: bright, sky: bright.max(4) };
            let still = Pose::default();
            let mut accelerator = Pose::default();
            accelerator
                .moved([0.0, -0.155, 0.0])
                .turned(Z, (seconds * -25.0 + 360.0 * shot) % 360.0)
                .moved([0.0, 0.155, 0.0]);
            vec![
                still.part(SHAPER, Light::World),
                still.part(SHAPER_CORE, glow),
                still.part(SHAPER_GLOW, glow),
                accelerator.part(SHAPER_ACCELERATOR, Light::World),
            ]
        }
        Tool::LinkedController => controller(time, hand.map(|hand| hand.controller).unwrap_or_default()),
    }
}

/// `clamp(animation * 5, 0, 1)`: a shot starts at 0.2.
fn shot(animation: f32) -> f32 {
    (animation * 5.0).clamp(0.0, 1.0)
}

/// `ExtendoGripItemRenderer.render`: the grip, its four bars and two ends, the hand at their end and the cog.
fn grip(time: f32, hand: Option<&InHand>) -> Vec<Part> {
    let out = hand.map_or(0.25, |hand| hand.animation).powi(3);
    let extension = 24.0 + (156.0 - 24.0) * out;
    let half = extension / 2.0;
    let opposite = 180.0 - extension;
    let centre = [0.0, 0.5, 0.5];
    let back = [0.0, -0.5, -0.5];
    let light = Light::World;
    let mut all = vec![Pose::default().part(GRIP, light)];

    let mut bits = Pose::default();
    bits.moved([0.0, TEXEL, -7.0 * TEXEL]).scaled([1.0, 1.0, 1.0 + out]);

    let mut one = bits.clone();
    one.turned(X, -half).moved(centre);
    all.push(one.part(THIN_SHORT, light));
    one.moved(back).moved([0.0, 5.5 * TEXEL, 0.0]).turned(X, -opposite).moved(centre);
    all.push(one.part(WIDE_LONG, light));
    one.moved(back).moved([0.0, 11.0 * TEXEL, 0.0]).turned(X, opposite).moved(centre).moved([0.0, 0.5 * TEXEL, 0.0]);
    all.push(one.part(THIN_SHORT, light));

    let mut two = bits;
    two.turned(X, -180.0 + half).moved(centre);
    all.push(two.part(WIDE_SHORT, light));
    two.moved(back).moved([0.0, 5.5 * TEXEL, 0.0]).turned(X, opposite).moved(centre);
    all.push(two.part(THIN_LONG, light));
    two.moved(back).moved([0.0, 11.0 * TEXEL, 0.0]).turned(X, -opposite).moved(centre).moved([0.0, 0.5 * TEXEL, 0.0]);
    all.push(two.part(WIDE_SHORT, light));

    two.moved(back)
        .moved([0.0, 5.5 * TEXEL, 0.0])
        .turned(X, 180.0 - half)
        .turned(Y, 180.0)
        .moved([0.0, 0.0, -4.0 * TEXEL])
        .scaled([1.0, 1.0, 1.0 / (1.0 + out)]);
    all.push(two.part(
        match hand {
            None => HAND_POINTING,
            Some(hand) if hand.holds_block => HAND_HOLDING,
            Some(_) => HAND_PUNCHING,
        },
        light,
    ));

    let turn = time * -2.0 + if hand.is_some() { 360.0 * out } else { 0.0 };
    let mut cog = Pose::default();
    cog.moved([0.0, TEXEL, 0.0]).turned(Z, turn % 360.0).moved([0.0, -TEXEL, 0.0]);
    all.push(cog.part(GRIP_COG, light));
    all
}

/// Where the six buttons stand, in texels (`LinkedControllerItemRenderer.render`): forward, back, left, right, jump, sneak in
/// the order Create draws them.
const BUTTONS: [[f32; 2]; 6] = [[2.0, 8.0], [6.0, 8.0], [4.0, 10.0], [4.0, 6.0], [3.0, 3.0], [5.0, 3.0]];

fn controller(time: f32, state: Controller) -> Vec<Part> {
    if !state.active {
        return vec![Pose::default().part(CONTROLLER, Light::World)];
    }
    let mut all = vec![Pose::default().part(CONTROLLER_POWERED, Light::World)];
    let light = if state.binding {
        Light::Level { block: 0, sky: (5.0 + 10.0 * ((time / 4.0).sin() + 1.0) / 2.0) as u8 }
    } else {
        Light::World
    };
    for ([x, z], pressed) in BUTTONS.into_iter().zip(state.pressed) {
        let mut pose = Pose::default();
        pose.moved([x * TEXEL, -0.75 * TEXEL * pressed, z * TEXEL]);
        all.push(pose.part(CONTROLLER_BUTTON, light));
    }
    all
}

/// The 3 x 4 row-major transform of `ops` about the centre of a model whose origin is its corner.
pub fn matrix(ops: &[Op]) -> [f32; 12] {
    let mut m = [1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 0.0, 0.5, 0.0, 0.0, 1.0, 0.5];
    for op in ops.iter().chain(std::iter::once(&Op::Translate([-0.5; 3]))) {
        m = step(&m, op);
    }
    m
}

/// `m` followed by `op`.
fn step(m: &[f32; 12], op: &Op) -> [f32; 12] {
    let by: [f32; 12] = match *op {
        Op::Translate([x, y, z]) => [1.0, 0.0, 0.0, x, 0.0, 1.0, 0.0, y, 0.0, 0.0, 1.0, z],
        Op::Scale([x, y, z]) => [x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0],
        Op::Rotate([x, y, z], degrees) => {
            let (s, c) = degrees.to_radians().sin_cos();
            let t = 1.0 - c;
            [
                t * x * x + c, t * x * y - s * z, t * x * z + s * y, 0.0,
                t * x * y + s * z, t * y * y + c, t * y * z - s * x, 0.0,
                t * x * z - s * y, t * y * z + s * x, t * z * z + c, 0.0,
            ]
        }
    };
    std::array::from_fn(|i| {
        let (row, column) = (i / 4 * 4, i % 4);
        let turned: f32 = (0..3).map(|k| m[row + k] * by[k * 4 + column]).sum();
        if column == 3 { turned + m[row + 3] } else { turned }
    })
}

fn side(left: bool) -> f32 {
    if left { -1.0 } else { 1.0 }
}

/// The model's `firstperson_righthand` (`ItemTransform.apply`; all five models use it for both hands but the controller,
/// whose left hand has its own), after which the model is drawn about its centre.
pub fn display(tool: Tool, left: bool) -> Vec<Op> {
    let (rotation, translation, scale): ([f32; 3], [f32; 3], f32) = match tool {
        Tool::ExtendoGrip => ([11.0, 11.0, 0.0], [0.25, 2.25, 2.75], 0.5),
        Tool::PotatoCannon => ([5.0, 5.0, 5.0], [0.25, 5.0, 0.75], 1.0),
        Tool::SymmetryWand => ([15.0, 0.0, 0.0], [0.0, 0.0, -2.0], 0.6),
        Tool::Worldshaper => ([10.0, 0.0, 10.0], [1.0, 4.0, 1.0], 1.0),
        Tool::LinkedController if left => ([0.0, 71.0, 17.0], [1.13, 3.0, 1.13], 0.68),
        Tool::LinkedController => ([0.0, -90.0, -13.0], [1.13, 3.0, 1.13], 0.68),
    };
    let flip = side(left);
    vec![
        Op::Translate([flip * translation[0] * TEXEL, translation[1] * TEXEL, translation[2] * TEXEL]),
        Op::Rotate(X, rotation[0]),
        Op::Rotate(Y, flip * rotation[1]),
        Op::Rotate(Z, flip * rotation[2]),
        Op::Scale([scale; 3]),
    ]
}

/// Vanilla's place of an item in a hand that swings (`applyItemArmTransform`, `applyItemArmAttackTransform`): `equip` is how
/// far the hand is down, 0 to 1.
pub fn arm(left: bool, equip: f32, swing: f32) -> Vec<Op> {
    use std::f32::consts::{PI, TAU};
    let flip = side(left);
    let root = swing.sqrt();
    let turn = (root * PI).sin();
    vec![
        Op::Translate([flip * 0.56, -0.52 - equip * 0.6, -0.72]),
        Op::Translate([flip * -0.4 * turn, 0.2 * (root * TAU).sin(), -0.2 * (swing * PI).sin()]),
        Op::Rotate(Y, flip * (45.0 - (swing * swing * PI).sin() * 20.0)),
        Op::Rotate(Z, flip * turn * -20.0),
        Op::Rotate(X, turn * -80.0),
        Op::Rotate(Y, flip * -45.0),
    ]
}

/// The controller comes up in front of the eyes while it is used: `equip` is how far, 0 to 1. After [`display`].
pub fn controller_raised(left: bool, equip: f32) -> Vec<Op> {
    let flip = side(left);
    vec![
        Op::Translate([0.0, equip / 4.0, equip / 4.0 * flip]),
        Op::Rotate(Y, equip * -30.0 * flip),
        Op::Rotate(Z, equip * -30.0),
    ]
}

/// The player's own arm holding a gadget, after its place: Create's copy of vanilla's `renderPlayerArm`.
fn bare_arm(pose: &mut Pose, flip: f32) {
    pose.moved([flip * -1.0, 3.6, 3.5])
        .turned(Z, flip * 120.0)
        .turned(X, 200.0)
        .turned(Y, flip * -135.0)
        .moved([flip * 5.6, 0.0, 0.0])
        .turned(Y, flip * 40.0);
}

/// Where a gadget and its arm are in a swing: the shift, and the turns about y and z.
fn gadget_swing(swing: f32) -> ([f32; 3], f32, f32) {
    use std::f32::consts::{PI, TAU};
    let root = swing.sqrt();
    let turn = (root * PI).sin();
    ([-0.3 * turn, 0.4 * (root * TAU).sin(), -0.4 * (swing * PI).sin()], turn * 70.0, (swing * swing * PI).sin() * -20.0)
}

/// `ShootableGadgetRenderHandler.onRenderPlayerHand` for the arm: draw the player's arm after it.
pub fn gadget_arm(tool: Tool, left: bool, equip: f32, swing: f32, recoil: f32) -> Vec<Op> {
    let flip = side(left);
    let ([x, y, z], about_y, about_z) = gadget_swing(swing);
    let mut pose = Pose::default();
    pose.moved([flip * (x + 0.64 - 0.1), y - 0.4 - equip * 0.6, z - 0.72 + 0.3 + recoil])
        .turned(Y, flip * 75.0)
        .turned(Y, flip * about_y)
        .turned(Z, flip * about_z);
    bare_arm(&mut pose, flip);
    if tool == Tool::PotatoCannon {
        pose.moved([flip * -0.09, -0.275, -0.25]).turned(Z, flip * -10.0);
    }
    pose.0
}

/// The same for the gadget: [`display`] and the parts come after it.
pub fn gadget_tool(tool: Tool, left: bool, equip: f32, swing: f32, recoil: f32) -> Vec<Op> {
    let flip = side(left);
    let ([x, y, z], about_y, about_z) = gadget_swing(swing);
    let mut pose = Pose::default();
    pose.moved([flip * (x + 0.64 - 0.1), y - 0.4 - equip * 0.6, z - 0.72 - 0.1 + recoil])
        .turned(Y, flip * about_y)
        .turned(Z, flip * about_z);
    if tool == Tool::PotatoCannon {
        pose.moved([flip * -0.1, 0.0, 0.14]).scaled([0.75; 3]).turned(X, recoil * 80.0);
    } else {
        pose.moved([flip * -0.1, 0.1, -0.4]).turned(Y, flip * 5.0);
    }
    pose.0
}

/// The arm that holds an Extendo Grip (`ExtendoGripRenderHandler.onRenderPlayerHand`). `equip` is a quarter of the hand's, 0
/// with a block in the hand ([`grip_equip`]).
pub fn grip_arm(left: bool, equip: f32) -> Vec<Op> {
    let flip = side(left);
    let mut pose = grip_place(flip, equip);
    pose.turned(Y, flip * 75.0);
    bare_arm(&mut pose, flip);
    pose.moved([flip * 0.05, -0.3, -0.3]);
    pose.0
}

fn grip_place(flip: f32, equip: f32) -> Pose {
    let mut pose = Pose::default();
    pose.moved([flip * (0.64 - 0.1), -0.4 - equip * 0.6, -0.72 + 0.3]);
    pose
}

pub fn grip_equip(equip: f32, holds_block: bool) -> f32 {
    if holds_block { 0.0 } else { equip / 4.0 }
}

/// The grip itself, before its [`display`].
pub fn grip_tool(left: bool, equip: f32) -> Vec<Op> {
    let flip = side(left);
    let mut pose = grip_place(flip, equip);
    pose.moved([flip * -0.1, 0.0, -0.3]);
    pose.0
}

/// What the main hand holds, at the end of an off-hand grip: after [`grip_tool`] and the grip's [`display`]. The item is
/// drawn with its own first-person display after it.
pub fn grip_held(left: bool, animation: f32, solid_block: bool) -> Vec<Op> {
    let flip = side(left);
    let mut pose = Pose::default();
    pose.moved([flip * -0.05, 0.15, -1.2]).moved([0.0, 0.0, animation.powi(3) * -2.25]);
    if solid_block {
        pose.turned(Y, flip * 45.0).moved([flip * 0.15, -0.15, -0.05]).scaled([1.25; 3]);
    }
    pose.0
}

/// How the grip goes out and back: hit, it is out at 0.95 and falls back a tick at a time (`ExtendoGripRenderHandler.tick`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GripSwing {
    now: f32,
    last: f32,
}

impl GripSwing {
    pub const REST: GripSwing = GripSwing { now: 0.0, last: 0.0 };

    pub fn tick(&mut self) {
        self.last = self.now;
        self.now *= self.now.clamp(0.8, 0.99);
    }

    /// The hand is drawn this far into its swing: a new swing sends the grip out.
    pub fn swung(&mut self, swing: f32) {
        if 1.0 - swing > self.now && swing > 0.0 {
            self.now = 0.95;
        }
    }

    pub fn at(self, partial: f32) -> f32 {
        self.last + (self.now - self.last) * partial
    }
}

/// The recoil of the gadgets in the two hands (`ShootableGadgetRenderHandler`), by the arm: left, right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Recoil {
    now: [f32; 2],
    last: [f32; 2],
}

impl Recoil {
    pub const REST: Recoil = Recoil { now: [0.0; 2], last: [0.0; 2] };

    pub fn shoot(&mut self, left: bool) {
        self.now[usize::from(!left)] = 0.2;
    }

    pub fn tick(&mut self) {
        self.last = self.now;
        self.now = self.now.map(|now| now * 0.8);
    }

    pub fn at(&self, left: bool, partial: f32) -> f32 {
        let i = usize::from(!left);
        self.last[i] + (self.now[i] - self.last[i]) * partial
    }

    /// How far down the hand is: a shot changes the stack (its wear), which must not lower it.
    pub fn equip(&self, left: bool, equip: f32) -> f32 {
        if self.now[usize::from(!left)] > 0.01 { 0.0 } else { equip }
    }
}

/// The controller coming up and its buttons going in (`LinkedControllerItemRenderer.tick`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ControllerMotion {
    raised: [f32; 2],
    pressed: [[f32; 2]; 6],
}

impl ControllerMotion {
    pub const REST: ControllerMotion = ControllerMotion { raised: [0.0; 2], pressed: [[0.0; 2]; 6] };

    /// One tick of `Chaser.EXP`: `[last, now]`.
    fn chase(value: &mut [f32; 2], target: f32, speed: f32) {
        value[0] = value[1];
        let rest = target - value[1];
        value[1] = if rest.abs() < 1.0 / 8192.0 { target } else { value[1] + rest * speed };
    }

    pub fn tick(&mut self, active: bool, down: impl Fn(usize) -> bool) {
        Self::chase(&mut self.raised, f32::from(active), 0.2);
        if active {
            for (i, button) in self.pressed.iter_mut().enumerate() {
                Self::chase(button, f32::from(down(i)), 0.4);
            }
        } else {
            self.pressed = [[0.0; 2]; 6];
        }
    }

    pub fn raised(&self, partial: f32) -> f32 {
        self.raised[0] + (self.raised[1] - self.raised[0]) * partial
    }

    pub fn pressed(&self, partial: f32) -> [f32; 6] {
        self.pressed.map(|[last, now]| last + (now - last) * partial)
    }
}

/// Whether the item of block `id` is a flat picture (not `isGui3d`): the block's name tells.
pub fn flat_block_item(id: &str) -> bool {
    let name = id.rsplit(':').next().unwrap_or(id);
    const ENDS: [&str; 24] = [
        "_door", "torch", "_sapling", "_pane", "_bars", "chain", "lantern", "ladder", "rail", "_sign", "candle", "campfire",
        "_tulip", "_orchid", "_mushroom", "_fungus", "_roots", "_coral", "_coral_fan", "vine", "_seeds", "_lichen", "_propagule",
        "_bush",
    ];
    const NAMES: [&str; 28] = [
        "hopper", "cauldron", "brewing_stand", "bell", "redstone", "string", "lever", "tripwire_hook", "repeater", "comparator",
        "poppy", "dandelion", "allium", "azure_bluet", "cornflower", "lily_of_the_valley", "wither_rose", "sunflower", "lilac",
        "peony", "short_grass", "fern", "large_fern", "tall_grass", "seagrass", "kelp", "sugar_cane", "lily_pad",
    ];
    ENDS.iter().any(|end| name.ends_with(end)) || NAMES.contains(&name)
}

/// `ShootableGadgetItemMethods.getGunBarrelVec`: where a gadget's barrel ends, from the eye, for a player looking at `yaw` and
/// `pitch` degrees. `forward` is the barrel in the right hand: aside, up, ahead.
pub fn barrel(yaw: f32, pitch: f32, left: bool, forward: [f64; 3]) -> [f64; 3] {
    let flip = if left { 1.0 } else { -1.0 };
    let (sp, cp) = f64::from(-pitch).to_radians().sin_cos();
    let (sy, cy) = f64::from(-yaw).to_radians().sin_cos();
    let [x, y, z] = [flip * forward[0], forward[1], forward[2]];
    // `Vec3.xRot`, then `Vec3.yRot`.
    let (y, z) = (y * cp + z * sp, z * cp - y * sp);
    [x * cy + z * sy, y, z * cy - x * sy]
}

/// Where a look from `eye` along `look` meets the plane of `face` of the block at `at`.
pub fn on_face(eye: [f64; 3], look: [f64; 3], at: [i32; 3], face: Dir) -> [f64; 3] {
    let axis = face.axis().index();
    let plane = f64::from(at[axis] + i32::from(face.sign() > 0));
    if look[axis].abs() < 1e-9 {
        return at.map(|c| f64::from(c) + 0.5);
    }
    let far = (plane - eye[axis]) / look[axis];
    [0, 1, 2].map(|i| eye[i] + look[i] * far)
}

/// The Worldshaper's barrel and the Potato Cannon's (`getGunBarrelVec`'s last argument).
pub const SHAPER_BARREL: [f64; 3] = [0.35, -0.1, 1.0];
pub const CANNON_BARREL: [f64; 3] = [0.75, -0.15, 1.5];

/// A Worldshaper's beam fades by 0.6 a tick and is gone under 0.1 (`ZapperRenderHandler.tick`): how bright it is after
/// `ticks`, and `None` once it is over. Its width is an eighth of that, in blocks.
pub fn beam(ticks: u32) -> Option<f32> {
    let bright = 0.6f32.powi(ticks as i32);
    (bright >= 0.1).then_some(bright)
}

/// The four long sides of a beam `width` blocks thick between two points.
pub fn beam_sides(from: [f64; 3], to: [f64; 3], width: f64) -> Option<[[[f64; 3]; 4]; 4]> {
    let cross = |a: [f64; 3], b: [f64; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |v: [f64; 3]| {
        let length = v.iter().map(|c| c * c).sum::<f64>().sqrt();
        (length > 1e-6).then(|| v.map(|c| c / length))
    };
    let along = unit([0, 1, 2].map(|i| to[i] - from[i]))?;
    let side = unit(cross(along, if along[1].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }))?;
    let over = cross(side, along);
    let ring = [[1.0, 1.0], [1.0, -1.0], [-1.0, -1.0], [-1.0, 1.0]]
        .map(|[a, b]| [0, 1, 2].map(|i| (side[i] * a + over[i] * b) * width / 2.0));
    let at = |end: [f64; 3], corner: usize| [0, 1, 2].map(|i| end[i] + ring[corner][i]);
    Some([0, 1, 2, 3].map(|i| {
        let next = (i + 1) % 4;
        [at(from, i), at(from, next), at(to, next), at(to, i)]
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(m: &[f32; 12], [x, y, z]: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|r| m[r * 4] * x + m[r * 4 + 1] * y + m[r * 4 + 2] * z + m[r * 4 + 3])
    }

    fn close(a: [f32; 3], b: [f32; 3]) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4), "{a:?} is not {b:?}");
    }

    #[test]
    fn no_steps_leave_a_model_where_it_is() {
        close(place(&matrix(&[]), [0.25, 1.0, 0.0]), [0.25, 1.0, 0.0]);
    }

    #[test]
    fn a_turn_is_about_the_models_centre() {
        // A quarter turn about y takes +x to -z.
        close(place(&matrix(&[Op::Rotate(Y, 90.0)]), [1.0, 0.5, 0.5]), [0.5, 0.5, 0.0]);
        // Steps act on what comes after them: moved, then turned.
        close(place(&matrix(&[Op::Translate([1.0, 0.0, 0.0]), Op::Rotate(Z, 90.0)]), [1.0, 0.5, 0.5]), [1.5, 1.0, 0.5]);
        close(place(&matrix(&[Op::Scale([1.0, 1.0, 2.0])]), [0.5, 0.5, 1.0]), [0.5, 0.5, 1.5]);
    }

    #[test]
    fn every_part_has_a_listed_model() {
        let hand = InHand { controller: Controller { active: true, ..Default::default() }, ..Default::default() };
        let block = InHand { holds_block: true, ..hand };
        for tool in Tool::ALL {
            assert_eq!(Tool::of(tool.id()), Some(tool));
            for hand in [None, Some(&hand), Some(&block)] {
                for part in parts(tool, 7.0, hand) {
                    assert!(MODELS.contains(&part.model), "{}", part.model);
                }
            }
        }
        assert_eq!(Tool::of("create:wrench"), None);
    }

    #[test]
    fn a_grip_that_goes_out_reaches_further() {
        // How far ahead (-z) the hand's centre is.
        let hand = |animation: f32| {
            let all = parts(Tool::ExtendoGrip, 0.0, Some(&InHand { animation, ..Default::default() }));
            let part = all.iter().find(|part| part.model == HAND_PUNCHING).unwrap();
            place(&matrix(&part.ops), [0.5; 3])
        };
        let (rest, out) = (hand(0.0), hand(0.95));
        assert!(out[2] < rest[2] - 0.5, "{rest:?} {out:?}");
        assert!((rest[0] - 0.5).abs() < 1e-4 && (out[0] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn the_grip_shows_a_hand_for_what_it_does() {
        let shown = |hand: Option<InHand>| parts(Tool::ExtendoGrip, 0.0, hand.as_ref())[7].model;
        assert_eq!(shown(None), HAND_POINTING);
        assert_eq!(shown(Some(InHand::default())), HAND_PUNCHING);
        assert_eq!(shown(Some(InHand { holds_block: true, ..Default::default() })), HAND_HOLDING);
    }

    #[test]
    fn a_swing_sends_the_grip_out_once() {
        let mut grip = GripSwing::REST;
        grip.swung(0.0);
        assert_eq!(grip.at(1.0), 0.0);
        grip.swung(0.2);
        assert_eq!(grip.at(1.0), 0.95);
        grip.tick();
        let after = grip.at(1.0);
        assert!(after < 0.95 && after > 0.85);
        // The same swing a little later doesn't start it again.
        grip.swung(0.3);
        assert_eq!(grip.at(1.0), after);
        for _ in 0..80 {
            grip.tick();
        }
        assert!(grip.at(1.0) < 0.01);
    }

    #[test]
    fn a_shot_kicks_the_arm_that_made_it() {
        let mut recoil = Recoil::REST;
        recoil.shoot(false);
        assert_eq!((recoil.at(false, 1.0), recoil.at(true, 1.0)), (0.2, 0.0));
        assert_eq!((recoil.equip(false, 0.5), recoil.equip(true, 0.5)), (0.0, 0.5));
        recoil.tick();
        assert!((recoil.at(false, 0.5) - 0.18).abs() < 1e-6);
        for _ in 0..20 {
            recoil.tick();
        }
        assert_eq!(recoil.equip(false, 0.5), 0.5);
        assert_eq!(shot(0.2), 1.0);
    }

    #[test]
    fn the_worldshapers_core_lights_up_with_a_shot() {
        let light = |animation| parts(Tool::Worldshaper, 3.0, Some(&InHand { animation, ..Default::default() }))[1].light;
        assert_eq!(light(0.0), Light::Glow { block: 0, sky: 4 });
        assert_eq!(light(0.2), Light::Glow { block: 15, sky: 15 });
    }

    #[test]
    fn the_controller_shows_its_buttons_only_in_use() {
        assert_eq!(parts(Tool::LinkedController, 0.0, None).len(), 1);
        assert_eq!(parts(Tool::LinkedController, 0.0, Some(&InHand::default())).len(), 1);
        let mut motion = ControllerMotion::REST;
        for _ in 0..40 {
            motion.tick(true, |key| key == 2);
        }
        assert!(motion.raised(1.0) > 0.99);
        let pressed = motion.pressed(1.0);
        assert!(pressed[2] > 0.99 && pressed[0] == 0.0);
        let used = InHand { controller: Controller { active: true, binding: false, pressed }, ..Default::default() };
        let all = parts(Tool::LinkedController, 0.0, Some(&used));
        assert_eq!(all.len(), 7);
        close(place(&matrix(&all[3].ops), [0.0; 3]), [0.25, -0.75 / 16.0 * pressed[2], 0.625]);
        motion.tick(false, |_| true);
        assert_eq!(motion.pressed(1.0), [0.0; 6]);
    }

    #[test]
    fn a_hand_at_rest_is_where_vanilla_holds_it() {
        let about_origin = |ops: &[Op]| {
            let m = matrix(ops);
            let p = place(&m, [0.5; 3]);
            p.map(|c| c - 0.5)
        };
        close(about_origin(&arm(false, 0.0, 0.0)), [0.56, -0.52, -0.72]);
        close(about_origin(&arm(true, 1.0, 0.0)), [-0.56, -1.12, -0.72]);
        // The gadgets of the two hands mirror each other.
        for tool in [Tool::PotatoCannon, Tool::Worldshaper] {
            let (right, left) = (about_origin(&gadget_tool(tool, false, 0.1, 0.3, 0.1)), about_origin(&gadget_tool(tool, true, 0.1, 0.3, 0.1)));
            close(right, [-left[0], left[1], left[2]]);
        }
    }

    #[test]
    fn a_barrel_is_ahead_of_the_eye_and_to_its_side() {
        let near = |a: [f64; 3], b: [f64; 3]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6), "{a:?} is not {b:?}");
        // Looking south (+z), the right hand is to the west (-x).
        near(barrel(0.0, 0.0, false, SHAPER_BARREL), [-0.35, -0.1, 1.0]);
        near(barrel(0.0, 0.0, true, SHAPER_BARREL), [0.35, -0.1, 1.0]);
        // Looking west (yaw 90) the right hand is to the north.
        near(barrel(90.0, 0.0, false, SHAPER_BARREL), [-1.0, -0.1, -0.35]);
        // Looking straight down, ahead is down.
        near(barrel(0.0, 90.0, false, [0.0, 0.0, 1.0]), [0.0, -1.0, 0.0]);
    }

    #[test]
    fn a_beam_ends_on_the_face_it_hits() {
        let hit = on_face([0.5, 1.6, 0.5], [0.0, -0.6, 0.8], [0, -1, 2], Dir::Up);
        assert!(hit[1].abs() < 1e-9 && (hit[2] - (0.5 + 1.6 / 0.6 * 0.8)).abs() < 1e-9);
        assert_eq!(on_face([0.5; 3], [1.0, 0.0, 0.0], [4, 0, 0], Dir::West), [4.0, 0.5, 0.5]);
    }

    #[test]
    fn a_beam_lasts_five_ticks() {
        assert_eq!(beam(0), Some(1.0));
        assert!(beam(4).is_some() && beam(5).is_none());
    }

    #[test]
    fn a_beam_has_four_sides_of_its_width() {
        for to in [[4.0, 0.0, 0.0], [0.0, 4.0, 0.0], [1.0, -2.0, 3.0]] {
            for [a, b, c, d] in beam_sides([0.0; 3], to, 0.5).unwrap() {
                let far = |a: [f64; 3], b: [f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>().sqrt();
                assert!((far(a, b) - 0.5).abs() < 1e-9 && (far(c, d) - 0.5).abs() < 1e-9);
                assert!((far(a, d) - far([0.0; 3], to)).abs() < 1e-9);
            }
        }
        assert_eq!(beam_sides([1.0; 3], [1.0; 3], 0.5), None);
    }

    #[test]
    fn flat_items_are_told_by_name() {
        assert!(flat_block_item("minecraft:oak_door") && flat_block_item("minecraft:torch") && flat_block_item("minecraft:hopper"));
        assert!(!flat_block_item("minecraft:stone") && !flat_block_item("minecraft:oak_trapdoor") && !flat_block_item("create:cogwheel"));
    }
}
