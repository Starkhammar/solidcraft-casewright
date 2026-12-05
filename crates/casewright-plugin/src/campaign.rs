//! Random cases with openings for a headless build campaign (`tools/campaign.py`): the three
//! kinds of holes in turn (the rectangular pattern, a list of none to eight holes, some under
//! 2 mm, and a board without holes), each case accepted with three to ten openings that its rules accept, two in five of them pushed to an
//! end of the range a refusal gave. `CAMPAIGN_OUT=file CAMPAIGN_N=100 CAMPAIGN_SEED=1 cargo test
//! -p casewright-plugin campaign -- --ignored` writes them.

use crate::params::{case_params, opening_json};
use case_math::field::FIELDS;
use case_math::opening::{Opening, Shape, Wall};
use case_math::{CaseSpec, HoleKind, Screw};
use serde_json::{json, Value};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn between(&mut self, lo: f64, hi: f64) -> f64 {
        let (a, b) = ((lo * 100.0).ceil() as i64, (hi * 100.0).floor() as i64);
        if b <= a {
            return a as f64 / 100.0;
        }
        (a + (self.next() % (b - a + 1) as u64) as i64) as f64 / 100.0
    }
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

fn case(rng: &mut Rng, kind: HoleKind) -> CaseSpec {
    loop {
        let screw = [Screw::M2, Screw::M2_5, Screw::M3][(rng.next() % 3) as usize];
        let mut spec = CaseSpec { screw, ..CaseSpec::default() };
        let mut set = |key: &str, value: f64| {
            let field = FIELDS.iter().find(|f| f.key == key).unwrap();
            spec = spec.with(field, value);
        };
        let length = rng.between(10.0, 120.0);
        let width = rng.between(10.0, 90.0);
        set("board_length", length);
        set("board_width", width);
        let (oa, oc) = (rng.between(2.0, 9.0), rng.between(2.0, 9.0));
        set("hole_offset_along", oa);
        set("hole_offset_across", oc);
        set("hole_spacing_along", length - oa - rng.between(2.0, 9.0));
        set("hole_spacing_across", width - oc - rng.between(2.0, 9.0));
        set("standoff_height", rng.between(3.0, 10.0));
        set("room_above", rng.between(8.0, 30.0));
        // now and then a large clearance (round small boards on pins too: the review of
        // 2026-12-05, F3b)
        set("clearance", if rng.chance(15) { rng.between(3.0, 10.0) } else { rng.between(0.5, 3.0) });
        set("wall", rng.between(1.8, 4.0));
        set("floor", rng.between(1.4, 3.0));
        set("top", rng.between(1.2, 3.0));
        set("corner_radius", if rng.chance(30) { 0.0 } else { rng.between(1.0, 8.0) });
        set("pos_x", rng.between(-60.0, 60.0));
        set("pos_y", rng.between(-60.0, 60.0));
        // extra room per side and above, now and then (Task 9)
        for key in ["extra_front", "extra_back", "extra_left", "extra_right", "extra_above"] {
            if rng.chance(15) {
                set(key, rng.between(0.0, 25.0));
            }
        }
        match kind {
            HoleKind::Pattern => {}
            HoleKind::List => {
                if rng.chance(25) {
                    set("hole_diameter", rng.between(1.2, 1.99));
                }
                let count = (rng.next() % 9) as usize;
                let mut points = Vec::new();
                for _ in 0..count {
                    let mut near = |side: f64| {
                        if rng.chance(60) {
                            let d = rng.between(2.0, 8.0);
                            if rng.chance(50) { d } else { side - d }
                        } else {
                            rng.between(2.0, side - 2.0)
                        }
                    };
                    let x = near(length);
                    let y = near(width);
                    points.push((x, y));
                }
                spec = spec.with_holes(&points);
            }
            HoleKind::None => {
                spec.kind = HoleKind::None;
                // now and then no board at all: an inside size only
                spec.no_board = rng.chance(30);
            }
        }
        if let Ok(spec) = spec.settled() {
            if let Ok(arranged) = spec.arranged(&[]) {
                // vents where the case has room for them, now and then
                let offered = arranged.vents_offered(&[]);
                if !offered.is_empty() && rng.chance(35) {
                    return CaseSpec { vents: Some(offered[(rng.next() % offered.len() as u64) as usize]), ..spec };
                }
                return spec;
            }
        }
    }
}

fn opening(rng: &mut Rng, spec: &CaseSpec, number: u32) -> Opening {
    let wall = Wall::ALL[(rng.next() % 5) as usize];
    let shape = Shape::ALL[(rng.next() % 4) as usize];
    let span = if matches!(wall, Wall::Left | Wall::Right) { spec.board_width() } else { spec.board_length() };
    let tall = if rng.chance(60) { 8.0 } else { spec.room_above() };
    Opening {
        number,
        wall,
        shape,
        width: rng.between(1.0, (span / 2.0).min(30.0)),
        height: rng.between(1.0, tall),
        position: rng.between(0.0, span),
        across: rng.between(0.0, spec.board_width()),
        above: rng.between(-(spec.board_thickness() + spec.standoff_height()), spec.room_above() / 2.0),
        rounding: rng.between(0.0, 3.0),
    }
}

/// An end of the first range a refusal of the position gives, if there is one.
fn an_end(message: &str, low: bool) -> Option<f64> {
    let (_, range) = message.rsplit_once(": use ")?;
    let numbers: Vec<f64> =
        range.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).filter_map(|w| w.trim_end_matches('.').parse().ok()).collect();
    if low {
        numbers.first().copied()
    } else {
        numbers.get(1).copied()
    }
}

#[test]
#[ignore]
fn campaign() {
    let out = std::env::var("CAMPAIGN_OUT").expect("CAMPAIGN_OUT");
    let n: usize = std::env::var("CAMPAIGN_N").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let seed: u64 = std::env::var("CAMPAIGN_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut cases: Vec<Value> = Vec::new();
    while cases.len() < n {
        // as Create Case stores it: its growth for corner columns kept from then on
        let spec = case(&mut rng, HoleKind::ALL[cases.len() % 3]);
        let Ok((laid, _)) = spec.layout(&[]) else { continue };
        let spec = CaseSpec { grow_at: laid.growth_kept().grow_at, ..spec };
        let want = 3 + rng.next() % 8;
        let mut openings: Vec<Opening> = Vec::new();
        for _ in 0..60 {
            if openings.len() as u64 >= want {
                break;
            }
            let number = openings.len() as u32 + 1;
            let Ok(mut o) = opening(&mut rng, &spec, number).settled() else { continue };
            if rng.chance(40) {
                // pushed off the wall, then to the end of the range the refusal gives
                let low = rng.chance(50);
                let far = Opening { position: if low { -10.0 } else { 410.0 }, ..o };
                let mut with = openings.clone();
                with.push(far);
                if let Err(refusal) = spec.layout(&with) {
                    if let Some(end) = an_end(&refusal.message, low) {
                        o.position = end;
                    }
                }
            }
            let mut with = openings.clone();
            with.push(o);
            if spec.layout(&with).is_ok() {
                openings = with;
            }
        }
        if !openings.is_empty() {
            let mut params: Vec<Value> = openings.iter().map(opening_json).collect();
            for p in &mut params {
                p.as_object_mut().unwrap().remove("number");
            }
            // Create Case's fields only: Grow at is Edit Case's
            let mut given = case_params(&spec);
            given.as_object_mut().unwrap().remove(case_math::layout::GROW_KEY);
            cases.push(json!({"case": given, "openings": params}));
        }
    }
    std::fs::write(out, serde_json::to_string_pretty(&cases).unwrap()).unwrap();
}

/// Boards of the catalogue with random headers and add-ons among those the dialog offers,
/// random walls, clearance, corners and place, and none to three openings more (the board's
/// own come with Create Case). `CAMPAIGN_OUT=file CAMPAIGN_N=100 CAMPAIGN_SEED=1 cargo test -p
/// casewright-plugin catalogue_campaign -- --ignored` writes them; each case's `case` holds
/// only what Create Case is given, the board by its choice text.
#[test]
#[ignore]
fn catalogue_campaign() {
    use case_math::catalogue::BOARDS;
    let out = std::env::var("CAMPAIGN_OUT").expect("CAMPAIGN_OUT");
    let n: usize = std::env::var("CAMPAIGN_N").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let seed: u64 = std::env::var("CAMPAIGN_SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut cases: Vec<Value> = Vec::new();
    let pick = |rng: &mut Rng, reply: &Value, key: &str, all: &[&str]| -> String {
        let offered: Vec<String> = match reply[key]["choices"].as_array() {
            Some(c) => c.iter().map(|v| v.as_str().unwrap().to_string()).collect(),
            None => all.iter().map(|s| s.to_string()).collect(),
        };
        offered[(rng.next() % offered.len() as u64) as usize].clone()
    };
    while cases.len() < n {
        let board = &BOARDS[(rng.next() % BOARDS.len() as u64) as usize];
        let mut given = json!({"board": board.choice()});
        let reply = crate::dialog::update_fields("create", &given, &Value::Null);
        given["headers"] = json!(pick(&mut rng, &reply, "headers", &["none", "up", "down"]));
        let reply = crate::dialog::update_fields("create", &given, &Value::Null);
        let addons: Vec<&str> = case_math::catalogue::Addon::ALL.iter().map(|a| a.name()).collect();
        let addon = pick(&mut rng, &reply, "addon", &addons);
        given["addon"] = json!(addon);
        let chosen = case_math::catalogue::Addon::from_name(&addon).unwrap();
        if chosen.stacked() {
            given["addon_spacing"] = json!(rng.between(chosen.least_spacing(), chosen.least_spacing() + 8.0));
        }
        if chosen != case_math::catalogue::Addon::None {
            given["addon_height"] = json!(rng.between(0.0, 25.0));
        }
        if let Some(screws) = reply["board_screw"]["choices"].as_array() {
            given["board_screw"] = screws[(rng.next() % screws.len() as u64) as usize].clone();
        }
        for (key, lo, hi) in [("wall", 1.8, 4.0), ("clearance", 0.5, 3.0), ("floor", 1.4, 3.0), ("top", 1.2, 3.0), ("pos_x", -60.0, 60.0), ("pos_y", -60.0, 60.0), ("extra_front", 0.0, 20.0), ("extra_back", 0.0, 20.0), ("extra_left", 0.0, 20.0), ("extra_right", 0.0, 20.0), ("extra_above", 0.0, 15.0)] {
            if rng.chance(if key.starts_with("extra") { 15 } else { 60 }) {
                given[key] = json!(rng.between(lo, hi));
            }
        }
        if rng.chance(50) {
            given["corner_radius"] = json!(if rng.chance(30) { 0.0 } else { rng.between(1.0, 8.0) });
        }
        if rng.chance(30) {
            given["standoff_height"] = json!(rng.between(3.0, 12.0));
        }
        if rng.chance(30) {
            given["room_above"] = json!(rng.between(8.0, 40.0));
        }
        let Ok(asked) = crate::params::read_case(&given) else { continue };
        let Ok(spec) = asked.settled() else { continue };
        let mut openings = board.openings(spec.board_thickness());
        let Ok((laid, _)) = spec.layout(&openings) else { continue };
        let mut spec = laid.growth_kept();
        let offered = laid.vents_offered(&openings);
        if !offered.is_empty() && rng.chance(35) {
            let place = offered[(rng.next() % offered.len() as u64) as usize];
            // as Create Case does: the growth decided with the vents (decided without them, a
            // wall the vents then moved it to was taken for openings, the ninth review)
            let Ok((with_vents, _)) = CaseSpec { vents: Some(place), ..asked.settled().expect("settled above") }.layout(&openings) else { continue };
            spec = with_vents.growth_kept();
            given["vents"] = json!(place.name());
        }
        let mut extra = Vec::new();
        let want = rng.next() % 4;
        for _ in 0..30 {
            if extra.len() as u64 >= want {
                break;
            }
            let Ok(o) = opening(&mut rng, &spec, openings.len() as u32 + 1).settled() else { continue };
            let mut with = openings.clone();
            with.push(o);
            if spec.layout(&with).is_ok() {
                openings = with;
                let mut p = opening_json(&o);
                p.as_object_mut().unwrap().remove("number");
                extra.push(p);
            }
        }
        cases.push(json!({"case": given, "openings": extra}));
    }
    std::fs::write(out, serde_json::to_string_pretty(&cases).unwrap()).unwrap();
}
