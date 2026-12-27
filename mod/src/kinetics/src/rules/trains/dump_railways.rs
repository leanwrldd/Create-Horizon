//! `/create trains` (`DumpRailwaysCommand`): the lines about the tracks and the trains nearest to who asks. Ported from Create
//! (MIT, the Creators of Create). No game types: the glue is `machines/create_command.rs`.

use super::graph::{EdgePointType, Uuid};
use super::network::TrackGraph;
use super::railways::Railways;
use super::schedule::State;
use super::train::Train;
use super::vec::{Vec3, block_containing, sub};
use crate::Pos;
use crate::rules::seat::uuid_text;

const WHITE: u32 = 0xFF_FFFF;
const BLUE: u32 = 0xAA_C8E0;
pub const DARK_BLUE: u32 = 0x88_A5B7;
const DARKER_BLUE: u32 = 0x6B_8694;
const BRIGHT: u32 = 0xFF_EFEF;
pub const ORANGE: u32 = 0xFF_AD60;
/// How many graphs and trains are told of.
const NEAREST: usize = 5;

/// One line of the report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Plain(String, u32),
    /// `createTeleportButton` and `createDeleteButton`: `[label]` after `lead`, `hover` over it, a click runs `command`.
    Button { lead: &'static str, colour: u32, label: &'static str, hover: String, command: String },
}

/// `id.toString().substring(0, 5)`.
pub fn short_id(id: Uuid) -> String {
    uuid_text(id)[..5].to_owned()
}

/// A graph's name in the report. Graphs are numbered from 1 here, so it's the end of the id that tells them apart.
fn graph_id(id: Uuid) -> String {
    uuid_text(id)[31..].to_owned()
}

/// `UuidArgument`: the five groups of hexadecimal digits.
pub fn parse_uuid(text: &str) -> Option<Uuid> {
    let groups: Vec<&str> = text.split('-').collect();
    if groups.len() != 5 {
        return None;
    }
    groups.iter().zip([8, 4, 4, 4, 12]).try_fold(0u128, |all, (group, digits)| {
        let fits = !group.is_empty() && group.len() <= digits && group.bytes().all(|b| b.is_ascii_hexdigit());
        fits.then(|| u128::from_str_radix(group, 16).ok()).flatten().map(|n| (all << (4 * digits)) | n)
    })
}

/// `Train.getPositionInDimension`: the block of the first carriage that is there.
pub fn position_in(train: &Train, dimension: u32) -> Option<Pos> {
    train.carriages.iter().find_map(|c| c.dimensional_if_present(dimension)?.position_anchor).map(block_containing)
}

/// `Train.getPresentDimensions`.
pub fn present_dimensions(train: &Train) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for carriage in &train.carriages {
        for (dimension, there) in &carriage.dimensions {
            if there.position_anchor.is_some() && !out.contains(dimension) {
                out.push(*dimension);
            }
        }
    }
    out
}

/// `Train.distanceToLocationSqr`.
fn distance_sqr(train: &Train, dimension: u32, at: Vec3) -> f32 {
    train
        .carriages
        .iter()
        .filter_map(|c| c.dimensional_if_present(dimension)?.position_anchor)
        .map(|anchor| sub(anchor, at).iter().map(|d| d * d).sum::<f64>() as f32)
        .fold(f32::MAX, f32::min)
}

/// `fillReport`, for someone at `at` in `dimension`. `dimension_name` and `owner` name a dimension and a train's owner.
pub fn report(
    rails: &Railways,
    dimension: u32,
    at: Vec3,
    dimension_name: &dyn Fn(u32) -> String,
    owner: &dyn Fn(Uuid) -> Option<String>,
) -> Vec<Line> {
    let mut out = Vec::new();
    let mut chat = |text: String, colour: u32| out.push(Line::Plain(text, colour));
    let graphs = &rails.nets.graphs;
    chat(String::new(), WHITE);
    chat("-+------<< Train Summary: >>------+-".into(), WHITE);
    chat(format!("Track Networks: {}", graphs.len()), BLUE);
    chat(format!("Signal Groups: {}", rails.nets.signal_edge_groups.len()), BLUE);
    chat(format!("Trains: {}", rails.trains.len()), BLUE);
    chat(String::new(), WHITE);

    let mut nearest: Vec<(&Uuid, &TrackGraph)> = graphs.iter().collect();
    nearest.sort_by(|a, b| a.1.distance_to_location_sqr(dimension, at).total_cmp(&b.1.distance_to_location_sqr(dimension, at)));
    if !nearest.is_empty() {
        chat("Nearest Graphs: ".into(), ORANGE);
        chat(String::new(), WHITE);
        for (id, graph) in nearest.iter().take(NEAREST) {
            chat(format!("{} with {} Nodes", graph_id(**id), graph.node_count()), WHITE);
            for (kind, name) in [(EdgePointType::Signal, "Signals"), (EdgePointType::Station, "Stations")] {
                let count = graph.edge_points.values(kind).len();
                if count > 0 {
                    chat(format!(" -> {count} {name}"), BLUE);
                }
            }
        }
        chat(String::new(), WHITE);
        if nearest.len() > NEAREST {
            chat("[...]".into(), WHITE);
            chat(String::new(), WHITE);
        }
    }

    let mut trains: Vec<&Train> = rails.trains.values().collect();
    trains.sort_by(|a, b| distance_sqr(a, dimension, at).total_cmp(&distance_sqr(b, dimension, at)));
    if !trains.is_empty() {
        out.push(Line::Plain("Nearest Trains: ".into(), ORANGE));
        out.push(Line::Plain(String::new(), WHITE));
        for train in trains.iter().take(NEAREST) {
            about(&mut out, rails, train, dimension_name, owner);
        }
        if trains.len() > NEAREST {
            out.push(Line::Plain("[...]".into(), WHITE));
            out.push(Line::Plain(String::new(), WHITE));
        }
    }
    out.push(Line::Plain("-+--------------------------------+-".into(), WHITE));
    out
}

fn about(
    out: &mut Vec<Line>,
    rails: &Railways,
    train: &Train,
    dimension_name: &dyn Fn(u32) -> String,
    owner: &dyn Fn(Uuid) -> Option<String>,
) {
    let mut chat = |text: String, colour: u32| out.push(Line::Plain(text, colour));
    chat(format!("┬{}: {}, {} Wagons", short_id(train.id), train.name, train.carriages.len()), BRIGHT);
    if train.derailed {
        chat("├─Derailed".into(), ORANGE);
    } else if let Some(graph) = train.graph {
        chat(format!("├─On Track: {}", graph_id(graph)), BLUE);
    }
    if let Some(name) = train.owner.and_then(owner) {
        chat(format!("├─Owned by {name}"), BLUE);
    }
    let station = |id: Uuid| {
        let graph = rails.nets.graphs.get(&train.graph?)?;
        graph.edge_points.get(EdgePointType::Station, id)?.station().map(|s| s.name.clone())
    };
    if let Some(name) = train.current_station.and_then(station) {
        chat(format!("├─Waiting at: {name}"), BLUE);
    } else if let Some(name) = train.navigation.destination.and_then(station) {
        let away = train.navigation.distance_to_destination.floor() as i64;
        chat(format!("├─Travelling to {name} ({away}m away)"), DARK_BLUE);
    }
    let runtime = &train.runtime;
    if runtime.schedule.is_some() {
        let state = match runtime.state {
            _ if runtime.paused => "Paused",
            State::PreTransit => "PRE TRANSIT",
            State::InTransit => "IN TRANSIT",
            State::PostTransit => "POST TRANSIT",
        };
        chat(format!("├─Schedule, Entry {}, {state}", runtime.current_entry), if runtime.paused { DARK_BLUE } else { BLUE });
    } else {
        chat("├─Idle, No Schedule".into(), DARK_BLUE);
    }
    let present = present_dimensions(train);
    if present.len() > 1 {
        chat("├─Travelling between Dimensions:".into(), DARKER_BLUE);
    }
    for dimension in present {
        if let Some([x, y, z]) = position_in(train, dimension) {
            chat(format!("├─In {} near [{x}, {y}, {z}]", dimension_name(dimension)), DARKER_BLUE);
        }
    }
    let id = uuid_text(train.id);
    out.push(Line::Button {
        lead: "├─",
        colour: DARK_BLUE,
        label: "Teleport",
        hover: format!("Click to teleport to {}", train.name),
        command: format!("/c train tp {id}"),
    });
    out.push(Line::Button {
        lead: "└─",
        colour: BLUE,
        label: "Remove",
        hover: format!("Click to remove {}", train.name),
        command: format!("/c train remove {id}"),
    });
    out.push(Line::Plain(String::new(), WHITE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_read_back_as_it_was_written() {
        let id = 0x0123_4567_89ab_cdef_0123_4567_89ab_cdef;
        assert_eq!(uuid_text(id), "01234567-89ab-cdef-0123-456789abcdef");
        assert_eq!(parse_uuid(&uuid_text(id)), Some(id));
        assert_eq!(short_id(id), "01234");
        assert_eq!(graph_id(7), "00007");
        // Java reads short groups as numbers.
        assert_eq!(parse_uuid("1-2-3-4-5"), Some(0x0000_0001_0002_0003_0004_0000_0000_0005));
        for wrong in ["", "01234", "01234567-89ab-cdef-0123", "x1234567-89ab-cdef-0123-456789abcdef", "123456789-1-1-1-1"] {
            assert_eq!(parse_uuid(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_world_without_tracks_is_told_so() {
        let lines = report(&Railways::new(), 0, [0.0; 3], &|_| String::new(), &|_| None);
        let texts: Vec<&str> = lines.iter().map(|l| if let Line::Plain(t, _) = l { t.as_str() } else { "" }).collect();
        assert_eq!(texts[2..5], ["Track Networks: 0", "Signal Groups: 0", "Trains: 0"]);
        assert_eq!(texts.len(), 7);
    }
}
