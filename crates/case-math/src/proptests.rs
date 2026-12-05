//! Property tests over random inputs: no refusal shows an upside-down range, and every value a
//! refusal suggests for its field is not refused for that field again (the other fields kept;
//! a later refusal may name another field).

use crate::field::{Field, FIELDS};
use crate::opening::{Opening, Shape, Wall, OPENING_FIELDS};
use crate::screw::Screw;
use crate::{CaseSpec, HoleKind};

/// A small, seeded generator (xorshift64*), so that a failure can be run again.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub(crate) fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A value from `lo` to `hi`, on the 0.01 step.
    pub(crate) fn hundredths(&mut self, lo: f64, hi: f64) -> f64 {
        let (a, b) = ((lo * 100.0 - 1e-6).ceil() as i64, (hi * 100.0 + 1e-6).floor() as i64);
        if b <= a {
            return a as f64 / 100.0;
        }
        (a + (self.next() % (b - a + 1) as u64) as i64) as f64 / 100.0
    }

    pub(crate) fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[(self.next() % items.len() as u64) as usize]
    }

    pub(crate) fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

/// A case near what people ask for, with now and then a value far off (after the review's
/// sampling: about one in three is accepted).
pub(crate) fn random_case(rng: &mut Rng) -> CaseSpec {
    let mut spec = CaseSpec { screw: rng.pick(&Screw::ALL), ..CaseSpec::default() };
    let set = |spec: &mut CaseSpec, key: &str, value: f64| {
        let field = FIELDS.iter().find(|f| f.key == key).expect("a field");
        *spec = spec.with(field, value);
    };
    let length = if rng.chance(90) { rng.hundredths(12.0, 160.0) } else { rng.hundredths(10.0, 400.0) };
    let width = rng.hundredths(12.0, length.min(120.0));
    set(&mut spec, "board_length", length);
    set(&mut spec, "board_width", width);
    for (board, spacing, offset) in
        [(length, "hole_spacing_along", "hole_offset_along"), (width, "hole_spacing_across", "hole_offset_across")]
    {
        let first = match rng.next() % 3 {
            0 => rng.hundredths(1.0, 4.0),
            1 => rng.hundredths(1.0, 10.0),
            _ => rng.hundredths(1.0, board / 2.0),
        };
        let far = if rng.chance(50) { rng.hundredths(1.0, 4.0) } else { rng.hundredths(1.0, 10.0) };
        set(&mut spec, offset, first);
        set(&mut spec, spacing, (board - first - far).max(8.0));
    }
    let mut one = |rng: &mut Rng, key: &str, usual: f64, near: (f64, f64), far: (f64, f64)| {
        let value = match rng.next() % 3 {
            0 => usual,
            1 => rng.hundredths(near.0, near.1),
            _ => rng.hundredths(far.0, far.1),
        };
        set(&mut spec, key, value);
    };
    one(rng, "board_thickness", 1.6, (0.4, 5.0), (0.4, 5.0));
    one(rng, "standoff_height", 5.0, (1.0, 12.0), (1.0, 50.0));
    one(rng, "room_above", 16.0, (5.0, 30.0), (5.0, 80.0));
    one(rng, "clearance", 1.0, (0.2, 3.0), (0.2, 10.0));
    one(rng, "wall", 2.0, (1.7, 4.0), (1.7, 10.0));
    one(rng, "floor", 2.0, (0.8, 4.0), (0.8, 10.0));
    one(rng, "top", 2.0, (0.8, 4.0), (0.8, 10.0));
    one(rng, "joint_gap", 0.2, (0.1, 0.5), (0.1, 0.5));
    one(rng, "corner_radius", 3.0, (0.0, 15.0), (0.1, 30.0));
    // the holes: the pattern, a list of up to eight near the edges or anywhere, or none; now
    // and then holes under 2 mm (locating pins)
    if rng.chance(30) {
        set(&mut spec, "hole_diameter", rng.hundredths(1.0, 6.0));
    }
    match rng.next() % 10 {
        0..=4 => {}
        5..=7 => {
            let count = (rng.next() % 9) as usize;
            let mut points = Vec::new();
            for _ in 0..count {
                let near = |rng: &mut Rng, side: f64| {
                    if rng.chance(60) {
                        let d = rng.hundredths(1.0, 6.0);
                        if rng.chance(50) { d } else { side - d }
                    } else {
                        rng.hundredths(1.0, side)
                    }
                };
                points.push((near(rng, length), near(rng, width)));
            }
            spec = spec.with_holes(&points);
        }
        _ => spec.kind = HoleKind::None,
    }
    spec
}

/// A random case with, half the time, a board of the catalogue, and any headers and add-on
/// (offered or not), its spacing and height usual, near or far off.
pub(crate) fn with_catalogue(rng: &mut Rng, spec: CaseSpec) -> CaseSpec {
    use crate::catalogue::{Addon, Pins, BOARDS};
    let board = if rng.chance(50) { Some(&BOARDS[(rng.next() % BOARDS.len() as u64) as usize]) } else { None };
    let mut spec = CaseSpec { board, pins: rng.pick(&Pins::ALL), addon: rng.pick(&Addon::ALL), ..spec };
    if let Some(b) = board {
        if rng.chance(70) {
            spec.screw = b.screw();
        }
    }
    let spacing = match rng.next() % 3 {
        0 => spec.addon.spacing(),
        1 => rng.hundredths(0.0, 20.0),
        _ => rng.hundredths(0.0, 100.0),
    };
    let height = match rng.next() % 3 {
        0 => spec.addon.parts(),
        1 => rng.hundredths(0.0, 30.0),
        _ => rng.hundredths(0.0, 200.0),
    };
    spec.with(&crate::field::ADDON_SPACING, spacing).with(&crate::field::ADDON_HEIGHT, height)
}

/// The numbers in a text, in order ("1e308" read too).
fn numbers(text: &str) -> Vec<f64> {
    let mut found = Vec::new();
    let mut word = String::new();
    for ch in text.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_digit() || ch == '.' || ch == '-' || ch == 'e' && !word.is_empty() {
            word.push(ch);
        } else {
            if let Ok(value) = word.trim_end_matches('.').parse::<f64>() {
                found.push(value);
            }
            word.clear();
        }
    }
    found
}

/// The ranges a refusal's suggestion names: each `A to B mm` and each single `A mm`, with
/// `0, or` read as the single value 0. None for a suggestion that needs another field to change
/// as well (`..., with a ...`).
pub(crate) fn suggested(message: &str) -> Option<Vec<(f64, f64)>> {
    let (_, suggestion) = message.rsplit_once(": use ")?;
    let suggestion = suggestion.trim_end_matches('.');
    if suggestion.contains(", with a") {
        return None;
    }
    // the part about this field only (not ", or a clearance of at least ...")
    let own = suggestion.split(", or a ").next().unwrap_or(suggestion);
    let mut ranges = Vec::new();
    for part in own.split(", or ").filter(|part| !["Room above", "lower edge", "clearance"].iter().any(|other| part.contains(other))) {
        let found = numbers(part);
        match found.as_slice() {
            [a, b] if part.contains(" to ") => ranges.push((*a, *b)),
            [a] => ranges.push((*a, *a)),
            _ => {}
        }
    }
    Some(ranges)
}

/// Every `A to B` in a text: none upside down.
pub(crate) fn upside_down(message: &str) -> Option<String> {
    let words: Vec<&str> = message.split(' ').collect();
    for i in 1..words.len().saturating_sub(1) {
        if words[i] == "to" {
            let (a, b) = (numbers(words[i - 1]), numbers(words[i + 1]));
            if let (Some(a), Some(b)) = (a.first(), b.first()) {
                if a > b {
                    return Some(format!("{a} to {b}"));
                }
            }
        }
    }
    None
}

/// Values to try from each range: both ends and a few between.
pub(crate) fn tries(rng: &mut Rng, ranges: &[(f64, f64)]) -> Vec<f64> {
    let mut values = Vec::new();
    for &(lo, hi) in ranges {
        values.extend([lo, hi]);
        for _ in 0..3 {
            values.push(rng.hundredths(lo, hi));
        }
    }
    values
}

pub(crate) fn field(key: &str) -> Option<&'static Field> {
    FIELDS.iter().find(|f| f.key == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_are_read() {
        assert_eq!(suggested("Wall 0.3 mm is too small: use 1.7 to 10 mm."), Some(vec![(1.7, 10.0)]));
        assert_eq!(
            suggested("Outside corner radius 9 mm is too large ...: use 0, or 0.1 to 5.91 mm, or a clearance of at least 1.37 mm."),
            Some(vec![(0.0, 0.0), (0.1, 5.91)])
        );
        assert_eq!(suggested("X 9 mm is wrong: use 4.5 mm."), Some(vec![(4.5, 4.5)]));
        assert_eq!(suggested("X: use -10000 to 10000 mm."), Some(vec![(-10000.0, 10000.0)]));
        assert_eq!(
            suggested("F 30 mm is too large ...: use 2 to 9 mm, with a hole spacing ... (first hole and spacing together 76 to 83 mm)."),
            None
        );
        assert_eq!(upside_down("use 1.45 to 1 mm."), Some("1.45 to 1".into()));
        assert_eq!(upside_down("use 1 to 1.45 mm."), None);
    }

    /// The review found 2.9% of 30,000 random cases refused with an upside-down range, and
    /// suggestions refused again for the reach rule. Every case refusal over 30,000 random
    /// cases: no range upside down, and every value suggested for the refused field is not
    /// refused for that field again.
    #[test]
    fn every_value_a_case_refusal_suggests_is_accepted_for_its_field() {
        let mut rng = Rng::new(20261205);
        let (mut refusals, mut checked) = (0, 0);
        for _ in 0..30_000 {
            let spec = random_case(&mut rng);
            let Err(refusal) = spec.settled() else { continue };
            refusals += 1;
            assert_eq!(upside_down(&refusal.message), None, "{}", refusal.message);
            let Some(ranges) = suggested(&refusal.message) else { continue };
            if refusal.field == crate::field::HOLE_LIST_KEY {
                // "Hole 3 along 70 mm is too large ...: use 1.95 to 66.63 mm."
                let words: Vec<&str> = refusal.message.split(' ').collect();
                let (Some(n), Some(axis)) = (words.get(1).and_then(|w| w.parse::<usize>().ok()), words.get(2)) else { continue };
                if !["along", "across"].contains(axis) {
                    continue;
                }
                let start = format!("Hole {n} {axis} ");
                for value in tries(&mut rng, &ranges) {
                    checked += 1;
                    let mut points = spec.list.points().to_vec();
                    if *axis == "along" { points[n - 1].0 = value } else { points[n - 1].1 = value }
                    if let Err(again) = spec.with_holes(&points).settled() {
                        assert!(!again.message.starts_with(&start), "{}\n  {value} gives: {}", refusal.message, again.message);
                    }
                }
                continue;
            }
            let refused = field(refusal.field).expect("a case refusal names a field");
            for value in tries(&mut rng, &ranges) {
                checked += 1;
                if let Err(again) = spec.with(refused, value).settled() {
                    assert_ne!(again.field, refusal.field, "{}\n  {value} gives: {}\n  case: {spec:?}", refusal.message, again.message);
                }
            }
            // the clearance a radius refusal offers
            if let Some((_, rest)) = refusal.message.split_once("or a clearance of at least ") {
                let value = numbers(rest)[0];
                let clearance = field("clearance").unwrap();
                if let Err(again) = spec.with(clearance, value).settled() {
                    assert_ne!(again.field, "clearance", "{}\n  {value} gives: {}", refusal.message, again.message);
                }
            }
        }
        assert!(refusals > 10_000 && checked > 50_000, "{refusals} refusals, {checked} values");
    }

    /// The property above with boards of the catalogue, headers and add-ons: every value a
    /// refusal suggests is not refused for its field again, every header or add-on a refusal
    /// names is taken, and a far-out add-on spacing or height is told a range that is taken.
    #[test]
    fn every_suggestion_is_accepted_with_boards_headers_and_add_ons() {
        use crate::catalogue::{Addon, Pins};
        let mut rng = Rng::new(6122026);
        let (mut refusals, mut checked, mut named, mut taken) = (0, 0, 0, 0);
        for _ in 0..20_000 {
            let base = random_case(&mut rng);
            let spec = with_catalogue(&mut rng, base);
            let refusal = match spec.settled() {
                Ok(settled) => {
                    taken += 1;
                    // far-out add-on values
                    for f in [&crate::field::ADDON_SPACING, &crate::field::ADDON_HEIGHT] {
                        for far in [f.min - 1000.0, f.max + 1000.0] {
                            let refusal = spec.with(f, far).settled().expect_err("far out of range");
                            assert_eq!(refusal.field, f.key, "{far}: {}", refusal.message);
                            for value in tries(&mut rng, &suggested(&refusal.message).expect("a range")) {
                                checked += 1;
                                if let Err(again) = spec.with(f, value).settled() {
                                    assert_ne!(again.field, f.key, "{}\n  {value} gives: {}", refusal.message, again.message);
                                }
                            }
                        }
                    }
                    let _ = settled;
                    continue;
                }
                Err(refusal) => refusal,
            };
            refusals += 1;
            assert_eq!(upside_down(&refusal.message), None, "{}", refusal.message);
            if refusal.field == Pins::KEY || refusal.field == Addon::KEY {
                let (_, list) = refusal.message.rsplit_once(": use ").expect("what to use");
                let pins = refusal.field == Pins::KEY;
                // headers as "none or up", add-ons as "none, fan or heatsink" (a name with "or")
                for name in list.trim_end_matches('.').split(", ").flat_map(|n| if pins { n.split(" or ").collect::<Vec<_>>() } else { vec![n] }) {
                    named += 1;
                    let again = if refusal.field == Pins::KEY {
                        CaseSpec { pins: Pins::from_name(name).expect(name), ..spec }.settled()
                    } else {
                        CaseSpec { addon: Addon::from_name(name).expect(name), ..spec }.settled()
                    };
                    if let Err(again) = again {
                        assert_ne!(again.field, refusal.field, "{}\n  {name} gives: {}", refusal.message, again.message);
                    }
                }
                continue;
            }
            let Some(ranges) = suggested(&refusal.message) else { continue };
            let Some(refused) = field(refusal.field) else { continue };
            for value in tries(&mut rng, &ranges) {
                checked += 1;
                if let Err(again) = spec.with(refused, value).settled() {
                    assert_ne!(again.field, refusal.field, "{}\n  {value} gives: {}\n  case: {spec:?}", refusal.message, again.message);
                }
            }
        }
        assert!(refusals > 3_000 && named > 500 && taken > 1_500 && checked > 20_000, "{refusals} refusals, {named} names, {taken} taken, {checked} values");
    }

    /// The review (N1): a value far outside a field's own range was told that range, though the
    /// other fields narrowed it. For cases the rules take, each field set far below and far
    /// above its range: refused for that field, and every value suggested is not refused for
    /// it again.
    #[test]
    fn a_far_out_value_of_any_field_is_told_the_range_the_other_fields_leave() {
        let mut rng = Rng::new(5122026);
        let (mut cases, mut checked) = (0, 0);
        while cases < 5_000 {
            let Ok(spec) = random_case(&mut rng).settled() else { continue };
            cases += 1;
            for f in &FIELDS {
                for far in [f.min - 1000.0, f.max + 1000.0] {
                    let refusal = spec.with(f, far).settled().expect_err("far out of range");
                    assert_eq!(refusal.field, f.key, "{far}: {}", refusal.message);
                    assert_eq!(upside_down(&refusal.message), None, "{}", refusal.message);
                    let ranges = suggested(&refusal.message).expect("a range");
                    for value in tries(&mut rng, &ranges) {
                        checked += 1;
                        if let Err(again) = spec.with(f, value).settled() {
                            assert_ne!(again.field, f.key, "{}\n  {value} gives: {}\n  case: {:?} {:?} {:?}", refusal.message, again.message, spec.values, spec.kind, spec.list);
                        }
                    }
                }
            }
        }
        assert!(checked > 100_000, "{checked} values");
    }

    /// Every case the rules take is laid out without openings: the cover held by two columns
    /// half the board's length apart, the board by two screws or by pressers and ledges.
    #[test]
    fn every_case_taken_is_held() {
        let mut rng = Rng::new(4122026);
        let mut kinds = [0; 3];
        let mut cases = 0;
        while cases < 20_000 {
            let Ok(spec) = random_case(&mut rng).settled() else { continue };
            cases += 1;
            let laid = match spec.arranged(&[]) {
                Ok(laid) => laid,
                Err(refusal) => {
                    // only a list whose holes take every corner may leave none for a column
                    assert_eq!(refusal.field, "hole_list", "{}\n  case: {spec:?}", refusal.message);
                    continue;
                }
            };
            kinds[HoleKind::ALL.iter().position(|k| *k == spec.kind).unwrap()] += 1;
            assert!(laid.cover_held(), "{spec:?}");
            assert!(laid.board_screws() >= 2 || laid.supports().len() >= 2, "{spec:?}");
            assert!(laid.base_volume() > 0.0 && laid.cover_volume() > 0.0);
        }
        assert!(kinds.iter().all(|k| *k > 1_000), "{kinds:?}");
    }

    /// A random opening on a random wall, near where connectors are.
    fn random_opening(rng: &mut Rng, spec: &CaseSpec, number: u32) -> Option<Opening> {
        let wall = rng.pick(&Wall::ALL);
        let shape = rng.pick(&Shape::ALL);
        let span = if matches!(wall, Wall::Left | Wall::Right) { spec.board_width() } else { spec.board_length() };
        let width = if rng.chance(70) { rng.hundredths(1.0, 20.0) } else { rng.hundredths(1.0, span + 5.0) };
        let tall = if rng.chance(70) { 12.0 } else { spec.room_above() + 2.0 };
        let height = rng.hundredths(1.0, tall);
        let opening = Opening {
            number,
            wall,
            shape,
            width,
            height,
            position: rng.hundredths(-5.0, span + 5.0),
            across: rng.hundredths(-5.0, spec.board_width() + 5.0),
            above: rng.hundredths(-(spec.board_thickness() + spec.standoff_height()) - 1.0, spec.room_above()),
            rounding: rng.hundredths(0.0, 3.0),
        };
        opening.settled().ok()
    }

    fn set(o: &Opening, key: &str, value: f64) -> Opening {
        let mut o = *o;
        match key {
            "width" => o.width = value,
            "height" => o.height = value,
            "position" => o.position = value,
            "across" => o.across = value,
            "above" => o.above = value,
            _ => o.rounding = value,
        }
        o
    }

    /// The review found opening ranges rounded outwards and ranges that ignored blocks and
    /// webs, so that the value suggested was refused again. Every opening refusal over random
    /// cases with one to three openings: no range upside down, and every value suggested for
    /// the refused opening's field is not refused again for that field of that opening.
    #[test]
    fn every_value_an_opening_refusal_suggests_is_accepted_for_its_field() {
        let mut rng = Rng::new(5122026);
        let (mut refusals, mut checked, mut rooms) = (0, 0, 0);
        let mut cases = 0;
        while cases < 6_000 {
            let Ok(spec) = random_case(&mut rng).settled() else { continue };
            cases += 1;
            let count = 1 + rng.next() % 3;
            let openings: Vec<Opening> = (1..=count as u32).filter_map(|n| random_opening(&mut rng, &spec, n)).collect();
            let Err(refusal) = spec.layout(&openings) else { continue };
            refusals += 1;
            assert_eq!(upside_down(&refusal.message), None, "{}", refusal.message);
            // a larger Room above the board, when offered, lets the openings be cut (N1b)
            if let Some((_, rest)) = refusal.message.split_once("a Room above the board of at least ") {
                let room = numbers(rest)[0];
                let bigger = spec.with(field("room_above").unwrap(), room);
                rooms += 1;
                assert!(bigger.settled().and_then(|b| b.layout(&openings)).is_ok(), "{}\n  case: {spec:?}\n  openings: {openings:?}", refusal.message);
            }
            let Some(ranges) = suggested(&refusal.message) else { continue };
            // the opening it is about: the message starts with its label
            let Some(at) = openings.iter().position(|o| {
                refusal.message.starts_with(&format!("{} ", o.label())) || refusal.message.starts_with(&format!("{}:", o.label()))
            }) else {
                continue;
            };
            if !OPENING_FIELDS.iter().any(|f| f.key == refusal.field) {
                continue;
            }
            let label = openings[at].label();
            for value in tries(&mut rng, &ranges) {
                checked += 1;
                let mut changed = openings.clone();
                let settled = set(&openings[at], refusal.field, value).settled();
                let one = match settled {
                    Ok(one) => one,
                    Err(again) => {
                        assert_ne!(again.field, refusal.field, "{}\n  {value} gives: {}", refusal.message, again.message);
                        continue;
                    }
                };
                changed[at] = one;
                if let Err(again) = spec.layout(&changed) {
                    let same = again.field == refusal.field && again.message.starts_with(&label);
                    assert!(!same, "{}\n  {value} gives: {}\n  case: {spec:?}\n  openings: {openings:?}", refusal.message, again.message);
                }
            }
        }
        assert!(refusals > 1_000 && checked > 3_000 && rooms > 50, "{refusals} refusals, {checked} values, {rooms} rooms");
    }
}
