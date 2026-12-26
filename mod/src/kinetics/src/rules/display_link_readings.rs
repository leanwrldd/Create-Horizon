//! What the Display Link's larger sources make of their block (`BoilerDisplaySource`, `AccumulatedItemCountDisplaySource`,
//! `ItemThroughputDisplaySource`, `EnchantPowerDisplaySource`): the boiler's four rows, what passed a tunnel, and the best
//! level an enchanting table offers.
//!
//! The boiler's bars are coloured with the game's own `§` codes on a sign or in a book, where Create sends styled text.

use super::goggles_blocks::levels;
use super::steam_engine::{Boiler, MAX_LEVEL};

// --- the boiler ------------------------------------------------------------------------------------

/// `labelWidth`: the longest of the three labels.
const LABEL_WIDTH: usize = 5;
/// `BoilerDisplaySource.notEnoughSpace*`.
pub const NOT_ENOUGH_SPACE: [&str; 2] = ["Not enough space ", "for Boiler Status"];

/// `BoilerData.getHeatLevelTextComponent`.
fn level_text(boiler: &Boiler, size: i32) -> String {
    let l = levels(boiler, size);
    let level = boiler.active_heat.min(l.for_water.min(l.for_size));
    if boiler.is_passive(size) {
        "Passive".to_owned()
    } else if level == 0 {
        "Idle".to_owned()
    } else if level == MAX_LEVEL {
        "Max".to_owned()
    } else {
        format!("Lvl {level}")
    }
}

/// The three measures, in the order they are shown: name, dots that line the bars up on a sign, level.
fn measures(boiler: &Boiler, size: i32) -> [(&'static str, &'static str, i32); 3] {
    let l = levels(boiler, size);
    [
        ("Size", "....... ", l.for_size),
        ("Water", "... ", l.for_water),
        ("Heat", "...... ", if boiler.passive_heat { 1 } else { boiler.active_heat }),
    ]
}

/// `BoilerData.barComponent`, with the colours of the goggles' tooltip.
fn bars(level: i32, min: i32, max: i32) -> String {
    let run = |colour: char, count: i32| {
        if count > 0 { format!("\u{a7}{colour}{}", "|".repeat(count as usize)) } else { String::new() }
    };
    [
        run('2', min - 1),
        run('a', i32::from(min > 0)),
        run('2', level - min),
        run('4', max - level),
        run('8', (MAX_LEVEL - max).min((max / 5 + 1) * 5 - max)),
    ]
    .concat()
}

/// `BoilerDisplaySource.provideText`: four rows for a sign, one page for a book, or that there is too little room.
pub fn boiler_text(boiler: &Boiler, size: i32, rows: usize, book: bool) -> Vec<String> {
    if rows < 2 {
        return vec![NOT_ENOUGH_SPACE.concat()];
    }
    if rows < 4 {
        return NOT_ENOUGH_SPACE.map(|s| s.trim_end().to_owned()).to_vec();
    }
    let l = levels(boiler, size);
    let mut out = vec![format!("Boiler: {}", level_text(boiler, size))];
    out.extend(measures(boiler, size).map(|(name, dots, level)| format!("{name}{dots}{}", bars(level, l.min, l.max))));
    if book { vec![out.join("\n\u{a7}r")] } else { out }
}

/// Whether a board of `rows` lines of `columns` characters holds the boiler's rows (`provideFlapDisplayText`).
pub fn boiler_fits(boiler: &Boiler, size: i32, rows: usize, columns: usize, wide: f32) -> bool {
    rows >= 4 && columns as f32 >= 6.0 + levels(boiler, size).max.max(0) as f32 * wide
}

/// `BoilerDisplaySource.provideFlapDisplayText`: the label and the blocks of each row (`blockComponent`), the labels right-aligned.
pub fn boiler_rows(boiler: &Boiler, size: i32, fits: bool) -> Vec<Vec<String>> {
    if !fits {
        return NOT_ENOUGH_SPACE.map(|s| vec![s.trim_end().to_owned()]).to_vec();
    }
    let l = levels(boiler, size);
    let run = |c: char, n: i32| c.to_string().repeat(n.max(0) as usize);
    let mut out = vec![vec![format!("Boiler Status: {}", level_text(boiler, size))]];
    out.extend(measures(boiler, size).map(|(name, _, level)| {
        let blocks = [run('\u{2588}', l.min), run('\u{2592}', level - l.min), run('\u{2591}', l.max - level)].concat();
        vec![format!("{name:>LABEL_WIDTH$}"), blocks]
    }));
    out
}

/// The width of a boiler row's label section, in characters.
pub const BOILER_LABEL: usize = LABEL_WIDTH;

// --- what passed a tunnel ----------------------------------------------------------------------------

/// `ItemThroughputDisplaySource.POOL_SIZE`.
const POOL: usize = 10;

/// What a link on a tunnel remembers of the items that passed (`Collected`, and the throughput's `LastReceived`,
/// `LastReceivedAmount`, `PrevRates`, `Index`, `Rate`, `Inactive`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Passed {
    pub total: i32,
    pub last: Option<i64>,
    pub last_amount: i32,
    /// Items a tick of the last ten stacks; below 0 while unknown.
    pub rates: Vec<f32>,
    pub index: i32,
    pub rate: Option<f32>,
    pub inactive: bool,
}

impl Passed {
    /// `AccumulatedItemCountDisplaySource.itemReceived`.
    pub fn count(&mut self, amount: i32) {
        self.total = self.total.saturating_add(amount);
    }

    /// `ItemThroughputDisplaySource.itemReceived`. False for the first stack, which only starts the clock. Two stacks in one
    /// tick count as a tick apart (Create divides by zero there).
    pub fn measure(&mut self, amount: i32, now: i64) -> bool {
        let Some(before) = self.last else {
            self.last = Some(now);
            return false;
        };
        if self.rates.len() != POOL {
            self.rates = vec![-1.0; POOL];
        }
        let index = self.index.rem_euclid(POOL as i32) as usize;
        self.rates[index] = (f64::from(amount) / (now - before).max(1) as f64) as f32;
        let known: Vec<f32> = self.rates.iter().copied().filter(|r| *r >= 0.0).collect();
        self.rate = (!known.is_empty()).then(|| known.iter().sum::<f32>() / known.len() as f32);
        self.inactive = false;
        self.last_amount = amount;
        self.last = Some(now);
        self.index = index as i32 + 1;
        true
    }

    /// `ItemThroughputDisplaySource.provideLine`: items a second, minute or hour (`interval` 0 to 2); 0 once nothing has come
    /// for twice the time it should have taken.
    pub fn throughput(&mut self, interval: i32, now: i64) -> f64 {
        if self.inactive {
            return 0.0;
        }
        let interval = 20.0 * 60f64.powi(interval.clamp(0, 2));
        let rate = f64::from(self.rate.unwrap_or(0.0)) * interval;
        // Create compares with the rate of the shown interval, so a slower interval waits less; the time between two stacks is
        // meant in ticks, so the rate a tick is used here.
        if let (Some(per_tick), Some(last)) = (self.rate.filter(|r| *r > 0.0), self.last)
            && (now - last) as f64 > f64::from(self.last_amount) / f64::from(per_tick) * 2.0
        {
            self.inactive = true;
        }
        rate
    }
}

// --- the enchanting table --------------------------------------------------------------------------------

/// `EnchantingTableBlock.BOOKSHELF_OFFSETS`: where a shelf counts, with the block between it and the table that must be free.
pub fn bookshelf_offsets() -> Vec<([i32; 3], [i32; 3])> {
    let mut out = Vec::new();
    for y in 0..=1 {
        for z in -2..=2i32 {
            for x in -2..=2i32 {
                if x.abs() == 2 || z.abs() == 2 {
                    out.push(([x, y, z], [x / 2, y, z / 2]));
                }
            }
        }
    }
    out
}

/// `EnchantmentHelper.getEnchantmentCost` for the third offer of a diamond pickaxe with `shelves` shelves: `a` is a random number below 8
/// and `b` one from 0 to the shelves counted (15 at most).
pub fn enchant_cost(shelves: i32, a: i32, b: i32) -> i32 {
    let power = shelves.clamp(0, 15);
    (a + 1 + (power >> 1) + b).max(power * 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boiler(heat: i32, water: f32) -> Boiler {
        Boiler { water_supply: water, active_heat: heat, passive_heat: false, engines: 1, whistles: 0 }
    }

    #[test]
    fn a_boiler_fills_a_sign_and_a_book_page() {
        // 4 levels of heat, 2 of water; 8 tank blocks hold 2 levels.
        let b = boiler(4, 20.0);
        let sign = boiler_text(&b, 8, 4, false);
        assert_eq!(sign[0], "Boiler: Lvl 2");
        assert_eq!(sign[1], "Size....... \u{a7}2|\u{a7}a|\u{a7}4||\u{a7}8|");
        assert_eq!(sign[3], "Heat...... \u{a7}2|\u{a7}a|\u{a7}2||\u{a7}8|");
        assert_eq!(boiler_text(&b, 8, 50, true).len(), 1);
        assert_eq!(boiler_text(&b, 8, 1, false), vec!["Not enough space for Boiler Status"]);
        assert_eq!(boiler_text(&b, 8, 2, false).len(), 2);
        assert_eq!(boiler_text(&boiler(0, 0.0), 8, 4, false)[0], "Boiler: Idle");
    }

    #[test]
    fn a_boiler_fills_four_board_rows() {
        let b = boiler(4, 20.0);
        let rows = boiler_rows(&b, 8, true);
        assert_eq!(rows[0], vec!["Boiler Status: Lvl 2"]);
        assert_eq!(rows[1], vec![" Size", "\u{2588}\u{2588}\u{2591}\u{2591}"]);
        assert_eq!(rows[2][0], "Water");
        assert_eq!(rows[3], vec![" Heat", "\u{2588}\u{2588}\u{2592}\u{2592}"]);
        assert_eq!(boiler_rows(&b, 8, false).len(), 2);
        assert!(boiler_fits(&b, 8, 4, 20, 9.0 / 7.0));
        assert!(!boiler_fits(&b, 8, 2, 20, 9.0 / 7.0));
        assert!(!boiler_fits(&b, 8, 4, 8, 9.0 / 7.0));
    }

    #[test]
    fn a_tunnel_counts_what_passes() {
        let mut p = Passed::default();
        p.count(16);
        p.count(4);
        assert_eq!(p.total, 20);
    }

    #[test]
    fn a_tunnel_measures_the_rate_and_forgets_it() {
        let mut p = Passed::default();
        assert!(!p.measure(16, 100));
        assert!(p.measure(16, 140));
        // 16 in 40 ticks: 8 a second, 480 a minute.
        assert!((p.throughput(0, 150) - 8.0).abs() < 1e-6);
        assert!((p.throughput(1, 150) - 480.0).abs() < 1e-3);
        assert!(p.measure(16, 160));
        assert!((p.rate.unwrap() - 0.6).abs() < 1e-6);
        // Twice the time a stack takes (53 ticks) and it stops.
        p.throughput(0, 200);
        assert!(!p.inactive);
        p.throughput(0, 220);
        assert_eq!(p.throughput(0, 221), 0.0);
        // A new stack starts it again.
        p.measure(16, 240);
        assert!(p.throughput(0, 241) > 0.0);
        assert!(p.measure(1, 240));
        assert!(p.rate.unwrap().is_finite());
    }

    #[test]
    fn an_enchanting_table_counts_fifteen_shelves() {
        assert_eq!(bookshelf_offsets().len(), 32);
        assert!(bookshelf_offsets().contains(&([2, 1, -1], [1, 1, 0])));
        assert_eq!(enchant_cost(0, 0, 0), 1);
        assert_eq!(enchant_cost(15, 0, 0), 30);
        assert_eq!(enchant_cost(40, 7, 15), 30);
    }
}
