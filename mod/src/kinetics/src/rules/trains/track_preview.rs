//! What a player holding a picked track sees of the curve before placing it (`TrackPlacement.clientTick`, content/trains/track/
//! TrackPlacement.java, `TrackPlacementOverlay`, and `BlueprintOverlayRenderer.displayTrackRequirements`): the outlined rails, the
//! green and red ground, the line over the hotbar, the sprint key's tip and the slots with the tracks it takes.
//!
//! A client can't count its own items through the mod API, so the server tells it ([`Stock`]).

use super::placement::{PlacementError, PlacementInfo};
use super::train_hud::Chaser;
use super::vec::{bezier, bezier_derivative, cross, length, normalize, scale, sub, add, Vec3};
use crate::rules::analog_lever::mix_colours;
use crate::rules::gui_textures::{gui, Blit, Gui};
use crate::Pos;

pub const BAD: u32 = 0xEA_5C2B;
pub const GOOD: u32 = 0x95_CD41;
/// `ChatFormatting.GREEN`, `RED`, `WHITE`, `GRAY`, `GOLD`.
const GREEN: u32 = 0x55_FF55;
pub const RED: u32 = 0xFF_5555;
const WHITE: u32 = 0xFF_FFFF;
const GRAY: u32 = 0xAA_AAAA;
pub const GOLD: u32 = 0xFF_AA00;
/// The tip's own colour.
const TIP: u32 = 0x4A_DB4A;
/// `thin_checkerboard.png` is a one-texel chequer of 51 and 30 out of 255: the hints are drawn at their mean.
pub const HINT_ALPHA: u32 = 40;

/// Client to server: the click that follows wants the longest turn (`PlaceExtendedCurvePacket`).
pub const CHANNEL_EXTEND: &str = "create:track_extend";
/// Server to client: what the player has to build with.
pub const CHANNEL_STOCK: &str = "create:track_stock";
/// A packet that wasn't followed by its click within this many ticks is forgotten.
pub const EXTEND_KEEPS: i64 = 5;

// --- the outlined rails ------------------------------------------------------------------------------------------------

/// `Outliner.showLine`: a square bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub from: Vec3,
    pub to: Vec3,
    pub width: f64,
}

impl Bar {
    /// `Outline.bufferCuboidLine`: the bar's six faces, half its width longer at both ends.
    pub fn faces(&self) -> [[Vec3; 4]; 6] {
        let along = sub(self.to, self.from);
        let half = self.width / 2.0;
        let forward = if length(along) < 1.0e-6 { [0.0, 0.0, 1.0] } else { normalize(along) };
        let flat = [forward[2], 0.0, -forward[0]];
        let right = if length(flat) < 1.0e-6 { [1.0, 0.0, 0.0] } else { normalize(flat) };
        let up = cross(forward, right);
        let corner = |i: usize| {
            let side = |bit: usize| if i & bit == 0 { -half } else { half };
            let end = if i & 4 == 0 { sub(self.from, scale(forward, half)) } else { add(self.to, scale(forward, half)) };
            add(end, add(scale(right, side(1)), scale(up, side(2))))
        };
        [[0, 2, 6, 4], [1, 3, 7, 5], [0, 1, 5, 4], [2, 3, 7, 6], [0, 1, 3, 2], [4, 5, 7, 6]].map(|face| face.map(corner))
    }
}

fn between(t: f64, from: Vec3, to: Vec3) -> Vec3 {
    add(from, scale(sub(to, from), t))
}

/// The straight rails at both ends and the curve's, in pieces with gaps that close as `animation` nears 1.
pub fn bars(info: &PlacementInfo, animation: f32) -> Vec<Bar> {
    let animation = f64::from(animation);
    let raised = |v: Vec3| add(v, [0.0, 4.0 / 16.0, 0.0]);
    let (extent1, extent2) = if info.valid { (info.end1_extent, info.end2_extent) } else { (0, 0) };
    let mut out = Vec::new();
    let mut ends = |end: Vec3, axis: Vec3, normal: Vec3, extent: i32| {
        let a = normalize(axis);
        let n = scale(cross(normal, a), 15.0 / 16.0);
        let to = scale(a, f64::from(extent) * length(axis));
        for v in [raised(add(end, n)), raised(sub(end, n))] {
            out.push(Bar { from: sub(v, scale(a, 0.125)), to: add(v, to), width: 1.0 / 8.0 });
        }
    };
    let shorter = if info.curve.is_none() && extent1 > 0 { 2 } else { 0 };
    ends(info.end1, info.axis1, info.normal1, extent1 - shorter);
    ends(info.end2, info.axis2, info.normal2, extent2);

    let Some(bc) = &info.curve else { return out };
    let filled = animation * 7.0 / 8.0 + 1.0 / 8.0;
    let width = animation / 16.0 + 1.0 / 16.0;
    let [end1, end2] = bc.starts;
    let [finish1, finish2] = bc.finishes();
    let count = bc.segment_count();
    let mut previous: Option<[Vec3; 2]> = None;
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let at = bezier(end1, end2, finish1, finish2, t);
        let along = normalize(bezier_derivative(end1, end2, finish1, finish2, t));
        let normal = scale(cross(bc.normal(f64::from(t)), along), 15.0 / 16.0);
        let rails = [raised(add(at, normal)), raised(sub(at, normal))];
        if let Some(previous) = previous {
            for (a, b) in previous.into_iter().zip(rails) {
                let middle = between(0.5, a, b);
                out.push(Bar { from: between(filled, middle, a), to: between(filled, middle, b), width });
            }
        }
        previous = Some(rails);
    }
    out
}

/// The rails' colour: from the red to the green as the animation goes.
pub fn colour(animation: f32) -> u32 {
    mix_colours(BAD, GOOD, animation)
}

// --- the ground around ---------------------------------------------------------------------------------------------------

/// `tryConnect`'s and the hints' `lookAngle`: the hints are worked out again when it changes.
pub fn look_bucket(look: Vec3) -> i32 {
    ((22.5 + look[2].atan2(look[0]).to_degrees() % 360.0) as i32) / 8
}

/// The five by five places around the aimed one.
pub fn hint_places(pos: Pos) -> impl Iterator<Item = Pos> {
    (-2..=2).flat_map(move |x| (-2..=2).map(move |z| [pos[0] + x, pos[1], pos[2] + z]))
}

/// The hints: the places a track can and can't go to. Drawn only while there are both.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hints {
    pub good: Vec<Pos>,
    pub bad: Vec<Pos>,
}

impl Hints {
    pub fn of(places: impl Iterator<Item = (Pos, bool)>) -> Self {
        let mut out = Self::default();
        for (pos, valid) in places {
            if valid { out.good.push(pos) } else { out.bad.push(pos) }
        }
        out
    }

    /// The top faces of the blocks below, just over them, in their colours.
    pub fn faces(&self) -> Vec<([Vec3; 4], u32)> {
        if self.good.is_empty() || self.bad.is_empty() {
            return Vec::new();
        }
        let face = |p: &Pos| {
            let [x, y, z] = p.map(f64::from);
            let y = y + 1.0 / 128.0;
            [[x, y, z], [x, y, z + 1.0], [x + 1.0, y, z + 1.0], [x + 1.0, y, z]]
        };
        let argb = |rgb: u32| HINT_ALPHA << 24 | rgb;
        let good = self.good.iter().map(|p| (face(p), argb(GOOD)));
        good.chain(self.bad.iter().map(|p| (face(p), argb(BAD)))).collect()
    }
}

// --- what it takes -------------------------------------------------------------------------------------------------------

/// The tracks and off-hand blocks a placement takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Need {
    pub tracks: i32,
    pub pavement: i32,
}

/// What the player has of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stock {
    pub creative: bool,
    pub tracks: i32,
    pub pavement: i32,
}

impl Stock {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![u8::from(self.creative)];
        out.extend(self.tracks.to_le_bytes());
        out.extend(self.pavement.to_le_bytes());
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 9 {
            return None;
        }
        let read = |i: usize| bytes[i..i + 4].try_into().ok().map(i32::from_le_bytes);
        Some(Self { creative: bytes[0] != 0, tracks: read(1)?, pavement: read(5)? })
    }
}

/// A slot of the requirements: the off hand's block or tracks, how many, and whether the player has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub pavement: bool,
    pub count: i32,
    pub enough: bool,
}

/// `tryConnect`'s last part: too little to build with refuses a connection that would do. Returns the slots
/// `displayTrackRequirements` shows, 64 to a slot (none in creative).
pub fn settle(info: &mut PlacementInfo, need: Need, stock: Option<Stock>) -> Vec<Slot> {
    let Some(stock) = stock.filter(|s| !s.creative && info.valid) else { return Vec::new() };
    let short = if stock.tracks < need.tracks {
        Some(PlacementError::NotEnoughTracks)
    } else if stock.pavement < need.pavement {
        Some(PlacementError::NotEnoughPavement)
    } else {
        None
    };
    if short.is_some() {
        info.valid = false;
        info.curve = None;
        info.error = short;
    }
    let mut out = Vec::new();
    for (pavement, mut left, missing) in [
        (false, need.tracks, PlacementError::NotEnoughTracks),
        (true, need.pavement, PlacementError::NotEnoughPavement),
    ] {
        while left > 0 {
            out.push(Slot { pavement, count: left.min(64), enough: short != Some(missing) });
            left -= 64;
        }
    }
    out
}

const HOTSLOT: Gui = gui("widgets", 0, 68, 22, 22);
const HOTSLOT_ACTIVE: Gui = gui("widgets", 0, 46, 22, 22);

/// `BlueprintOverlayRenderer.renderOverlay` without an output: where each slot's frame is.
pub fn slot_frames(slots: &[Slot], size: [f32; 2]) -> Vec<Blit> {
    let x = (size[0] as i32 - 21 * slots.len() as i32) / 2;
    let y = size[1] as i32 - 100;
    let frame = |s: &Slot| if s.enough { HOTSLOT_ACTIVE } else { HOTSLOT };
    slots.iter().enumerate().map(|(i, s)| frame(s).render(x + 21 * i as i32, y)).collect()
}

// --- the lines of text ----------------------------------------------------------------------------------------------------

/// The line over the hotbar for a hovered end: its key and colour.
pub fn message(info: &PlacementInfo) -> Option<(&'static str, u32)> {
    if info.valid {
        return Some(("track.valid_connection", GREEN));
    }
    let error = info.error?;
    Some((error.key(), if error == PlacementError::SecondPoint { WHITE } else { RED }))
}

/// `Gui.setOverlayMessage`: the last line said and the ticks it has left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Said {
    line: Option<(&'static str, u32)>,
    ticks: i32,
}

impl Said {
    pub const fn new() -> Self {
        Self { line: None, ticks: 0 }
    }

    pub fn tick(&mut self, line: Option<(&'static str, u32)>) {
        if line.is_some() {
            *self = Self { line, ticks: 60 };
        } else {
            self.ticks = (self.ticks - 1).max(0);
        }
    }

    /// The key, colour and opacity of what is still to be read.
    pub fn at(&self, partial: f32) -> Option<(&'static str, u32, u32)> {
        let (key, rgb) = self.line?;
        let alpha = ((self.ticks as f32 - partial) * 255.0 / 20.0).min(255.0) as i32;
        (alpha > 8).then_some((key, rgb, alpha as u32))
    }
}

/// `TrackPlacement.extraTipWarmup` and the hotbar's name line, which the tip waits for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tip {
    warmup: i32,
    name_line: i32,
    maximised: bool,
}

impl Tip {
    pub const fn new() -> Self {
        Self { warmup: 0, name_line: 0, maximised: false }
    }

    /// Another item came to hand: its name shows for two seconds (`toolHighlightTimer`).
    pub fn name_shows(&mut self) {
        self.name_line = 40;
    }

    /// Once a tick: the connection aimed at and whether the sprint key is down, `None` when there isn't one.
    pub fn tick(&mut self, aimed: Option<(&PlacementInfo, bool)>) {
        self.name_line = (self.name_line - 1).max(0);
        let Some((info, maximised)) = aimed else {
            self.warmup = 0;
            return;
        };
        self.maximised = maximised;
        self.warmup = (self.warmup + 1).min(20);
        if !info.valid || info.curve.is_none() || (!maximised && (info.end1_extent == 0 || info.end2_extent == 0)) {
            self.warmup = 0;
        }
    }

    /// The tip's colour with its opacity, and the key's.
    pub fn colours(&self) -> Option<[u32; 2]> {
        if self.warmup < 4 || self.name_line > 0 {
            return None;
        }
        let alpha = ((self.warmup - 4) as f32 / 3.0).clamp(0.1, 1.0);
        let argb = |rgb: u32| ((alpha * 255.0) as u32) << 24 | rgb;
        Some([argb(TIP), argb(if self.maximised { WHITE } else { GRAY })])
    }
}

/// The rails' animation.
pub fn chase(animation: &mut Chaser, valid: bool) {
    animation.chase(if valid { 1.0 } else { 0.0 }, 0.25);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::trains::placement::{try_connect, ConnectingFrom, PlacementInput};
    use crate::rules::trains::track_block::{curve_start, select, target_end};
    use crate::rules::trains::track_shape::TrackShape;

    /// From a track along x at the origin, looking east, to one at `to` looked at along `look`.
    fn connect(to: Pos, shape: TrackShape, look: Vec3, maximise: bool) -> PlacementInfo {
        let from: ConnectingFrom = select([0, 0, 0], TrackShape::Xo, [1.0, 0.0, 0.0]);
        let (axis2, normal2, end2) = target_end(to, shape, look);
        try_connect(&PlacementInput {
            from,
            original_has_be: true,
            pos2: to,
            axis2,
            normal2,
            end2,
            target_tilted: false,
            curve_start1: &|a| curve_start([0, 0, 0], a),
            curve_start2: &|a| curve_start(to, a),
            max_length: 32,
            maximise_turn: maximise,
            girder: false,
            material: "create:andesite".into(),
            client: true,
        })
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1.0e-6)
    }

    #[test]
    fn a_straight_line_is_two_long_bars_and_two_stubs() {
        let info = connect([10, 0, 0], TrackShape::Xo, [-1.0, 0.0, 0.0], false);
        assert!(info.valid && info.curve.is_none());
        let bars = bars(&info, 1.0);
        assert_eq!(bars.len(), 4);
        // Eleven blocks from end to end, two of them left off.
        assert_eq!(info.end1_extent, 11);
        assert!((length(sub(bars[0].to, bars[0].from)) - 9.125).abs() < 1.0e-6);
        assert!((length(sub(bars[2].to, bars[2].from)) - 0.125).abs() < 1.0e-6);
        // The rails are 15/16 of a block to either side and a quarter over the ground.
        assert!((bars[0].to[2] - bars[1].to[2]).abs() - 30.0 / 16.0 < 1.0e-6);
        assert_eq!(bars[0].from[1], 0.25);
    }

    #[test]
    fn the_curves_pieces_close_up_with_the_animation() {
        let info = connect([14, 0, 4], TrackShape::Xo, [-1.0, 0.0, 0.0], false);
        assert!(info.valid);
        let count = info.curve.as_ref().unwrap().segment_count();
        let (open, closed) = (bars(&info, 0.0), bars(&info, 1.0));
        assert_eq!(open.len(), 4 + 2 * count);
        assert_eq!(open[4].width, 1.0 / 16.0);
        assert_eq!(closed[4].width, 1.0 / 8.0);
        // Closed, a rail's piece ends where the next begins; open, an eighth of it is drawn.
        assert!(close(closed[4].to, closed[6].from));
        let whole = length(sub(closed[4].to, closed[4].from));
        assert!((length(sub(open[4].to, open[4].from)) - whole / 8.0).abs() < 1.0e-6);
    }

    #[test]
    fn a_refused_connection_keeps_its_curve_but_no_straight_run() {
        let info = connect([4, 0, 3], TrackShape::Xo, [-1.0, 0.0, 0.0], false);
        assert_eq!(message(&info), Some(("track.too_sharp", RED)));
        let bars = bars(&info, 0.0);
        assert!(bars.len() > 4);
        assert!((length(sub(bars[0].to, bars[0].from)) - 0.125).abs() < 1.0e-6);
    }

    #[test]
    fn a_bar_is_a_box_half_its_width_longer_at_each_end() {
        for to in [[0.0, 0.0, 2.0], [0.0, 3.0, 0.0], [1.0, 1.0, 1.0], [0.0; 3]] {
            let bar = Bar { from: [0.0; 3], to, width: 0.5 };
            let faces = bar.faces();
            let all: Vec<Vec3> = faces.iter().flatten().copied().collect();
            assert!(all.iter().flatten().all(|v| v.is_finite()));
            let spread = all.iter().map(|a| all.iter().map(|b| length(sub(*a, *b))).fold(0.0, f64::max)).fold(0.0, f64::max);
            let long = length(to) + 0.5;
            assert!((spread - (long * long + 0.5).sqrt()).abs() < 1.0e-6);
        }
    }

    #[test]
    fn hints_need_both_colours() {
        let at = |good: bool| Hints::of(hint_places([5, 1, 5]).map(move |p| (p, good || p[0] > 5)));
        assert!(at(true).faces().is_empty());
        let faces = at(false).faces();
        assert_eq!(faces.len(), 25);
        assert_eq!(faces.iter().filter(|(_, c)| c & 0xFF_FFFF == GOOD).count(), 10);
        // Just over the ground the track would stand on.
        assert!(faces.iter().all(|(f, _)| f[0][1] > 1.0 && f[0][1] < 1.02));
    }

    #[test]
    fn too_few_tracks_refuse_a_good_connection_and_show_what_is_missing() {
        let need = Need { tracks: 70, pavement: 4 };
        let has = |tracks, pavement, creative| Some(Stock { creative, tracks, pavement });
        let mut info = connect([10, 0, 0], TrackShape::Xo, [-1.0, 0.0, 0.0], false);
        let fine = settle(&mut info, need, has(70, 4, false));
        assert!(info.valid);
        assert_eq!(fine.iter().map(|s| (s.pavement, s.count, s.enough)).collect::<Vec<_>>(), [(false, 64, true), (false, 6, true), (true, 4, true)]);
        let mut poor = info.clone();
        assert!(!settle(&mut poor, need, has(69, 4, false))[0].enough);
        assert_eq!(message(&poor).unwrap().0, "track.not_enough_tracks");
        let mut bare = info.clone();
        let slots = settle(&mut bare, need, has(70, 0, false));
        assert!(slots[0].enough && !slots[2].enough);
        assert_eq!(message(&bare).unwrap().0, "track.not_enough_pavement");
        // Creative, or not told yet: nothing to pay.
        assert!(settle(&mut info, need, has(0, 0, true)).is_empty() && info.valid);
        assert!(settle(&mut info, need, None).is_empty() && info.valid);
        assert_eq!(slot_frames(&fine, [640.0, 360.0])[0].dst[..2], [288.0, 260.0]);
    }

    #[test]
    fn the_line_stays_two_seconds_and_fades_in_the_last() {
        let mut said = Said::new();
        assert_eq!(said.at(0.0), None);
        said.tick(Some(("track.too_far", RED)));
        assert_eq!(said.at(0.0), Some(("track.too_far", RED, 255)));
        for _ in 0..50 {
            said.tick(None);
        }
        assert_eq!(said.at(0.0).unwrap().2, 127);
        for _ in 0..10 {
            said.tick(None);
        }
        assert_eq!(said.at(0.0), None);
    }

    #[test]
    fn the_tip_shows_where_the_turn_could_be_longer() {
        // Room for a longer turn on both sides.
        let long = connect([20, 0, 20], TrackShape::Zo, [0.0, 0.0, -1.0], false);
        assert!(long.valid && long.end1_extent > 0 && long.end2_extent > 0);
        let mut tip = Tip::new();
        tip.name_shows();
        for _ in 0..39 {
            tip.tick(Some((&long, false)));
        }
        assert_eq!(tip.colours(), None);
        tip.tick(Some((&long, false)));
        assert_eq!(tip.colours(), Some([0xFF00_0000 | TIP, 0xFF00_0000 | GRAY]));
        // The key held, the turn takes it all and the tip stays, its key lit.
        let whole = connect([20, 0, 20], TrackShape::Zo, [0.0, 0.0, -1.0], true);
        assert_eq!((whole.end1_extent, whole.end2_extent), (0, 0));
        tip.tick(Some((&whole, true)));
        assert_eq!(tip.colours().unwrap()[1], 0xFF00_0000 | WHITE);
        tip.tick(Some((&whole, false)));
        assert_eq!(tip.colours(), None);
    }

    #[test]
    fn stock_survives_the_wire() {
        let stock = Stock { creative: false, tracks: 130, pavement: 7 };
        assert_eq!(Stock::decode(&stock.encode()), Some(stock));
        assert_eq!(Stock::decode(&[1, 2]), None);
    }
}
