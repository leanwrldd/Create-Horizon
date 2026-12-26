//! What lies on the face of a value box (`ValueBox.render`, `TextValueBox`, `IconValueBox`, `ItemValueBox`,
//! `AllIcons.render`): the outline of the box under the crosshair, an option's icon, a number, or a filter's amount, all
//! flat on the block as Create draws them.
//!
//! Horizon draws no textured quads in the world, only copies of models. So each icon of Create's `icons` sheet and each
//! glyph of the font used here is a model of one flat square (`tools/value_box_models.py`), one block wide with its
//! corner at the origin and its picture reading along +x and +y, and this file says where the copies go.

use super::value_box::Pose;

/// Row-major 3x4 affine transform, built up as a `PoseStack` is: each step applies before the ones already there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame([[f64; 4]; 3]);

impl Frame {
    /// The box's own frame (`ValueBoxTransform.transform`) in the block's.
    pub fn of(pose: &Pose) -> Self {
        let o = pose.apply([0.0; 3]);
        let [x, y, z] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|v| pose.apply(v));
        Self([0, 1, 2].map(|i| [x[i] - o[i], y[i] - o[i], z[i] - o[i], o[i]]))
    }

    pub fn translate(self, by: [f64; 3]) -> Self {
        let at = self.apply(by);
        let mut next = self;
        for i in 0..3 {
            next.0[i][3] = at[i];
        }
        next
    }

    pub fn scale(self, by: [f64; 3]) -> Self {
        Self(self.0.map(|r| [r[0] * by[0], r[1] * by[1], r[2] * by[2], r[3]]))
    }

    pub fn apply(&self, p: [f64; 3]) -> [f64; 3] {
        self.0.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
    }

    pub fn row_major(&self) -> [f32; 12] {
        let mut out = [0.0; 12];
        for (i, value) in self.0.iter().flatten().enumerate() {
            out[i] = *value as f32;
        }
        out
    }
}

/// A cell of Create's `icons` sheet, `(column, row)` of 16 pixels (`AllIcons`).
pub type Cell = (u8, u8);

/// `AllIcons.VALUE_BOX_HOVER_6PX` and `VALUE_BOX_HOVER_4PX`.
pub const HOVER_WIDE: Cell = (2, 8);
pub const HOVER: Cell = (3, 8);

/// `INamedIconOptions.getIcon`, by the option's language key.
pub fn icon_of(key: &str) -> Option<Cell> {
    Some(match key.strip_prefix("create.")? {
        "tunnel.selection_mode.split" => (4, 3),
        "tunnel.selection_mode.forced_split" => (5, 3),
        "tunnel.selection_mode.round_robin" => (6, 3),
        "tunnel.selection_mode.forced_round_robin" => (7, 3),
        "tunnel.selection_mode.prefer_nearest" => (8, 3),
        "tunnel.selection_mode.randomize" => (9, 3),
        "tunnel.selection_mode.synchronize" => (10, 3),
        "mechanical_arm.selection_mode.round_robin" => (4, 4),
        "mechanical_arm.selection_mode.forced_round_robin" => (5, 4),
        "mechanical_arm.selection_mode.prefer_first" => (6, 4),
        "contraptions.cart_movement_mode.rotate" => (12, 1),
        "contraptions.cart_movement_mode.rotate_paused" => (13, 1),
        "contraptions.cart_movement_mode.rotation_locked" => (14, 1),
        "contraptions.roller_mode.tunnel_pave" => (9, 4),
        "contraptions.roller_mode.straight_fill" => (10, 4),
        "contraptions.roller_mode.wide_fill" => (11, 4),
        "contraptions.movement_mode.rotate_place" => (6, 1),
        "contraptions.movement_mode.rotate_place_returned" => (7, 1),
        "contraptions.movement_mode.rotate_never_place" => (8, 1),
        "contraptions.movement_mode.move_place" => (9, 1),
        "contraptions.movement_mode.move_place_returned" => (10, 1),
        "contraptions.movement_mode.move_never_place" => (11, 1),
        "generic.clockwise" => (3, 1),
        "generic.counter_clockwise" => (4, 5),
        "contraptions.clockwork.hour_first" => (5, 5),
        "contraptions.clockwork.minute_first" => (6, 5),
        "contraptions.clockwork.hour_first_24" => (7, 5),
        _ => return None,
    })
}

/// The glyphs a box can show: digits, the "any amount" star, the units of a delay and an angle, and a gauge's marks (stacks,
/// more on the way, without end).
pub const GLYPHS: &str = "0123456789*-tsm\u{b0}/?\u{25a4}\u{23f6}\u{221e}";

/// The model of an icon, and of a glyph.
pub fn icon_model(cell: Cell) -> String {
    format!("create:block/value_box/icon_{}_{}", cell.0, cell.1)
}

pub fn glyph_model(c: char) -> String {
    format!("create:block/value_box/glyph_{:x}", c as u32)
}

/// Every model this file names.
pub fn models() -> Vec<String> {
    let mut cells: Vec<Cell> = super::value_box_blocks::option_keys().filter_map(icon_of).collect();
    cells.extend([HOVER, HOVER_WIDE]);
    cells.sort_unstable();
    cells.dedup();
    cells.into_iter().map(icon_model).chain(GLYPHS.chars().map(glyph_model)).collect()
}

/// One copy of a model on the box.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub model: String,
    /// From the model's own space to the block's.
    pub transform: [f32; 12],
    /// `0xAARRGGBB`.
    pub color: u32,
}

const WHITE: u32 = 0xFF_FFFFFF;
/// `0xEDEDED`, and the outline `drawString8x` draws round it.
const INK: u32 = 0xFF_EDEDED;
const EDGE: u32 = 0xFF_333333;
/// `ValueBoxTransform.getFontScale`: `1 / 64`, turned over since text runs down.
const FONT: f64 = -1.0 / 64.0;
/// `Font.lineHeight`.
const LINE: f64 = 9.0;
/// A glyph's cell in the font's sheet, in font pixels.
const GLYPH: f64 = 8.0;

/// The outline of the box under the crosshair (`ValueBox.render` when it isn't passive).
pub fn outline(pose: &Pose, wide: bool) -> Copy {
    let frame = Frame::of(pose).scale([-2.01, -2.01, 2.01]).translate([-0.5, -0.5, -0.5 / 16.0]);
    Copy { model: icon_model(if wide { HOVER_WIDE } else { HOVER }), transform: frame.row_major(), color: WHITE }
}

/// `IconValueBox.renderContents`.
pub fn option(pose: &Pose, icon: Cell, override_color: Option<u32>) -> Copy {
    let frame = Frame::of(pose).scale([FONT; 3]).scale([32.0; 3]).translate([-0.5, -0.5, 5.0 / 32.0]);
    Copy {
        model: icon_model(icon),
        transform: frame.row_major(),
        color: override_color.map_or(WHITE, |rgb| 0xFF00_0000 | rgb),
    }
}

/// `text` from the corner of `frame` (in font pixels), plain in one colour or with an outline of eight more copies
/// (`Font.drawInBatch8xOutline`). `advance` is a glyph's width with its gap.
fn write(frame: Frame, text: &str, advance: &dyn Fn(char) -> f64, plain: Option<u32>, out: &mut Vec<Copy>) {
    write_all(frame, &[(text.to_owned(), None)], advance, plain, out);
}

/// [`write`] of pieces one after another, each with its own ink.
fn write_all(
    frame: Frame,
    pieces: &[(String, Option<u32>)],
    advance: &dyn Fn(char) -> f64,
    plain: Option<u32>,
    out: &mut Vec<Copy>,
) {
    let mut x = 0.0;
    for (c, ink) in pieces.iter().flat_map(|(text, ink)| text.chars().map(move |c| (c, *ink))) {
        if GLYPHS.contains(c) {
            // The letter stands a little before its outline, which lies in one plane with it in the game's own font.
            let mut put = |dx: f64, dy: f64, lift: f64, color: u32| {
                let at = frame.translate([x + dx, dy, lift]).scale([GLYPH, GLYPH, 1.0]);
                out.push(Copy { model: glyph_model(c), transform: at.row_major(), color });
            };
            if plain.is_none() {
                for (dx, dy) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                    put(f64::from(dx), f64::from(dy), 0.0, EDGE);
                }
            }
            put(0.0, 0.0, 0.2, plain.or(ink.map(|rgb| 0xFF00_0000 | rgb)).unwrap_or(INK));
        }
        x += advance(c);
    }
}

fn width(text: &str, advance: &dyn Fn(char) -> f64) -> f64 {
    text.chars().map(advance).sum()
}

/// `TextValueBox.renderContents`: the number as wide as the box, a single digit at half that.
pub fn number(pose: &Pose, text: &str, advance: &dyn Fn(char) -> f64, override_color: Option<u32>) -> Vec<Copy> {
    let mut out = Vec::new();
    let string = width(text, advance);
    if string <= 0.0 {
        return out;
    }
    let single = string < 10.0;
    let scale = LINE / string * if single { 0.5 } else { 1.0 };
    let margin = (string - LINE) / 2.0;
    let frame = Frame::of(pose)
        .scale([FONT; 3])
        .scale([3.0, 3.0, 1.0])
        .translate([-4.0, -3.75, 5.0])
        .scale([scale; 3])
        // `stringWidth / 2` is a division of whole numbers.
        .translate([if single { (string / 2.0).floor() } else { 0.0 }, if single { -margin } else { margin }, 0.0]);
    write(frame, text, advance, override_color.map(|rgb| 0xFF00_0000 | rgb), &mut out);
    out
}

/// What a filter slot holds, for where its amount goes (`ItemValueBox.renderContents`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Empty,
    /// A List or Attribute Filter.
    Filter,
    Flat,
    /// An item drawn as a block (`BakedModel.isGui3d`).
    Block,
}

/// `ItemValueBox.renderContents`: the amount at the slot's lower right corner.
pub fn amount(pose: &Pose, text: &str, held: Held, advance: &dyn Fn(char) -> f64) -> Vec<Copy> {
    amounts(pose, &[(text.to_owned(), None)], held, advance)
}

/// [`amount`] in pieces of their own colours.
pub fn amounts(pose: &Pose, pieces: &[(String, Option<u32>)], held: Held, advance: &dyn Fn(char) -> f64) -> Vec<Copy> {
    let text: String = pieces.iter().map(|(text, _)| text.as_str()).collect();
    let mut out = Vec::new();
    let mut scale = 1.5;
    let mut frame = Frame::of(pose)
        .scale([FONT; 3])
        .translate([17.5, -5.0, 7.0])
        .translate([-width(&text, advance), 0.0, 0.0]);
    frame = match held {
        Held::Filter => frame.translate([-5.0, 8.0, 0.0]),
        Held::Empty => {
            scale = 1.65;
            frame.translate([-15.0, -1.0, -2.75])
        }
        Held::Flat => frame.translate([-7.0, 10.0, 0.0]),
        Held::Block => frame.translate([-7.0, 10.0, 10.25]),
    };
    if text == "*" {
        frame = frame.translate([-1.0, 3.0, 0.0]);
    }
    write_all(frame.scale([scale; 3]), pieces, advance, None, &mut out);
    if held == Held::Filter {
        for copy in out.iter_mut().filter(|copy| copy.color == INK) {
            copy.color = WHITE;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Axis;

    /// A box in the middle of the south face, looking out.
    fn south() -> Pose {
        Pose { offset: [0.5, 0.5, 15.5 / 16.0], rotations: vec![(Axis::Y, 180.0), (Axis::X, 0.0)], scale: 0.5 }
    }

    fn at(copy: &Copy, p: [f64; 2]) -> [f64; 3] {
        let t = copy.transform;
        [0, 1, 2].map(|i| f64::from(t[i * 4]) * p[0] + f64::from(t[i * 4 + 1]) * p[1] + f64::from(t[i * 4 + 3]))
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4)
    }

    /// The game's own widths of the digits.
    fn six(_: char) -> f64 {
        6.0
    }

    #[test]
    fn the_outline_is_a_block_wide_round_the_box_and_reads_the_right_way() {
        let copy = outline(&south(), true);
        // Someone looking at the south face has west (-x) on the left: the picture starts there, at the top.
        assert!(close(at(&copy, [0.0, 0.0]), [0.5 - 0.5025, 0.5 + 0.5025, 15.5 / 16.0 + 0.0314]), "{:?}", at(&copy, [0.0, 0.0]));
        assert!(close(at(&copy, [1.0, 1.0]), [0.5 + 0.5025, 0.5 - 0.5025, 15.5 / 16.0 + 0.0314]));
        assert_eq!(copy.model, "create:block/value_box/icon_2_8");
    }

    #[test]
    fn an_icon_is_a_quarter_of_a_block_in_front_of_the_middle() {
        let copy = option(&south(), (4, 3), Some(0x59_2424));
        assert!(close(at(&copy, [0.5, 0.5]), [0.5, 0.5, 15.5 / 16.0 + 5.0 / 128.0]), "{:?}", at(&copy, [0.5, 0.5]));
        assert!((at(&copy, [1.0, 0.0])[0] - at(&copy, [0.0, 0.0])[0] - 0.25).abs() < 1e-6);
        assert_eq!(copy.color, 0xFF59_2424);
    }

    #[test]
    fn a_number_is_as_wide_as_the_box_whatever_its_length() {
        for text in ["16", "128"] {
            let copies = number(&south(), text, &six, None);
            assert_eq!(copies.len(), text.len() * 9);
            let first = at(&copies[8], [0.0, 0.0])[0];
            // The end of the last glyph's six pixels.
            let last = at(copies.last().unwrap(), [6.0 / 8.0, 0.0])[0];
            assert!((last - first - 27.0 / 128.0).abs() < 1e-6, "{text}: {}", last - first);
        }
        // One digit is half as high as the box's text could be.
        let one = number(&south(), "8", &six, None);
        let height = at(&one[8], [0.0, 0.0])[1] - at(&one[8], [0.0, 1.0])[1];
        assert!((height - 8.0 * 3.0 * (9.0 / 6.0 / 2.0) / 128.0).abs() < 1e-6);
    }

    #[test]
    fn a_tinted_box_writes_plainly() {
        let copies = number(&south(), "20", &six, Some(0x59_2424));
        assert_eq!(copies.len(), 2);
        assert!(copies.iter().all(|c| c.color == 0xFF59_2424));
    }

    #[test]
    fn an_amount_ends_at_the_slot_s_right_and_stands_before_a_block() {
        let flat = amount(&south(), "64", Held::Flat, &six);
        let block = amount(&south(), "64", Held::Block, &six);
        assert!(at(&block[8], [0.0, 0.0])[2] > at(&flat[8], [0.0, 0.0])[2] + 0.07);
        // Right of the middle and below it.
        assert!(at(&flat[8 + 9], [0.0, 0.0])[0] > 0.5 && at(&flat[8], [0.0, 0.0])[1] < 0.5);
        assert_eq!(amount(&south(), "", Held::Empty, &six).len(), 0);
    }

    #[test]
    fn a_gauge_s_amounts_keep_their_colours_and_stand_side_by_side() {
        let pieces = [("  3".to_owned(), Some(0xD7_FFA8)), ("/".to_owned(), Some(0xFF_FFFF)), ("4".to_owned(), None)];
        let copies = amounts(&south(), &pieces, Held::Flat, &six);
        assert_eq!(copies.len(), 27);
        assert_eq!([copies[8].color, copies[17].color, copies[26].color], [0xFFD7_FFA8, 0xFFFF_FFFF, INK]);
        assert!(at(&copies[8], [0.0; 2])[0] < at(&copies[17], [0.0; 2])[0]);
        assert_eq!(copies[17].model, "create:block/value_box/glyph_2f");
    }

    #[test]
    fn every_option_has_an_icon() {
        for key in crate::rules::value_box_blocks::option_keys() {
            assert!(icon_of(key).is_some(), "{key}");
        }
        let models = models();
        assert_eq!(models.iter().collect::<std::collections::BTreeSet<_>>().len(), models.len());
    }
}
