//! Create's coloured outlines (Catnip's `Outliner`, `AABBOutline`, `ChasingAABBOutline`, `BlockClusterOutline`): boxes and
//! clusters of blocks drawn round what a tool has picked, with thick edges and, for some, a texture on the faces.
//!
//! The server decides what a player is shown (`machines/look_outlines.rs`) and sends a [`Group`]'s outlines whenever they
//! change ([`encode`], [`decode`]). The client keeps them ([`Outliner`]): one that is no longer sent fades over
//! [`FADE_TICKS`], and one that chases glides to its new place.
//!
//! Known difference from Create, for the README: the edges aren't shaded by the light (`disableLineNormals` everywhere), and
//! of a face with very many blocks only the textures within [`TILE_RANGE`] of the camera are drawn. The checkered ones are
//! drawn as plain squares: a model writes depth, so what stands behind a see-through side would be gone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::rules::schematic_pose::Pose;
use crate::{Dir, Pos};

/// `OutlineEntry.FADE_TICKS`.
pub const FADE_TICKS: i32 = 8;
/// How far an outline stands off what it outlines (`AABBOutline.render`: `1 / 128f`).
pub const STAND_OFF: f64 = 1.0 / 128.0;
/// The blocks a cluster may have: a message has to end somewhere.
pub const MAX_CLUSTER: usize = 4096;
/// How far along a face its textures are drawn.
pub const TILE_RANGE: f64 = 40.0;

/// The textures an outline's faces can have (`AllSpecialTextures`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Texture {
    Glue,
    Checkered,
    HighlightCheckered,
}

impl Texture {
    pub const ALL: [Texture; 3] = [Texture::Glue, Texture::Checkered, Texture::HighlightCheckered];

    /// How solid the dark and the bright squares are, of 255, for the textures that are two by two squares and nothing else.
    const fn squares(self) -> Option<[u32; 2]> {
        match self {
            Texture::Glue => None,
            Texture::Checkered => Some([28, 58]),
            Texture::HighlightCheckered => Some([101, 128]),
        }
    }

    /// The model of one face with this texture (`tools/content/outlines.py`): a square of a block in the xz plane.
    pub const fn model(self) -> &'static str {
        match self {
            Texture::Glue => "create:block/outline/glue",
            Texture::Checkered => "create:block/outline/checkered",
            Texture::HighlightCheckered => "create:block/outline/highlight_checkered",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// `showAABB` (and `chaseAABB`), from corner to corner in the world.
    Box([f64; 3], [f64; 3]),
    /// `showCluster`: whole blocks, outlined round their outside.
    Cluster(Vec<Pos>),
    /// A cluster whose outside is worked out already, moved to where it stands: for a client's own, which may be big and move
    /// every tick. It isn't sent.
    Hull(Arc<Hull>, Pos),
}

/// What is seen of a cluster of blocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hull {
    pub edges: Vec<(Pos, usize, i32)>,
    pub faces: Vec<(Pos, usize, bool)>,
}

impl Hull {
    pub fn of(blocks: &[Pos]) -> Self {
        Self { edges: cluster_edges(blocks), faces: cluster_faces(blocks) }
    }
}

/// One outline and its `OutlineParams`.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// The slot: what is sent again under the same number is the same outline.
    pub id: u64,
    pub shape: Shape,
    /// `0xRRGGBB`.
    pub colour: u32,
    /// The colour it blinks to every eight ticks (`LogisticallyLinkedClientHandler`).
    pub blink: Option<u32>,
    /// The edges' width in blocks (`lineWidth`).
    pub width: f32,
    pub texture: Option<Texture>,
    /// `chaseAABB`: it glides to a new box instead of jumping.
    pub chase: bool,
    /// `highlightFace`: the box's face that stands out.
    pub highlight: Option<Dir>,
}

impl Outline {
    /// `Outliner.showAABB(..).colored(colour).lineWidth(width)`.
    pub fn around(id: u64, low: [f64; 3], high: [f64; 3], colour: u32, width: f32) -> Self {
        Self { id, shape: Shape::Box(low, high), colour, blink: None, width, texture: None, chase: false, highlight: None }
    }

    /// `Outliner.showCluster(..)`.
    pub fn cluster(id: u64, blocks: impl IntoIterator<Item = Pos>, colour: u32, width: f32) -> Self {
        let blocks: BTreeSet<Pos> = blocks.into_iter().take(MAX_CLUSTER).collect();
        Self { shape: Shape::Cluster(blocks.into_iter().collect()), ..Self::around(id, [0.0; 3], [0.0; 3], colour, width) }
    }

    pub fn hull(id: u64, hull: Arc<Hull>, at: Pos, colour: u32, width: f32) -> Self {
        Self { shape: Shape::Hull(hull, at), ..Self::around(id, [0.0; 3], [0.0; 3], colour, width) }
    }

    pub fn textured(self, texture: Option<Texture>) -> Self {
        Self { texture, ..self }
    }

    pub fn highlighting(self, highlight: Option<Dir>) -> Self {
        Self { highlight, ..self }
    }

    pub fn chasing(self) -> Self {
        Self { chase: true, ..self }
    }

    pub fn blinking(self, other: u32) -> Self {
        Self { blink: Some(other), ..self }
    }
}

/// A slot number for a block's outline.
pub fn slot_of(pos: Pos) -> u64 {
    pos.iter().fold(0xcbf2_9ce4_8422_2325, |hash, n| (hash ^ u64::from(*n as u32)).wrapping_mul(0x0000_0100_0000_01b3))
}

// --- the message ------------------------------------------------------------------------------------------

/// The message that sets what `group` shows: outlines of the group left out of it fade away.
pub fn encode(group: &str, outlines: &[Outline]) -> Vec<u8> {
    let mut out = vec![group.len().min(255) as u8];
    out.extend(group.bytes().take(255));
    for outline in outlines {
        out.extend(outline.id.to_le_bytes());
        out.extend(outline.colour.to_le_bytes());
        out.extend(outline.blink.unwrap_or(u32::MAX).to_le_bytes());
        out.extend(outline.width.to_le_bytes());
        out.push(outline.texture.map_or(0, |texture| texture as u8 + 1));
        out.push(u8::from(outline.chase));
        out.push(outline.highlight.map_or(0, |face| face as u8 + 1));
        match &outline.shape {
            Shape::Box(low, high) => {
                out.extend(0u32.to_le_bytes());
                out.extend(low.iter().chain(high).flat_map(|n| n.to_le_bytes()));
            }
            Shape::Cluster(blocks) => {
                out.extend((blocks.len() as u32 + 1).to_le_bytes());
                out.extend(blocks.iter().flatten().flat_map(|n| n.to_le_bytes()));
            }
            // Never sent: an empty cluster.
            Shape::Hull(..) => out.extend(1u32.to_le_bytes()),
        }
    }
    out
}

/// Reads [`encode`]'s message; None for one that isn't whole.
pub fn decode(data: &[u8]) -> Option<(String, Vec<Outline>)> {
    struct Reader<'a>(&'a [u8]);
    impl Reader<'_> {
        fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
            let (head, rest) = self.0.split_first_chunk::<N>()?;
            self.0 = rest;
            Some(*head)
        }
        fn byte(&mut self) -> Option<u8> {
            self.take::<1>().map(|b| b[0])
        }
        fn u32(&mut self) -> Option<u32> {
            self.take().map(u32::from_le_bytes)
        }
        fn place(&mut self) -> Option<[f64; 3]> {
            let place = [self.take().map(f64::from_le_bytes)?, self.take().map(f64::from_le_bytes)?, self.take().map(f64::from_le_bytes)?];
            place.iter().all(|n| n.is_finite()).then_some(place)
        }
    }
    let length = usize::from(*data.first()?);
    let group = String::from_utf8(data.get(1..=length)?.to_vec()).ok()?;
    let mut read = Reader(&data[length + 1..]);
    let mut outlines = Vec::new();
    while !read.0.is_empty() {
        let id = u64::from_le_bytes(read.take()?);
        let colour = read.u32()?;
        let blink = Some(read.u32()?).filter(|other| *other != u32::MAX);
        let width = f32::from_le_bytes(read.take()?);
        let texture = match read.byte()? {
            0 => None,
            n => Some(*Texture::ALL.get(usize::from(n) - 1)?),
        };
        let chase = read.byte()? != 0;
        let highlight = match read.byte()? {
            0 => None,
            n => Some(*Dir::ALL.get(usize::from(n) - 1)?),
        };
        let shape = match read.u32()? as usize {
            0 => Shape::Box(read.place()?, read.place()?),
            n if n - 1 > MAX_CLUSTER => return None,
            n => {
                let mut blocks = Vec::with_capacity(n - 1);
                for _ in 1..n {
                    blocks.push([read.u32()? as i32, read.u32()? as i32, read.u32()? as i32]);
                }
                Shape::Cluster(blocks)
            }
        };
        if !width.is_finite() {
            return None;
        }
        outlines.push(Outline { id, shape, colour, blink, width, texture, chase, highlight });
    }
    Some((group, outlines))
}

// --- what the client keeps --------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Entry {
    outline: Outline,
    /// `ChasingAABBOutline`: where the box was last tick and where it is, on its way to `outline.shape`.
    from: ([f64; 3], [f64; 3]),
    now: ([f64; 3], [f64; 3]),
    /// Ticks since it was last wanted; None while it is.
    fading: Option<i32>,
}

/// `Outliner`.
#[derive(Clone, Debug, Default)]
pub struct Outliner {
    entries: BTreeMap<(String, u64), Entry>,
    ticks: u64,
}

impl Outliner {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The outlines `group` shows from now on.
    pub fn set(&mut self, group: &str, outlines: Vec<Outline>) {
        for ((of, _), entry) in &mut self.entries {
            if of == group && entry.fading.is_none() {
                entry.fading = Some(0);
            }
        }
        for outline in outlines {
            let key = (group.to_owned(), outline.id);
            let target = match &outline.shape {
                Shape::Box(low, high) => (*low, *high),
                Shape::Cluster(_) | Shape::Hull(..) => ([0.0; 3], [0.0; 3]),
            };
            let (from, now) = match self.entries.get(&key) {
                Some(old) if outline.chase => (old.from, old.now),
                _ => (target, target),
            };
            self.entries.insert(key, Entry { outline, from, now, fading: None });
        }
    }

    /// `Outliner.tickOutlines`.
    pub fn tick(&mut self) {
        self.ticks += 1;
        for entry in self.entries.values_mut() {
            if let Some(ticks) = &mut entry.fading {
                *ticks += 1;
            }
            entry.from = entry.now;
            if let Shape::Box(low, high) = entry.outline.shape {
                // `interpolateBBs(bb, targetBB, .5f)`.
                let half = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * 0.5);
                entry.now = if entry.outline.chase { (half(entry.now.0, low), half(entry.now.1, high)) } else { (low, high) };
            }
        }
        self.entries.retain(|_, entry| entry.fading.is_none_or(|ticks| ticks <= FADE_TICKS));
    }

    /// Everything to draw for a camera, `partial` of the way to the next tick.
    pub fn draw(&self, camera: [f64; 3], partial: f32) -> Drawn {
        let mut drawn = Drawn::default();
        for entry in self.entries.values() {
            let Some(alpha) = alpha(entry.fading, partial) else { continue };
            let outline = &entry.outline;
            let colour = outline.blink.filter(|_| self.ticks % 16 >= 8).unwrap_or(outline.colour);
            let argb = ((alpha * 255.0) as u32) << 24 | (colour & 0xFF_FFFF);
            match &outline.shape {
                Shape::Box(..) => {
                    let at = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * f64::from(partial));
                    drawn.put_box(camera, at(entry.from.0, entry.now.0), at(entry.from.1, entry.now.1), outline, argb);
                }
                Shape::Cluster(blocks) => drawn.put_hull(camera, &Hull::of(blocks), [0; 3], outline, argb),
                Shape::Hull(hull, at) => drawn.put_hull(camera, hull, *at, outline, argb),
            }
        }
        drawn
    }
}

/// `Outliner.renderOutlines`: how solid an outline is, `fading` ticks after it was last wanted; None once it can't be seen.
fn alpha(fading: Option<i32>, partial: f32) -> Option<f32> {
    let Some(ticks) = fading else { return Some(1.0) };
    let left = 1.0 - (ticks as f32 + partial) / FADE_TICKS as f32;
    let alpha = left.clamp(0.0, 1.0).powi(3);
    (alpha >= 1.0 / 8.0).then_some(alpha)
}

// --- the shapes -------------------------------------------------------------------------------------------

/// A textured square of a block: the [`Texture`]'s model, where it stands and how it is turned (3x4, by rows).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub texture: Texture,
    pub origin: [f64; 3],
    pub transform: [f32; 12],
    pub argb: u32,
}

/// What a frame draws.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawn {
    pub quads: Vec<([[f64; 3]; 4], u32)>,
    pub tiles: Vec<Tile>,
}

/// The model's square (in xz) turned to stand across `axis`.
fn tile_turn(axis: usize) -> [f32; 12] {
    match axis {
        0 => [0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        1 => [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        _ => [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    }
}

/// `AABBOutline.renderBoxFace`: a face is half as solid as the outline's colour, but for the one that stands out.
fn face_argb(argb: u32, lit: bool) -> u32 {
    if lit { argb } else { (argb >> 25) << 24 | (argb & 0xFF_FFFF) }
}

/// The blocks of a face `size` long from `low` whose textures are drawn for a camera at `camera`.
fn near(low: f64, size: usize, camera: f64, range: f64) -> std::ops::Range<usize> {
    if size as f64 <= range {
        return 0..size;
    }
    let at = |n: f64| (n.max(0.0) as usize).min(size);
    at((camera - low - range).floor())..at((camera - low + range).ceil())
}

/// The most blocks of a box's side, and sides of a cluster, that get their squares: a frame has 4096 quads for everything.
const CHECKERED_BLOCKS: usize = 400;
const CHECKERED_SIDES: usize = 400;

/// `argb` for the whole side, and for the bright squares on top of it.
fn checkers(argb: u32, [dark, bright]: [u32; 2]) -> [u32; 2] {
    let of = |n: u32| (argb >> 24) * n / 255;
    let (under, wanted) = (of(dark), of(bright));
    let over = (wanted - under) * 255 / (255 - under);
    [under, over].map(|alpha| alpha << 24 | (argb & 0xFF_FFFF))
}

impl Drawn {
    /// A box outline alone, for one the client places itself every frame: `outline` is in the frame `pose` puts into the world.
    pub fn posed(camera: [f64; 3], pose: &Pose, outlines: &[Outline]) -> Self {
        let eye = pose.to_local(camera);
        let mut drawn = Self::default();
        for outline in outlines {
            if let Shape::Box(low, high) = outline.shape {
                drawn.put_box(eye, low, high, outline, 0xFF00_0000 | outline.colour);
            }
        }
        for (corners, _) in &mut drawn.quads {
            *corners = corners.map(|corner| pose.to_world(corner));
        }
        let turn = pose.linear();
        for tile in &mut drawn.tiles {
            tile.origin = pose.to_world(tile.origin);
            let old = tile.transform;
            tile.transform = std::array::from_fn(|i| {
                let (row, column) = (i / 4, i % 4);
                (0..3).map(|k| turn[row][k] as f32 * old[k * 4 + column]).sum()
            });
        }
        drawn
    }

    /// The sides of a solid box that face the camera.
    fn cuboid(&mut self, camera: [f64; 3], low: [f64; 3], high: [f64; 3], argb: u32) {
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            let at = if camera[axis] < low[axis] {
                low[axis]
            } else if camera[axis] > high[axis] {
                high[axis]
            } else {
                continue;
            };
            let corner = |x: f64, y: f64| {
                let mut p = [0.0; 3];
                (p[axis], p[a], p[b]) = (at, x, y);
                p
            };
            self.quads.push(([corner(low[a], low[b]), corner(low[a], high[b]), corner(high[a], high[b]), corner(high[a], low[b])], argb));
        }
    }

    /// `Outline.bufferCuboidLine`: an edge along `axis` from `start`, half a width longer at both ends.
    fn edge(&mut self, camera: [f64; 3], start: [f64; 3], axis: usize, length: f64, width: f32, argb: u32) {
        let half = f64::from(width) / 2.0;
        let mut end = start;
        end[axis] += length;
        self.cuboid(camera, start.map(|n| n - half), end.map(|n| n + half), argb);
    }

    fn tile(&mut self, texture: Texture, axis: usize, origin: [f64; 3], argb: u32) {
        self.tiles.push(Tile { texture, origin, transform: tile_turn(axis), argb });
    }

    /// A square across `axis` with its lower corner at `origin`.
    fn square(&mut self, axis: usize, origin: [f64; 3], size: [f64; 2], argb: u32) {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let corner = |x: f64, y: f64| {
            let mut p = origin;
            (p[a], p[b]) = (p[a] + x * size[0], p[b] + y * size[1]);
            p
        };
        self.quads.push(([corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)], argb));
    }

    /// The two bright squares of a block's side.
    fn bright(&mut self, axis: usize, origin: [f64; 3], argb: u32) {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for side in [a, b] {
            let mut at = origin;
            at[side] += 0.5;
            self.square(axis, at, [0.5; 2], argb);
        }
    }

    /// `AABBOutline.renderBox`.
    fn put_box(&mut self, camera: [f64; 3], low: [f64; 3], high: [f64; 3], outline: &Outline, argb: u32) {
        let inside = (0..3).all(|i| low[i] < camera[i] && camera[i] < high[i]);
        let off = if inside { -STAND_OFF } else { STAND_OFF };
        let (lo, hi) = (low.map(|n| n - off), high.map(|n| n + off));
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            if outline.width > 0.0 {
                for (x, y) in [(lo[a], lo[b]), (lo[a], hi[b]), (hi[a], lo[b]), (hi[a], hi[b])] {
                    let mut start = lo;
                    (start[a], start[b]) = (x, y);
                    self.edge(camera, start, axis, hi[axis] - lo[axis], outline.width, argb);
                }
            }
            let Some(texture) = outline.texture else { continue };
            for (at, sign, seen) in
                [(lo[axis], -1, inside || camera[axis] < lo[axis]), (hi[axis], 1, inside || camera[axis] > hi[axis])]
            {
                if !seen {
                    continue;
                }
                let lit = outline.highlight.is_some_and(|face| (face.axis().index(), face.sign()) == (axis, sign));
                let argb = face_argb(argb, lit);
                let size = |i: usize| (high[i] - low[i]).round().max(0.0) as usize;
                let blocks = |range: f64| {
                    (near(low[a], size(a), camera[a], range), near(low[b], size(b), camera[b], range))
                };
                let (mut across, mut down) = blocks(TILE_RANGE);
                let squares = texture.squares().map(|squares| checkers(argb, squares));
                if let Some([under, _]) = squares {
                    let mut origin = low;
                    origin[axis] = at;
                    self.square(axis, origin, [high[a] - low[a], high[b] - low[b]], under);
                    let mut range = TILE_RANGE;
                    while across.len() * down.len() > CHECKERED_BLOCKS {
                        range -= 2.0;
                        (across, down) = blocks(range);
                    }
                }
                for (x, y) in across.flat_map(|x| down.clone().map(move |y| (x, y))) {
                    let mut origin = low;
                    (origin[axis], origin[a], origin[b]) = (at, low[a] + x as f64, low[b] + y as f64);
                    match squares {
                        Some([_, over]) => self.bright(axis, origin, over),
                        None => self.tile(texture, axis, origin, argb),
                    }
                }
            }
        }
    }

    /// `BlockClusterOutline`: the edges and faces that blocks don't share.
    fn put_hull(&mut self, camera: [f64; 3], hull: &Hull, by: Pos, outline: &Outline, argb: u32) {
        let moved = |at: Pos| -> [f64; 3] { std::array::from_fn(|i| f64::from(at[i] + by[i])) };
        if outline.width > 0.0 {
            for &(start, axis, length) in &hull.edges {
                self.edge(camera, moved(start), axis, f64::from(length), outline.width, argb);
            }
        }
        let Some(texture) = outline.texture else { return };
        let seen = |&&(at, axis, positive): &&(Pos, usize, bool)| (camera[axis] > moved(at)[axis]) == positive;
        let few = hull.faces.iter().filter(seen).nth(CHECKERED_SIDES).is_none();
        let squares = texture.squares().filter(|_| few).map(|squares| checkers(argb, squares));
        for &(at, axis, positive) in hull.faces.iter().filter(seen) {
            let mut origin = moved(at);
            origin[axis] += if positive { STAND_OFF } else { -STAND_OFF };
            match squares {
                Some([under, over]) => {
                    self.square(axis, origin, [1.0; 2], under);
                    self.bright(axis, origin, over);
                }
                None => self.tile(texture, axis, origin, argb),
            }
        }
    }
}

/// `Cluster.visibleEdges`: an edge is seen when an odd number of blocks share it. Edges in a row are one: where it starts, its
/// axis and its length.
pub fn cluster_edges(blocks: &[Pos]) -> Vec<(Pos, usize, i32)> {
    let mut seen: BTreeSet<(usize, i32, i32, i32)> = BTreeSet::new();
    for block in blocks {
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            for (x, y) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let key = (axis, block[a] + x, block[b] + y, block[axis]);
                if !seen.remove(&key) {
                    seen.insert(key);
                }
            }
        }
    }
    let mut edges: Vec<(Pos, usize, i32)> = Vec::new();
    for (axis, x, y, along) in seen {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        if let Some((start, last, length)) = edges.last_mut()
            && (*last, start[a], start[b], start[axis] + *length) == (axis, x, y, along)
        {
            *length += 1;
            continue;
        }
        let mut start = [0; 3];
        (start[axis], start[a], start[b]) = (along, x, y);
        edges.push((start, axis, 1));
    }
    edges
}

/// `Cluster.visibleFaces`: the faces only one block has, their low corner, their axis and whether they look along it.
pub fn cluster_faces(blocks: &[Pos]) -> Vec<(Pos, usize, bool)> {
    let mut seen: BTreeMap<(Pos, usize), bool> = BTreeMap::new();
    for block in blocks {
        for axis in 0..3 {
            for positive in [false, true] {
                let mut at = *block;
                at[axis] += i32::from(positive);
                if seen.remove(&(at, axis)).is_none() {
                    seen.insert((at, axis), positive);
                }
            }
        }
    }
    seen.into_iter().map(|((at, axis), positive)| (at, axis, positive)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAR: [f64; 3] = [10.0, 10.0, 10.0];

    fn unit(id: u64) -> Outline {
        Outline::around(id, [0.0; 3], [1.0; 3], 0x68C586, 1.0 / 16.0)
    }

    #[test]
    fn a_hull_is_drawn_as_the_same_cluster_moved() {
        let blocks = [[0, 0, 0], [1, 0, 0], [1, 1, 0]];
        let hull = Outline::hull(1, Arc::new(Hull::of(&blocks)), [5, -3, 2], 0xBF_BFBF, 1.0 / 32.0).textured(Some(Texture::Checkered));
        let cluster = Outline::cluster(1, blocks.map(|[x, y, z]| [x + 5, y - 3, z + 2]), 0xBF_BFBF, 1.0 / 32.0).textured(Some(Texture::Checkered));
        let draw = |outline: Outline| {
            let mut outliner = Outliner::default();
            outliner.set("a", vec![outline]);
            outliner.draw(FAR, 0.0)
        };
        let drawn = draw(hull);
        assert!(!drawn.quads.is_empty() && drawn.tiles.is_empty());
        assert_eq!(drawn, draw(cluster));
    }

    #[test]
    fn a_message_reads_back() {
        let outlines = vec![
            unit(3).textured(Some(Texture::Glue)),
            unit(4).chasing().blinking(0x90ADCD).highlighting(Some(Dir::East)),
            Outline::cluster(5, [[1, -2, 3], [1, -2, 3], [4, 5, 6]], 0x4D9162, 1.0 / 64.0).textured(Some(Texture::HighlightCheckered)),
        ];
        let data = encode("glue", &outlines);
        assert_eq!(decode(&data), Some(("glue".to_owned(), outlines)));
        assert_eq!(decode(&encode("arm", &[])), Some(("arm".to_owned(), Vec::new())));
        assert_eq!(decode(&data[..data.len() - 1]), None);
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[9, b'a']), None);
    }

    #[test]
    fn an_outline_left_out_fades_and_the_others_stay() {
        let mut outliner = Outliner::default();
        outliner.set("glue", vec![unit(1), unit(2)]);
        outliner.set("arm", vec![unit(1)]);
        outliner.set("glue", vec![unit(2)]);
        assert_eq!(outliner.entries.len(), 3);
        let solid = |outliner: &Outliner| outliner.draw(FAR, 0.0).quads.iter().filter(|(_, argb)| argb >> 24 == 255).count();
        for _ in 0..3 {
            outliner.tick();
        }
        assert_eq!(solid(&outliner), 2 * 12 * 3);
        for _ in 0..6 {
            outliner.tick();
        }
        assert_eq!(outliner.entries.len(), 2);
        // Wanted again half way: solid at once.
        outliner.set("arm", Vec::new());
        outliner.tick();
        outliner.set("arm", vec![unit(1)]);
        assert_eq!(solid(&outliner), 2 * 12 * 3);
    }

    #[test]
    fn an_outline_is_gone_from_sight_before_its_time_is_up() {
        assert_eq!(alpha(None, 0.5), Some(1.0));
        assert_eq!(alpha(Some(0), 0.0), Some(1.0));
        assert_eq!(alpha(Some(4), 0.0), Some(1.0 / 8.0));
        assert_eq!(alpha(Some(4), 0.5), None);
        assert_eq!(alpha(Some(20), 0.0), None);
    }

    #[test]
    fn a_chasing_box_goes_half_the_way_each_tick() {
        let mut outliner = Outliner::default();
        let at = |x: f64| Outline::around(1, [x, 0.0, 0.0], [x + 1.0, 1.0, 1.0], 0, 0.1);
        outliner.set("valid", vec![at(0.0).chasing()]);
        outliner.set("valid", vec![at(8.0).chasing()]);
        outliner.tick();
        let entry = &outliner.entries[&("valid".to_owned(), 1)];
        assert_eq!((entry.from.0[0], entry.now.0[0]), (0.0, 4.0));
        outliner.set("valid", vec![at(2.0)]);
        assert_eq!(outliner.entries[&("valid".to_owned(), 1)].now.0[0], 2.0);
    }

    #[test]
    fn a_box_has_twelve_edges_and_a_tile_for_each_block_of_the_faces_seen() {
        let mut outliner = Outliner::default();
        let long = Outline::around(1, [0.0; 3], [3.0, 1.0, 2.0], 0x68C586, 1.0 / 16.0).textured(Some(Texture::Glue));
        outliner.set("glue", vec![long]);
        let drawn = outliner.draw(FAR, 0.0);
        assert_eq!(drawn.quads.len(), 36);
        // The three faces towards the camera: 1x2, 3x2 and 3x1.
        assert_eq!(drawn.tiles.len(), 2 + 6 + 3);
        assert!(drawn.tiles.iter().all(|tile| tile.argb == 0x7F68_C586));
        // From the inside, all six.
        assert_eq!(outliner.draw([1.0, 0.5, 1.0], 0.0).tiles.len(), 22);
    }

    #[test]
    fn the_face_that_stands_out_is_twice_as_solid() {
        let lit = Outline::around(1, [0.0; 3], [3.0, 1.0, 2.0], 0x6886C5, 1.0 / 16.0)
            .textured(Some(Texture::Checkered))
            .highlighting(Some(Dir::East));
        let drawn = Drawn::posed(FAR, &Pose::AT_REST, &[lit]);
        let count = |argb: u32| drawn.quads.iter().filter(|quad| quad.1 == argb).count();
        // The lit side is 1x2, the others 3x2 and 3x1: the side whole, and two bright squares for each block.
        let [under, over] = checkers(0xFF68_86C5, [28, 58]);
        assert_eq!((count(under), count(over)), (1, 4));
        let [under, over] = checkers(0x7F68_86C5, [28, 58]);
        assert_eq!((count(under), count(over)), (2, 18));
        assert!(drawn.tiles.is_empty());
    }

    #[test]
    fn a_bright_square_over_the_side_is_as_solid_as_the_texture_says() {
        for argb in [0xFF68_86C5, 0x7F68_86C5, 0x10FF_FFFF] {
            for squares in [[28, 58], [101, 128]] {
                let [under, over] = checkers(argb, squares).map(|argb| f64::from(argb >> 24) / 255.0);
                let wanted = f64::from(argb >> 24) * f64::from(squares[1]) / 255.0 / 255.0;
                assert!((1.0 - (1.0 - under) * (1.0 - over) - wanted).abs() < 0.012, "{argb:x} {squares:?}");
            }
        }
    }

    #[test]
    fn a_big_checkered_box_leaves_room_for_the_rest() {
        let big = Outline::around(1, [0.0; 3], [300.0; 3], 0x6886C5, 1.0 / 16.0).textured(Some(Texture::Checkered));
        let quads = Drawn::posed([301.0, 301.0, 301.0], &Pose::AT_REST, &[big]).quads.len();
        assert!((1000..2500).contains(&quads), "{quads}");
        // A cluster with too many sides has its models.
        let wall: Vec<Pos> = (0..30).flat_map(|x| (0..30).map(move |y| [x, y, 0])).collect();
        let mut outliner = Outliner::default();
        outliner.set("wall", vec![Outline::cluster(1, wall, 0x6886C5, 1.0 / 16.0).textured(Some(Texture::Checkered))]);
        assert!(outliner.draw([15.0, 15.0, 50.0], 0.0).tiles.len() >= 900);
    }

    #[test]
    fn a_huge_face_has_textures_near_the_camera_only() {
        let near = |low, size, camera| near(low, size, camera, TILE_RANGE);
        assert_eq!(near(0.0, 40, 1000.0), 0..40);
        assert_eq!(near(0.0, 500, 200.5), 160..241);
        assert_eq!(near(0.0, 500, -10.0), 0..30);
        assert_eq!(near(0.0, 500, 900.0), 500..500);
    }

    /// A box turned with its frame is the turned box, seen from the same place.
    #[test]
    fn a_posed_box_is_drawn_where_its_frame_stands() {
        let long = |low, high| Outline::around(1, low, high, 0x6886C5, 1.0 / 16.0).textured(Some(Texture::Checkered));
        let pose = Pose { pos: [10.0, 0.0, 0.0], turn: 90.0, ..Pose::AT_REST };
        let camera = [30.0, 20.0, 30.0];
        let drawn = Drawn::posed(camera, &pose, &[long([0.0; 3], [3.0, 1.0, 2.0])]);
        // About the corner, a quarter turn: x goes to -z and z to x.
        let plain = Drawn::posed(camera, &Pose::AT_REST, &[long([10.0, 0.0, -3.0], [12.0, 1.0, 0.0])]);
        assert_eq!((drawn.quads.len(), drawn.tiles.len()), (plain.quads.len(), plain.tiles.len()));
        let span = |drawn: &Drawn| {
            let points: Vec<[f64; 3]> = drawn.quads.iter().flat_map(|(corners, _)| *corners).collect();
            let least = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).fold(f64::MAX, f64::min));
            let most = [0, 1, 2].map(|i| points.iter().map(|p| p[i]).fold(f64::MIN, f64::max));
            [least, most].map(|p| p.map(|n| (n * 1e6).round() / 1e6))
        };
        assert_eq!(span(&drawn), span(&plain));
    }

    #[test]
    fn an_outline_blinks_every_eight_ticks() {
        let mut outliner = Outliner::default();
        outliner.set("link", vec![unit(1).blinking(0x90ADCD)]);
        let colour = |outliner: &Outliner| outliner.draw(FAR, 0.0).quads[0].1 & 0xFF_FFFF;
        assert_eq!(colour(&outliner), 0x68C586);
        for _ in 0..8 {
            outliner.tick();
        }
        assert_eq!(colour(&outliner), 0x90ADCD);
    }

    #[test]
    fn a_cluster_shows_only_its_outside() {
        assert_eq!(cluster_edges(&[[0, 0, 0]]).len(), 12);
        assert_eq!(cluster_faces(&[[0, 0, 0]]).len(), 6);
        // Three in a row: one long box, its long edges in one piece.
        let row = [[0, 0, 0], [1, 0, 0], [2, 0, 0]];
        let edges = cluster_edges(&row);
        assert_eq!(edges.len(), 12);
        assert_eq!(edges.iter().filter(|(_, axis, length)| (*axis, *length) == (0, 3)).count(), 4);
        assert_eq!(cluster_faces(&row).len(), 14);
        // An L keeps its inner edge.
        let l = [[0, 0, 0], [1, 0, 0], [0, 0, 1]];
        assert!(cluster_edges(&l).contains(&([1, 0, 1], 1, 1)));
    }

    #[test]
    fn a_tile_stands_across_its_axis() {
        let turned = |axis: usize| {
            let t = tile_turn(axis);
            let p = [1.0f32, 0.0, 1.0];
            [0, 1, 2].map(|row| (0..3).map(|i| t[row * 4 + i] * p[i]).sum::<f32>())
        };
        assert_eq!(turned(0), [0.0, 1.0, 1.0]);
        assert_eq!(turned(1), [1.0, 0.0, 1.0]);
        assert_eq!(turned(2), [1.0, 1.0, 0.0]);
    }

    #[test]
    fn blocks_have_slots_of_their_own() {
        let slots: BTreeSet<u64> = (-8..8).flat_map(|x| (-8..8).flat_map(move |y| (-8..8).map(move |z| slot_of([x, y, z])))).collect();
        assert_eq!(slots.len(), 16 * 16 * 16);
    }
}
