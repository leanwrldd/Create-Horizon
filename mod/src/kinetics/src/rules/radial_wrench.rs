//! The radial menu of the Wrench (`RadialWrenchMenu`, `RadialWrenchHandler`, `RadialWrenchMenuSubmitPacket`): what of a block
//! it turns, the choices in a ring, which one the pointer is on, and the shapes drawn. No game types.

/// What the client sends: the block, the property and the value.
pub const CHANNEL: &str = "create:radial_wrench";
/// `RadialWrenchHandler.COOLDOWN`.
pub const COOLDOWN: u8 = 2;
const INNER: f32 = 50.0;
const OUTER: f32 = 110.0;
/// `BLOCK_BLACKLIST`.
const NOT_THESE: [&str; 2] = ["create:large_water_wheel", "create:water_wheel_structure"];

const FACINGS: [&[&str]; 3] = [
    &["north", "east", "south", "west", "up", "down"],
    // `FACING_HOPPER` has the game's own order.
    &["down", "north", "south", "west", "east"],
    &["north", "east", "south", "west"],
];
const AXES: [&[&str]; 2] = [&["x", "y", "z"], &["x", "z"]];

/// `VALID_PROPERTIES`: a property is known by its name and its values, as Java's `Property.equals` does. Its order is a hash
/// map's in Create; here it is the order of registration.
const PROPERTIES: [(&str, &[&[&str]], &str); 4] = [
    ("axis", &AXES, "Axis"),
    ("facing", &FACINGS, "Facing"),
    ("target", &[&["floor", "wall", "ceiling"]], "Target"),
    ("vertical", &[&["true", "false"]], "Vertical"),
];

/// A property the menu turns, with its values from the top clockwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice {
    pub property: &'static str,
    pub values: &'static [&'static str],
    pub label: &'static str,
}

/// `tryCreateFor`: what of `block` can be turned. `takes` says whether the block has the property with that value.
pub fn choices(block: &str, takes: impl Fn(&str, &str) -> bool) -> Vec<Choice> {
    if NOT_THESE.contains(&block) {
        return vec![];
    }
    let of = |(property, sets, label): &(&'static str, &'static [&'static [&'static str]], &'static str)| {
        // The widest set comes first, and every value of any set is in it.
        let has = sets[0].iter().filter(|value| takes(property, value)).count();
        let values = sets.iter().find(|set| set.len() == has && set.iter().all(|value| takes(property, value)))?;
        Some(Choice { property, values, label })
    };
    PROPERTIES.iter().filter_map(of).collect()
}

/// Whether the server may set that.
pub fn allowed(block: &str, property: &str, value: &str) -> bool {
    !NOT_THESE.contains(&block)
        && PROPERTIES.iter().any(|(name, sets, _)| *name == property && sets.iter().any(|set| set.contains(&value)))
}

/// A state as `/setblock` takes it (`id[key=value,..]`) with `property` at `value`.
pub fn with(state: &str, property: &str, value: &str) -> String {
    let (block, rest) = state.split_once('[').unwrap_or((state, ""));
    let others = rest.trim_end_matches(']').split(',').filter(|pair| {
        !pair.is_empty() && pair.split_once('=').is_none_or(|(key, _)| key != property)
    });
    let pairs: Vec<String> = others.map(str::to_owned).chain([format!("{property}={value}")]).collect();
    format!("{block}[{}]", pairs.join(","))
}

pub fn encode(pos: [i32; 3], property: &str, value: &str) -> String {
    format!("{} {} {} {property} {value}", pos[0], pos[1], pos[2])
}

pub fn decode(text: &str) -> Option<([i32; 3], &str, &str)> {
    let mut parts = text.split(' ');
    let mut number = || parts.next()?.parse().ok();
    let pos = [number()?, number()?, number()?];
    let out = (pos, parts.next()?, parts.next()?);
    parts.next().is_none().then_some(out)
}

/// The open menu.
#[derive(Clone, Debug, PartialEq)]
pub struct Menu {
    pub choices: Vec<Choice>,
    /// The values the block has, for each choice.
    now: Vec<usize>,
    pub property: usize,
    pub value: usize,
}

impl Menu {
    /// `has` is the block's value of a property.
    pub fn new(choices: Vec<Choice>, has: impl Fn(&str) -> Option<String>) -> Option<Menu> {
        let now: Vec<usize> = choices
            .iter()
            .map(|choice| has(choice.property).and_then(|now| choice.values.iter().position(|v| *v == now)).unwrap_or(0))
            .collect();
        let value = *now.first()?;
        Some(Menu { choices, now, property: 0, value })
    }

    pub fn choice(&self) -> Choice {
        self.choices[self.property]
    }

    /// The pointer from the middle of the screen; the ring's direction to it (`theta`) once it is out of the middle.
    pub fn point(&mut self, [x, y]: [f32; 2]) -> Option<f32> {
        if x.hypot(y) <= INNER - 5.0 {
            return None;
        }
        let sector = 360.0 / self.choice().values.len() as f32;
        let theta = x.atan2(y);
        self.value = ((-theta.to_degrees() + 180.0 + sector / 2.0) % 360.0 / sector) as usize;
        Some(theta)
    }

    /// `mouseScrolled`: the next or the previous property.
    pub fn scroll(&mut self, dy: f64) {
        let to = self.property as i32 - if dy > 0.0 { 1 } else if dy < 0.0 { -1 } else { 0 };
        if to != self.property as i32 && (0..self.choices.len() as i32).contains(&to) {
            self.property = to as usize;
            self.value = self.now[self.property];
        }
    }

    /// `submitChange`: what to tell the server; None when the block has it already.
    pub fn submit(&self) -> Option<(&'static str, &'static str)> {
        (self.value != self.now[self.property]).then(|| (self.choice().property, self.choice().values[self.value]))
    }

    /// Where the block of choice `i` is drawn, from the middle.
    pub fn block_at(&self, i: usize) -> [f32; 2] {
        let angle = (i as f32 * 360.0 / self.choice().values.len() as f32).to_radians();
        let far = INNER + (OUTER - INNER) / 2.0;
        [angle.sin() * far, -angle.cos() * far]
    }

    /// The ring, the lines between its parts and the pointer's arrow, from the middle.
    pub fn shapes(&self, theta: Option<f32>) -> Vec<Triangle> {
        let mut out = Vec::new();
        if let Some(theta) = theta {
            arrow(&mut out, theta);
        }
        let parts = self.choice().values.len();
        if parts < 2 {
            return out;
        }
        let sector = 360.0 / parts as f32;
        for i in 0..parts {
            let middle = i as f32 * sector;
            let chosen = i == self.value;
            let (inner, outer) = if chosen { (CHOSEN_INNER, CHOSEN_OUTER) } else { (PART_INNER, PART_OUTER) };
            if chosen {
                arc(&mut out, [OUTER + 2.0, OUTER + 3.0], middle, sector, [outer; 2]);
            }
            arc(&mut out, [INNER, OUTER], middle, sector, [inner, outer]);
            arc(&mut out, [INNER - 3.0, INNER - 2.0], middle, sector, [inner & 0xFF_FFFF | 0x8000_0000; 2]);
            let edge = middle + sector / 2.0;
            line(&mut out, edge, [INNER + 20.0, INNER + 20.0 + (OUTER - INNER - 10.0)]);
            line(&mut out, edge, [INNER + 20.0, INNER + 20.0 - 25.0]);
        }
        out
    }
}

/// Three corners and their colours.
pub type Triangle = [([f32; 2], u32); 3];

const PART_INNER: u32 = 0x0D_FFFFFF;
const PART_OUTER: u32 = 0x4D_FFFFFF;
/// Half of `(.8, .8, .2)` at .2 and .6 over those.
const CHOSEN_INNER: u32 = 0x20_E6E699;
const CHOSEN_OUTER: u32 = 0x73_E6E699;

/// `UIRenderHelper.streak` to the right and to the left of the middle: what darkens the ring's hole for the words.
pub fn streaks() -> Vec<Triangle> {
    // Black at .8, scaled by these where they begin and end.
    const STOPS: [(f32, u32); 4] = [(0.0, 0x80_000000), (32.0, 0x66_000000), (48.0, 0x0D_000000), (65.0, 0)];
    let mut out = Vec::new();
    for side in [1.0, -1.0] {
        for pair in STOPS.windows(2) {
            let [(from, a), (to, b)] = [pair[0], pair[1]];
            let (from, to) = (from * side, to * side);
            quad(&mut out, [([from, -16.0], a), ([from, 16.0], a), ([to, 16.0], b), ([to, -16.0], b)]);
        }
    }
    out
}

/// `degrees` clockwise from the top.
fn on_circle(radius: f32, degrees: f32) -> [f32; 2] {
    let angle = degrees.to_radians();
    [angle.sin() * radius, -angle.cos() * radius]
}

/// `UIRenderHelper.drawRadialSector`.
fn arc(out: &mut Vec<Triangle>, [inner, outer]: [f32; 2], middle: f32, sweep: f32, [in_colour, out_colour]: [u32; 2]) {
    let steps = (sweep / 5.0).ceil() as usize;
    for i in 0..steps {
        let at = |i: usize| middle - sweep / 2.0 + sweep * i as f32 / steps as f32;
        let (a, b) = (at(i), at(i + 1));
        quad(out, [(on_circle(outer, a), out_colour), (on_circle(outer, b), out_colour), (on_circle(inner, b), in_colour), (
            on_circle(inner, a),
            in_colour,
        )]);
    }
}

fn quad(out: &mut Vec<Triangle>, [a, b, c, d]: [([f32; 2], u32); 4]) {
    out.extend([[a, b, c], [a, c, d]]);
}

/// `angledGradient`: a line a pixel wide that fades away from `from`.
fn line(out: &mut Vec<Triangle>, degrees: f32, [from, to]: [f32; 2]) {
    let side = on_circle(0.5, degrees + 90.0);
    let corner = |radius: f32, by: f32| {
        let [x, y] = on_circle(radius, degrees);
        [x + side[0] * by, y + side[1] * by]
    };
    let (near, far) = (0x80_FFFFFF, 0x26_FFFFFF);
    quad(out, [(corner(from, -1.0), near), (corner(from, 1.0), near), (corner(to, 1.0), far), (corner(to, -1.0), far)]);
}

/// `renderDirectionIndicator`.
fn arrow(out: &mut Vec<Triangle>, theta: f32) {
    const FAN: [[f32; 2]; 5] = [[5.0, -5.0], [3.0, -4.5], [0.0, -4.2], [-3.0, -4.5], [-5.0, -5.0]];
    // `rotateZ(-theta)`, then `translateY(innerRadius + 3)`.
    let (sin, cos) = (-theta).sin_cos();
    let at = |[x, y]: [f32; 2]| [x * cos - (y + INNER + 3.0) * sin, x * sin + (y + INNER + 3.0) * cos];
    for pair in FAN.windows(2) {
        out.push([(at([0.0; 2]), 0xBF_CCCCCC), (at(pair[0]), 0x66_CCCCCC), (at(pair[1]), 0x66_CCCCCC)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facing(values: &'static [&'static str]) -> Vec<Choice> {
        choices("create:x", |key, value| key == "facing" && values.contains(&value))
    }

    #[test]
    fn a_property_is_known_by_its_values() {
        assert_eq!(facing(FACINGS[0])[0].values, FACINGS[0]);
        assert_eq!(facing(FACINGS[1])[0].values, FACINGS[1]);
        assert_eq!(facing(FACINGS[2])[0].values, FACINGS[2]);
        // No registered property has only these.
        assert_eq!(facing(&["up", "down"]), vec![]);
        assert_eq!(facing(&["north", "south", "up", "down"]), vec![]);
        let gearshift = choices("create:sequenced_gearshift", |key, value| match key {
            "axis" => value != "y",
            "vertical" => true,
            _ => false,
        });
        assert_eq!(gearshift.iter().map(|c| (c.label, c.values.len())).collect::<Vec<_>>(), [("Axis", 2), ("Vertical", 2)]);
    }

    #[test]
    fn water_wheels_have_no_menu() {
        assert_eq!(choices("create:large_water_wheel", |_, _| true), vec![]);
        assert!(!allowed("create:large_water_wheel", "axis", "x"));
    }

    #[test]
    fn the_first_value_is_on_top_and_they_go_round_clockwise() {
        let mut menu = Menu::new(facing(FACINGS[2]), |_| Some("south".into())).unwrap();
        assert_eq!((menu.value, menu.submit()), (2, None));
        assert!(menu.point([0.0, -60.0]).is_some());
        assert_eq!(menu.submit(), Some(("facing", "north")));
        for (at, value) in [([60.0, 0.0], "east"), ([0.0, 60.0], "south"), ([-60.0, 0.0], "west"), ([-5.0, -60.0], "north")] {
            menu.point(at);
            assert_eq!(menu.choice().values[menu.value], value);
            let [x, y] = menu.block_at(menu.value);
            assert!(x * at[0] + y * at[1] > 0.0);
        }
        // In the middle the last one stays.
        assert_eq!(menu.point([0.0, 45.0]), None);
        assert_eq!(menu.choice().values[menu.value], "north");
    }

    #[test]
    fn the_wheel_goes_to_the_other_property_with_its_own_value() {
        let both = choices("x", |key, value| key == "axis" && value != "y" || key == "vertical");
        let mut menu = Menu::new(both, |key| Some(if key == "axis" { "z" } else { "false" }.into())).unwrap();
        menu.scroll(1.0);
        assert_eq!((menu.property, menu.value), (0, 1));
        menu.point([0.0, -60.0]);
        menu.scroll(-1.0);
        assert_eq!((menu.property, menu.value, menu.submit()), (1, 1, None));
        menu.scroll(-1.0);
        assert_eq!(menu.property, 1);
    }

    #[test]
    fn one_property_of_a_state_changes() {
        assert_eq!(with("a:b", "axis", "x"), "a:b[axis=x]");
        assert_eq!(with("a:b[axis=y]", "axis", "x"), "a:b[axis=x]");
        assert_eq!(with("a:b[axis=y,lit=true]", "axis", "x"), "a:b[lit=true,axis=x]");
        assert_eq!(with("a:b[axis_along=y]", "axis", "x"), "a:b[axis_along=y,axis=x]");
    }

    #[test]
    fn a_change_is_written_and_read() {
        assert_eq!(decode(&encode([1, -60, 3], "axis", "z")), Some(([1, -60, 3], "axis", "z")));
        assert_eq!(decode("1 2 axis z"), None);
        assert_eq!(decode("1 2 3 axis z more"), None);
        assert!(allowed("minecraft:oak_log", "axis", "y"));
        assert!(!allowed("minecraft:oak_log", "waterlogged", "true"));
        assert!(!allowed("minecraft:oak_log", "axis", "up"));
    }

    #[test]
    fn the_arrow_points_at_the_pointer() {
        let mut menu = Menu::new(facing(FACINGS[2]), |_| None).unwrap();
        for at in [[60.0, 0.0], [0.0, 60.0], [-40.0, -40.0]] {
            let theta = menu.point(at);
            let tip = menu.shapes(theta)[0][0].0;
            let long = tip[0].hypot(tip[1]);
            assert!((long - 53.0).abs() < 0.01);
            assert!((tip[0] * at[0] + tip[1] * at[1]) / (long * at[0].hypot(at[1])) > 0.999);
        }
    }
}
