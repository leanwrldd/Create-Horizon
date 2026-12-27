//! Create's own commands, `/create` and its short form `/c` (`AllCommands`): `trains`, `train remove|tp`, `glue`, `coupling` and
//! `highlight`. The report about the trains is `create_kinetics::rules::trains::dump_railways`.
//!
//! Differences from Create, for the README:
//! - Not here: `passenger` (a structure is no entity to sit on; the game's own `/ride` does the rest), `clone` (the game's own, which
//!   leaves the glue), `util replaceInCommandBlocks`, and the client's own (`overlay`, `rainbowDebug`, `dismissFabulousWarning`,
//!   `fixLighting`, `util camera`, `util angle`, `util clearRenderBuffers`).
//! - `highlight` needs the block: the port keeps no position with what stopped an assembly.
//! - `trains` tells of the dimension it is asked in: each has its own railways here (`trains.rs`).

use create_kinetics::Pos;
use create_kinetics::rules::super_glue::GlueBox;
use create_kinetics::rules::trains::dump_railways::{self as dump, Line, ORANGE};

use super::{coupling, outliner, super_glue, track, trains, train_net};
use crate::compat::{
    Flow, Hooks, Host, NativeCommand, NativeServerPlayer, PerformCommandEvent, RegisterCommandsEvent, Text, TextExt,
};
use mod_api::text::{TextClick, TextHover};
use crate::util;

struct CreateCommand;

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(CreateCommand)
}

/// What follows `/create`, and the permission it takes (`cs.hasPermission`).
const USAGES: [(&str, u8); 9] = [
    ("trains", 2),
    ("train remove <train:word>", 2),
    ("train tp <train:word>", 2),
    ("glue <from:block_pos> <to:block_pos>", 2),
    ("coupling add <cart1:entity> <cart2:entity>", 2),
    ("coupling add <carts:entities>", 2),
    ("coupling remove <cart1:entity> <cart2:entity>", 2),
    ("coupling removeAll <cart:entity>", 2),
    ("highlight <pos:block_pos>", 0),
];
const NAMES: [&str; 2] = ["create", "c"];
/// `HighlightPacket`.
const HIGHLIGHT: u32 = 0xEE_EEEE;
const HIGHLIGHT_TICKS: i64 = 200;

fn numbers(words: &[&str]) -> Option<Vec<i32>> {
    words.iter().map(|w| w.parse().ok()).collect()
}

fn position(words: &[&str]) -> Option<Pos> {
    numbers(words)?.try_into().ok()
}

fn entities(words: &[&str]) -> Option<Vec<u32>> {
    words.iter().map(|w| w.parse().ok()).collect()
}

fn line_text(line: Line) -> Text {
    match line {
        Line::Plain(text, colour) => Text::colored(text, colour),
        Line::Button { lead, colour, label, hover, command } => {
            let mut button = Text::colored("[", colour).append(Text::colored(label, ORANGE)).append(Text::colored("]", colour));
            button.style.click = Some(TextClick::RunCommand(command));
            button.style.hover = Some(TextHover::Text(Box::new(Text::literal(hover))));
            Text::colored(lead, colour).append(button)
        }
    }
}

fn list_trains(host: &mut dyn Host, player: &NativeServerPlayer) {
    let dimension = host.dimension();
    let names = &*host;
    let lines = track::with_railways(dimension, |rails| {
        let owner = |id| names.profile_by_uuid(id);
        dump::report(rails, track::dimension_id(dimension), player.position, &track::dimension_name, &owner)
    });
    let lines = lines.unwrap_or_else(|| dump::report(&Default::default(), 0, player.position, &|_| String::new(), &|_| None));
    for line in lines {
        host.tell(player.uuid, line_text(line));
    }
}

/// `TrainCommand`: what to answer.
fn train(host: &mut dyn Host, player: &NativeServerPlayer, what: &str, id: &str) -> String {
    let Some(id) = dump::parse_uuid(id) else { return "Invalid UUID".to_owned() };
    let dimension = host.dimension();
    let number = track::dimension_id(dimension);
    let remove = what == "remove";
    if !remove && ![util::CREATIVE, util::SPECTATOR].contains(&player.game_mode) {
        return "Can only teleport to train when in Creative or Spectator Mode!".to_owned();
    }
    let found = track::with_railways(dimension, |rails| {
        let train = rails.trains.get_mut(&id)?;
        train.invalid |= remove;
        Some((train.name.clone(), dump::position_in(train, number)))
    });
    let Some((name, at)) = found.flatten() else {
        return format!("No Train with id {}[...] was found", dump::short_id(id));
    };
    if remove {
        trains::with_dim(dimension, |dim| dim.dirty());
        return format!("Train '{name}' removed successfully");
    }
    let me = host.entity(player.entity_id as u32);
    match at.zip(me) {
        Some((at, me)) => {
            host.entity_teleport_to(me, [f64::from(at[0]), f64::from(at[1] + 5), f64::from(at[2])], None);
            format!("Teleported to Train '{name}' successfully")
        }
        None => "Unable to teleport to Train. No valid location found".to_owned(),
    }
}

/// `CouplingCommand`: what to answer, if anything.
fn couple(host: &mut dyn Host, what: &str, carts: &[u32]) -> Option<String> {
    if what == "add" && carts.len() != 2 {
        let many = carts.len();
        return Some(format!("Your selector targeted {many} entities. You can only couple 2 Minecarts at a time."));
    }
    if !carts.iter().all(|cart| coupling::is_cart(&*host, *cart)) {
        return Some("Only Minecarts can be coupled".to_owned());
    }
    match (what, carts) {
        ("add", [a, b]) => {
            coupling::couple_by_command(host, *a, *b);
            None
        }
        ("remove", [a, b]) => {
            let of = coupling::partners_of(host, *a);
            if of.is_empty() {
                return Some("Minecart has no Couplings Attached".to_owned());
            }
            if !of.contains(b) {
                return Some("The specified Carts are not coupled".to_owned());
            }
            coupling::decouple(host, *a, *b);
            None
        }
        ("removeAll", [cart]) => {
            let of = coupling::partners_of(host, *cart);
            for other in &of {
                coupling::decouple(host, *cart, *other);
            }
            Some(match of.len() {
                0 => "Minecart has no Couplings Attached".to_owned(),
                n => format!("Removed {n} couplings from the Minecart"),
            })
        }
        _ => None,
    }
}

impl Hooks for CreateCommand {
    fn register_commands(&self, _: &mut dyn Host, event: &mut RegisterCommandsEvent<'_>) {
        for name in NAMES {
            for (usage, level) in USAGES {
                event.commands.push(NativeCommand { level, ..NativeCommand::new(&format!("{name} {usage}")) });
            }
        }
    }

    fn perform_command(&self, host: &mut dyn Host, event: &mut PerformCommandEvent<'_>) -> Flow {
        let words: Vec<&str> = event.command.split_whitespace().collect();
        let Some((name, words)) = words.split_first() else { return Flow::Continue };
        if !NAMES.contains(name) {
            return Flow::Continue;
        }
        let player = event.player;
        let answer = match words {
            ["trains"] => {
                list_trains(host, player);
                None
            }
            ["train", what, id] => Some(train(host, player, what, id)),
            ["glue", rest @ ..] if rest.len() == 6 => {
                let (Some(from), Some(to)) = (position(&rest[..3]), position(&rest[3..])) else { return Flow::Continue };
                let glue = GlueBox::span(from, to);
                super_glue::put(host, glue);
                util::create_sound(host, "slime_added", util::centre(from), 0.5, 0.95);
                None
            }
            ["coupling", what, carts @ ..] => {
                let Some(carts) = entities(carts) else { return Flow::Continue };
                couple(host, what, &carts)
            }
            ["highlight", at @ ..] => {
                let Some(at) = position(at) else { return Flow::Continue };
                let outline = outliner::block(at, HIGHLIGHT, 1.0 / 32.0);
                outliner::flash(host, player.uuid, "highlight_command", vec![outline], HIGHLIGHT_TICKS);
                None
            }
            _ => return Flow::Continue,
        };
        if let Some(answer) = answer {
            train_net::tell(host, player.uuid, answer);
        }
        Flow::Cancel
    }
}
