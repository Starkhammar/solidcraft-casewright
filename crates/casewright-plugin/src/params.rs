//! Reading Create Case's parameters as the dialog or a script sends them, and writing a case's
//! specification in the same form (which is how it is stored in the design).

use case_math::case::MOST_HOLES;
use case_math::catalogue::{Addon, Board, Pins, BOARD_KEY, BOARD_TITLE, CUSTOM, NO_BOARD};
use case_math::layout::{grow_choices, grow_from_name, grow_name, GROW_AUTOMATIC, GROW_KEY, GROW_TITLE};
use case_math::field::{not_an_object, not_offered, BOARD_SCREW_KEY, BOARD_SCREW_TITLE, HOLES_KEY, HOLES_TITLE, HOLE_LIST_KEY, HOLE_LIST_TITLE};
use case_math::opening::{Opening, Shape, Wall, ABOVE, ACROSS, HEIGHT, NO_VENTS, POSITION, ROUNDING, VENTS_KEY, VENTS_TITLE, WIDTH};
use case_math::{CaseSpec, HoleKind, HoleList, Refusal, Screw, FIELDS};
use serde_json::{json, Map, Value};

/// Parameters that are not an object of fields (a list, a text) are refused: read as "nothing
/// given" they would build the default case.
pub fn fields_of<'a>(raw: &'a Value, entry: &str) -> Result<&'a Map<String, Value>, Refusal> {
    raw.as_object().ok_or_else(|| not_an_object(entry))
}

/// The case asked for by Create Case: a field left out (or null) takes its default; a value
/// that is not a number is refused, naming the field as the dialog shows it. Keys the plugin
/// does not know are left alone.
pub fn read_case(raw: &Value) -> Result<CaseSpec, Refusal> {
    fields_of(raw, "Create Case")?;
    read_case_over(raw, &start_of(raw))
}

/// Create Case's parameters as a run brings them: as [`read_case`], but for "Custom (from
/// <board>)" a board field at Create Case's own default is read as not given
/// (`board_defaults_unset`). Not for a stored case, whose every value is its own.
pub fn read_create(raw: &Value) -> Result<CaseSpec, Refusal> {
    fields_of(raw, "Create Case")?;
    let start = start_of(raw);
    if start.from.is_none() {
        return read_case_over(raw, &start);
    }
    read_case_over(&board_defaults_unset(raw), &start)
}

/// The fields "Custom (from <board>)" starts from the board, and Create Case's own default of
/// each (the manifest's).
fn board_field_defaults() -> Vec<(&'static str, Value)> {
    use case_math::field::*;
    let mut out: Vec<(&str, Value)> = [BOARD_LENGTH, BOARD_WIDTH, BOARD_THICKNESS, HOLE_SPACING_ALONG, HOLE_SPACING_ACROSS, HOLE_OFFSET_ALONG, HOLE_OFFSET_ACROSS, HOLE_DIAMETER, OVERHANG]
        .iter()
        .map(|f| (f.key, json!(f.default)))
        .collect();
    out.push((HOLES_KEY, json!(HoleKind::Pattern.name())));
    out.push((HOLE_LIST_KEY, json!("")));
    out.push((BOARD_SCREW_KEY, json!(Screw::DEFAULT.name())));
    out
}

/// "Custom (from <board>)" with a field at Create Case's own default reads that field as not
/// given, so that it starts from the board. A script run through `plugin.run` of an entry with a
/// dialog hook gets every field the person left out filled with the schema's default before the
/// plugin sees it (seen with solidcraft-cli 0.54.1: a probe entry echoed board_width 56, holes
/// "rectangular pattern", hole_diameter 3.2 and the rest for `{board, board_length: 90}`; the
/// hook's default patches do not reach the run). In the app the hook has set each such field to
/// the board's value, so a field still at the generic default is one nobody chose.
fn board_defaults_unset(raw: &Value) -> Value {
    let mut raw = raw.clone();
    if !host_filled(&raw) {
        return raw;
    }
    if let Some(fields) = raw.as_object_mut() {
        for (key, default) in board_field_defaults() {
            let same = match (fields.get(key), &default) {
                (Some(Value::Number(a)), Value::Number(b)) => a.as_f64() == b.as_f64(),
                (Some(a), b) => a == b,
                _ => false,
            };
            if same {
                fields.remove(key);
            }
        }
    }
    raw
}

/// For "Custom (from <board>)" filled in by the host (`host_filled`): each field given at
/// Create Case's own default and read as the board's value instead, as "<title> <given> as the
/// board's <value>", for the reply's note (the ninth review: a value replaced is named).
pub fn from_board_replaced(raw: &Value) -> Vec<String> {
    if !host_filled(raw) {
        return Vec::new();
    }
    let start = start_of(raw);
    let own = case_params(&CaseSpec { board: None, from: start.from, ..start });
    let title = |key: &'static str| -> &'static str {
        match key {
            HOLES_KEY => HOLES_TITLE,
            HOLE_LIST_KEY => HOLE_LIST_TITLE,
            BOARD_SCREW_KEY => BOARD_SCREW_TITLE,
            _ => FIELDS.iter().find(|f| f.key == key).map_or(key, |f| f.title),
        }
    };
    let text = |key: &str, v: &Value| match v.as_f64() {
        Some(n) => format!("{} mm", case_math::shown(n)),
        None if key == HOLE_LIST_KEY && v.as_str() == Some("") => "empty".to_string(),
        None => v.as_str().map_or_else(|| v.to_string(), |t| format!("\"{t}\"")),
    };
    let mut out = Vec::new();
    for (key, default) in board_field_defaults() {
        let (Some(given), Some(theirs)) = (raw.get(key), own.get(key)) else { continue };
        let same = |a: &Value, b: &Value| match (a.as_f64(), b.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-9,
            _ => a == b,
        };
        if same(given, &default) && !same(theirs, &default) {
            out.push(format!("{} {} as the board's {}", title(key), text(key, given), text(key, theirs)));
        }
    }
    out
}

/// Whether a "Custom (from <board>)" run looks filled in by the host: every board field is
/// there, and of those where the board differs from Create Case's default, more hold the generic
/// default than the board's value. In the app the hook has given each untouched field the board's
/// value, so a run from the dialog looks so only if the person changed most of them back to the
/// generic defaults; a script names a few fields and the host fills the rest with the defaults;
/// a native test's left-out field is not there at all.
fn host_filled(raw: &Value) -> bool {
    let start = start_of(raw);
    let Some(board) = start.from else { return false };
    let own = case_params(&CaseSpec { board: None, from: Some(board), ..start });
    let same = |a: &Value, b: &Value| match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    };
    let (mut generic, mut theirs) = (0, 0);
    for (key, default) in board_field_defaults() {
        let Some(given) = raw.get(key).filter(|v| !v.is_null()) else { return false };
        let board_value = own.get(key).unwrap_or(&Value::Null);
        if same(board_value, &default) {
            continue;
        }
        if same(given, &default) {
            generic += 1;
        } else if same(given, board_value) {
            theirs += 1;
        }
    }
    generic > theirs
}

/// Edit Case's fields over a stored case. Another board (the review of 2026-12-05, N7) starts
/// from what it sets, over the case's own walls, floor, top, place and room: a board of the
/// catalogue sets its fields as in Create Case; "Custom (from <board>)" starts from the board's
/// values; Custom and No board keep the case's values. Headers and add-on go back to the
/// defaults unless given.
pub fn read_edit(raw: &Value, stored: &CaseSpec) -> Result<CaseSpec, Refusal> {
    let asked = read_case_over(raw, stored)?;
    let changed = (asked.board.map(|b| b.id), asked.from.map(|b| b.id), asked.no_board) != (stored.board.map(|b| b.id), stored.from.map(|b| b.id), stored.no_board);
    if !changed {
        return Ok(asked);
    }
    // the walls it grew at were chosen for the old board's openings: another board's go where
    // its connectors are, so Grow at goes back to automatic unless given (the eighth review, E2)
    let mut base =
        CaseSpec { board: asked.board, from: asked.from, no_board: asked.no_board, pins: Pins::default(), addon: Addon::None, grow_at: None, ..*stored };
    if stored.no_board && !asked.no_board {
        // No board set these to nothing; a board starts from Create Case's own (the eighth
        // review, E1: a thickness of 0 was refused, and the hook's search for a clearance that
        // builds ran out of fuel)
        use case_math::field::{BOARD_THICKNESS, CLEARANCE, OVERHANG};
        for f in [BOARD_THICKNESS, CLEARANCE, OVERHANG] {
            base.values[f.index] = f.default;
        }
    }
    if let Some(board) = asked.from {
        let start = CaseSpec { board: Some(board), ..base }.board_applied();
        // and the screw its holes pass, as in Create Case (the ninth review: a script's Edit to
        // Custom (from LOLIN S2 mini) kept M2.5 and was refused for the board's 2 mm holes)
        let screw = from_screw(board, stored.screw);
        // another screw takes the table's sizes
        let sizes = if screw == stored.screw { stored.sizes } else { None };
        base = CaseSpec { board: None, from: Some(board), screw, sizes, ..start };
    }
    read_case_over(raw, &base)
}

/// The board screw for "Custom (from <board>)": the one the case has (or the dialog shows) if the
/// board's holes pass it, else the board's own. Edit Case's run and the dialog hook of Create
/// Case and Edit Case (whose default a script's run takes for a screw it leaves out).
pub fn from_screw(board: &Board, now: Screw) -> Screw {
    if board.screws_that_fit().contains(&now) {
        now
    } else {
        board.screw()
    }
}

/// What Create Case starts from: the defaults, or for "Custom (from <board>)" the board's own
/// values (outline, holes, thickness, screw), each then the person's to change (the review of
/// 2026-12-05, N2: a script that named it got the defaults).
pub fn start_of(raw: &Value) -> CaseSpec {
    match raw.get(BOARD_KEY).and_then(Value::as_str).and_then(Board::find_from) {
        Some(board) => {
            let start = CaseSpec { board: Some(board), ..CaseSpec::default() }.board_applied();
            CaseSpec { board: None, from: Some(board), screw: board.screw(), ..start }
        }
        None => CaseSpec::default(),
    }
}

/// A case's fields laid over `stored`: a field left out (or null) keeps its stored value.
pub fn read_case_over(raw: &Value, stored: &CaseSpec) -> Result<CaseSpec, Refusal> {
    let mut spec = *stored;
    for field in &FIELDS {
        spec.values[field.index] = match raw.get(field.key) {
            None | Some(Value::Null) => stored.values[field.index],
            // a number too large for a float reads as none, and is refused like any other text
            Some(given) => given.as_f64().ok_or_else(|| field.not_a_number())?,
        };
    }
    spec.screw = match raw.get(BOARD_SCREW_KEY) {
        None | Some(Value::Null) => stored.screw,
        // the screw asked is the one the case has: it keeps its sizes
        Some(given) if given.as_str() == Some(stored.screw.name()) => stored.screw,
        Some(given) => given.as_str().and_then(Screw::from_name).ok_or_else(|| {
            let offered: Vec<&str> = Screw::ALL.iter().map(Screw::name).collect();
            not_offered(BOARD_SCREW_KEY, BOARD_SCREW_TITLE, &shown_choice(given), &offered, true)
        })?,
    };
    // another screw takes the table's sizes
    if spec.screw != stored.screw {
        spec.sizes = None;
    }
    let kinds: Vec<&str> = HoleKind::ALL.iter().map(HoleKind::name).collect();
    spec.kind = choice(raw, HOLES_KEY, HOLES_TITLE, &kinds, Some(stored.kind), HoleKind::from_name)?.unwrap_or(stored.kind);
    if let Some(given) = raw.get(HOLE_LIST_KEY).filter(|v| !v.is_null()) {
        spec.list = read_hole_list(given)?;
    }
    spec.no_board = match raw.get(BOARD_KEY) {
        None | Some(Value::Null) => stored.no_board,
        Some(given) => given.as_str() == Some(NO_BOARD),
    };
    (spec.board, spec.from) = match raw.get(BOARD_KEY) {
        None | Some(Value::Null) => (stored.board, stored.from),
        Some(Value::String(text)) if text == NO_BOARD => (None, None),
        Some(Value::String(text)) if text == CUSTOM => (None, None),
        Some(Value::String(text)) if Board::find_from(text).is_some() => (None, Board::find_from(text)),
        Some(given) => (
            Some(given.as_str().and_then(Board::find).ok_or_else(|| Refusal {
                field: BOARD_KEY,
                message: format!("{BOARD_TITLE} {} is not in the catalogue: use {CUSTOM} or a board the dialog lists.", shown_choice(given).chars().take(40).collect::<String>()),
            })?),
            None,
        ),
    };
    let pins: Vec<&str> = Pins::ALL.iter().map(Pins::name).collect();
    spec.pins = choice(raw, Pins::KEY, Pins::TITLE, &pins, Some(stored.pins), Pins::from_name)?.unwrap_or(stored.pins);
    let addons: Vec<&str> = Addon::ALL.iter().map(Addon::name).collect();
    spec.addon = choice(raw, Addon::KEY, Addon::TITLE, &addons, Some(stored.addon), Addon::from_name)?.unwrap_or(stored.addon);
    let grows = grow_choices();
    let grows: Vec<&str> = grows.iter().map(String::as_str).collect();
    spec.grow_at = choice(raw, GROW_KEY, GROW_TITLE, &grows, Some(stored.grow_at), grow_from_name)?.unwrap_or(stored.grow_at);
    let places = vent_choices();
    let places: Vec<&str> = places.iter().map(String::as_str).collect();
    spec.vents = choice(raw, VENTS_KEY, VENTS_TITLE, &places, Some(stored.vents), vents_from_name)?.unwrap_or(stored.vents);
    Ok(spec)
}

/// The Vents field's choices: none, the Top, the walls.
pub fn vent_choices() -> Vec<String> {
    std::iter::once(NO_VENTS.to_string()).chain(VENT_PLACES.iter().map(|w| w.name().to_string())).collect()
}

/// Where vents may go, in the field's order.
pub const VENT_PLACES: [Wall; 5] = [Wall::Top, Wall::Front, Wall::Back, Wall::Left, Wall::Right];

fn vents_from_name(name: &str) -> Option<Option<Wall>> {
    if name == NO_VENTS {
        return Some(None);
    }
    VENT_PLACES.iter().find(|w| w.name() == name).map(|w| Some(*w))
}

/// The refusal of a hole list that cannot be read.
fn unreadable_list(given: &str) -> Refusal {
    let given: String = given.chars().take(30).collect();
    Refusal {
        field: HOLE_LIST_KEY,
        message: format!(
            "{HOLE_LIST_TITLE} \"{given}\" cannot be read: give each hole as along, across in mm from the board's corner, the holes apart by \";\", such as 3.5, 3.5; 61.5, 3.5."
        ),
    }
}

/// A hole list as the dialog gives it ("13.97, 2.54; 15.24, 50.8") or a script ([[13.97, 2.54], ...]).
pub fn read_hole_list(given: &Value) -> Result<HoleList, Refusal> {
    let points: Vec<(f64, f64)> = match given {
        Value::String(text) => {
            let mut points = Vec::new();
            for hole in text.split(';').map(str::trim).filter(|h| !h.is_empty()) {
                let numbers: Vec<f64> = hole.split(',').map(|n| n.trim().parse::<f64>()).collect::<Result<_, _>>().map_err(|_| unreadable_list(text))?;
                match numbers.as_slice() {
                    [x, y] if x.is_finite() && y.is_finite() => points.push((*x, *y)),
                    _ => return Err(unreadable_list(text)),
                }
            }
            points
        }
        Value::Array(items) => items
            .iter()
            .map(|item| match serde_json::from_value::<[f64; 2]>(item.clone()) {
                Ok([x, y]) if x.is_finite() && y.is_finite() => Ok((x, y)),
                _ => Err(unreadable_list(&given.to_string())),
            })
            .collect::<Result<_, _>>()?,
        other => return Err(unreadable_list(&other.to_string())),
    };
    HoleList::new(&points).ok_or_else(|| Refusal {
        field: HOLE_LIST_KEY,
        message: format!("{HOLE_LIST_TITLE} has {} holes, too many: use 0 to {MOST_HOLES} holes.", points.len()),
    })
}

/// A choice that is not offered, as text (case-math cuts it short).
fn shown_choice(given: &Value) -> String {
    given.as_str().map(str::to_string).unwrap_or_else(|| given.to_string())
}

/// A choice among names: the one given, the default when left out, or a refusal that lists them.
fn choice<T>(
    raw: &Value,
    key: &'static str,
    title: &str,
    names: &[&str],
    default: Option<T>,
    read: impl Fn(&str) -> Option<T>,
) -> Result<Option<T>, Refusal> {
    match raw.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(given) => given.as_str().and_then(read).map(Some).ok_or_else(|| not_offered(key, title, &shown_choice(given), names, false)),
    }
}

/// The wall named in the parameters, if one is.
pub fn read_wall(raw: &Value) -> Result<Option<Wall>, Refusal> {
    let names: Vec<&str> = Wall::ALL.iter().map(Wall::name).collect();
    choice(raw, "wall", "Wall", &names, None, Wall::from_name)
}

/// The opening Add Opening asks for, on `wall`, to be number `number`: a field left out takes
/// its default.
pub fn read_opening(raw: &Value, number: u32, wall: Wall) -> Result<Opening, Refusal> {
    let names: Vec<&str> = Shape::ALL.iter().map(Shape::name).collect();
    let shape = choice(raw, "shape", "Shape", &names, Some(Shape::Rounded), Shape::from_name)?.unwrap_or(Shape::Rounded);
    let number_of = |field: &case_math::Field| match raw.get(field.key) {
        None | Some(Value::Null) => Ok(field.default),
        Some(given) => given.as_f64().ok_or_else(|| field.not_a_number()),
    };
    Ok(Opening {
        number,
        wall,
        shape,
        width: number_of(&WIDTH)?,
        height: number_of(&HEIGHT)?,
        position: number_of(&POSITION)?,
        across: number_of(&ACROSS)?,
        above: number_of(&ABOVE)?,
        rounding: number_of(&ROUNDING)?,
    })
}

/// An opening as it is stored and listed.
pub fn opening_json(o: &Opening) -> Value {
    let mut value = json!({
        "number": o.number,
        "wall": o.wall.name(),
        "shape": o.shape.name(),
        "width": tidy(o.width),
        "height": tidy(o.height),
        "position": tidy(o.position),
        "rounding": tidy(o.rounding),
    });
    if o.wall == Wall::Top {
        value["across"] = json!(tidy(o.across));
    } else {
        value["above"] = json!(tidy(o.above));
    }
    value
}

/// A stored opening read back; none when it cannot be read.
pub fn stored_opening(raw: &Value) -> Option<Opening> {
    let number = |key: &str| raw.get(key).and_then(Value::as_f64);
    Some(Opening {
        number: u32::try_from(raw.get("number")?.as_u64()?).ok()?,
        wall: Wall::from_name(raw.get("wall")?.as_str()?)?,
        shape: Shape::from_name(raw.get("shape")?.as_str()?)?,
        width: number("width")?,
        height: number("height")?,
        position: number("position")?,
        across: number("across").unwrap_or(0.0),
        above: number("above").unwrap_or(0.0),
        rounding: number("rounding")?,
    })
}

/// A tick box: true when ticked; left out is not ticked.
pub fn ticked(raw: &Value, key: &str) -> bool {
    raw.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// What was picked in the view for a selection field: the body's name, and for a face the
/// point that was clicked. SolidCraft sends `{"type": "face", "body": "c1 Cover", "index": 3,
/// "point": [x, y, z]}` or `{"type": "body", "name": "c1 Cover"}`, in a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Pick {
    pub body: String,
    pub point: Option<[f64; 3]>,
}

pub fn read_pick(raw: &Value, key: &str) -> Option<Pick> {
    let item = match raw.get(key)? {
        Value::Array(items) => items.first()?,
        one => one,
    };
    let body = item.get("body").or_else(|| item.get("name"))?.as_str()?.to_string();
    let point = item.get("point").and_then(|p| serde_json::from_value::<[f64; 3]>(p.clone()).ok());
    Some(Pick { body, point })
}

/// A value for a reply or the stored data: free of the last digits of float noise.
pub fn tidy(value: f64) -> f64 {
    (value * 1e6).round() / 1e6 + 0.0
}

/// A case's specification as Create Case's parameters.
pub fn case_params(spec: &CaseSpec) -> Value {
    let mut params = Map::new();
    for field in &FIELDS {
        params.insert(field.key.into(), json!(tidy(spec.value(field))));
    }
    params.insert(BOARD_SCREW_KEY.into(), json!(spec.screw.name()));
    params.insert(HOLES_KEY.into(), json!(spec.kind.name()));
    params.insert(HOLE_LIST_KEY.into(), json!(spec.list.text()));
    params.insert(BOARD_KEY.into(), json!(spec.board_choice()));
    params.insert(Pins::KEY.into(), json!(spec.pins.name()));
    params.insert(Addon::KEY.into(), json!(spec.addon.name()));
    params.insert(GROW_KEY.into(), json!(spec.grow_at.map_or_else(|| GROW_AUTOMATIC.to_string(), grow_name)));
    params.insert(VENTS_KEY.into(), json!(spec.vents.map_or(NO_VENTS, |w| w.name())));
    Value::Object(params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use case_math::field::{BOARD_LENGTH, POS_X, WALL};

    #[test]
    fn an_edit_keeps_the_screw_sizes_unless_the_screw_changes() {
        let old = CaseSpec { screw: Screw::M3, sizes: Some(Screw::M3.sizes_before_2026_12_05()), ..CaseSpec::default() };
        assert_eq!(read_case_over(&json!({"wall": 3}), &old).unwrap().sizes, old.sizes);
        assert_eq!(read_case_over(&json!({"board_screw": "M3"}), &old).unwrap().sizes, old.sizes);
        assert_eq!(read_case_over(&json!({"board_screw": "M2"}), &old).unwrap().sizes, None);
    }

    #[test]
    fn fields_left_out_take_their_defaults() {
        assert_eq!(read_case(&json!({})), Ok(CaseSpec::default()));
        assert_eq!(read_case(&json!({"wall": null, "board_screw": null})), Ok(CaseSpec::default()));
    }

    #[test]
    fn every_field_is_read_by_its_key() {
        let mut raw = Map::new();
        let mut expected = CaseSpec { screw: Screw::M3, ..CaseSpec::default() };
        for field in &FIELDS {
            let value = field.default + 0.25;
            raw.insert(field.key.into(), json!(value));
            expected.values[field.index] = value;
        }
        raw.insert("board_screw".into(), json!("M3"));
        assert_eq!(read_case(&Value::Object(raw)), Ok(expected));
    }

    #[test]
    fn a_case_reads_back_from_its_own_parameters() {
        let spec = CaseSpec { screw: Screw::M2, ..CaseSpec::default() }.with(&WALL, 2.31).with(&POS_X, -12.5).with(&BOARD_LENGTH, 51.0);
        assert_eq!(read_case(&case_params(&spec)), Ok(spec));
        assert_eq!(case_params(&CaseSpec::default())["board_screw"], "M2.5");
        // "Custom (from X)" in a script starts from X's fields; what is given is laid over them
        let from = read_case(&json!({"board": "Custom (from Raspberry Pi 4 Model B)", "board_length": 90})).unwrap();
        assert_eq!((from.board_length(), from.board_width(), from.kind, from.from.map(|b| b.id)), (90.0, 56.0, HoleKind::List, Some("raspberry-pi-4b")));
        assert_eq!(from.list.text(), "3.5, 3.5; 61.5, 3.5; 3.5, 52.5; 61.5, 52.5");
        assert_eq!(from.hole_diameter(), 2.7);
        assert_eq!(case_params(&CaseSpec::default()).as_object().unwrap().len(), FIELDS.len() + 8);
        let vented = CaseSpec { vents: Some(Wall::Top), ..spec };
        assert_eq!(case_params(&vented)["vents"], "Top");
        assert_eq!(read_case(&case_params(&vented)), Ok(vented));
        assert_eq!(read_case(&json!({"vents": "Bottom"})).unwrap_err().message, "Vents Bottom is not offered: use none, Top, Front, Back, Left, Right.");
        let grown = CaseSpec { grow_at: Some(0b0101), ..spec };
        assert_eq!(case_params(&grown)["grow_at"], "Front and Left");
        assert_eq!(read_case(&case_params(&grown)), Ok(grown));
        let pi = CaseSpec { board: Board::find("raspberry-pi-5"), pins: Pins::Up, addon: Addon::Hat, ..CaseSpec::default() };
        assert_eq!(case_params(&pi)["board"], "Raspberry Pi 5 (complete)");
        assert_eq!(read_case(&case_params(&pi)), Ok(pi));
        assert_eq!(read_case(&json!({"board": "raspberry-pi-5"})).unwrap().board, pi.board);
        assert_eq!(read_case(&json!({"board": "Custom"})).unwrap().board, None);
        // Custom (from a board): Custom in every rule, the board kept as where it started
        let from = CaseSpec { from: Board::find("raspberry-pi-5"), ..CaseSpec::default() };
        assert_eq!(case_params(&from)["board"], "Custom (from Raspberry Pi 5)");
        assert_eq!(read_case(&case_params(&from)), Ok(from));
        // named alone, it starts from the board's own fields
        let named = read_case(&json!({"board": "Custom (from raspberry-pi-5)"})).unwrap();
        assert_eq!((named.from, named.board_thickness(), named.hole_diameter(), named.kind), (from.from, 1.34, 2.7, HoleKind::List));
        assert_eq!(read_case_over(&json!({"board": "Custom"}), &from).unwrap().from, None);
        assert_eq!(
            read_case(&json!({"board": "Custom (from Pi 9)"})).unwrap_err().message,
            "Board Custom (from Pi 9) is not in the catalogue: use Custom or a board the dialog lists."
        );
        assert_eq!(
            read_case(&json!({"board": "Pi 9"})).unwrap_err().message,
            "Board Pi 9 is not in the catalogue: use Custom or a board the dialog lists."
        );
        let uno = CaseSpec::default().with_holes(&[(13.97, 2.54), (15.24, 50.8)]);
        assert_eq!(case_params(&uno)["hole_list"], "13.97, 2.54; 15.24, 50.8");
        assert_eq!(read_case(&case_params(&uno)), Ok(uno));
    }

    #[test]
    fn text_in_a_number_field_is_refused() {
        let refusal = read_case(&json!({"wall": "thick"})).unwrap_err();
        assert_eq!(refusal, WALL.not_a_number());
        assert_eq!(refusal.message, "Wall must be a number: use 1.7 to 10 mm.");
        for odd in [json!("2"), json!(true), json!([2]), json!({})] {
            assert_eq!(read_case(&json!({"wall": odd})), Err(WALL.not_a_number()));
        }
    }

    #[test]
    fn a_screw_that_is_not_offered_is_refused() {
        let refusal = read_case(&json!({"board_screw": "M4"})).unwrap_err();
        assert_eq!((refusal.field, refusal.message.as_str()), ("board_screw", "Board screw M4 is not offered: use M2, M2.5 or M3."));
        assert_eq!(read_case(&json!({"board_screw": 3})).unwrap_err().message, "Board screw 3 is not offered: use M2, M2.5 or M3.");
        let long = read_case(&json!({"board_screw": "x".repeat(500)})).unwrap_err().message;
        assert_eq!(long, format!("Board screw {} is not offered: use M2, M2.5 or M3.", "x".repeat(20)));
    }

    #[test]
    fn parameters_that_are_no_object_are_refused() {
        for raw in [json!([1, 2]), json!("x"), json!(3), json!(null), json!(true)] {
            let refusal = read_case(&raw).unwrap_err();
            assert_eq!(refusal.field, "params", "{raw}");
            assert!(refusal.message.starts_with("Create Case takes its values as an object of fields"), "{raw}");
        }
        assert_eq!(
            fields_of(&json!([1]), "Add Opening").unwrap_err().message,
            "Add Opening takes its values as an object of fields, such as {\"wall\": 2}."
        );
    }

    #[test]
    fn a_hole_list_is_read_as_text_or_as_pairs() {
        let list = |v: Value| read_case(&json!({"holes": "list", "hole_list": v})).map(|s| s.list.points().to_vec());
        assert_eq!(list(json!("13.97, 2.54; 15.24,50.8;")), Ok(vec![(13.97, 2.54), (15.24, 50.8)]));
        assert_eq!(list(json!([[1, 2], [3.5, 4]])), Ok(vec![(1.0, 2.0), (3.5, 4.0)]));
        assert_eq!(list(json!("")), Ok(vec![]));
        assert_eq!(
            list(json!("1, 2; 3")).unwrap_err().message,
            "Hole list \"1, 2; 3\" cannot be read: give each hole as along, across in mm from the board's corner, the holes apart by \";\", such as 3.5, 3.5; 61.5, 3.5."
        );
        assert_eq!(list(json!("1,1;2,2;3,3;4,4;5,5;6,6;7,7;8,8;9,9")).unwrap_err().message, "Hole list has 9 holes, too many: use 0 to 8 holes.");
        assert_eq!(
            read_case(&json!({"holes": "grid"})).unwrap_err().message,
            "Holes grid is not offered: use rectangular pattern, list, none."
        );
        assert_eq!(read_case(&json!({"holes": "none"})).unwrap().kind, HoleKind::None);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        assert_eq!(read_case(&json!({"colour": "red"})), Ok(CaseSpec::default()));
    }

    #[test]
    fn values_for_a_reply_carry_no_float_noise() {
        assert_eq!(tidy(59.620000000000005), 59.62);
        assert_eq!(tidy(-0.0).to_string(), "0");
    }

    #[test]
    fn a_field_left_out_of_an_edit_keeps_its_stored_value() {
        let stored = CaseSpec { screw: Screw::M3, ..CaseSpec::default() }.with(&WALL, 2.5).with(&POS_X, 40.0);
        assert_eq!(read_case_over(&json!({}), &stored), Ok(stored));
        assert_eq!(read_case_over(&json!({"wall": null, "board_length": 90}), &stored), Ok(stored.with(&BOARD_LENGTH, 90.0)));
        assert_eq!(read_case_over(&json!({"board_screw": "M2"}), &stored).unwrap().screw, Screw::M2);
        assert_eq!(read_case_over(&json!({"wall": "thick"}), &stored), Err(WALL.not_a_number()));
    }

    #[test]
    fn an_opening_is_read_with_its_defaults() {
        let o = read_opening(&json!({}), 3, Wall::Back).unwrap();
        assert_eq!(o, Opening { number: 3, wall: Wall::Back, ..Opening::default() });
        let o = read_opening(&json!({"shape": "round", "width": 7, "position": 54, "above": -0.5}), 1, Wall::Front).unwrap();
        assert_eq!((o.shape, o.width, o.position, o.above), (Shape::Round, 7.0, 54.0, -0.5));
        assert_eq!(
            read_opening(&json!({"shape": "star"}), 1, Wall::Front).unwrap_err().message,
            "Shape star is not offered: use rounded rectangle, rectangle, round, slot."
        );
        assert_eq!(
            read_opening(&json!({"width": "wide"}), 1, Wall::Front).unwrap_err().message,
            "Width must be a number: use 1 to 390 mm."
        );
        assert_eq!(read_wall(&json!({"wall": "Left"})), Ok(Some(Wall::Left)));
        assert_eq!(read_wall(&json!({})), Ok(None));
        assert_eq!(
            read_wall(&json!({"wall": "Bottom"})).unwrap_err().message,
            "Wall Bottom is not offered: use Front, Back, Left, Right, Top."
        );
    }

    #[test]
    fn an_opening_reads_back_as_it_was_stored() {
        let wall = Opening {
            number: 2,
            wall: Wall::Right,
            shape: Shape::Slot,
            width: 15.5,
            height: 3.0,
            position: 9.0,
            across: 0.0,
            above: -0.5,
            rounding: 1.5,
        };
        assert_eq!(
            opening_json(&wall),
            json!({"number": 2, "wall": "Right", "shape": "slot", "width": 15.5, "height": 3.0, "position": 9.0, "above": -0.5, "rounding": 1.5})
        );
        assert_eq!(stored_opening(&opening_json(&wall)), Some(wall));
        let top = Opening { wall: Wall::Top, across: 30.0, above: 0.0, ..wall };
        assert_eq!(opening_json(&top)["across"], 30.0);
        assert!(opening_json(&top).get("above").is_none());
        assert_eq!(stored_opening(&opening_json(&top)), Some(top));
        assert_eq!(stored_opening(&json!({"number": 1, "wall": "Side"})), None);
    }

    #[test]
    fn a_pick_gives_the_body_and_the_point() {
        let face = json!({"face": [{"type": "face", "body": "c1 Cover", "index": 3, "point": [40.0, 0.0, 15.0]}]});
        assert_eq!(read_pick(&face, "face"), Some(Pick { body: "c1 Cover".into(), point: Some([40.0, 0.0, 15.0]) }));
        let body = json!({"body": [{"type": "body", "name": "c2 Base"}]});
        assert_eq!(read_pick(&body, "body"), Some(Pick { body: "c2 Base".into(), point: None }));
        assert_eq!(read_pick(&json!({"face": []}), "face"), None);
        assert_eq!(read_pick(&json!({}), "face"), None);
        assert!(ticked(&json!({"rebuild_anyway": true}), "rebuild_anyway"));
        assert!(!ticked(&json!({"rebuild_anyway": "yes"}), "rebuild_anyway") && !ticked(&json!({}), "rebuild_anyway"));
    }
}

#[cfg(test)]
mod host_filled_tests {
    use super::*;

    /// What `plugin.run` hands Create Case from a script of `{board, board_length: 90}`: every
    /// other field at the schema's default (solidcraft-cli 0.54.1, the eighth review's N2).
    fn filled(board: &str, length: f64) -> Value {
        let mut raw = case_params(&CaseSpec::default());
        raw["board"] = json!(board);
        raw["board_length"] = json!(length);
        raw
    }

    #[test]
    fn custom_from_a_board_filled_in_by_the_host_starts_from_the_board() {
        let spec = read_create(&filled("Custom (from Raspberry Pi 4 Model B)", 90.0)).unwrap();
        assert_eq!((spec.board_length(), spec.kind, spec.hole_diameter()), (90.0, HoleKind::List, 2.7));
        let replaced = from_board_replaced(&filled("Custom (from Raspberry Pi 4 Model B)", 90.0));
        assert!(replaced.contains(&"Board hole diameter 3.2 mm as the board's 2.7 mm".to_string()), "{replaced:?}");
        assert_eq!(spec.list.points()[..4], [(3.5, 3.5), (61.5, 3.5), (3.5, 52.5), (61.5, 52.5)]);
        // the dialog's run: the hook gave the untouched fields the board's values, and a field the
        // person set to the generic default stays theirs
        let mut dialog = case_params(&start_of(&json!({"board": "Custom (from Raspberry Pi 4 Model B)"})));
        dialog["board"] = json!("Custom (from Raspberry Pi 4 Model B)");
        dialog[HOLES_KEY] = json!("rectangular pattern");
        let spec = read_create(&dialog).unwrap();
        assert_eq!((spec.kind, spec.hole_diameter()), (HoleKind::Pattern, 2.7));
        // a stored case reads exactly as stored
        assert_eq!(read_case(&filled("Custom (from Raspberry Pi 4 Model B)", 90.0)).unwrap().hole_diameter(), 3.2);
    }

    #[test]
    fn custom_from_a_board_takes_the_screw_its_holes_pass() {
        for raw in [json!({"board": "Custom (from LOLIN S2 mini)"}), filled("Custom (from LOLIN S2 mini)", 34.3)] {
            let spec = read_create(&raw).unwrap();
            assert!(spec.settled().is_ok(), "{raw}");
            assert_eq!(spec.screw, Board::find_from("Custom (from LOLIN S2 mini)").unwrap().screw());
        }
    }
}
