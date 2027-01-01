//! What Create adds to an item's tooltip: the summary behind Shift, the controls behind Ctrl, and what a kinetic block
//! costs or gives. No game types.
//!
//! Ported from Create `foundation/item/ItemDescription`, `foundation/item/KineticStats`, `CKinetics` (the default
//! thresholds), `BlockStressValues.setGeneratorSpeed` in `AllBlocks` and `BuilderTransformers.valveHandle`, and Catnip's
//! `FontHelper.Palette.STANDARD_CREATE`.
//!
//! The text itself is Create's: it's asked of the client's language (the player's own Create jar).

use super::goggles::{Builder, DARK_GRAY, GOLD, GRAY, Lang, Line, RED, Seg, WHITE, YELLOW, blank, cut_text, progress_bar};
use super::goggles_kinetic::{capacity, impact};

/// `FontHelper.Palette.STANDARD_CREATE`.
const PRIMARY: u32 = 0xC9974C;
const HIGHLIGHT: u32 = 0xF1DD79;

/// The key held over an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Nothing,
    Shift,
    Control,
}

impl Held {
    /// `getCurrentLines`: Shift before Ctrl.
    pub fn of(shift: bool, control: bool) -> Self {
        match (shift, control) {
            (true, _) => Self::Shift,
            (_, true) => Self::Control,
            _ => Self::Nothing,
        }
    }
}

/// `ItemDescription.useKey` and `referKey`: the items told of under another's name.
fn shared_key(path: &str) -> Option<&'static str> {
    Some(match path {
        "mysterious_cuckoo_clock" => "block.create.cuckoo_clock",
        "red_sand_paper" => "item.create.sand_paper",
        "cardboard_helmet" | "cardboard_chestplate" | "cardboard_leggings" | "cardboard_boots" => {
            "item.create.cardboard_armor"
        }
        _ if path.ends_with("_postbox") => "block.create.package_postbox",
        _ if path.ends_with("_toolbox") => "block.create.toolbox",
        _ if path.ends_with("_seat") => "block.create.seat",
        _ if path.ends_with("_table_cloth") => "block.create.table_cloth",
        _ => return None,
    })
}

/// `getTooltipTranslationKey`, for an item that has a summary.
fn key(lang: &Lang, path: &str) -> Option<String> {
    let has = |key: &String| lang.get(&format!("{key}.summary")).is_some();
    let named = |kind: &str| format!("{kind}.create.{path}.tooltip");
    match shared_key(path) {
        Some(shared) => Some(format!("{shared}.tooltip")).filter(has),
        None => Some(named("block")).filter(has).or_else(|| Some(named("item")).filter(has)),
    }
}

/// The pairs `<key>.<first>1` and `<key>.<second>1`, 2, ... as far as they go.
fn pairs(lang: &Lang, key: &str, first: &str, second: &str) -> Vec<(String, String)> {
    (1..100)
        .map_while(|i| {
            let condition = lang.get(&format!("{key}.{first}{i}"))?;
            Some((condition, lang.translate(&format!("{key}.{second}{i}"), &[])))
        })
        .collect()
}

/// "Hold [Shift] for Summary": the key white while it's held.
pub(crate) fn hold(lang: &Lang, text: &str, key: &str, held: bool) -> Line {
    let key = (lang.tr(key, &[]), Some(if held { WHITE } else { GRAY }));
    Builder::new().tr_styled(lang, text, &[key]).style(DARK_GRAY).line()
}

/// `ItemDescription.getCurrentLines` of `item` (`create:cogwheel`); nothing for one without a summary.
pub fn description(lang: &Lang, item: &str, held: Held, width: &dyn Fn(&str) -> f32) -> Vec<Line> {
    let Some(key) = item.strip_prefix("create:").and_then(|path| key(lang, path)) else { return Vec::new() };
    let actions = pairs(lang, &key, "control", "action");
    // Without controls Ctrl shows what no key does.
    let held = if held == Held::Control && actions.is_empty() { Held::Nothing } else { held };

    let mut lines =
        vec![hold(lang, "tooltip.holdForDescription", "tooltip.keyShift", held == Held::Shift)];
    if !actions.is_empty() {
        lines.push(hold(lang, "tooltip.holdForControls", "tooltip.keyCtrl", held == Held::Control));
    }
    let told = |lines: &mut Vec<Line>, pairs: &[(String, String)]| {
        for (condition, text) in pairs {
            lines.push(vec![Seg { text: condition.clone(), color: GRAY, strike: false }]);
            lines.extend(cut_text(text, PRIMARY, HIGHLIGHT, 1, width));
        }
    };
    match held {
        Held::Nothing => {}
        Held::Shift => {
            lines.push(blank());
            lines.extend(cut_text(&lang.translate(&format!("{key}.summary"), &[]), PRIMARY, HIGHLIGHT, 0, width));
            let behaviours = pairs(lang, &key, "condition", "behaviour");
            if !behaviours.is_empty() {
                lines.push(blank());
            }
            told(&mut lines, &behaviours);
        }
        Held::Control => {
            lines.push(blank());
            told(&mut lines, &actions);
        }
    }
    lines
}

/// `BlockStressValues.RPM`: the speed a generator turns at, and whether it may be less.
fn generated_speed(path: &str) -> Option<(f64, bool)> {
    Some(match path {
        "creative_motor" => (256.0, true),
        "water_wheel" => (8.0, false),
        "large_water_wheel" => (4.0, false),
        "hand_crank" | "copper_valve_handle" => (32.0, false),
        "steam_engine" => (64.0, true),
        "windmill_bearing" => (16.0, true),
        _ => return None,
    })
}

/// `StressImpact`: low, medium or high, by the default thresholds of `CKinetics`.
fn level(value: f32, medium: f32, high: f32) -> usize {
    if value >= high {
        2
    } else {
        usize::from(value >= medium)
    }
}

const LEVELS: [&str; 3] = ["low", "medium", "high"];
/// `StressImpact.getAbsoluteColor`.
const COLOURS: [u32; 3] = [YELLOW, GOLD, RED];

/// `KineticStats.getKineticStats`: what `item` costs or gives, in words, and in numbers to who wears the goggles.
pub fn kinetic_stats(lang: &Lang, item: &str, goggles: bool) -> Vec<Line> {
    let Some(path) = item.strip_prefix("create:") else { return Vec::new() };
    let path = if path.ends_with("_valve_handle") { "copper_valve_handle" } else { path };
    let mut lines = Vec::new();
    let mut stat = |key: &str, value: f32, level: usize, colour: u32| {
        lines.push(Builder::new().tr(lang, key, &[]).style(GRAY).line());
        let bar = Builder::new().text(progress_bar(3, level + 1));
        let line = if goggles {
            bar.number(f64::from(value)).text("x ").tr(lang, "generic.unit.rpm", &[])
        } else {
            bar.tr(lang, &format!("{key}.{}", LEVELS[level]), &[])
        };
        lines.push(line.style(colour).line());
    };
    let cost = impact(path);
    if cost > 0.0 {
        let level = level(cost, 4.0, 8.0);
        stat("tooltip.stressImpact", cost, level, COLOURS[level]);
    }
    let given = capacity(path);
    if given > 0.0 {
        let level = level(given, 256.0, 1024.0);
        stat("tooltip.capacityProvided", given, level, COLOURS[2 - level]);
        if let Some((speed, less)) = generated_speed(path).filter(|_| goggles) {
            let amount = Builder::new().number(f64::from(given) * speed).tr(lang, "generic.unit.stress", &[]);
            let amount = super::goggles::plain(&amount.line());
            let amount = if less { lang.tr("tooltip.up_to", &[amount]) } else { amount };
            lines.push(Builder::new().text(" -> ").text(amount).style(DARK_GRAY).line());
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::goggles::plain;
    use super::*;

    fn lang() -> Lang<'static> {
        Lang::new(
            [
                ("create.tooltip.holdForDescription", "Press [%1$s] to read"),
                ("create.tooltip.holdForControls", "Press [%1$s] for keys"),
                ("create.tooltip.keyShift", "Shift"),
                ("create.tooltip.keyCtrl", "Ctrl"),
                ("create.tooltip.stressImpact", "Costs"),
                ("create.tooltip.stressImpact.medium", "Some"),
                ("create.tooltip.capacityProvided", "Gives"),
                ("create.tooltip.capacityProvided.low", "Little"),
                ("create.tooltip.up_to", "at most %1$s"),
                ("create.generic.unit.rpm", "RPM"),
                ("create.generic.unit.stress", "su"),
                ("block.create.seat.tooltip.summary", "A _soft_ place."),
                ("block.create.seat.tooltip.condition1", "When clicked"),
                ("block.create.seat.tooltip.behaviour1", "_Sits_ you down."),
                ("item.create.wand.tooltip.summary", "Waves."),
                ("item.create.wand.tooltip.control1", "On click"),
                ("item.create.wand.tooltip.action1", "Waves _it_."),
            ]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into(),
        )
    }

    fn lines(item: &str, held: Held) -> Vec<String> {
        description(&lang(), item, held, &|s| s.len() as f32).iter().map(|line| plain(line)).collect()
    }

    #[test]
    fn the_summary_waits_behind_shift() {
        assert_eq!(lines("create:red_seat", Held::Nothing), ["Press [Shift] to read"]);
        // No controls: Ctrl changes nothing.
        assert_eq!(lines("create:red_seat", Held::Control), ["Press [Shift] to read"]);
        assert_eq!(
            lines("create:red_seat", Held::Shift),
            ["Press [Shift] to read", "", "A soft place.", "", "When clicked", " Sits you down."]
        );
        assert!(lines("create:cogwheel", Held::Shift).is_empty());
        assert!(lines("minecraft:red_seat", Held::Shift).is_empty());
    }

    #[test]
    fn controls_wait_behind_ctrl() {
        let hints = ["Press [Shift] to read", "Press [Ctrl] for keys"];
        assert_eq!(lines("create:wand", Held::Nothing), hints);
        assert_eq!(lines("create:wand", Held::Control), [hints[0], hints[1], "", "On click", " Waves it."]);
        assert_eq!(lines("create:wand", Held::Shift), [hints[0], hints[1], "", "Waves."]);
        assert_eq!(Held::of(true, true), Held::Shift);
    }

    #[test]
    fn the_key_lights_up_and_marked_words_stand_out() {
        let shown = description(&lang(), "create:red_seat", Held::Shift, &|s| s.len() as f32);
        assert_eq!(shown[0].iter().map(|s| s.color).collect::<Vec<_>>(), [DARK_GRAY, WHITE, DARK_GRAY]);
        assert_eq!(shown[2].iter().map(|s| s.color).collect::<Vec<_>>(), [PRIMARY, HIGHLIGHT, PRIMARY]);
        let still = description(&lang(), "create:red_seat", Held::Nothing, &|s| s.len() as f32);
        assert_eq!(still[0][1].color, GRAY);
    }

    #[test]
    fn a_kinetic_block_says_its_cost_in_words_and_numbers_with_goggles() {
        let shown = |item, goggles| -> Vec<String> {
            kinetic_stats(&lang(), item, goggles).iter().map(|line| plain(line)).collect()
        };
        assert_eq!(shown("create:millstone", false), ["Costs", " \u{2588}\u{2588}\u{2592} Some"]);
        assert_eq!(shown("create:millstone", true), ["Costs", " \u{2588}\u{2588}\u{2592} 4x RPM"]);
        assert_eq!(shown("create:water_wheel", false), ["Gives", " \u{2588}\u{2592}\u{2592} Little"]);
        assert_eq!(shown("create:red_valve_handle", true)[2], " -> 256su");
        assert_eq!(shown("create:windmill_bearing", true)[2], " -> at most 8,192su");
        assert!(shown("create:shaft", true).is_empty());
        // A little given is a warning colour, a lot isn't.
        assert_eq!(kinetic_stats(&lang(), "create:water_wheel", false)[1][0].color, RED);
        assert_eq!(kinetic_stats(&lang(), "create:creative_motor", false)[1][0].color, YELLOW);
    }
}
