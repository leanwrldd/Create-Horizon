//! Where a coupling between two minecarts is drawn (`CouplingRenderer`): a cart's pose on its rail
//! (`AbstractMinecart.getPos` and `getPosOffs`), the end of the cart that faces the other one, and the bar between the
//! two ends. No game types: the glue is `machines/coupling.rs`.
//!
//! Known differences from Create, for the README:
//! - A cart's wobble after a hit (`getHurtTime`) doesn't shake its end of the coupling, and the hair-thin offset by
//!   entity id that keeps carts in one place from flickering is left out.

use super::chain_conveyor::rotate_y;

/// `AbstractMinecart.EXITS`: the two ends of a rail, as offsets from its cell.
pub fn exits(shape: &str) -> Option<[[i32; 3]; 2]> {
    const NORTH: [i32; 3] = [0, 0, -1];
    const SOUTH: [i32; 3] = [0, 0, 1];
    const WEST: [i32; 3] = [-1, 0, 0];
    const EAST: [i32; 3] = [1, 0, 0];
    let below = |d: [i32; 3]| [d[0], -1, d[2]];
    Some(match shape {
        "north_south" => [NORTH, SOUTH],
        "east_west" => [WEST, EAST],
        "ascending_east" => [below(WEST), EAST],
        "ascending_west" => [WEST, below(EAST)],
        "ascending_north" => [NORTH, below(SOUTH)],
        "ascending_south" => [below(NORTH), SOUTH],
        "south_east" => [SOUTH, EAST],
        "south_west" => [SOUTH, WEST],
        "north_west" => [NORTH, WEST],
        "north_east" => [NORTH, EAST],
        _ => return None,
    })
}

/// The rail a cart at `at` is on: its cell and its shape. `rail` tells the shape of the rail in a cell.
fn rail_under(at: [f64; 3], rail: &dyn Fn([i32; 3]) -> Option<String>) -> Option<([i32; 3], String)> {
    let cell = at.map(|v| v.floor() as i32);
    let below = [cell[0], cell[1] - 1, cell[2]];
    rail(below).map(|shape| (below, shape)).or_else(|| rail(cell).map(|shape| (cell, shape)))
}

/// `getPos`: the point of the rail's line next to `at`.
fn on_rail(at: [f64; 3], rail: &dyn Fn([i32; 3]) -> Option<String>) -> Option<[f64; 3]> {
    let (cell, shape) = rail_under(at, rail)?;
    let [a, b] = exits(&shape)?;
    let end = |e: [i32; 3]| {
        [
            f64::from(cell[0]) + 0.5 + f64::from(e[0]) * 0.5,
            f64::from(cell[1]) + 0.0625 + f64::from(e[1]) * 0.5,
            f64::from(cell[2]) + 0.5 + f64::from(e[2]) * 0.5,
        ]
    };
    let (from, to) = (end(a), end(b));
    let along = [to[0] - from[0], (to[1] - from[1]) * 2.0, to[2] - from[2]];
    let t = if along[0] == 0.0 {
        at[2] - f64::from(cell[2])
    } else if along[2] == 0.0 {
        at[0] - f64::from(cell[0])
    } else {
        ((at[0] - from[0]) * along[0] + (at[2] - from[2]) * along[2]) * 2.0
    };
    let mut y = from[1] + along[1] * t;
    if along[1] < 0.0 {
        y += 1.0;
    } else if along[1] > 0.0 {
        y += 0.5;
    }
    Some([from[0] + along[0] * t, y, from[2] + along[2] * t])
}

/// `getPosOffs`: the point `offset` further along the rail.
fn along_rail(at: [f64; 3], offset: f64, rail: &dyn Fn([i32; 3]) -> Option<String>) -> Option<[f64; 3]> {
    let (cell, shape) = rail_under(at, rail)?;
    let [a, b] = exits(&shape)?;
    let mut y = f64::from(cell[1] + i32::from(shape.starts_with("ascending")));
    let (dx, dz) = (f64::from(b[0] - a[0]), f64::from(b[2] - a[2]));
    let size = dx.hypot(dz);
    let (x, z) = (at[0] + dx / size * offset, at[2] + dz / size * offset);
    let left = [x.floor() as i32 - cell[0], z.floor() as i32 - cell[2]];
    for exit in [a, b] {
        if exit[1] != 0 && left == [exit[0], exit[2]] {
            y += f64::from(exit[1]);
            break;
        }
    }
    on_rail([x, y, z], rail)
}

/// The end of a cart a coupling hangs on (`CartEndpoint`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Endpoint {
    /// The cart's own point the end is turned about.
    pub at: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    /// How far along the turned cart the end is: 13/16 before or behind.
    pub offset: f32,
    pub flip: bool,
}

/// `getSuitableCartEndpoint`: the end of the cart at `at`, turned by `yaw`, that is nearer to `centre`.
pub fn endpoint(at: [f64; 3], yaw: f32, centre: [f64; 3], rail: &dyn Fn([i32; 3]) -> Option<String>) -> Endpoint {
    const RAISED: f64 = 0.375 + 2.0 / 16.0;
    const REACH: f32 = 13.0 / 16.0;
    let plus = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| a[i] + b[i]) };
    let mut out = Endpoint { at: plus(at, [0.0, RAISED, 0.0]), yaw: 180.0 - yaw, pitch: 0.0, offset: REACH, flip: false };
    let mut front = plus(at, rotate_y([0.5, 0.0, 0.0], f64::from(180.0 - yaw)));
    let mut back = plus(at, rotate_y([-0.5, 0.0, 0.0], f64::from(180.0 - yaw)));
    if let Some(on) = on_rail(at, rail) {
        front = along_rail(at, 0.3, rail).unwrap_or(on);
        back = along_rail(at, -0.3, rail).unwrap_or(on);
        out.at = [on[0], (front[1] + back[1]) / 2.0 + RAISED, on[2]];
        let diff: [f64; 3] = std::array::from_fn(|i| back[i] - front[i]);
        let size = diff.iter().map(|v| v * v).sum::<f64>().sqrt();
        if size != 0.0 {
            out.yaw = 180.0 - diff[2].atan2(diff[0]).to_degrees() as f32;
            out.pitch = -((diff[1] / size).atan() * 73.0) as f32;
        }
    }
    let far = |p: [f64; 3]| (0..3).map(|i| (p[i] - centre[i]).powi(2)).sum::<f64>();
    if far(front) > far(back) {
        out.offset = -REACH;
        out.flip = true;
    }
    out
}

impl Endpoint {
    /// `apply(Vec3.ZERO)`: where the end is.
    pub fn point(&self) -> [f64; 3] {
        let (sin, cos) = f64::from(self.pitch).to_radians().sin_cos();
        let offset = f64::from(self.offset);
        let turned = rotate_y([offset * cos, offset * sin, 0.0], f64::from(self.yaw));
        std::array::from_fn(|i| turned[i] + self.at[i])
    }
}

/// The bar from one end to the other: its turn about y, then about z, and its length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Connector {
    pub yaw: f32,
    pub pitch: f32,
    pub length: f32,
}

pub fn connector(first: [f64; 3], second: [f64; 3]) -> Connector {
    let diff: [f64; 3] = std::array::from_fn(|i| second[i] - first[i]);
    let flat = diff[0].hypot(diff[2]);
    Connector {
        yaw: -diff[2].atan2(diff[0]).to_degrees() as f32,
        pitch: diff[1].atan2(flat).to_degrees() as f32,
        length: flat.hypot(diff[1]) as f32,
    }
}

/// `CouplingHandlerClient.spawnSelectionParticles`: dust for a cart that is picked, each tick, and sparks as it is clicked.
pub const PICKED_SPECKS: usize = 2;
pub const CLICKED_SPECKS: usize = 100;

/// Where a speck goes round a cart at `cart`: on a ring a block wide round the middle of its box, an eighth up or down.
/// `random` is three numbers from 0 to 1.
pub fn speck(cart: [f64; 3], random: [f64; 3]) -> [f64; 3] {
    let [x, y, z] = random.map(|r| (r - 0.5) * 2.0);
    let length = (x * x + z * z).sqrt().max(1e-4);
    [cart[0] + x / length, cart[1] + CART_HEIGHT / 2.0 + y / 8.0, cart[2] + z / length]
}

/// A minecart's box.
const CART_HEIGHT: f64 = 0.7;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specks_go_round_the_middle_of_the_cart() {
        for random in [[0.0, 0.0, 0.0], [0.9, 1.0, 0.3], [0.5, 0.5, 0.5]] {
            let at = speck([10.0, 5.0, -3.0], random);
            let away = ((at[0] - 10.0).powi(2) + (at[2] + 3.0).powi(2)).sqrt();
            assert!(away < 1.0001 && (random == [0.5; 3] || away > 0.999), "{at:?}");
            assert!((at[1] - 5.35).abs() <= 0.1251);
        }
    }

    fn close(a: [f64; 3], b: [f64; 3]) {
        assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-4), "{a:?} {b:?}");
    }

    #[test]
    fn the_ends_of_two_carts_on_a_straight_rail_face_each_other() {
        let rail = |p: [i32; 3]| (p[1] == 64 && p[2] == 0).then(|| "east_west".to_owned());
        let (a, b) = ([0.5, 64.0625, 0.5], [3.5, 64.0625, 0.5]);
        let centre = [2.0, 64.0625, 0.5];
        let first = endpoint(a, 0.0, centre, &rail).point();
        let second = endpoint(b, 0.0, centre, &rail).point();
        close(first, [0.5 + 0.8125, 64.5625, 0.5]);
        close(second, [3.5 - 0.8125, 64.5625, 0.5]);
        let bar = connector(first, second);
        assert!(bar.yaw.abs() < 1e-3 && bar.pitch.abs() < 1e-3);
        assert!((bar.length - (3.0 - 1.625)).abs() < 1e-4);
        // The other way round the bar turns back.
        assert!((connector(second, first).yaw.abs() - 180.0).abs() < 1e-3);
    }

    #[test]
    fn a_cart_on_a_slope_tips_its_end() {
        // A rail going up to the east.
        let rail = |p: [i32; 3]| (p == [0, 64, 0]).then(|| "ascending_east".to_owned());
        let at = on_rail([0.5, 64.6, 0.5], &rail).unwrap();
        close(at, [0.5, 64.5625, 0.5]);
        let up = endpoint(at, 0.0, [9.0, 70.0, 0.5], &rail);
        let down = endpoint(at, 0.0, [-9.0, 60.0, 0.5], &rail);
        assert!(up.point()[1] > up.at[1] + 0.3 && up.point()[0] > 0.5, "{up:?} {:?}", up.point());
        assert!(down.point()[1] < down.at[1] - 0.3 && down.point()[0] < 0.5, "{down:?} {:?}", down.point());
    }

    #[test]
    fn a_cart_off_the_rails_uses_its_own_yaw() {
        let none = |_: [i32; 3]| None;
        // Yaw 90: along z.
        let end = endpoint([0.0; 3], 90.0, [0.0, 0.0, 5.0], &none).point();
        close(end, [0.0, 0.5, 0.8125]);
        let end = endpoint([0.0; 3], 90.0, [0.0, 0.0, -5.0], &none).point();
        close(end, [0.0, 0.5, -0.8125]);
    }

    #[test]
    fn every_rail_shape_has_two_ends() {
        for shape in ["north_south", "east_west", "ascending_east", "ascending_west", "ascending_north", "ascending_south",
            "south_east", "south_west", "north_west", "north_east"] {
            let [a, b] = exits(shape).unwrap();
            assert_ne!(a, b);
            // A slope has one end down.
            assert_eq!([a, b].iter().filter(|e| e[1] == -1).count(), usize::from(shape.starts_with("ascending")));
        }
        assert_eq!(exits("sideways"), None);
    }
}
