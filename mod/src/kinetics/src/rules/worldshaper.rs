//! The Creative Worldshaper's rules (`WorldshaperItem`, `TerrainBrushes`, `CuboidBrush`, `SphereBrush`, `CylinderBrush`,
//! `DynamicBrush`, `TerrainTools`, `FlattenTool`, `PlacementOptions`, `PlacementPatterns`, `ZapperInteractionHandler`): which
//! blocks a brush covers, what each tool does to them and which blocks can be chosen. No game types: the game glue is
//! `machines/worldshaper.rs`; the screen is `worldshaper_screen.rs`.
//!
//! Known difference from Create, for the README: of a chosen block's saved data only what a schematic keeps is placed again
//! (`schematic_cannon::safe_block_entity_data`).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use super::contraption::State;
use crate::{Axis, Dir};

pub type Pos = [i32; 3];

/// `TerrainBrushes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Cuboid,
    Sphere,
    Cylinder,
    Surface,
    Cluster,
}

impl Brush {
    pub const ALL: [Brush; 5] = [Self::Cuboid, Self::Sphere, Self::Cylinder, Self::Surface, Self::Cluster];

    pub fn name(self) -> &'static str {
        match self {
            Self::Cuboid => "cuboid",
            Self::Sphere => "sphere",
            Self::Cylinder => "cylinder",
            Self::Surface => "surface",
            Self::Cluster => "cluster",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|b| b.name() == name)
    }

    /// `Brush.amtParams`: how many of the three numbers the brush uses.
    pub fn amount(self) -> usize {
        match self {
            Self::Cuboid => 3,
            Self::Cylinder => 2,
            Self::Sphere | Self::Surface | Self::Cluster => 1,
        }
    }

    /// `Brush.getMin` and `getMax` of one of its numbers.
    pub fn range(self, index: usize) -> (i32, i32) {
        match self {
            Self::Cuboid => (1, 32),
            Self::Sphere => (0, 10),
            Self::Cylinder => (i32::from(index != 0), 8),
            Self::Surface | Self::Cluster => (1, 10),
        }
    }

    /// `Brush.getParamLabel`: a key in Create's language file, after `create.`.
    pub fn label(self, index: usize) -> &'static str {
        match self {
            Self::Surface | Self::Cluster => "generic.range",
            Self::Sphere => "generic.radius",
            Self::Cylinder if index == 0 => "generic.radius",
            _ => ["generic.width", "generic.height", "generic.length"][index.min(2)],
        }
    }

    /// `Brush.hasConnectivityOptions`.
    pub fn follows(self) -> bool {
        matches!(self, Self::Surface | Self::Cluster)
    }

    /// `Brush.getSupportedTools`.
    pub fn tools(self) -> &'static [Tool] {
        match self {
            Self::Surface => &[Tool::Overlay, Tool::Replace, Tool::Clear],
            Self::Cluster => &[Tool::Replace, Tool::Clear],
            _ => &Tool::ALL,
        }
    }

    /// `Brush.hasPlacementOptions`.
    pub fn has_placement_options(self) -> bool {
        !matches!(self, Self::Surface | Self::Cluster)
    }

    /// `DynamicBrush.redirectTool`: the Surface brush's overlay is a place.
    pub fn redirect(self, tool: Tool) -> Tool {
        if self == Self::Surface && tool == Tool::Overlay { Tool::Place } else { tool }
    }

}

/// `TerrainTools`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Fill,
    Place,
    Replace,
    Clear,
    Overlay,
    Flatten,
}

impl Tool {
    pub const ALL: [Tool; 6] = [Self::Fill, Self::Place, Self::Replace, Self::Clear, Self::Overlay, Self::Flatten];

    pub fn name(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Place => "place",
            Self::Replace => "replace",
            Self::Clear => "clear",
            Self::Overlay => "overlay",
            Self::Flatten => "flatten",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.name() == name)
    }

    /// `TerrainTools.requiresSelectedBlock`.
    pub fn requires_block(self) -> bool {
        !matches!(self, Self::Clear | Self::Flatten)
    }
}

/// `PlacementOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Merged,
    Attached,
    Inserted,
}

impl Placement {
    pub const ALL: [Placement; 3] = [Self::Merged, Self::Attached, Self::Inserted];

    pub fn name(self) -> &'static str {
        match self {
            Self::Merged => "merged",
            Self::Attached => "attached",
            Self::Inserted => "inserted",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

}

/// `PlacementPatterns`: which of the positions are left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    Solid,
    Checkered,
    InverseCheckered,
    Chance25,
    Chance50,
    Chance75,
}

impl Pattern {
    pub const ALL: [Pattern; 6] =
        [Self::Solid, Self::Checkered, Self::InverseCheckered, Self::Chance25, Self::Chance50, Self::Chance75];

    pub fn name(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Checkered => "checkered",
            Self::InverseCheckered => "inversecheckered",
            Self::Chance25 => "chance25",
            Self::Chance50 => "chance50",
            Self::Chance75 => "chance75",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == name)
    }

    /// `applyPattern`: whether the position stays; `toss` is `RandomSource.nextBoolean`.
    pub fn keeps(self, pos: Pos, toss: &mut dyn FnMut() -> bool) -> bool {
        let odd = (pos[0] + pos[1] + pos[2]) % 2 != 0;
        match self {
            Self::Solid => true,
            Self::Checkered => odd,
            Self::InverseCheckered => !odd,
            Self::Chance25 => !(toss() || toss()),
            Self::Chance50 => !toss(),
            Self::Chance75 => !(toss() && toss()),
        }
    }
}

/// What the screen sets (`ConfigureWorldshaperPacket`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub pattern: Pattern,
    pub brush: Brush,
    pub params: [i32; 3],
    pub tool: Tool,
    pub placement: Placement,
}

impl Settings {
    /// What a new one has (`getOrDefault`), with the numbers its screen starts from.
    pub const NEW: Settings = Settings {
        pattern: Pattern::Solid,
        brush: Brush::Cuboid,
        params: [1, 1, 1],
        tool: Tool::Fill,
        placement: Placement::Merged,
    };

    pub fn encode(&self) -> String {
        let [a, b, c] = self.params;
        format!("{} {} {a} {b} {c} {} {}", self.pattern.name(), self.brush.name(), self.tool.name(), self.placement.name())
    }

    /// None for a message no screen sends: the numbers must be ones the brush takes.
    pub fn decode(text: &str) -> Option<Self> {
        let words: Vec<&str> = text.split(' ').collect();
        let [pattern, brush, a, b, c, tool, placement] = words[..] else { return None };
        let brush = Brush::from_name(brush)?;
        let params = [a.parse().ok()?, b.parse().ok()?, c.parse().ok()?];
        let tool = Tool::from_name(tool).filter(|tool| brush.tools().contains(tool))?;
        for (index, value) in params.iter().enumerate() {
            let (min, max) = if brush.follows() && index > 0 { (0, 1) } else { brush.range(index) };
            if !(min..=max).contains(value) {
                return None;
            }
        }
        Some(Self { pattern: Pattern::from_name(pattern)?, brush, params, tool, placement: Placement::from_name(placement)? })
    }
}

/// `ZapperInteractionHandler.trySelect`: the state to use for the block looked at; None for one that can't be chosen. `item` says
/// whether an item places it, `data` whether it has a block entity and `safe` whether that may be copied (`create:safe_nbt`).
pub fn chosen(state: &State, item: bool, data: bool, safe: bool) -> Option<State> {
    let is = |key: &str, values: &[&str]| state.props.iter().any(|(k, v)| k == key && values.contains(&v.as_str()));
    if !item
        || (data && !safe)
        || is("half", &["upper", "lower"])
        || is("part", &["head", "foot"])
        || ["attached", "hanging"].iter().any(|key| is(key, &["true", "false"]))
    {
        return None;
    }
    let mut out = state.clone();
    if is("shape", &["straight", "inner_left", "inner_right", "outer_left", "outer_right"]) {
        out.set("shape", "straight");
    }
    if is("persistent", &["true", "false"]) {
        out.set("persistent", "true");
    }
    if is("waterlogged", &["true", "false"]) {
        out.set("waterlogged", "false");
    }
    Some(out)
}

fn add(a: Pos, b: Pos) -> Pos {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn relative(face: Dir, n: i32) -> Pos {
    let [x, y, z] = face.normal();
    [x * n, y * n, z * n]
}

/// The blocks a shaped brush covers, relative to its centre (`ShapedBrush.getIncludedPositions`).
pub fn shape(brush: Brush, params: [i32; 3]) -> Vec<Pos> {
    let [p0, p1, p2] = params;
    match brush {
        Brush::Cuboid => {
            // `betweenClosed(((p - 1) / -2), (p / 2))`: Java's division truncates, as Rust's does.
            let lo = [(p0 - 1) / -2, (p1 - 1) / -2, (p2 - 1) / -2];
            let hi = [p0 / 2, p1 / 2, p2 / 2];
            let mut out = Vec::new();
            for x in lo[0]..=hi[0] {
                for y in lo[1]..=hi[1] {
                    for z in lo[2]..=hi[2] {
                        out.push([x, y, z]);
                    }
                }
            }
            out
        }
        Brush::Sphere => {
            let r = p0.clamp(0, 10);
            let mut out = Vec::new();
            for x in -r - 1..=r + 1 {
                for y in -r - 1..=r + 1 {
                    for z in -r - 1..=r + 1 {
                        let d = f64::from(x * x + y * y + z * z).sqrt();
                        if d < f64::from(r) + 0.5 {
                            out.push([x, y, z]);
                        }
                    }
                }
            }
            out
        }
        Brush::Cylinder => {
            let (r, h) = (p0.clamp(0, 8), p1.clamp(0, 8));
            let mut flat = Vec::new();
            for x in -r - 1..=r + 1 {
                for z in -r - 1..=r + 1 {
                    if f64::from(x * x + z * z).sqrt() < f64::from(r) + 0.42 {
                        flat.push([x, 0, z]);
                    }
                }
            }
            let mut out = Vec::new();
            for layer in 0..h {
                let y = layer - h / 2;
                out.extend(flat.iter().map(|p| [p[0], p[1] + y, p[2]]));
            }
            out
        }
        Brush::Surface | Brush::Cluster => Vec::new(),
    }
}

/// `Brush.getOffset`: where the brush's centre sits from the block hit, for the face hit.
pub fn offset(brush: Brush, params: [i32; 3], face: Dir, placement: Placement) -> Pos {
    if placement == Placement::Merged {
        return [0; 3];
    }
    let attached = placement == Placement::Attached;
    let sign = if attached { 1 } else { -1 };
    let negative = face.sign() < 0;
    match brush {
        Brush::Cuboid => {
            let offset = if attached { if negative { 2 } else { 1 } } else { 0 };
            let part = |p: i32| (p + if p == 0 { 0 } else { offset }) / 2;
            let along = match face.axis() {
                Axis::X => part(params[0]),
                Axis::Y => part(params[1]),
                Axis::Z => part(params[2]),
            };
            relative(face, along * sign)
        }
        Brush::Sphere => {
            let r = params[0] + 1 + if attached { 0 } else { -1 };
            relative(face, r * sign)
        }
        Brush::Cylinder => {
            let offset = if attached { 0 } else { -1 };
            let y_offset = if attached {
                if negative { 1 } else { 2 }
            } else if negative {
                0
            } else {
                -1
            };
            let r = params[0] + 1 + offset;
            let y = (params[1] + if params[1] == 0 { 0 } else { y_offset }) / 2;
            relative(face, (if face.axis() == Axis::Y { y } else { r }) * sign)
        }
        Brush::Surface | Brush::Cluster => [0; 3],
    }
}

/// What a brush and tool ask of the world.
pub trait Terrain {
    /// `BlockState.canBeReplaced`.
    fn replaceable(&self, pos: Pos) -> bool;
    /// `getDestroySpeed == -1`: bedrock and the like.
    fn unbreakable(&self, pos: Pos) -> bool;
    /// Whether two positions hold the same block.
    fn same_block(&self, a: Pos, b: Pos) -> bool;
    /// `BlockHelper.hasBlockSolidSide`: the block at `pos` has a solid face on `side`.
    fn solid_side(&self, pos: Pos, side: Dir) -> bool;
}

/// `DynamicBrush.addToGlobalPositions`: a flood fill over like blocks from the one hit, within
/// `range`. `surface` is the Surface brush (the Cluster brush's is not); `params` are its
/// parameters (`[range, diagonals, fuzzy]`, 0 for on).
pub fn dynamic_positions(
    terrain: &dyn Terrain,
    surface: bool,
    params: [i32; 3],
    target: Pos,
    face: Dir,
    tool: Tool,
) -> Vec<Pos> {
    let search_diagonals = params[1] == 0;
    let fuzzy = params[2] == 0;
    let replace = tool != Tool::Overlay;
    let range = f64::from(params[0]);
    let mut offsets = Vec::new();
    for x in -1..=1i32 {
        for y in -1..=1i32 {
            for z in -1..=1i32 {
                let steps = x.abs() + y.abs() + z.abs();
                let along = match face.axis() {
                    Axis::X => x,
                    Axis::Y => y,
                    Axis::Z => z,
                };
                if (steps < 2 || search_diagonals) && (along == 0 || !surface) {
                    offsets.push([x, y, z]);
                }
            }
        }
    }
    let start = if replace { target } else { add(target, relative(face, 1)) };
    let mut visited: HashSet<Pos> = HashSet::new();
    let mut frontier = VecDeque::from([start]);
    let mut affected = Vec::new();
    while let Some(current) = frontier.pop_front() {
        if !visited.insert(current) {
            continue;
        }
        let d = [current[0] - start[0], current[1] - start[1], current[2] - start[2]];
        if f64::from(d[0] * d[0] + d[1] * d[1] + d[2] * d[2]) >= range * range {
            continue;
        }
        if replace {
            let above = add(current, relative(face, 1));
            if terrain.unbreakable(current)
                || (!terrain.same_block(current, target) && !fuzzy)
                || terrain.replaceable(current)
                || (terrain.solid_side(above, face.opposite()) && surface)
            {
                continue;
            }
        } else {
            let below = add(current, relative(face.opposite(), 1));
            if terrain.replaceable(below)
                || (!terrain.same_block(below, target) && !fuzzy)
                || !terrain.replaceable(current)
            {
                continue;
            }
        }
        affected.push(current);
        for o in &offsets {
            frontier.push_back(add(current, *o));
        }
    }
    affected
}

/// What a tool does to one block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    /// Put the block to use here.
    Set(Pos),
    /// Put air here.
    Air(Pos),
}

/// `TerrainTools.run`: the edits for the positions a brush found.
pub fn run(terrain: &dyn Terrain, tool: Tool, positions: &[Pos], painted_is_same: &dyn Fn(Pos) -> bool) -> Vec<Edit> {
    let mut edits = Vec::new();
    for &p in positions {
        match tool {
            Tool::Clear => edits.push(Edit::Air(p)),
            // Its own: `flatten`.
            Tool::Flatten => {}
            Tool::Fill => {
                if terrain.replaceable(p) {
                    edits.push(Edit::Set(p));
                }
            }
            Tool::Place => edits.push(Edit::Set(p)),
            Tool::Replace => {
                if !terrain.replaceable(p) {
                    edits.push(Edit::Set(p));
                }
            }
            Tool::Overlay => {
                if terrain.replaceable(p) || painted_is_same(p) {
                    continue;
                }
                let above = add(p, [0, 1, 0]);
                if terrain.replaceable(above) {
                    edits.push(Edit::Set(above));
                }
            }
        }
    }
    edits
}

/// What [`flatten`] asks of the world; `S` is a block state.
pub trait Ground<S> {
    fn get(&self, pos: Pos) -> S;
    fn replaceable(&self, state: &S) -> bool;
    /// `state.getBlock() instanceof LiquidBlock`.
    fn liquid(&self, state: &S) -> bool;
    /// `getFluidState().createLegacyBlock()`: the water left where a wet block goes, else air.
    fn drained(&self, state: &S) -> S;
}

/// `FlattenTool.kernel`: gaussian with sigma 1.
const KERNEL: [[f32; 5]; 5] = [
    [0.003765, 0.015019, 0.023792, 0.015019, 0.003765],
    [0.015019, 0.059912, 0.094907, 0.059912, 0.015019],
    [0.023792, 0.094907, 0.150342, 0.094907, 0.023792],
    [0.015019, 0.059912, 0.094907, 0.059912, 0.015019],
    [0.003765, 0.015019, 0.023792, 0.015019, 0.003765],
];

/// `FlattenTool.apply`: smooths the surface that faces `facing` among `positions`; what each changed block becomes.
pub fn flatten<S: Clone + PartialEq>(ground: &dyn Ground<S>, positions: &[Pos], facing: Dir) -> Vec<(Pos, S)> {
    /// A column with no surface: only air (`MIN_VALUE`), or solid to the brush's edge (`MAX_VALUE`).
    #[derive(Clone, Copy, PartialEq)]
    enum Column {
        Empty,
        Full,
        At(i32),
    }
    let (along, across) = match facing.axis() {
        Axis::X => (0, [2, 1]),
        Axis::Y => (1, [0, 2]),
        Axis::Z => (2, [0, 1]),
    };
    let up = facing.sign();
    let coords = |p: Pos| [p[across[0]], p[across[1]]];
    let mut changed: HashMap<Pos, S> = HashMap::new();
    let mut surfaces: Vec<Pos> = Vec::new();
    let (mut lowest, mut highest) = (i32::MAX, i32::MIN);
    let mut heights: BTreeMap<[i32; 2], Column> = BTreeMap::new();
    for &below in positions {
        let column = heights.entry(coords(below)).or_insert(Column::Empty);
        if ground.replaceable(&ground.get(below)) {
            continue;
        }
        let p = add(below, facing.normal());
        if !ground.replaceable(&ground.get(p)) {
            if *column == Column::Empty {
                *column = Column::Full;
            }
            continue;
        }
        surfaces.push(p);
        match *column {
            Column::At(height) if height * up >= p[along] * up => {}
            _ => {
                *column = Column::At(p[along]);
                (lowest, highest) = (lowest.min(p[along]), highest.max(p[along]));
            }
        }
    }
    let Some(low) = heights.keys().copied().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1])]) else { return Vec::new() };
    if surfaces.is_empty() {
        return Vec::new();
    }
    let height_of = |at: [i32; 2]| {
        heights.get(&at).map(|column| match *column {
            Column::At(height) => height,
            Column::Full => if up == 1 { highest + 2 } else { lowest - 2 },
            Column::Empty => if up == 1 { lowest - 2 } else { highest + 2 },
        })
    };
    let high = heights.keys().copied().fold(low, |a, b| [a[0].max(b[0]), a[1].max(b[1])]);
    // `applyKernel`: what lies outside the brush counts as high as the column itself.
    let smooth = |at: [i32; 2]| {
        let own = height_of(at).unwrap_or(0);
        let mut sum = 0.0f32;
        for (i, row) in KERNEL.iter().enumerate() {
            for (j, weight) in row.iter().enumerate() {
                let near = [at[0] + i as i32 - 2, at[1] + j as i32 - 2];
                let inside = (0..2).all(|k| (low[k]..=high[k]).contains(&near[k]));
                sum += weight * if inside { height_of(near).unwrap_or(own) } else { own } as f32;
            }
        }
        (sum + 0.5).floor() as i32
    };
    let read = |changed: &HashMap<Pos, S>, pos: Pos| changed.get(&pos).cloned().unwrap_or_else(|| ground.get(pos));
    let mut order: Vec<Pos> = Vec::new();
    let mut write = |changed: &mut HashMap<Pos, S>, pos: Pos, state: S| {
        if changed.insert(pos, state).is_none() {
            order.push(pos);
        }
    };
    for mut p in surfaces {
        let mut from = p[along] * up;
        let to = smooth(coords(p)) * up;
        let state = read(&changed, p);
        while from > to {
            let below = add(p, facing.opposite().normal());
            write(&mut changed, below, state.clone());
            write(&mut changed, p, ground.drained(&state));
            p = below;
            from -= 1;
        }
        while from < to {
            let above = add(p, facing.normal());
            if !ground.liquid(&state) {
                write(&mut changed, above, state.clone());
            }
            let under = read(&changed, add(p, facing.opposite().normal()));
            write(&mut changed, p, under);
            p = above;
            from += 1;
        }
    }
    order.into_iter().filter_map(|pos| changed.get(&pos).map(|state| (pos, state.clone()))).filter(|(pos, state)| ground.get(*pos) != *state).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuboids_cover_their_size() {
        assert_eq!(shape(Brush::Cuboid, [1, 1, 1]), vec![[0, 0, 0]]);
        assert_eq!(shape(Brush::Cuboid, [3, 3, 3]).len(), 27);
        assert_eq!(shape(Brush::Cuboid, [4, 2, 1]).len(), 8);
        // An even width reaches one block further to the positive side.
        let two = shape(Brush::Cuboid, [2, 1, 1]);
        assert_eq!(two, vec![[0, 0, 0], [1, 0, 0]]);
    }

    #[test]
    fn spheres_and_cylinders_are_round() {
        assert_eq!(shape(Brush::Sphere, [0, 0, 0]), vec![[0, 0, 0]]);
        // Radius 1: the centre, six faces and twelve edges (< 1.5 away); the corners are 1.73 away.
        assert_eq!(shape(Brush::Sphere, [1, 0, 0]).len(), 19);
        assert!(shape(Brush::Sphere, [3, 0, 0]).contains(&[3, 0, 0]));
        assert!(!shape(Brush::Sphere, [3, 0, 0]).contains(&[3, 3, 0]));
        let flat = shape(Brush::Cylinder, [1, 1, 0]);
        // The diagonals are 1.414 away, inside 1 + .42.
        assert_eq!(flat.len(), 9);
        assert!(flat.iter().all(|p| p[1] == 0));
        // Three layers are centred on the middle one.
        let tall = shape(Brush::Cylinder, [1, 3, 0]);
        assert_eq!(tall.len(), 27);
        assert!(tall.iter().any(|p| p[1] == -1) && tall.iter().any(|p| p[1] == 1));
    }

    #[test]
    fn the_placement_options_move_the_brush_off_the_face() {
        let params = [2, 0, 0];
        assert_eq!(offset(Brush::Sphere, params, Dir::Up, Placement::Merged), [0, 0, 0]);
        // Attached: the sphere sits on the face, radius + 1 blocks out.
        assert_eq!(offset(Brush::Sphere, params, Dir::Up, Placement::Attached), [0, 3, 0]);
        // Inserted: it is pushed into the block instead.
        assert_eq!(offset(Brush::Sphere, params, Dir::Up, Placement::Inserted), [0, -2, 0]);
        let cube = [3; 3];
        assert_eq!(offset(Brush::Cuboid, cube, Dir::East, Placement::Attached), [2, 0, 0]);
        assert_eq!(offset(Brush::Cuboid, cube, Dir::West, Placement::Attached), [-2, 0, 0]);
    }

    #[test]
    fn brushes_take_the_tools_and_numbers_create_gives_them() {
        assert_eq!(Brush::Cluster.tools(), [Tool::Replace, Tool::Clear]);
        assert_eq!(Brush::Sphere.tools().len(), 6);
        assert_eq!(Brush::Surface.redirect(Tool::Overlay), Tool::Place);
        assert!(!Tool::Clear.requires_block() && !Tool::Flatten.requires_block() && Tool::Fill.requires_block());
        assert_eq!((Brush::Cylinder.range(0), Brush::Cylinder.range(1)), ((0, 8), (1, 8)));
        assert_eq!((Brush::Cylinder.label(0), Brush::Cylinder.label(1), Brush::Cuboid.label(2)), ("generic.radius", "generic.height", "generic.length"));
        for brush in Brush::ALL {
            assert_eq!(Brush::from_name(brush.name()), Some(brush));
        }
        for tool in Tool::ALL {
            assert_eq!(Tool::from_name(tool.name()), Some(tool));
        }
    }

    #[test]
    fn settings_read_back_and_nonsense_is_refused() {
        let set = Settings { pattern: Pattern::Chance25, brush: Brush::Surface, params: [7, 0, 1], tool: Tool::Overlay, placement: Placement::Attached };
        assert_eq!(Settings::decode(&set.encode()), Some(set));
        assert_eq!(Settings::decode(&Settings::NEW.encode()), Some(Settings::NEW));
        for bad in [
            "solid cuboid 33 1 1 fill merged",
            "solid cuboid 1 0 1 fill merged",
            "solid surface 3 2 0 overlay merged",
            "solid cluster 3 0 0 overlay merged",
            "solid cuboid 1 1 1 fill",
            "",
        ] {
            assert_eq!(Settings::decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn patterns_leave_positions_out() {
        let mut never = || false;
        assert!(Pattern::Solid.keeps([1, 1, 1], &mut never));
        assert!(!Pattern::Checkered.keeps([1, -1, 0], &mut never) && Pattern::Checkered.keeps([-1, 0, 0], &mut never));
        assert!(Pattern::InverseCheckered.keeps([1, -1, 0], &mut never) && !Pattern::InverseCheckered.keeps([-1, 0, 0], &mut never));
        // Every outcome of two tosses once: a quarter, a half and three quarters stay.
        let count = |pattern: Pattern| {
            (0..4)
                .filter(|n| {
                    let mut tosses = [n & 1 == 0, n & 2 == 0].into_iter();
                    pattern.keeps([0; 3], &mut || tosses.next().unwrap())
                })
                .count()
        };
        assert_eq!([Pattern::Chance25, Pattern::Chance50, Pattern::Chance75].map(count), [1, 2, 3]);
    }

    #[test]
    fn only_whole_blocks_can_be_chosen_and_they_are_tidied() {
        let pick = |text: &str| chosen(&State::parse(text), true, false, false).map(|state| state.text());
        assert_eq!(pick("minecraft:oak_door[half=lower,facing=east]"), None);
        assert_eq!(pick("minecraft:red_bed[part=head]"), None);
        assert_eq!(pick("minecraft:lantern[hanging=false,waterlogged=false]"), None);
        let stairs = chosen(&State::parse("minecraft:oak_stairs[half=top,shape=inner_left,waterlogged=true]"), true, false, false).unwrap();
        assert_eq!((stairs.get("half"), stairs.get("shape"), stairs.get("waterlogged")), (Some("top"), Some("straight"), Some("false")));
        // A rail's shape is another thing.
        assert_eq!(chosen(&State::parse("minecraft:rail[shape=east_west]"), true, false, false).unwrap().get("shape"), Some("east_west"));
        assert_eq!(chosen(&State::parse("minecraft:oak_leaves[persistent=false]"), true, false, false).unwrap().get("persistent"), Some("true"));
        let chest = State::new("minecraft:chest");
        assert_eq!((chosen(&chest, true, true, false), chosen(&chest, false, false, false)), (None, None));
        assert!(chosen(&chest, true, true, true).is_some());
    }

    /// Columns of ground: `height(x)` is the first free block.
    struct Hills(fn(i32) -> i32);

    impl Ground<char> for Hills {
        fn get(&self, p: Pos) -> char {
            if p[1] < (self.0)(p[0]) { 'g' } else { ' ' }
        }
        fn replaceable(&self, state: &char) -> bool {
            *state != 'g'
        }
        fn liquid(&self, state: &char) -> bool {
            *state == '~'
        }
        fn drained(&self, _: &char) -> char {
            ' '
        }
    }

    #[test]
    fn flatten_leaves_flat_ground_and_takes_a_spike_down() {
        let brush = shape(Brush::Cuboid, [9, 9, 9]);
        assert!(flatten(&Hills(|_| 1), &brush, Dir::Up).is_empty());
        // A wall three high in the middle: it goes down and the ground beside it comes up.
        let edits = flatten(&Hills(|x| if x == 0 { 4 } else { 1 }), &brush, Dir::Up);
        assert!(edits.contains(&([0, 3, 0], ' ')), "{edits:?}");
        assert!(edits.contains(&([1, 1, 0], 'g')), "{edits:?}");
        // The middle: 0.4 of 4 and 0.6 of 1 is 2.2, so one block of the three stays.
        assert!(edits.contains(&([0, 2, 0], ' ')) && !edits.iter().any(|(p, _)| *p == [0, 1, 0]), "{edits:?}");
    }

    #[test]
    fn overlay_with_the_surface_brush_covers_the_ground() {
        let found = dynamic_positions(&Floor, true, [2, 0, 0], [0, 0, 0], Dir::Up, Tool::Overlay);
        assert!(found.contains(&[1, 1, 1]) && found.iter().all(|p| p[1] == 1));
    }

    /// A world of a stone floor (y <= 0) and air.
    struct Floor;

    impl Terrain for Floor {
        fn replaceable(&self, p: Pos) -> bool {
            p[1] > 0
        }
        fn unbreakable(&self, p: Pos) -> bool {
            p[1] < -3
        }
        fn same_block(&self, _: Pos, _: Pos) -> bool {
            true
        }
        fn solid_side(&self, p: Pos, _: Dir) -> bool {
            p[1] <= 0
        }
    }

    #[test]
    fn the_tools_edit_as_create_does() {
        let spots = [[0, 0, 0], [0, 1, 0]];
        let same = |_: Pos| false;
        // Fill only touches replaceable blocks, Replace only the others, Place everything.
        assert_eq!(run(&Floor, Tool::Fill, &spots, &same), vec![Edit::Set([0, 1, 0])]);
        assert_eq!(run(&Floor, Tool::Replace, &spots, &same), vec![Edit::Set([0, 0, 0])]);
        assert_eq!(run(&Floor, Tool::Place, &spots, &same).len(), 2);
        assert_eq!(run(&Floor, Tool::Clear, &spots, &same), vec![Edit::Air([0, 0, 0]), Edit::Air([0, 1, 0])]);
        // Overlay lays the block on top of the solid ones, unless they are the block already.
        assert_eq!(run(&Floor, Tool::Overlay, &spots, &same), vec![Edit::Set([0, 1, 0])]);
        assert!(run(&Floor, Tool::Overlay, &spots, &|_| true).is_empty());
    }

    #[test]
    fn the_surface_brush_floods_the_floor_within_its_range() {
        let found = dynamic_positions(&Floor, true, [2, 0, 0], [0, 0, 0], Dir::Up, Tool::Replace);
        // Range 2 around the block hit: those closer than 2 on the floor plane.
        assert!(found.contains(&[0, 0, 0]));
        assert!(found.contains(&[1, 0, 0]));
        assert!(found.contains(&[1, 0, 1]));
        assert!(!found.contains(&[2, 0, 0]));
        assert!(found.iter().all(|p| p[1] == 0));
    }
}
