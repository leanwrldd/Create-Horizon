//! The light on a moving structure's blocks (`SuperByteBuffer.useLevelLight`, `VirtualRenderWorld.runLightEngine`): the world's
//! where each block is, and the structure's own lamps. No game types.
//!
//! Known differences from Create: a block has one light, its middle's, where Create looks at every corner; a structure the game
//! turns by itself (a windmill) takes the mean of the places it goes through.

use std::collections::HashMap;

use crate::Pos;

/// Where a pose puts a point: what a `PoseStack`'s calls come to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    rows: [[f64; 4]; 3],
}

impl Place {
    /// A frame whose corner is at `origin` in the world.
    pub fn at(origin: [f64; 3]) -> Self {
        let mut rows = [[0.0; 4]; 3];
        for i in 0..3 {
            rows[i][i] = 1.0;
            rows[i][3] = origin[i];
        }
        Self { rows }
    }

    pub fn point(&self, p: [f32; 3]) -> [f64; 3] {
        self.rows.map(|row| (0..3).map(|i| row[i] * f64::from(p[i])).sum::<f64>() + row[3])
    }

    pub fn direction(&self, p: [f32; 3]) -> [f64; 3] {
        self.rows.map(|row| (0..3).map(|i| row[i] * f64::from(p[i])).sum())
    }

    pub fn translate(&mut self, by: [f32; 3]) {
        let moved = self.point(by);
        for i in 0..3 {
            self.rows[i][3] = moved[i];
        }
    }

    pub fn scale(&mut self, by: [f32; 3]) {
        for row in &mut self.rows {
            for i in 0..3 {
                row[i] *= f64::from(by[i]);
            }
        }
    }

    /// Right-handed about the positive end of `axis`, through `pivot`.
    pub fn rotate_about(&mut self, axis: [f32; 3], degrees: f32, pivot: [f32; 3]) {
        let axis = axis.map(f64::from);
        let length = axis.iter().map(|v| v * v).sum::<f64>().sqrt();
        if length == 0.0 {
            return;
        }
        let turn = turn(axis.map(|v| v / length), f64::from(degrees).to_radians());
        self.translate(pivot);
        for row in &mut self.rows {
            let old = *row;
            for i in 0..3 {
                row[i] = (0..3).map(|k| old[k] * turn[k][i]).sum();
            }
        }
        self.translate(pivot.map(|v| -v));
    }
}

/// Rodrigues' matrix about a unit `axis`, by rows.
fn turn([x, y, z]: [f64; 3], radians: f64) -> [[f64; 3]; 3] {
    let (s, c) = radians.sin_cos();
    let d = 1.0 - c;
    [
        [c + x * x * d, x * y * d - z * s, x * z * d + y * s],
        [y * x * d + z * s, c + y * y * d, y * z * d - x * s],
        [z * x * d - y * s, z * y * d + x * s, c + z * z * d],
    ]
}

/// How many places of its round a turning block is lit from.
const STOPS: usize = 8;

/// The cells to read the light of a block in whose middle is at `middle`: its own, or those it passes while the game turns
/// it about `axis` through `pivot`.
pub fn cells(middle: [f64; 3], turning: Option<([f64; 3], [f64; 3])>) -> Vec<Pos> {
    let cell = |p: [f64; 3]| p.map(|v| v.floor() as i32);
    let Some((axis, pivot)) = turning else { return vec![cell(middle)] };
    let from: [f64; 3] = std::array::from_fn(|i| middle[i] - pivot[i]);
    let mut cells: Vec<Pos> = (0..STOPS)
        .map(|stop| {
            let turn = turn(axis, std::f64::consts::TAU * stop as f64 / STOPS as f64);
            // A hair up, so that a middle on a cell's edge doesn't fall either way by rounding.
            cell(std::array::from_fn(|i| (0..3).map(|k| turn[i][k] * from[k]).sum::<f64>() + pivot[i] + 1e-6))
        })
        .collect();
    if cells.iter().all(|other| *other == cells[0]) {
        cells.truncate(1);
    }
    cells
}

/// The world's light at a block of a structure, as last read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Read {
    pub tick: i64,
    pub middle: [f64; 3],
    pub light: (u8, u8),
}

impl Read {
    /// Whether it does for a frame of `tick` with the block's middle at `middle`: light changes with the ticks, and no structure
    /// goes half a block between two (another one of the same blocks may stand elsewhere).
    pub fn holds(&self, tick: i64, middle: [f64; 3]) -> bool {
        self.tick == tick && (0..3).all(|i| (self.middle[i] - middle[i]).abs() < 0.5)
    }
}

/// The mean of some `(block, sky)` lights, rounded.
pub fn mean(lights: &[(u8, u8)]) -> (u8, u8) {
    let n = lights.len().max(1) as u32;
    let of = |part: fn(&(u8, u8)) -> u8| ((lights.iter().map(|l| u32::from(part(l))).sum::<u32>() + n / 2) / n) as u8;
    (of(|l| l.0), of(|l| l.1))
}

/// A block's and a sky's light (0 to 15) as the game's draws take them.
pub fn packed((block, sky): (u8, u8)) -> u32 {
    u32::from(sky) << 4 | u32::from(block) << 12
}

/// One block of a structure, as its own light sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub at: Pos,
    pub emission: u8,
    /// 15 lets nothing through.
    pub dampening: u8,
}

const TO: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

fn step(at: Pos, by: Pos) -> Pos {
    std::array::from_fn(|i| at[i] + by[i])
}

/// The light a structure's own lamps give each of its blocks; on one that lets none in, what its brightest side gets.
pub fn glow(cells: &[Cell]) -> Vec<u8> {
    if cells.iter().all(|cell| cell.emission == 0) {
        return vec![0; cells.len()];
    }
    let dampening: HashMap<Pos, u8> = cells.iter().map(|cell| (cell.at, cell.dampening)).collect();
    let low: Pos = std::array::from_fn(|i| cells.iter().map(|c| c.at[i]).min().unwrap_or(0) - 1);
    let high: Pos = std::array::from_fn(|i| cells.iter().map(|c| c.at[i]).max().unwrap_or(0) + 1);
    let mut levels: HashMap<Pos, u8> = HashMap::new();
    let mut waiting: [Vec<Pos>; 16] = Default::default();
    for cell in cells.iter().filter(|cell| cell.emission > 0) {
        let level = cell.emission.min(15);
        levels.insert(cell.at, level);
        waiting[usize::from(level)].push(cell.at);
    }
    for level in (2..16u8).rev() {
        for at in std::mem::take(&mut waiting[usize::from(level)]) {
            if levels.get(&at) != Some(&level) {
                continue;
            }
            for by in TO {
                let next = step(at, by);
                if (0..3).any(|i| next[i] < low[i] || next[i] > high[i]) {
                    continue;
                }
                let left = level.saturating_sub(dampening.get(&next).copied().unwrap_or(0).max(1));
                if left > levels.get(&next).copied().unwrap_or(0) {
                    levels.insert(next, left);
                    waiting[usize::from(left)].push(next);
                }
            }
        }
    }
    let level = |at: Pos| levels.get(&at).copied().unwrap_or(0);
    cells
        .iter()
        .map(|cell| {
            let own = level(cell.at);
            if cell.dampening < 15 { own } else { TO.iter().map(|by| level(step(cell.at, *by))).fold(own, u8::max) }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3]) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-5), "{a:?} {b:?}");
    }

    #[test]
    fn a_pose_is_what_its_calls_come_to() {
        let mut place = Place::at([10.0, 64.0, -5.0]);
        close(place.point([0.5; 3]), [10.5, 64.5, -4.5]);
        place.translate([1.0, 0.0, 0.0]);
        // A quarter turn about the cell's middle: east goes to north.
        place.rotate_about([0.0, 1.0, 0.0], 90.0, [0.5; 3]);
        close(place.point([0.5; 3]), [11.5, 64.5, -4.5]);
        close(place.point([1.5, 0.5, 0.5]), [11.5, 64.5, -5.5]);
        close(place.direction([1.0, 0.0, 0.0]), [0.0, 0.0, -1.0]);
        place.scale([2.0; 3]);
        close(place.direction([0.0, 1.0, 0.0]), [0.0, 2.0, 0.0]);
    }

    #[test]
    fn a_block_at_rest_is_lit_where_its_middle_is() {
        assert_eq!(cells([3.5, 64.9, -0.1], None), [[3, 64, -1]]);
    }

    #[test]
    fn a_turning_block_is_lit_from_its_whole_round() {
        let about = Some(([0.0, 0.0, 1.0], [0.5, 64.5, 0.5]));
        let round = cells([4.5, 64.5, 0.5], about);
        assert_eq!(round.len(), 8);
        for cell in [[4, 64, 0], [0, 68, 0], [-4, 64, 0], [0, 60, 0]] {
            assert!(round.contains(&cell), "{cell:?} in {round:?}");
        }
        // The block on the axis stays where it is.
        assert_eq!(cells([0.5, 64.5, 2.5], about), [[0, 64, 2]]);
    }

    #[test]
    fn a_light_read_does_for_its_tick_and_place() {
        let read = Read { tick: 7, middle: [1.5, 64.5, 0.5], light: (3, 15) };
        assert!(read.holds(7, [1.9, 64.5, 0.5]));
        assert!(!read.holds(8, [1.5, 64.5, 0.5]));
        assert!(!read.holds(7, [1.5, 65.5, 0.5]));
    }

    #[test]
    fn lights_are_averaged_and_packed() {
        assert_eq!(mean(&[(0, 15), (15, 0), (1, 1)]), (5, 5));
        assert_eq!(mean(&[]), (0, 0));
        assert_eq!(packed((15, 15)), 0xF0F0);
        assert_eq!(packed((7, 0)), 0x7000);
    }

    #[test]
    fn a_lamp_lights_the_blocks_it_reaches() {
        let cell = |x, emission, dampening| Cell { at: [x, 0, 0], emission, dampening };
        // A lantern, two panes of glass and a stone.
        assert_eq!(glow(&[cell(0, 15, 0), cell(1, 0, 0), cell(2, 0, 0), cell(3, 0, 15)]), [15, 14, 13, 13]);
        assert_eq!(glow(&[cell(0, 0, 0), cell(1, 0, 15)]), [0, 0]);
    }

    #[test]
    fn light_goes_round_a_wall_not_through_it() {
        // A wall of one block between the lamp and the glass: round it by the margin, four steps instead of two.
        let cells = [
            Cell { at: [0, 0, 0], emission: 15, dampening: 0 },
            Cell { at: [1, 0, 0], emission: 0, dampening: 15 },
            Cell { at: [2, 0, 0], emission: 0, dampening: 0 },
        ];
        assert_eq!(glow(&cells), [15, 15, 11]);
    }
}
