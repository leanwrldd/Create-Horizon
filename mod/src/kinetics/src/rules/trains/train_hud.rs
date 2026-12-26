//! The driver's display (`TrainHUD`, content/trains/TrainHUD.java) and the Train Controls' levers (`ControlsRenderer`,
//! `ControlsMovementBehaviour.LeverAngles`, content/contraptions/actors/trainControls/): the speed bar, the throttle the scroll
//! wheel sets, the prompt over them, the arrow that says which way the forward key drives, and what the server and the driver
//! tell each other (`TrainHUDUpdatePacket`, `TrainPromptPacket`).
//!
//! The arrow's picture is Ponder's (`placement_indicator.png`), which isn't in Create's own assets: [`arrow`] is a plain arrow
//! of the same size, turned in the same 22.5 degree steps.

use super::carriage_pose::Op;
use super::train_controls::{Prompt, BACK, LEFT, PROGRESS_BARS, RIGHT};
use crate::rules::belt_look::horizontal_angle;
use crate::rules::gui_textures::{gui, sprite_name, Blit, Gui};
use crate::Dir;

pub const SPEED_BG: Gui = gui("widgets", 0, 190, 182, 5);
pub const SPEED: Gui = gui("widgets", 0, 185, 182, 5);
pub const THROTTLE: Gui = gui("widgets", 0, 195, 182, 5);
pub const THROTTLE_POINTER: Gui = gui("widgets", 0, 209, 6, 9);
pub const FRAME: Gui = gui("widgets", 0, 200, 186, 7);
pub const DIRECTION: Gui = gui("widgets", 77, 165, 28, 20);
pub const PROMPT_L: Gui = gui("widgets", 8, 209, 3, 16);
pub const PROMPT_R: Gui = gui("widgets", 11, 209, 3, 16);
pub const PROMPT: Gui = gui("widgets", 0, 230, 256, 16);

/// The bars move in eighteenths, and so does the throttle (`1 / 18f` a notch).
pub const NOTCHES: f32 = 18.0;
/// `hudPacketCooldown`: a packet every sixth tick, both ways.
pub const PACKET_COOLDOWN: i32 = 5;
/// `TrainHUD.promptKeepAlive`.
pub const PROMPT_TICKS: i32 = 30;
/// The prompt's own colour and a station's name in it.
pub const TEXT: u32 = 0x54_4D45;
pub const NAME: u32 = 0x70_4630;
const GOING: u32 = 0xFF_C244;
const ARRIVED: u32 = 0x52_9915;

/// `LerpedFloat.linear()` with `Chaser.EXP`: each tick closes `speed` of what is left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chaser {
    pub value: f32,
    prev: f32,
}

impl Chaser {
    pub const fn at(value: f32) -> Self {
        Self { value, prev: value }
    }

    /// `chase(target, speed, EXP)` and `tickChaser()`. A speed of 0 keeps the value.
    pub fn chase(&mut self, target: f32, speed: f32) {
        self.prev = self.value;
        self.value += (target - self.value) * speed;
        if (self.value - target).abs() < 1e-5 {
            self.value = target;
        }
    }

    /// `getValue(partialTicks)`.
    pub fn get(&self, partial: f32) -> f32 {
        self.prev + (self.value - self.prev) * partial
    }
}

// --- what is told ------------------------------------------------------------------------------------------------------

/// `TrainHUDUpdatePacket.Clientbound`: the train's speed (signed, blocks a tick), the most it does by hand
/// (`maxSpeed() * manualTrainSpeedModifier`, which a client can't work out) and its throttle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct News {
    pub speed: f32,
    pub top: f32,
    pub throttle: f32,
}

impl News {
    pub fn encode(&self) -> Vec<u8> {
        [self.speed, self.top, self.throttle].iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 12 {
            return None;
        }
        let read = |i: usize| bytes[i * 4..i * 4 + 4].try_into().ok().map(f32::from_le_bytes).filter(|v| v.is_finite());
        Some(Self { speed: read(0)?, top: read(1)?, throttle: read(2)? })
    }
}

/// The throttle a driver asks for (`TrainHUDUpdatePacket.Serverbound`), held to what the wheel can set.
pub fn asked_throttle(bytes: &[u8]) -> Option<f32> {
    let value = f32::from_le_bytes(bytes.try_into().ok()?);
    value.is_finite().then(|| value.clamp(1.0 / NOTCHES, 1.0))
}

/// Which controls the player took: the carriage's key, the block in it and whether it faces against the train.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub carriage: [i32; 3],
    pub controls: [i32; 3],
    pub inverted: bool,
}

impl Seat {
    pub fn encode(&self) -> Vec<u8> {
        let mut out: Vec<u8> = self.carriage.iter().chain(&self.controls).flat_map(|v| v.to_le_bytes()).collect();
        out.push(u8::from(self.inverted));
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() != 25 {
            return None;
        }
        let mut read = [0i32; 6];
        for (i, v) in read.iter_mut().enumerate() {
            *v = i32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().ok()?);
        }
        Some(Self { carriage: [read[0], read[1], read[2]], controls: [read[3], read[4], read[5]], inverted: bytes[24] != 0 })
    }
}

/// `TrainPromptPacket`: the text in its colours, and whether it has a shadow.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub parts: Vec<(u32, String)>,
    pub shadow: bool,
}

/// `Color.mixColors`: `w` of the way from one colour to the other, channel by channel.
fn mix(from: u32, to: u32, w: f32) -> u32 {
    [16, 8, 0].iter().fold(0, |out, shift| {
        let (a, b) = (((from >> shift) & 255) as f32, ((to >> shift) & 255) as f32);
        out | ((a + (b - a) * w) as u32) << shift
    })
}

/// What `CarriageContraptionEntity.control` sends for each prompt.
pub fn line(prompt: &Prompt) -> Line {
    let text = |t: String| (TEXT, t);
    match prompt {
        Prompt::ArrivedAt(name) => Line { parts: vec![text("Arrived at ".into()), (NAME, name.clone())], shadow: false },
        Prompt::DepartingFrom(name) => Line { parts: vec![text("Departing from ".into()), (NAME, name.clone())], shadow: false },
        Prompt::ApproachStation(name) => Line { parts: vec![text(format!("Hold Space to approach {name}"))], shadow: false },
        Prompt::Progress { progress, arrived } => {
            let left = (*progress).clamp(0, PROGRESS_BARS);
            let done = mix(ARRIVED, GOING, left as f32 / PROGRESS_BARS as f32);
            let bars = |n: i32| "|".repeat(n as usize);
            let mut parts = vec![(done, bars(PROGRESS_BARS - left))];
            if !arrived {
                parts.push((TEXT, bars(left)));
            }
            parts.retain(|(_, t)| !t.is_empty());
            Line { parts, shadow: true }
        }
    }
}

impl Line {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![u8::from(self.shadow)];
        for (colour, text) in &self.parts {
            let mut end = text.len().min(usize::from(u16::MAX));
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            out.extend(colour.to_le_bytes());
            out.extend((end as u16).to_le_bytes());
            out.extend(&text.as_bytes()[..end]);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let (shadow, mut rest) = bytes.split_first()?;
        let mut parts = Vec::new();
        while !rest.is_empty() {
            let colour = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?);
            let len = usize::from(u16::from_le_bytes(rest.get(4..6)?.try_into().ok()?));
            parts.push((colour & 0xFF_FFFF, std::str::from_utf8(rest.get(6..6 + len)?).ok()?.to_owned()));
            rest = &rest[6 + len..];
        }
        Some(Self { parts, shadow: *shadow != 0 })
    }
}

// --- the display's state ---------------------------------------------------------------------------------------------------

/// `TrainHUD`'s fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Hud {
    speed: Chaser,
    throttle: Chaser,
    prompt_size: Chaser,
    edited: Option<f32>,
    cooldown: i32,
    keep_alive: i32,
    pub prompt: Option<Line>,
    pub news: News,
}

impl Hud {
    pub const fn new() -> Self {
        Self {
            speed: Chaser::at(0.0),
            throttle: Chaser::at(0.0),
            prompt_size: Chaser::at(0.0),
            edited: None,
            cooldown: PACKET_COOLDOWN,
            keep_alive: 0,
            prompt: None,
            news: News { speed: 0.0, top: 0.0, throttle: 1.0 },
        }
    }

    /// `TrainPromptPacket.handle`.
    pub fn show(&mut self, line: Line) {
        self.prompt = Some(line);
        self.keep_alive = PROMPT_TICKS;
    }

    /// `TrainHUD.tick`: `width` measures the prompt. The throttle to tell the server, when it is time to.
    pub fn tick(&mut self, width: &dyn Fn(&Line) -> f32) -> Option<f32> {
        if self.keep_alive > 0 {
            self.keep_alive -= 1;
        } else {
            self.prompt = None;
        }
        self.prompt_size.chase(self.prompt.as_ref().map_or(0.0, |l| width(l) + 17.0), 0.5);
        self.speed.chase(speed_shown(self.news), 0.5);
        self.throttle.chase(self.edited.unwrap_or(self.news.throttle), 0.75);
        let edited = self.edited?;
        if (edited - self.news.throttle).abs() < 1e-4 {
            self.edited = None;
            self.cooldown = PACKET_COOLDOWN;
            return None;
        }
        self.cooldown -= 1;
        if self.cooldown >= 0 {
            return None;
        }
        self.cooldown = PACKET_COOLDOWN;
        Some(edited)
    }

    /// `TrainHUD.onScroll`: a notch up or down.
    pub fn scroll(&mut self, delta: f64) {
        let step = if delta > 0.0 { 1.0 } else { -1.0 };
        let next = self.edited.unwrap_or(self.news.throttle) + step / NOTCHES;
        self.edited = Some(next.clamp(1.0 / NOTCHES, 1.0));
    }

    /// The pieces of `renderOverlay` up to the arrow, on a window of `size` GUI pixels.
    pub fn blits(&self, size: [f32; 2], partial: f32) -> Vec<Blit> {
        let [x, y] = origin(size);
        let at = |g: Gui, dx: f32, dy: f32| part(g, [0.0, 0.0, g.w as f32, g.h as f32], [x + dx, y + dy]);
        let mut out = vec![at(FRAME, -2.0, 1.0), at(SPEED_BG, 0.0, 0.0)];
        let (width, height) = (SPEED.w as f32, SPEED.h as f32);
        let lit = (width * self.speed.get(partial)).floor();
        if lit > 0.0 {
            out.push(part(SPEED, [0.0, 0.0, lit, height], [x, y]));
        }
        let prompt = self.prompt_width(partial);
        if prompt > 1.0 {
            let left = x + 91.0 - prompt / 2.0;
            out.push(part(PROMPT_L, [0.0, 0.0, 3.0, 16.0], [left - 3.0, y - 27.0]));
            out.push(part(PROMPT_R, [0.0, 0.0, 3.0, 16.0], [left + prompt, y - 27.0]));
            out.push(part(PROMPT, [128.0 - prompt / 2.0, 0.0, prompt, 16.0], [left, y - 27.0]));
        }
        out.push(at(DIRECTION, 77.0, -20.0));
        let unlit = (width * (1.0 - self.throttle.get(partial))).trunc();
        if unlit > 0.0 {
            out.push(part(THROTTLE, [width - unlit, 0.0, unlit, height], [x + width - unlit, y]));
        }
        out.push(at(THROTTLE_POINTER, (width - unlit).max(1.0) - 3.0, -2.0));
        out
    }

    fn prompt_width(&self, partial: f32) -> f32 {
        self.prompt_size.get(partial).trunc().min(PROMPT.w as f32)
    }

    /// Where the prompt's text starts, once its box is wide enough for the `width` pixels of it.
    pub fn text_at(&self, size: [f32; 2], width: f32, partial: f32) -> Option<[f32; 2]> {
        let [x, y] = origin(size);
        (width < self.prompt_width(partial) - 10.0).then_some([x + 91.0 - width / 2.0, y - 23.0])
    }
}

impl Default for Hud {
    fn default() -> Self {
        Self::new()
    }
}

/// The speed bar's target: a little more than the speed, in whole eighteenths.
fn speed_shown(news: News) -> f32 {
    let part = if news.top > 0.0 { news.speed.abs() / news.top } else { 0.0 };
    ((part + 0.05).clamp(0.0, 1.0) * NOTCHES).trunc() / NOTCHES
}

/// `translate(guiWidth() / 2 - 91, guiHeight() - 29)`.
fn origin(size: [f32; 2]) -> [f32; 2] {
    [(size[0] / 2.0).floor() - 91.0, size[1] - 29.0]
}

fn part(g: Gui, src: [f32; 4], at: [f32; 2]) -> Blit {
    let [u, v, w, h] = src;
    Blit { sprite: sprite_name(g.sheet), src: [g.u as f32 + u, g.v as f32 + v, w, h], dst: [at[0], at[1], w, h], alpha: 1.0 }
}

// --- the arrow ---------------------------------------------------------------------------------------------------------------

/// The arrow's turn, clockwise from up: which way the forward key drives, seen from where the player looks. `down` says
/// which of the six keys are held; `yaw` is the carriage's (`entity.yaw`).
pub fn arrow_angle(view_yaw: f32, yaw: f32, inverted: bool, down: &[bool; 6]) -> f32 {
    let held = |key: i32| down[key as usize];
    let reversing = held(BACK);
    let inverted = inverted ^ reversing;
    let mut offset = if held(LEFT) { -45.0 } else { 0.0 } + if held(RIGHT) { 45.0 } else { 0.0 };
    if reversing {
        offset = -offset;
    }
    let mut diff = (yaw - view_yaw + 180.0).rem_euclid(360.0) - 180.0 + if inverted { -90.0 } else { 90.0 };
    // As Create has it: only a turn of less than 60 degrees counts as looking ahead.
    if diff.abs() < 60.0 {
        diff = 0.0;
    }
    (22.5 * ((diff + offset) / 22.5 + 0.5).floor()) % 360.0
}

/// The arrow as quads on the screen with their colours: a dark rim, then the light arrow in it.
pub fn arrow(size: [f32; 2], angle: f32) -> Vec<([[f32; 2]; 4], u32)> {
    let [x, y] = origin(size);
    let centre = [x + 91.0, y - 9.0];
    let (sin, cos) = angle.to_radians().sin_cos();
    let place = |p: [f32; 2]| [centre[0] + p[0] * cos - p[1] * sin, centre[1] + p[0] * sin + p[1] * cos];
    // The head as a triangle (a quad with its tip twice), then the shaft.
    let shape = |grow: f32| {
        let head = [[0.0, -6.5 - grow * 1.4], [0.0, -6.5 - grow * 1.4], [5.5 + grow * 2.0, 0.5 + grow], [-5.5 - grow * 2.0, 0.5 + grow]];
        let shaft = [[-2.5 - grow, 0.5], [2.5 + grow, 0.5], [2.5 + grow, 5.5 + grow], [-2.5 - grow, 5.5 + grow]];
        [head.map(place), shaft.map(place)]
    };
    let rim = shape(1.0).map(|q| (q, 0xFF20_2020));
    let fill = shape(0.0).map(|q| (q, 0xFFF4_F4F4));
    rim.into_iter().chain(fill).collect()
}

// --- the levers -------------------------------------------------------------------------------------------------------------

pub const COVER: &str = "create:block/controls/train/cover";
pub const LEVER: &str = "create:block/controls/train/lever";

/// `ControlsMovementBehaviour.LeverAngles`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Levers {
    steering: Chaser,
    speed: Chaser,
    equip: Chaser,
}

impl Levers {
    /// `renderInContraption`'s targets and `tick`: the levers of the controls the player holds. `speed` is the train's,
    /// signed (`context.motion.length()` and `movingBackwards`).
    pub fn held(&mut self, speed: f32, inverted: bool, down: &[bool; 6]) {
        self.equip.chase(1.0, 0.2);
        let steer = f32::from(u8::from(down[RIGHT as usize])) - f32::from(u8::from(down[LEFT as usize]));
        self.steering.chase(steer, 0.2);
        let sign = if (speed < 0.0) ^ inverted { -1.0 } else { 1.0 };
        self.speed.chase(speed.abs().min(0.5) * sign, 0.2);
    }

    /// The same for controls nobody holds: the levers sink as they stand.
    pub fn released(&mut self) {
        self.equip.chase(0.0, 0.2);
        self.steering.chase(0.0, 0.0);
        self.speed.chase(0.0, 0.0);
    }

    /// `(equipAnimation, firstLever, secondLever)`.
    pub fn at(&self, partial: f32) -> [f32; 3] {
        [self.equip.get(partial), self.speed.get(partial), self.steering.get(partial)]
    }
}

/// The cover's turn about the block's middle, and each lever's calls (`ControlsRenderer.render`), all about the point
/// they start from: `[equip, speed, steering]` as [`Levers::at`] gives them.
pub fn cover_turn(facing: Dir) -> f32 {
    180.0 + horizontal_angle(facing)
}

pub fn lever_ops(facing: Dir, [equip, speed, steering]: [f32; 3], first: bool) -> [Op; 9] {
    let y = -0.15 + 0.2 * equip * equip;
    let angle = (if first { speed * 70.0 - 25.0 } else { steering * 15.0 }).clamp(-45.0, 45.0);
    [
        Op::Translate([0.5, 0.5, 0.5]),
        Op::RotateY(cover_turn(facing)),
        Op::Translate([0.0, 4.0 / 16.0, 4.0 / 16.0]),
        Op::RotateX(angle - 45.0),
        Op::Translate([0.0, f64::from(y), 0.0]),
        Op::RotateX(45.0),
        Op::Translate([-0.5, -0.5, -0.5]),
        Op::Translate([0.0, -6.0 / 16.0, -3.0 / 16.0]),
        Op::Translate([if first { 0.0 } else { 6.0 / 16.0 }, 0.0, 0.0]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f32; 2] = [640.0, 360.0];
    const NONE: [bool; 6] = [false; 6];

    fn keys(held: &[i32]) -> [bool; 6] {
        let mut out = NONE;
        held.iter().for_each(|k| out[*k as usize] = true);
        out
    }

    fn settled(news: News) -> Hud {
        let mut hud = Hud::new();
        hud.news = news;
        for _ in 0..60 {
            hud.tick(&|_| 0.0);
        }
        hud
    }

    #[test]
    fn what_is_told_comes_back_as_it_was() {
        let news = News { speed: -0.4, top: 1.05, throttle: 0.5 };
        assert_eq!(News::decode(&news.encode()), Some(news));
        assert_eq!(News::decode(&[0; 5]), None);
        assert_eq!(News::decode(&News { speed: f32::NAN, ..news }.encode()), None);
        let seat = Seat { carriage: [i32::MIN, -7, 2], controls: [3, 1, -4], inverted: true };
        assert_eq!(Seat::decode(&seat.encode()), Some(seat));
        assert_eq!(Seat::decode(&[]), None);
        let said = line(&Prompt::ArrivedAt("Bahnhof Süd".into()));
        assert_eq!(Line::decode(&said.encode()), Some(said));
        assert_eq!(Line::decode(&[0, 1, 2]), None);
    }

    #[test]
    fn a_driver_can_only_ask_for_what_the_wheel_sets() {
        assert_eq!(asked_throttle(&0.5f32.to_le_bytes()), Some(0.5));
        assert_eq!(asked_throttle(&9.0f32.to_le_bytes()), Some(1.0));
        assert_eq!(asked_throttle(&(-1.0f32).to_le_bytes()), Some(1.0 / 18.0));
        assert_eq!(asked_throttle(&f32::NAN.to_le_bytes()), None);
        assert_eq!(asked_throttle(&[1]), None);
    }

    #[test]
    fn the_speed_bar_fills_in_eighteenths() {
        assert_eq!(speed_shown(News { speed: 0.0, top: 1.0, throttle: 1.0 }), 0.0);
        assert_eq!(speed_shown(News { speed: -0.5, top: 1.0, throttle: 1.0 }), 0.5);
        assert_eq!(speed_shown(News { speed: 1.0, top: 1.0, throttle: 1.0 }), 1.0);
        let half = settled(News { speed: 0.5, top: 1.0, throttle: 1.0 }).blits(SIZE, 1.0);
        let bar = half.iter().find(|b| b.src[1] == 185.0).unwrap();
        assert_eq!((bar.src[2], bar.dst), (91.0, [229.0, 331.0, 91.0, 5.0]));
        // A standing train has no lit bar at all.
        assert!(settled(News { speed: 0.0, top: 1.0, throttle: 1.0 }).blits(SIZE, 1.0).iter().all(|b| b.src[1] != 185.0));
    }

    #[test]
    fn the_throttle_covers_the_bar_from_the_right() {
        let pieces = settled(News { speed: 0.0, top: 1.0, throttle: 0.5 }).blits(SIZE, 1.0);
        let cover = pieces.iter().find(|b| b.src[1] == 195.0).unwrap();
        assert_eq!((cover.src, cover.dst), ([91.0, 195.0, 91.0, 5.0], [320.0, 331.0, 91.0, 5.0]));
        let pointer = pieces.iter().find(|b| b.src[1] == 209.0).unwrap();
        assert_eq!(pointer.dst, [229.0 + 88.0, 329.0, 6.0, 9.0]);
        let full = settled(News { speed: 0.0, top: 1.0, throttle: 1.0 }).blits(SIZE, 1.0);
        assert!(full.iter().all(|b| b.src[1] != 195.0));
    }

    #[test]
    fn the_wheel_moves_the_throttle_and_tells_the_server_until_it_agrees() {
        let mut hud = settled(News { speed: 0.0, top: 1.0, throttle: 1.0 });
        hud.scroll(1.0);
        assert_eq!(hud.tick(&|_| 0.0), None, "it was full already");
        hud.scroll(-1.0);
        hud.scroll(-1.0);
        let told: Vec<Option<f32>> = (0..7).map(|_| hud.tick(&|_| 0.0)).collect();
        assert_eq!(told.iter().flatten().count(), 1);
        let asked = told[5].unwrap();
        assert!((asked - 16.0 / 18.0).abs() < 1e-5);
        hud.news.throttle = asked;
        assert!((0..20).all(|_| hud.tick(&|_| 0.0).is_none()));
        for _ in 0..40 {
            hud.scroll(-1.0);
        }
        assert_eq!(hud.edited, Some(1.0 / 18.0));
    }

    #[test]
    fn a_prompt_opens_shows_its_text_and_closes() {
        let mut hud = Hud::new();
        hud.show(line(&Prompt::DepartingFrom("High".into())));
        let width = |_: &Line| 100.0;
        hud.tick(&width);
        assert_eq!(hud.text_at(SIZE, 100.0, 1.0), None, "the box is still opening");
        for _ in 0..10 {
            hud.tick(&width);
        }
        assert_eq!(hud.text_at(SIZE, 100.0, 1.0), Some([270.0, 308.0]));
        let pieces = hud.blits(SIZE, 1.0);
        let middle = pieces.iter().find(|b| b.src[1] == 230.0).unwrap();
        assert_eq!(middle.dst[0] + middle.dst[2] / 2.0, 320.0);
        assert_eq!(middle.src[0] + middle.src[2] / 2.0, 128.0);
        for _ in 0..60 {
            hud.tick(&width);
        }
        assert_eq!(hud.prompt, None);
        assert!(hud.blits(SIZE, 1.0).iter().all(|b| b.src[1] != 230.0));
    }

    #[test]
    fn the_approach_bar_turns_green() {
        let far = line(&Prompt::Progress { progress: 30, arrived: false });
        assert_eq!(far.parts, vec![(TEXT, "|".repeat(30))]);
        let half = line(&Prompt::Progress { progress: 15, arrived: false });
        assert_eq!(half.parts.iter().map(|(_, t)| t.len()).collect::<Vec<_>>(), [15, 15]);
        let there = line(&Prompt::Progress { progress: 0, arrived: true });
        assert_eq!(there.parts, vec![(ARRIVED, "|".repeat(30))]);
        assert!(there.shadow);
    }

    #[test]
    fn the_arrow_points_where_forward_goes() {
        // Controls the right way round: the train goes 90 degrees left of its yaw, so a player looking that way sees "up".
        assert_eq!(arrow_angle(0.0, -90.0, false, &NONE), 0.0);
        assert_eq!(arrow_angle(20.0, -90.0, false, &NONE), 0.0);
        assert_eq!(arrow_angle(180.0, -90.0, false, &NONE).abs(), 180.0);
        // Controls the other way round, looking the other way.
        assert_eq!(arrow_angle(180.0, -90.0, true, &NONE), 0.0);
        // Backwards, and steering.
        assert_eq!(arrow_angle(0.0, -90.0, false, &keys(&[BACK])).abs(), 180.0);
        assert_eq!(arrow_angle(0.0, -90.0, false, &keys(&[LEFT])), -45.0);
        assert_eq!(arrow_angle(0.0, -90.0, false, &keys(&[RIGHT])), 45.0);
        // The tip of an upright arrow is over its middle; a quarter turn puts it on the right.
        let tip = |angle| arrow(SIZE, angle)[2].0[0];
        assert!((tip(0.0)[0] - 320.0).abs() < 1e-4 && tip(0.0)[1] < 322.0);
        assert!(tip(90.0)[0] > 325.0 && (tip(90.0)[1] - 322.0).abs() < 1e-4);
    }

    #[test]
    fn levers_rise_with_the_driver_and_sink_as_they_stand() {
        let mut levers = Levers::default();
        assert_eq!(levers.at(1.0), [0.0; 3]);
        for _ in 0..60 {
            levers.held(-0.3, false, &keys(&[LEFT]));
        }
        let [equip, speed, steering] = levers.at(1.0);
        assert!((equip - 1.0).abs() < 1e-3 && (speed + 0.3).abs() < 1e-3 && (steering + 1.0).abs() < 1e-3);
        for _ in 0..60 {
            levers.released();
        }
        let after = levers.at(1.0);
        assert!(after[0] < 1e-3);
        assert_eq!([after[1], after[2]], [speed, steering]);
        // Standing controls: the speed lever leans back 25 degrees, the steering lever stands straight.
        let ops = lever_ops(Dir::South, [0.0; 3], true);
        assert!(matches!(ops[3], Op::RotateX(a) if a == -70.0));
        assert!(matches!(lever_ops(Dir::South, [0.0; 3], false)[3], Op::RotateX(a) if a == -45.0));
        assert_eq!(cover_turn(Dir::North), 360.0);
    }
}
