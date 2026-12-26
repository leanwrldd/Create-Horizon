//! The Contraption Controls in an elevator's cabin: which floor they show, what is written on them and how
//! their dial turns while the cabin travels. Ported from Create (MIT, the Creators of Create),
//! `mc1.21.1/dev` at 4148fd8: `ContraptionControlsMovement` (`tick`, `tickFloorSelection`),
//! `ElevatorContraption` (`setClientYTarget`, `syncControlDisplays`, `isTargetUnreachable`),
//! `ElevatorFloorListPacket` and `ContraptionControlsRenderer.renderInContraption`.
//!
//! No game types: the glue is `machines/elevator.rs` (the floor list), `machines/structure_click.rs` (the
//! wheel and the click) and `machines/contraption_controls.rs` (the drawing).
//!
//! Known differences from Create:
//! - The server keeps each player's choice too (it is what a click calls), by the same rule as the client.
//! - The dial goes straight to rest when the cabin arrives; Create lets it turn on to the next full turn.

use super::elevator::target_unreachable;

/// One floor: the contact's height, its short name and its description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Floor {
    pub y: i32,
    pub short: String,
    pub long: String,
}

/// What a client knows of a cabin's floors (`namesList`, `clientYTarget`, `minContactY`, `maxContactY`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Floors {
    /// Lowest first.
    pub floors: Vec<Floor>,
    pub target: Option<i32>,
    pub min: i32,
    pub max: i32,
}

fn clean(name: &str) -> String {
    name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

impl Floors {
    /// One line for the target and the reach, then one for each floor.
    pub fn encode(&self) -> String {
        let target = self.target.map_or(String::new(), |y| y.to_string());
        let mut out = format!("{target}\t{}\t{}", self.min, self.max);
        for f in &self.floors {
            out.push_str(&format!("\n{}\t{}\t{}", f.y, clean(&f.short), clean(&f.long)));
        }
        out
    }

    pub fn decode(text: &str) -> Option<Floors> {
        let mut lines = text.split('\n');
        let mut head = lines.next()?.split('\t');
        let target = match head.next()? {
            "" => None,
            y => Some(y.parse().ok()?),
        };
        let (min, max) = (head.next()?.parse().ok()?, head.next()?.parse().ok()?);
        let floors = lines
            .map(|line| {
                let mut parts = line.splitn(3, '\t');
                Some(Floor {
                    y: parts.next()?.parse().ok()?,
                    short: parts.next()?.to_owned(),
                    long: parts.next()?.to_owned(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Floors { floors, target, min, max })
    }

    pub fn heights(&self) -> Vec<i32> {
        self.floors.iter().map(|f| f.y).collect()
    }
}

/// The floor a player turned the wheel to, and where the cabin was being sent then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub index: usize,
    pub target: Option<i32>,
}

/// `ElevatorFloorSelection.currentIndex`: the player's choice, until the cabin is sent somewhere else
/// (`setAllControlsToFloor`): then the floor it goes to.
pub fn selected(choice: Option<Choice>, heights: &[i32], target: Option<i32>) -> usize {
    let last = heights.len().saturating_sub(1);
    match choice {
        Some(choice) if choice.target == target => choice.index.min(last),
        _ => target
            .and_then(|y| heights.iter().position(|h| *h == y))
            .or(choice.map(|c| c.index.min(last)))
            .unwrap_or(0),
    }
}

/// What the Controls say (`tickFloorSelection`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub short: String,
    pub long: String,
    /// The floor shown is the one the cabin is at or goes to: white, not orange.
    pub at_target: bool,
}

/// `unreachable` is Create's word for a floor the cabin can't get to.
pub fn label(floors: &Floors, index: usize, unreachable: &str) -> Label {
    let Some(floor) = floors.floors.get(index.min(floors.floors.len().saturating_sub(1))) else {
        // Create's own words, which it doesn't translate.
        return Label { short: "X".to_owned(), long: "No Floors".to_owned(), at_target: true };
    };
    let long = if target_unreachable(floor.y, floors.min, floors.max) { unreachable } else { &floor.long };
    Label { short: floor.short.clone(), long: long.to_owned(), at_target: floors.target == Some(floor.y) }
}

/// Which of the dial's eight pictures shows `ticks` after the cabin set off, `below` when it goes down: it
/// spins round and lingers where the arrow points the way (`ContraptionControlsMovement.tick`).
pub fn dial(ticks: i64, below: bool) -> usize {
    // Two turns' worth of steps is more than the pattern needs to come round to the same place again.
    const ROUND: i64 = 1200;
    let mut angle: f32 = if below { 181.0 } else { -181.0 };
    for _ in 0..ticks.max(0) % ROUND {
        let stage = (angle.rem_euclid(360.0) / 45.0) as i32;
        let step = if stage == if below { 4 } else { 3 } { 2.25 } else { 33.75 };
        angle += if below { step } else { -step };
    }
    ((angle as i32 / 45) % 8 + 8) as usize % 8
}

/// The cabin is between floors: its contact, `y` high, isn't level with the one it is sent to.
pub fn travelling(target: Option<i32>, y: f32) -> Option<bool> {
    let level = (y + 0.5).floor() as i32;
    let target = target?;
    (target != level).then_some(target <= level)
}

/// Where a line is written on the panel, in its slanted frame: the corner of its first letter, and a pixel's size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub at: [f32; 2],
    pub scale: f32,
    /// In pixels, inside the scaled frame: half the room a short text leaves, and Create's `heightCentering`.
    pub inset: [f32; 2],
}

fn line(width: f32, least: f32, across: f32, at: [f32; 2]) -> Line {
    let room = width.max(least);
    Line { at, scale: 1.0 / (across * (room - 0.5)), inset: [(room - width).max(0.0) / 2.0, (room - 8.0) / 2.0] }
}

/// The floor's short name, `width` pixels wide.
pub fn short_line(width: f32) -> Line {
    line(width, 12.0, 5.0, [0.0, 0.15])
}

/// The floor's description.
pub fn long_line(width: f32) -> Line {
    line(width, 55.0, 3.0, [-0.0635, 0.06])
}

/// How far away the two lines are still written, as squared distances.
pub const SHORT_SEEN: f64 = 100.0;
pub const LONG_SEEN: f64 = 20.0;

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> Floors {
        let floor = |y, short: &str, long: &str| Floor { y, short: short.to_owned(), long: long.to_owned() };
        Floors {
            floors: vec![floor(-10, "B1", "Cellar"), floor(64, "0", ""), floor(80, "1", "Work\tshop\n")],
            target: Some(64),
            min: -5,
            max: 100,
        }
    }

    #[test]
    fn the_floor_list_comes_back_as_it_was_sent() {
        let mut sent = three();
        let read = Floors::decode(&sent.encode()).unwrap();
        // What would break a line is a space.
        sent.floors[2].long = "Work shop ".to_owned();
        assert_eq!(read, sent);
        let none = Floors { target: None, ..Floors::default() };
        assert_eq!(Floors::decode(&none.encode()), Some(none));
        assert_eq!(Floors::decode("what"), None);
        assert_eq!(Floors::decode(""), None);
    }

    #[test]
    fn the_choice_holds_until_the_cabin_is_sent_elsewhere() {
        let heights = [-10, 64, 80];
        // No choice yet: the floor the cabin goes to.
        assert_eq!(selected(None, &heights, Some(64)), 1);
        assert_eq!(selected(None, &heights, None), 0);
        let choice = Some(Choice { index: 2, target: Some(64) });
        assert_eq!(selected(choice, &heights, Some(64)), 2);
        assert_eq!(selected(choice, &heights, Some(-10)), 0);
        // Sent to a floor that isn't there any more: the choice stays, inside the list.
        assert_eq!(selected(choice, &heights[..2], Some(7)), 1);
        assert_eq!(selected(choice, &[], Some(64)), 0);
    }

    #[test]
    fn the_panel_names_the_floor_and_says_when_it_is_out_of_reach() {
        let floors = three();
        assert_eq!(label(&floors, 0, "no"), Label { short: "B1".into(), long: "no".into(), at_target: false });
        assert_eq!(label(&floors, 1, "no"), Label { short: "0".into(), long: String::new(), at_target: true });
        assert_eq!(label(&Floors::default(), 3, "no").short, "X");
    }

    #[test]
    fn the_dial_lingers_on_the_arrow_that_points_the_way() {
        for (below, arrow) in [(true, 4), (false, 4)] {
            let shown: Vec<usize> = (0..60).map(|t| dial(t, below)).collect();
            assert_eq!(shown[0], arrow);
            assert!(shown.iter().filter(|s| **s == arrow).count() > 30, "{below}: {shown:?}");
            // It goes all the way round in between.
            assert!((0..8).all(|s| shown.contains(&s)), "{below}: {shown:?}");
        }
        assert_eq!(travelling(Some(80), 64.2), Some(false));
        assert_eq!(travelling(Some(64), 80.0), Some(true));
        assert_eq!(travelling(Some(64), 64.4), None);
        assert_eq!(travelling(None, 64.4), None);
    }

    #[test]
    fn a_short_name_is_centred_and_a_long_one_shrinks() {
        let one = short_line(6.0);
        assert_eq!(one.inset, [3.0, 2.0]);
        assert!((one.scale - 1.0 / 57.5).abs() < 1e-6);
        let wide = short_line(24.0);
        assert!(wide.inset[0] == 0.0 && wide.scale < one.scale);
        assert!(long_line(120.0).scale < long_line(10.0).scale);
    }
}
