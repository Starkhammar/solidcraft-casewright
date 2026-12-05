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
        let length = rng.between(30.0, 120.0);
        let width = rng.between(25.0, length.min(90.0));
        set("board_length", length);
        set("board_width", width);
        let (oa, oc) = (rng.between(2.0, 9.0), rng.between(2.0, 9.0));
        set("hole_offset_along", oa);
        set("hole_offset_across", oc);
        set("hole_spacing_along", length - oa - rng.between(2.0, 9.0));
        set("hole_spacing_across", width - oc - rng.between(2.0, 9.0));
        set("standoff_height", rng.between(3.0, 10.0));
        set("room_above", rng.between(8.0, 30.0));
        set("clearance", rng.between(0.5, 3.0));
        set("wall", rng.between(1.8, 4.0));
        set("floor", rng.between(1.4, 3.0));
        set("top", rng.between(1.2, 3.0));
        set("corner_radius", if rng.chance(30) { 0.0 } else { rng.between(1.0, 8.0) });
        set("pos_x", rng.between(-60.0, 60.0));
        set("pos_y", rng.between(-60.0, 60.0));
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
            HoleKind::None => spec.kind = HoleKind::None,
        }
        if let Ok(spec) = spec.settled() {
            if spec.arranged(&[]).is_ok() {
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
        let spec = case(&mut rng, HoleKind::ALL[cases.len() % 3]);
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
            cases.push(json!({"case": case_params(&spec), "openings": params}));
        }
    }
    std::fs::write(out, serde_json::to_string_pretty(&cases).unwrap()).unwrap();
}
