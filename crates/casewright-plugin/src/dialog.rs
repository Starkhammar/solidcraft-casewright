//! The dialog hook: SolidCraft calls it while a dialog is open (and once before an entry run
//! from a script) with the values so far, and takes patches for the fields back. It only reads
//! the plugin's stored data, and replies with no patch for anything it cannot read: an error
//! here would fail a script's whole run.

use crate::entries::find_case;
use crate::params::{case_params, read_edit};
use crate::store::Store;
use case_math::catalogue::{connector_choices, Addon, Board, Pins, BOARD_KEY, CONNECTOR_KEY, OWN};
use case_math::opening::{ABOVE, HEIGHT, NO_VENTS, POSITION, ROUNDING, VENTS_KEY, WIDTH};
use crate::params::VENT_PLACES;
use case_math::{Opening, Wall};
use crate::params::read_opening;
use crate::entries::kept_growth;
use crate::store::StoredCase;
use case_math::field::{self, BOARD_SCREW_KEY, HOLES_KEY, HOLE_LIST_KEY};
use case_math::layout::{grow_name, GROW_AUTOMATIC, GROW_KEY};
use case_math::{shown, CaseSpec, Refusal, Screw};
use serde_json::{json, Map, Value};

/// The most bytes a hint may have: SolidCraft takes 1024 and ignores the whole reply past it.
const HINT_MAX: usize = 1000;

fn cut(text: &str) -> String {
    if text.len() <= HINT_MAX {
        return text.to_string();
    }
    let mut end = HINT_MAX;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

/// The patches for an entry's dialog, from the values so far and the reply of `storage.get`.
///
/// Edit Case: every field's default is the value Edit Case's run reads (`read_edit`): the chosen
/// case's stored value, so that the dialog opens showing the case as it is and a value left out
/// keeps what the case has; with another board chosen, the new board's (Rule A, `mod rules`).
/// Create Case and Edit Case: what a board of the catalogue sets is greyed with the board's
/// value; the headers, the add-ons and the board screws are narrowed to those that work with
/// the board, the others named in the field's hint with the reason; the hint of Room above the
/// board gives the outside size as it would be built.
/// Add Opening: nothing but the hint. The wall a picked face is on is read by the run itself:
/// the hook knows only the stored data, not where the case's component stands, and SolidCraft
/// takes a default the hook gives as the value of a script's run (a case moved by 30, 20, 5 got
/// its opening in the Top that way, the picked point read as the case's own).
pub fn update_fields(entry: &str, values: &Value, storage: &Value) -> Value {
    case_math::budget::within(HOOK_BUDGET, || update_fields_within(entry, values, storage)).0
}

/// The work the hook may do, in units of `case_math::budget` (allocations, and pairs of boxes
/// checked against a round corner). Measured in wasm (the tenth review, 118 inputs from the
/// sweep below, 0.55.0): 1,550 fuel a unit on the whole, at most 1,950 at 1,500 units or more.
/// The sweep holds every input to this and what finishing the step it was in costs (`SLACK`):
/// at most 3,000 units, under 6 million fuel at the dearest rate; the dearest inputs measured
/// 5.2 million. SolidCraft gives the hook 10 million.
pub const HOOK_BUDGET: u64 = 2600;

/// Whether a refusal is the budget's (the search stopped): the answer is unknown, and the
/// choice is left open for the run to decide.
fn unknown(refusal: &Refusal) -> bool {
    refusal.field == case_math::budget::KEY
}

fn update_fields_within(entry: &str, values: &Value, storage: &Value) -> Value {
    TRIALS.with(|t| t.borrow_mut().clear());
    let mut reply = Map::new();
    let found = if entry == "create" { None } else { Store::read(storage).ok().and_then(|store| find_case(&store, values).ok()) };
    if let Some((id, case, _)) = &found {
        let spec = &case.spec;
        let size = format!("{} x {} x {} mm", spec.outside_length(), spec.outside_width(), spec.outside_height());
        let openings = match case.openings.len() {
            0 => "no openings".to_string(),
            1 => "1 opening".to_string(),
            n => format!("{n} openings"),
        };
        reply.insert("case".into(), json!({"hint": format!("Case {id}: {size} outside, {openings}.")}));
        if entry == "edit" {
            if let Value::Object(stored) = case_params(spec) {
                for (key, value) in stored {
                    reply.insert(key, json!({"default": value}));
                }
            }
        }
    }
    let asked = match (entry, &found) {
        ("create", _) if values.is_object() => crate::params::read_create(values).ok().map(|spec| (spec, Vec::new())),
        ("edit", Some((_, case, _))) => read_edit(&another_board_s(values, &case.spec), &case.spec).ok().map(|spec| {
            // another board brings its own connector openings, as Edit Case's run does
            let mut openings: Vec<Opening> = case.openings.iter().filter(|o| spec.board.map(|b| b.id) == case.spec.board.map(|b| b.id) || !case.spec.is_connector_opening(o)).copied().collect();
            if spec.board.map(|b| b.id) != case.spec.board.map(|b| b.id) {
                if let Some(b) = spec.board {
                    openings.extend(b.openings(spec.board_thickness()).into_iter().enumerate().map(|(i, o)| Opening { number: case.next_opening + i as u32, ..o }));
                }
            }
            (spec, openings)
        }),
        _ => None,
    };
    if let (Some((_, case, _)), "opening") = (&found, entry) {
        opening_patches(&mut reply, values, case);
    }
    if let Some((spec, openings)) = asked {
        // Edit Case: each field's default is the value the run reads (Rule A, Rule C): the case's
        // own where nothing changed; with another board chosen, the board's values in the fields
        // still at the old case's (`another_board_s`), as `read_edit` gives them
        if entry == "edit" {
            if let Value::Object(asked) = case_params(&spec) {
                for (key, value) in asked {
                    patch(&mut reply, &key, json!({"default": value}));
                }
            }
        }
        let start = (entry == "create").then(|| crate::params::start_of(values));
        let spec = catalogue_patches(&mut reply, &spec, &openings, entry == "edit", start.as_ref());
        if entry == "edit" {
            grow_patch(&mut reply, &spec, &openings);
        }
    }
    Value::Object(reply)
}

/// Edit Case's values with another board chosen than the case's: a field still at the case's
/// stored value is read as not given, so that it takes the new board's value as `read_edit`
/// starts it (and the hook gives that as its default, which the dialog puts in each field the
/// person has not edited). A field the person changed keeps their value. With the board
/// unchanged, the values as they are. (A field set back by hand to the old case's value after
/// the board was changed cannot be told from one not yet refilled: the hook takes the new
/// board's there, the run the value given.)
fn another_board_s(values: &Value, stored: &CaseSpec) -> Value {
    let Value::Object(own) = case_params(stored) else { return values.clone() };
    let board = values.get(BOARD_KEY).filter(|b| !b.is_null());
    if board.is_none_or(|b| Some(b) == own.get(BOARD_KEY)) {
        return values.clone();
    }
    let mut values = values.clone();
    if let Some(fields) = values.as_object_mut() {
        fields.retain(|key, given| {
            key == BOARD_KEY
                || own.get(key).is_none_or(|was| match (given.as_f64(), was.as_f64()) {
                    (Some(a), Some(b)) => (a - b).abs() > 1e-9,
                    _ => given != was,
                })
        });
    }
    values
}

/// Add Opening: the connectors of the case's board not yet open, a chosen one's opening in the
/// fields (greyed); else the walls where an opening of the size asked has a place, those the
/// case grew at left out with the reason.
fn opening_patches(reply: &mut Map<String, Value>, values: &Value, case: &StoredCase) {
    let spec = &case.spec;
    let thickness = spec.board_thickness();
    let mut chosen = None;
    match spec.board.or(spec.from) {
        None => patch(reply, CONNECTOR_KEY, json!({"choices": [OWN], "enabled": false, "hint": "The case is for a board of your own: its connectors are not known."})),
        Some(b) => {
            let mut offered = vec![OWN];
            let mut open = Vec::new();
            let mut refused = Vec::new();
            // only a connector whose opening builds as it is: the case laid out with it
            let kept = kept_growth(spec, &case.openings);
            for name in connector_choices().into_iter().skip(1) {
                let Some(o) = b.opening_of(name, 0, thickness) else { continue };
                let same = |h: &&Opening| h.wall == o.wall && (h.position - o.position).abs() < 0.01 && (h.width - o.width).abs() < 0.01 && (h.above - o.above).abs() < 0.01;
                if let Some(have) = case.openings.iter().find(same) {
                    open.push(format!("{name} (opening {})", have.number));
                    continue;
                }
                let mut with = case.openings.clone();
                with.push(Opening { number: case.next_opening, ..o });
                match kept.layout(&with) {
                    Ok(_) => offered.push(name),
                    Err(r) if unknown(&r) || case_math::budget::out() => offered.push(name),
                    Err(r) => refused.push(format!("{name}: {}", first_sentence(&r.message).trim_end_matches('.'))),
                }
            }
            let mut hint = format!("The connectors of the {}", b.name);
            if !open.is_empty() {
                hint += &format!("; already open: {}", open.join(", "));
            }
            if !refused.is_empty() {
                hint += &format!("; not offered: {}", refused.join(" · "));
            }
            hint += ".";
            let mut connector = json!({"choices": offered, "hint": cut(&hint)});
            let asked = values.get(CONNECTOR_KEY).and_then(Value::as_str);
            if asked.is_some_and(|a| !offered.contains(&a)) {
                connector["default"] = json!(OWN);
            }
            patch(reply, CONNECTOR_KEY, connector);
            if let Some(name) = asked.filter(|a| *a != OWN && offered.contains(a)) {
                chosen = b.opening_of(name, case.next_opening, thickness).map(|o| (name, o));
            }
        }
    }
    if let Some((name, o)) = chosen {
        let why = format!("Set by the connector, {name}: choose {OWN} to change it.");
        let mut lock = |key: &str, value: Value| patch(reply, key, json!({"value": value, "default": value, "enabled": false, "hint": why}));
        lock("wall", json!(o.wall.name()));
        lock("shape", json!(o.shape.name()));
        lock(WIDTH.key, json!(o.width));
        lock(HEIGHT.key, json!(o.height));
        lock(POSITION.key, json!(o.position));
        lock(ABOVE.key, json!(o.above));
        lock(ROUNDING.key, json!(o.rounding));
        return;
    }
    let Ok((laid, _)) = kept_growth(spec, &case.openings).layout(&case.openings) else { return };
    let mut offered = Vec::new();
    let mut reasons = Vec::new();
    for wall in Wall::ALL {
        let grown = [Wall::Front, Wall::Back, Wall::Left, Wall::Right].iter().position(|w| *w == wall).is_some_and(|i| laid.layout.grow[i] > 0.0);
        if grown {
            reasons.push(format!("{}: the case grew at it for the columns in its corners, so the board stands back from it", wall.name()));
            continue;
        }
        match read_opening(values, case.next_opening, wall).and_then(|o| o.settled()) {
            Ok(o) if !laid.wall_fits(&o, &case.openings) && !case_math::budget::out() => reasons.push(format!("{}: no place for an opening {} mm wide", wall.name(), shown(o.width))),
            _ => offered.push(wall.name()),
        }
    }
    if !reasons.is_empty() && !offered.is_empty() {
        patch(reply, "wall", json!({"choices": offered, "hint": cut(&format!("Not offered: {}.", reasons.join(" · ")))}));
    } else if offered.is_empty() {
        // no wall takes it: the choices stay, the hint says why each does not
        patch(reply, "wall", json!({"hint": cut(&format!("No wall takes this opening: {}.", reasons.join(" · ")))}));
    }
}

/// Edit Case's Grow at: the walls that work with the case's openings, the others left out; greyed
/// when the board's holes hold the cover.
fn grow_patch(reply: &mut Map<String, Value>, spec: &CaseSpec, openings: &[case_math::Opening]) {
    if case_math::budget::out() {
        return;
    }
    let Ok(settled) = spec.settled() else { return };
    // whether each Grow at lays out, not why not (`budget::plainly`)
    let offered = case_math::budget::plainly(|| settled.grow_offered(openings));
    // the budget spent: the choices stay as they are, the run decides
    if case_math::budget::out() {
        return;
    }
    if offered.is_empty() {
        patch(reply, GROW_KEY, json!({"enabled": false, "hint": "The board's holes hold the cover: the case does not grow for columns in its corners."}));
        return;
    }
    let now = spec.grow_at.map_or_else(|| GROW_AUTOMATIC.to_string(), grow_name);
    let mut grow = json!({"choices": offered, "hint": format!("Now: {now}. Walls with openings are not offered.")});
    if !offered.contains(&now) {
        grow["default"] = json!(GROW_AUTOMATIC);
    }
    patch(reply, GROW_KEY, grow);
}

/// Merges a patch into the reply's patch for `key`.
fn patch(reply: &mut Map<String, Value>, key: &str, more: Value) {
    let entry = reply.entry(key.to_string()).or_insert_with(|| json!({}));
    if let (Some(into), Value::Object(more)) = (entry.as_object_mut(), more) {
        for (k, v) in more {
            into.insert(k, v);
        }
    }
}

/// Whether a case is built with these values and openings: settled and laid out. The standoff
/// is taken at least as high as the case needs (a value the person raises, not a choice that
/// does not work).
fn works(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool) -> Result<CaseSpec, Refusal> {
    laid_out_as(spec, openings, lay_out, false)
}

type Trial = (CaseSpec, Vec<case_math::Opening>, bool, bool, Result<CaseSpec, Refusal>);

thread_local! {
    /// The trials of one run of the hook: the same case is often tried twice (a header choice
    /// and the live line, Grow at's automatic), and a layout of a board on pressers is dear in
    /// fuel (the ninth review: Edit Case to the Pico ran out of the hook's 10 million).
    static TRIALS: std::cell::RefCell<Vec<Trial>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The case as the live line shows it: laid out (`lay_out`) or only settled, with a refusal's
/// whole message (the clearance or screw that would do, `CaseSpec::settled`).
fn laid_out(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool) -> Result<CaseSpec, Refusal> {
    laid_out_as(spec, openings, lay_out, true)
}

/// A trial of the hook (`full`: with the whole refusal; else its first sentence is all that is
/// shown, and the search for what would do is left out: run for each of the eight add-ons and
/// the header choices it ran the hook out of fuel, the tenth review). The budget's refusal
/// once it is spent (`unknown`).
fn laid_out_as(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool, full: bool) -> Result<CaseSpec, Refusal> {
    // a full trial answers a plain one too: `settled` gives what `settled_as_given` gives, or
    // refuses where it refuses, only telling more (the tenth review: the live line's case was
    // laid out again for the headers asked)
    let key = |(s, o, l, f, _): &&Trial| s == spec && o.as_slice() == openings && *l == lay_out && (*f == full || *f);
    if let Some(found) = TRIALS.with(|t| t.borrow().iter().find(key).map(|(.., r)| r.clone())) {
        return found;
    }
    let result = if case_math::budget::out() {
        Err(case_math::budget::refusal())
    } else if full {
        lay_out_once(spec, openings, lay_out, full)
    } else {
        case_math::budget::plainly(|| lay_out_once(spec, openings, lay_out, full))
    };
    let result = if case_math::budget::out() { Err(case_math::budget::refusal()) } else { result };
    TRIALS.with(|t| t.borrow_mut().push((*spec, openings.to_vec(), lay_out, full, result.clone())));
    result
}

/// The least standoff the board needs, as the run works it out: on the board's values rounded to
/// the hundredth (`settled_as_given`), the BeagleBone Black's 1.575 mm thickness as 1.58 (the
/// review of 0.1.1: the hook's 6.76, from 1.575, was given as the default, and the case came out
/// 0.01 mm higher than 0.1.0's 6.75).
fn standoff_needed(spec: &CaseSpec) -> f64 {
    spec.board_applied().rounded().standoff_needed()
}

fn lay_out_once(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool, full: bool) -> Result<CaseSpec, Refusal> {
    let spec = spec.with(&field::STANDOFF_HEIGHT, spec.standoff_height().max(standoff_needed(spec)));
    let settled = if full { spec.settled()? } else { spec.settled_as_given()? };
    if lay_out {
        let openings: Vec<case_math::Opening> = if openings.is_empty() {
            settled.board.map(|b| b.openings(settled.board_thickness())).unwrap_or_default()
        } else {
            openings.to_vec()
        };
        return settled.layout(&openings).map(|(laid, _)| laid);
    }
    Ok(settled)
}

/// The field under the others, whose hint is the dialog's live line.
pub const LINE_CREATE: &str = "extra_above";
pub const LINE_EDIT: &str = "rebuild_anyway";

/// The keys of the fields a refusal may name in Create Case and Edit Case.
fn is_case_field(key: &str) -> bool {
    case_math::FIELDS.iter().any(|f| f.key == key) || [BOARD_SCREW_KEY, HOLES_KEY, HOLE_LIST_KEY, Pins::KEY, Addon::KEY, BOARD_KEY, GROW_KEY, VENTS_KEY].contains(&key)
}

/// The first sentence of a refusal, for a hint.
fn first_sentence(message: &str) -> &str {
    message.split(": use ").next().unwrap_or(message)
}

/// The vents offered and the live line under the fields (the outside and the screws, or the
/// refusal, also at the field it names); returns the layout.
///
/// `not_offered`: the values asked that the hook's choices leave out, each with its field and why
/// (`spec` has the hook's choice instead): the live line says so, since the run is refused.
fn live_line(reply: &mut Map<String, Value>, spec: &CaseSpec, openings: &[case_math::Opening], edit: bool, not_offered: &[(&'static str, String)]) -> Result<CaseSpec, case_math::Refusal> {
    let line = if edit { LINE_EDIT } else { LINE_CREATE };
    let result = laid_out(spec, openings, true);
    // the places vents have room on, on the case as laid out (without vents, if they are what is refused)
    let for_vents = match &result {
        // (the budget spent: the vents' choices stay as they are)
        _ if case_math::budget::out() => None,
        Ok(laid) => Some(*laid),
        Err(r) if r.field == VENTS_KEY => laid_out_as(&CaseSpec { vents: None, ..*spec }, openings, true, false).ok(),
        Err(_) => None,
    };
    if let Some(laid) = for_vents {
        // exactly the places where the case lays out with vents there (the eighth review: the
        // count of slots alone offered one that was refused and hid nine that build). Vents on a
        // wall the way of holding the cover does not grow at (`Layout::mask`, with the walls whose
        // extra room holds the columns) leave it as it is: the count of slots on the case as laid
        // out answers (cheap); on the others the case is laid out again with them (a layout of a board on
        // pressers is dear in fuel, so only where needed); the place asked has its answer.
        let own: Vec<Opening> = if openings.is_empty() { laid.board.map(|b| b.openings(laid.board_thickness())).unwrap_or_default() } else { openings.to_vec() };
        let counted = laid.vents_offered(&own);
        let columns = laid.layout.corner_columns.iter().any(|&c| c);
        let offered: Vec<Wall> = VENT_PLACES
            .into_iter()
            .filter(|&place| {
                if spec.vents == Some(place) {
                    return !matches!(&result, Err(r) if !unknown(r));
                }
                let side = [Wall::Front, Wall::Back, Wall::Left, Wall::Right].iter().position(|w| *w == place);
                // a wall outside the walls the way grows at (those it grew by nothing at included)
                let settled = match side {
                    None => true,
                    Some(i) => !columns || laid.layout.mask & (1 << i) == 0,
                };
                if settled {
                    // (the count cut short by the budget: unknown, so offered)
                    return counted.contains(&place) || case_math::budget::out();
                }
                // (unknown once the budget is spent: offered, and the run decides)
                !matches!(laid_out_as(&CaseSpec { vents: Some(place), ..*spec }, openings, true, false), Err(r) if !unknown(&r))
            })
            .collect();
        let mut choices = vec![NO_VENTS.to_string()];
        let mut left = Vec::new();
        for place in VENT_PLACES {
            if offered.contains(&place) { choices.push(place.name().to_string()) } else { left.push(place.name()) }
        }
        let mut vents = json!({"choices": choices});
        if !left.is_empty() {
            vents["hint"] = json!(format!("Not offered: {}: the case does not build with vents there (no room for 3 slots, or the case grew at it).", left.join(", ")));
        }
        if spec.vents.is_some_and(|w| !offered.contains(&w)) {
            vents["default"] = json!(NO_VENTS);
        }
        patch(reply, VENTS_KEY, vents);
    }
    // (the field's own hint keeps the choices left out and why)
    if !not_offered.is_empty() {
        let said: Vec<&str> = not_offered.iter().map(|(_, why)| why.as_str()).collect();
        let message = said.join(" ");
        patch(reply, line, json!({"hint": cut(&message)}));
        return Err(Refusal { field: not_offered[0].0, message });
    }
    match &result {
        Ok(laid) => {
            let size = format!("{} x {} x {} mm", shown(laid.outside_length()), shown(laid.outside_width()), shown(laid.outside_height()));
            patch(reply, line, json!({"hint": cut(&format!("Outside {size}; {}.", laid.screws_text()))}));
        }
        Err(refusal) => {
            patch(reply, line, json!({"hint": cut(&refusal.message)}));
            if is_case_field(refusal.field) {
                patch(reply, refusal.field, json!({"hint": cut(&refusal.message)}));
            }
        }
    }
    result
}

/// "a, b or c".
fn or_list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// The live line for a screw the hook's choices leave out (`fit`, for holes of `diameter`).
fn screw_not_offered(screw: Screw, fit: &[Screw], diameter: f64) -> String {
    let names: Vec<&str> = fit.iter().map(Screw::name).collect();
    format!("{} {} is not offered: {}: use {}.", field::BOARD_SCREW_TITLE, screw.name(), too_large(fit, diameter).trim_end_matches('.'), or_list(&names))
}

/// The hint of Board screw narrowed to `fit`: the others too large for holes of `diameter`.
fn too_large(fit: &[Screw], diameter: f64) -> String {
    let left: Vec<&str> = Screw::ALL.iter().filter(|s| !fit.contains(s)).map(Screw::name).collect();
    format!("{} too large for the board's {} mm holes.", left.join(" and ") + if left.len() == 1 { " is" } else { " are" }, shown(diameter))
}

/// `start`: in Create Case, what "Custom (from <board>)" starts from (`params::start_of`). Returns
/// the case the live line shows.
///
/// The defaults (the rules in the review of 0.1.1, 2026-12-06; `mod rules` below holds them): in
/// Edit Case each field's default is the value `read_edit` reads (set by the caller), and a patch
/// here gives another only where that value does not work (a screw the holes do not pass,
/// headers, an add-on or vents not offered, a standoff or spacing below the least), with the
/// reason in the hint. In Create Case a default fills only a field the person has not edited (and
/// a field a script leaves out): the board's values for Custom (from <board>), the screw, headers
/// and add-on `read_create` reads or the ones that work, an add-on's own spacing and height, the
/// standoff the board needs. The live line is worked out from `read_create` / `read_edit`'s case
/// with those same changes, so that it is the case the run builds.
fn catalogue_patches(reply: &mut Map<String, Value>, asked: &CaseSpec, openings: &[case_math::Opening], edit: bool, start: Option<&CaseSpec>) -> CaseSpec {
    // no board: the board's size is the inside's; what belongs to a board is greyed
    if asked.no_board {
        let why = json!({"enabled": false, "hint": "No board: the case is an inside size only."});
        for key in [field::CLEARANCE.key, field::BOARD_THICKNESS.key, field::OVERHANG.key, field::HOLE_DIAMETER.key, field::HOLE_SPACING_ALONG.key, field::HOLE_SPACING_ACROSS.key, field::HOLE_OFFSET_ALONG.key, field::HOLE_OFFSET_ACROSS.key, field::ADDON_SPACING.key, field::ADDON_HEIGHT.key, HOLES_KEY, HOLE_LIST_KEY, Pins::KEY, Addon::KEY] {
            patch(reply, key, why.clone());
        }
        patch(reply, field::BOARD_LENGTH.key, json!({"hint": "No board: the inside length."}));
        patch(reply, field::BOARD_WIDTH.key, json!({"hint": "No board: the inside width."}));
        patch(reply, field::STANDOFF_HEIGHT.key, json!({"hint": "No board: the height of the base's rim above its floor."}));
        patch(reply, field::ROOM_ABOVE.key, json!({"hint": "No board: the inside height above the base's rim."}));
        patch(reply, BOARD_KEY, json!({"choices": Board::choices_shown(None)}));
        let _ = live_line(reply, asked, openings, edit, &[]);
        return *asked;
    }
    // A value asked that the hook's choices leave out (a choice the person made before choosing
    // another board: SolidCraft keeps it, and refuses the run): the live line says so and why, as
    // for vents (the review of 0.1.1, 2026-12-06: it showed the case of the hook's default, which
    // the run does not build). The trials and the dependent values (the standoff, the add-on's
    // spacing) are worked out on the values the hook offers, once, below.
    let mut not_offered: Vec<(&'static str, String)> = Vec::new();
    // In Create Case a value at the schema's default is taken as one the person has not touched:
    // the dialog puts the hook's default in such a field, and a script's run leaving it out gets
    // that default, so the live line shows the case with the hook's default, not "not offered".
    // (The review of 0.1.1, 2026-12-06: the first call's line must be right on its own; SolidCraft
    // calls a command's hook again after filling in defaults only by its importer hooks' rule.
    // The Pico, LOLIN D1 mini, S2 mini, MKR and ItsyBitsy said "M2.5 is not offered ... use M2"
    // while the run built M2.) The cost: someone who chose that very value for another board and
    // then switches sees the case of the hook's default, while SolidCraft refuses their run, as
    // 0.1.0 showed it.
    let untouched = |at_default: bool| !edit && at_default;
    let named = asked.board.map_or_else(|| "this board".to_string(), |b| format!("the {}", b.name));
    // below the least an add-on needs: raised, as the run raises it and to the value the field's
    // patch below sends (Create Case: the add-on's own spacing; Edit Case: the least; the review
    // of 0.1.1, 2026-12-06: the first line used the least, 8.5 for a shield where the field got 11)
    let mut spec = *asked;
    if spec.addon.stacked() && spec.addon_spacing() < spec.addon.least_spacing() {
        spec = spec.with(&field::ADDON_SPACING, if edit { spec.addon.least_spacing() } else { spec.addon.spacing() });
    }
    // a screw the board's holes do not pass: the hook narrows the choice to the ones they do
    if let Some(b) = spec.board {
        let fit = b.screws_that_fit();
        if !fit.is_empty() && !fit.contains(&spec.screw) && !spec.board_applied().pins() {
            if !untouched(spec.screw == Screw::DEFAULT) {
                not_offered.push((BOARD_SCREW_KEY, screw_not_offered(spec.screw, &fit, b.hole_diameter)));
            }
            spec.screw = b.screw();
            spec.sizes = None;
        }
    }
    // Custom (from a board): the screw the run reads (`read_create`: the board's own for the
    // schema's M2.5 a script's run brings, `host_filled`; `read_edit`: the case's, or with another
    // board the case's if the board's holes pass it, else the board's own), kept if the case's
    // holes pass it (as the run decides: the Pico's are left out for its headers and the Nano
    // Every's take pins, so every screw), else the largest that does; the choices narrowed to
    // those. (0.1.1 at first gave no default, so the schema's M2.5 was refused for the LOLIN S2
    // mini's 2 mm holes; then the board's own in every Edit Case, a Pico case with M3 shrinking
    // from 69.8 to 68 mm; then Create Case's live line kept M2 for an M2.5 the person chose.)
    if let (None, Some(_)) = (spec.board, spec.from) {
        let fit = spec.screws_that_fit();
        if let (false, Some(&largest)) = (fit.contains(&spec.screw), fit.last()) {
            not_offered.push((BOARD_SCREW_KEY, screw_not_offered(spec.screw, &fit, spec.hole_diameter())));
            spec.screw = largest;
            spec.sizes = None;
        }
        let mut field = json!({"default": spec.screw.name()});
        if !fit.is_empty() && fit.len() < Screw::ALL.len() {
            let names: Vec<&str> = fit.iter().map(Screw::name).collect();
            field["choices"] = json!(names);
            field["hint"] = json!(too_large(&fit, spec.hole_diameter()));
        }
        patch(reply, BOARD_SCREW_KEY, field);
    }
    // (raised for the trials as the run raises it; the field's patch is worked out below, once,
    // from the headers and add-on used)
    spec = spec.with(&field::STANDOFF_HEIGHT, spec.standoff_height().max(standoff_needed(&spec)));
    let board = spec.board;
    // (rounded to the hundredth, as the run reads them and the case stores them: the BeagleBone
    // Black's 1.575 mm thickness is 1.58, the NodeMCU's 2.921 mm holes 2.92)
    let applied = spec.board_applied().rounded();
    // pressers and ledges depend on where the headers are: a layout tells
    let on_pressers = applied.board_screws() < 2;
    if let Some(b) = board {
        let why = format!("Set by the board, {}: choose {} to change it.", b.choice(), b.custom_from());
        let lock = |reply: &mut Map<String, Value>, key: &str, value: Value| {
            patch(reply, key, json!({"value": value, "default": value, "enabled": false, "hint": why}))
        };
        lock(reply, field::BOARD_LENGTH.key, json!(applied.board_length()));
        lock(reply, field::BOARD_WIDTH.key, json!(applied.board_width()));
        lock(reply, field::OVERHANG.key, json!(applied.overhang()));
        lock(reply, HOLES_KEY, json!(applied.kind.name()));
        lock(reply, HOLE_LIST_KEY, json!(applied.list.text()));
        let unused = json!({"enabled": false, "hint": if b.holes.is_empty() { "The board has no mounting holes." } else { "The board's holes are given as a list." }});
        for f in [&field::HOLE_SPACING_ALONG, &field::HOLE_SPACING_ACROSS, &field::HOLE_OFFSET_ALONG, &field::HOLE_OFFSET_ACROSS] {
            patch(reply, f.key, unused.clone());
        }
        if b.holes.is_empty() {
            patch(reply, field::HOLE_DIAMETER.key, unused.clone());
        } else {
            lock(reply, field::HOLE_DIAMETER.key, json!(applied.hole_diameter()));
        }
        match b.thickness {
            Some(_) => lock(reply, field::BOARD_THICKNESS.key, json!(applied.board_thickness())),
            None => patch(reply, field::BOARD_THICKNESS.key, json!({"hint": format!("The maker of the {} gives no thickness: measure yours.", b.name)})),
        }
        let fit = b.screws_that_fit();
        if !b.holes.is_empty() && !applied.pins() && fit.len() < Screw::ALL.len() && !fit.is_empty() {
            let names: Vec<&str> = fit.iter().map(Screw::name).collect();
            let default = if fit.contains(&spec.screw) { spec.screw } else { b.screw() };
            let mut screw = json!({"choices": names, "hint": too_large(&fit, b.hole_diameter)});
            // (in Edit Case only a screw the holes do not pass is replaced, `asked`'s)
            if !edit || default != asked.screw {
                screw["default"] = json!(default.name());
            }
            patch(reply, BOARD_SCREW_KEY, screw);
        }
    }
    // Custom (from a board): the board's values to start from, each the person's to change. In
    // Create Case they are the fields' defaults, as `read_create` starts from them
    // (`params::start_of`; the review of 0.1.1: the hook's own start, worked out with the screw
    // chosen, gave the NodeMCU's holes for M2 while the run left them out for its headers, and a
    // script's run built 54.26 x 31.4 where the live line showed 36.9). In Edit Case the defaults
    // are `read_edit`'s (set by the caller): the case's own values, or the new board's.
    if let (None, Some(f)) = (board, spec.from) {
        let hint = json!({"hint": format!("From the {}: yours to change.", f.name)});
        let from = |reply: &mut Map<String, Value>, key: &str, value: Value| {
            if start.is_some() {
                patch(reply, key, json!({"default": value}));
            }
            patch(reply, key, hint.clone());
        };
        // (as `case_params` writes them, rounded as `read_create` compares them)
        let start = case_params(&start.copied().unwrap_or(spec));
        let mut keys = vec![field::BOARD_LENGTH.key, field::BOARD_WIDTH.key, field::OVERHANG.key, HOLES_KEY, HOLE_LIST_KEY, field::HOLE_DIAMETER.key];
        if f.thickness.is_some() {
            keys.push(field::BOARD_THICKNESS.key);
        }
        for key in keys {
            from(reply, key, start[key].clone());
        }
    }
    patch(reply, BOARD_KEY, json!({"choices": Board::choices_shown(board.or(spec.from))}));
    // the case as asked first, so that the budget goes to the live line before the trials
    let _ = laid_out(&spec, openings, true);
    // the headers that work
    let mut offered = Vec::new();
    let mut reasons = Vec::new();
    // without a board of the catalogue the headers have no rows: every choice works, untried
    for pins in Pins::ALL.into_iter().filter(|_| board.is_some()) {
        let allowed = board.is_none_or(|b| b.pins_offered().contains(&pins));
        let result = if allowed { works(&CaseSpec { pins, ..spec }, openings, on_pressers).map(|_| ()) } else { Err(Refusal { field: Pins::KEY, message: "its headers are soldered on its top by its maker".into() }) };
        match result {
            Ok(()) => offered.push(pins.name()),
            Err(why) if unknown(&why) => offered.push(pins.name()),
            Err(why) => reasons.push((pins.name(), first_sentence(&why.message).to_string())),
        }
    }
    if !offered.is_empty() && offered.len() < Pins::ALL.len() {
        let default = if offered.contains(&spec.pins.name()) { spec.pins.name() } else if offered.contains(&"up") { "up" } else { offered[0] };
        let listed: Vec<String> = reasons.iter().map(|(name, why)| format!("{name}: {why}")).collect();
        let mut headers = json!({"choices": offered, "hint": cut(&format!("Not offered: {}.", listed.join(" · ")))});
        if !edit || default != spec.pins.name() {
            headers["default"] = json!(default);
        }
        patch(reply, Pins::KEY, headers);
        if let Some((name, why)) = reasons.iter().find(|(name, _)| *name == spec.pins.name() && !untouched(spec.pins == Pins::DEFAULT)) {
            not_offered.push((Pins::KEY, format!("{} {name} is not offered for {named}: {why}: use {}.", Pins::TITLE, or_list(&offered))));
        }
        spec.pins = Pins::from_name(default).expect("a name");
        spec = spec.with(&field::STANDOFF_HEIGHT, asked.standoff_height().max(standoff_needed(&spec)));
    }
    // the add-ons that fit
    let mut offered = Vec::new();
    let mut reasons = Vec::new();
    for addon in Addon::ALL {
        let trial = CaseSpec { addon, ..spec }.with(&field::ADDON_SPACING, if spec.addon == addon { spec.addon_spacing() } else { addon.spacing() });
        let result = addon.fits(board, applied.board_screws() >= 2).map_err(|why| Refusal { field: Addon::KEY, message: why }).and_then(|_| works(&trial, openings, false).map(|_| ()));
        match result {
            Ok(()) => offered.push(addon.name()),
            Err(why) if unknown(&why) => offered.push(addon.name()),
            Err(why) => reasons.push((addon, first_sentence(&why.message).to_string())),
        }
    }
    if offered.len() < Addon::ALL.len() && offered.contains(&"none") {
        let listed: Vec<&str> = reasons.iter().map(|(_, why)| why.as_str()).collect();
        let mut addon = json!({"choices": offered, "hint": cut(&format!("Not offered: {}.", listed.join(" · ")))});
        if !offered.contains(&spec.addon.name()) || !edit {
            addon["default"] = json!(if offered.contains(&spec.addon.name()) { spec.addon.name() } else { "none" });
        }
        if !offered.contains(&spec.addon.name()) {
            if let Some((_, why)) = reasons.iter().find(|(a, _)| *a == spec.addon) {
                // (as the others: "why: use a or b"; `fits` names the add-on first)
                let why = why.strip_prefix(&format!("{}: ", spec.addon.name())).unwrap_or(why);
                not_offered.push((Addon::KEY, format!("{} {} is not offered for {named}: {why}: use {}.", Addon::TITLE, spec.addon.name(), or_list(&offered))));
            }
            spec.addon = Addon::None;
            spec = spec.with(&field::STANDOFF_HEIGHT, asked.standoff_height().max(standoff_needed(&spec)));
        }
        patch(reply, Addon::KEY, addon);
    }
    if spec.addon == Addon::None {
        for f in [&field::ADDON_SPACING, &field::ADDON_HEIGHT] {
            patch(reply, f.key, json!({"enabled": false, "hint": "No add-on chosen."}));
        }
    } else {
        let addon = spec.addon;
        if addon.stacked() {
            // the add-on's own spacing in Create Case (Rule B), the case's in Edit Case (Rule A);
            // below the least, raised: the `value` the same as the default (the review of 0.1.1,
            // 2026-12-06: Create Case gave the HAT+ over the Active Cooler `{value: 15, default: 16}`)
            let mut spacing = json!({"hint": format!("The {} needs at least {} mm.", addon.name(), shown(addon.least_spacing()))});
            let raised = if edit { addon.least_spacing() } else { addon.spacing() };
            if asked.addon_spacing() < addon.least_spacing() {
                spacing["value"] = json!(raised);
                spacing["default"] = json!(raised);
            } else if !edit {
                spacing["default"] = json!(raised);
            }
            patch(reply, field::ADDON_SPACING.key, spacing);
        } else {
            patch(reply, field::ADDON_SPACING.key, json!({"enabled": false, "hint": format!("The {} stands on the board.", addon.name())}));
        }
        if !edit {
            patch(reply, field::ADDON_HEIGHT.key, json!({"default": addon.parts()}));
        }
    }
    // the standoff the board needs, the room above, the outside size
    // worked out once, from the headers and add-on used: in Create Case what the board needs, at
    // least the schema's 5 (Rule B); in Edit Case the case's (Rule A); below what the board needs,
    // raised, the `value` the same as the default (the review of 0.1.1, 2026-12-06: Headers down
    // kept on a Raspberry Pi 4 gave `{value: 9, default: 5}`, the standoff going 9, 5, 9 for ever)
    let needed = standoff_needed(&spec);
    if needed > field::STANDOFF_HEIGHT.min {
        let at_least = if edit { needed } else { needed.max(field::STANDOFF_HEIGHT.default) };
        let mut standoff = json!({"hint": format!("At least {} mm for what hangs under the board.", shown(needed))});
        if asked.standoff_height() < needed {
            standoff["value"] = json!(at_least);
        }
        if !edit || asked.standoff_height() < needed {
            standoff["default"] = json!(at_least);
        }
        patch(reply, field::STANDOFF_HEIGHT.key, standoff);
    }
    spec = spec.with(&field::STANDOFF_HEIGHT, asked.standoff_height().max(needed));
    let result = live_line(reply, &spec, openings, edit, &not_offered);
    match result.map_err(|r| r.message) {
        Ok(laid) => {
            let size = format!("{} x {} x {} mm", shown(laid.outside_length()), shown(laid.outside_width()), shown(laid.outside_height()));
            let room = laid.room_asked();
            let hint = if case_math::rounded(room) > case_math::rounded(spec.room_asked()) {
                format!("Raised to {} mm for the board's parts, its openings and the add-on: the case is {size} outside.", shown(room))
            } else {
                format!("The case is {size} outside.")
            };
            patch(reply, field::ROOM_ABOVE.key, json!({"hint": hint}));
            if let Some(b) = board {
                let names: Vec<&str> = b.connectors.iter().map(|c| c.name).filter(|n| !b.on_request.contains(n)).collect();
                let what = if names.is_empty() { "no connectors to open".to_string() } else { format!("openings for {}", names.join(", ")) };
                patch(reply, BOARD_KEY, json!({"hint": cut(&format!("{}: {what}; {size} outside.", b.choice()))}));
            }
        }
        Err(why) => patch(reply, field::ROOM_ABOVE.key, json!({"hint": cut(&why)})),
    }
    spec
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::{FakeHost, Host};

    pub(super) fn storage(host: &mut FakeHost) -> Value {
        host.run("storage.get", json!({})).unwrap()
    }

    fn two_cases() -> FakeHost {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({})).unwrap();
        crate::entries::execute(&mut host, "create", &json!({"wall": 3, "board_screw": "M3", "pos_y": 100})).unwrap();
        host
    }

    #[test]
    fn edit_case_opens_with_the_case_s_own_values() {
        let mut host = two_cases();
        let storage = storage(&mut host);
        let reply = update_fields("edit", &json!({"case": "c2"}), &storage);
        assert_eq!(
            (&reply["wall"], &reply["board_screw"], &reply["pos_y"]),
            (&json!({"default": 3.0}), &json!({"default": "M3"}), &json!({"default": 100.0}))
        );
        assert_eq!(reply["case"], json!({"hint": "Case c2: 93 x 64 x 26.6 mm outside, no openings."}));
        // every field of the dialog has its default (the board too), the add-on's fields are
        // greyed while it has none, and nothing else is patched
        assert_eq!(reply.as_object().unwrap().len(), case_math::FIELDS.len() + 10);
        assert_eq!(reply["board"]["default"], "Custom");
        // the live line under the fields: the outside and the screws
        assert_eq!(reply["rebuild_anyway"], json!({"hint": "Outside 93 x 64 x 26.6 mm; screws: 4 M3 countersunk screws from below, 12 or 14 mm."}));
        assert_eq!(reply["board"]["choices"].as_array().unwrap().len(), 2 + case_math::catalogue::BOARDS.len());
        assert_eq!(reply["addon_spacing"], json!({"default": 8.0, "enabled": false, "hint": "No add-on chosen."}));
        assert_eq!(reply["headers"], json!({"default": "up"}));
        // by a picked body
        let reply = update_fields("edit", &json!({"body": [{"type": "body", "name": "c1 Cover"}]}), &storage);
        assert_eq!(reply["wall"], json!({"default": 2.0}));
    }

    #[test]
    fn add_opening_leaves_the_wall_of_a_picked_face_to_the_run() {
        let mut host = two_cases();
        let storage = storage(&mut host);
        let face = json!([{"type": "face", "body": "c1 Cover", "index": 3, "point": [91.0, 30.0, 15.0]}]);
        let reply = update_fields("opening", &json!({"face": face}), &storage);
        assert!(reply.get("wall").is_none());
        assert_eq!(reply["case"], json!({"hint": "Case c1: 91 x 62 x 26.6 mm outside, no openings."}));
    }

    #[test]
    fn what_cannot_be_read_gets_no_patch() {
        let mut host = two_cases();
        let good = storage(&mut host);
        // two cases and none chosen; a case that is not there; another entry
        assert_eq!(update_fields("edit", &json!({}), &good), json!({}));
        assert_eq!(update_fields("edit", &json!({"case": "c9"}), &good), json!({}));
        assert_eq!(update_fields("list", &json!({}), &good), json!({}));
        // Create Case reads no case
        assert!(update_fields("create", &json!({"case": "c1"}), &good).get("case").is_none());
        // no data, unreadable data, values that are no object
        assert_eq!(update_fields("edit", &json!({}), &json!({"document": null})), json!({}));
        assert_eq!(update_fields("edit", &json!({}), &json!({"document": "?"})), json!({}));
        assert_eq!(update_fields("edit", &json!(null), &json!(null)), json!({}));
        assert_eq!(update_fields("create", &json!(null), &json!(null)), json!({}));
        assert_eq!(update_fields("create", &json!({"wall": "thick"}), &json!(null)), json!({}));
    }

    /// The patches a reply may hold, as SolidCraft takes them: a hint of one line within 1024
    /// bytes, choices that are among the field's `oneOf` options in their order (SolidCraft
    /// narrows no field declared otherwise, and throws the whole reply away), a default among them;
    /// a field's `value` and `default` the same (the review of 0.1.1, 2026-12-06: Headers down
    /// kept on a Raspberry Pi 4 got Standoff height `{value: 9, default: 5}`, and the dialog's
    /// standoff went 9, 5, 9 for ever). And the dialog settles from `values`: with none of the
    /// fields the person's, the reply's values and defaults taken and the hook called again until
    /// they stay (SolidCraft's plugin reference: "If applying an update changes the visible
    /// values, the host calls the hook again").
    pub(super) fn check_reply(entry: &str, values: &Value, storage: &Value, reply: &Value) {
        check_reply_alone(entry, reply);
        let Value::Object(values) = values else { return };
        let mut values = values.clone();
        let mut reply = reply.clone();
        for _ in 0..8 {
            let mut changed = false;
            for (key, p) in reply.as_object().unwrap() {
                if let Some(v) = p.get("value").or_else(|| p.get("default")) {
                    if values.get(key) != Some(v) {
                        values.insert(key.clone(), v.clone());
                        changed = true;
                    }
                }
            }
            if !changed {
                return;
            }
            reply = update_fields(entry, &Value::Object(values.clone()), storage);
            check_reply_alone(entry, &reply);
        }
        panic!("{entry}: the dialog's values do not settle: {values:?}");
    }

    /// The hook's reply to `values`, checked (`check_reply`).
    pub(super) fn checked(entry: &str, values: &Value, storage: &Value) -> Value {
        let reply = update_fields(entry, values, storage);
        check_reply(entry, values, storage, &reply);
        reply
    }

    fn check_reply_alone(entry: &str, reply: &Value) {
        let manifest: Value = serde_json::from_str(include_str!("../../../casewright/plugin.json")).unwrap();
        let schema = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == entry).unwrap();
        let properties = &schema["input_schema"]["properties"];
        for (key, p) in reply.as_object().unwrap() {
            if key == "case" && entry == "create" {
                continue;
            }
            assert!(properties.get(key).is_some(), "{entry}: {key} is no field");
            if let Some(hint) = p.get("hint").and_then(Value::as_str) {
                assert!(hint.len() <= 1024 && !hint.contains('\n') && !hint.contains('\t'), "{key}: {hint}");
            }
            if let (Some(value), Some(default)) = (p.get("value"), p.get("default")) {
                assert_eq!(value, default, "{entry}: {key} has a value other than its default: {reply}");
            }
            if let Some(choices) = p.get("choices").and_then(Value::as_array) {
                let declared = &properties[key];
                assert!(declared.get("enum").is_none(), "{entry}: the hook narrows {key}, declared with enum: SolidCraft ignores the reply");
                let options: Vec<&Value> = declared["oneOf"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{entry}: the hook narrows {key}, which has no oneOf"))
                    .iter()
                    .map(|o| &o["const"])
                    .collect();
                let places: Vec<usize> = choices.iter().map(|c| options.iter().position(|o| *o == c).unwrap_or_else(|| panic!("{key}: {c} is no option"))).collect();
                assert!(places.windows(2).all(|w| w[0] < w[1]), "{key}: {choices:?}");
                assert!(!choices.is_empty());
                if let Some(default) = p.get("default") {
                    assert!(choices.contains(default), "{key}: default {default} not among {choices:?}");
                }
            }
        }
    }

    /// The review of the 0.1.0 release: a Raspberry Pi 4 with a HAT, the reply SolidCraft now
    /// takes (`tools/hook-run.py` sees its choices and defaults applied headless; the hints, this
    /// live line among them, only show in the app).
    #[test]
    fn a_pi_4_with_a_hat_gets_its_screws_in_the_live_line() {
        let reply = checked("create", &json!({"board": "Raspberry Pi 4 Model B (complete)", "addon": "HAT"}), &json!(null));
        assert_eq!(reply["board_screw"]["choices"], json!(["M2", "M2.5"]));
        assert_eq!(reply["headers"]["choices"], json!(["up"]));
        assert_eq!(reply["addon_spacing"]["default"], 11.0);
        assert_eq!(reply["board_length"]["enabled"], false);
        assert_eq!(reply[LINE_CREATE]["hint"], "Outside 91 x 62 x 28.6 mm; screws: 4 M2.5 countersunk screws from below, 22 or 25 mm.");
    }

    /// Custom (from a board): the screw shown if the board's holes pass it, else the board's own,
    /// as the field's default, which SolidCraft takes for a screw a script leaves out (the review
    /// of 0.1.1: the schema's M2.5, or a Pi 4 case's in Edit Case, was refused for the LOLIN S2
    /// mini's 2 mm holes, and kept for the Pico's 2.1 mm ones, the case 0.9 mm longer).
    #[test]
    fn custom_from_a_board_gets_a_screw_its_holes_pass() {
        let s2 = "Custom (from LOLIN S2 mini)";
        // Create Case: as SolidCraft fills in the schema's default, and with it left out
        for values in [json!({"board": s2, "board_screw": "M2.5"}), json!({"board": s2})] {
            let reply = checked("create", &values, &json!(null));
            assert_eq!(reply["board_screw"], json!({"default": "M2", "choices": ["M2"], "hint": "M2.5 and M3 are too large for the board's 2 mm holes."}), "{values}");
            // the line: M2.5 not offered while the field holds it (the person's, kept by
            // SolidCraft, and refused in the run; or the schema's, which the default replaces)
            let line = reply[LINE_CREATE]["hint"].as_str().unwrap();
            if values.get("board_screw").is_some() {
                assert_eq!(line, "Board screw M2.5 is not offered: M2.5 and M3 are too large for the board's 2 mm holes: use M2.");
            } else {
                assert!(line.starts_with("Outside 45.8 x 31.4 x 26.6 mm"), "{line}");
            }
        }
        // the dialog's first call, every other field at the schema's default (`host_filled`): the case
        let mut opened = super::rules::schema_defaults("create");
        opened["board"] = json!(s2);
        let reply = checked("create", &opened, &json!(null));
        assert!(reply[LINE_CREATE]["hint"].as_str().unwrap().starts_with("Outside 45.8 x 31.4 x 26.6 mm"), "{}", reply[LINE_CREATE]);
        // a screw the holes pass is kept: the Pi 4's 2.7 mm holes, M2 asked
        let reply = update_fields("create", &json!({"board": "Custom (from Raspberry Pi 4 Model B)", "board_screw": "M2"}), &json!(null));
        assert_eq!(reply["board_screw"]["default"], "M2");
        // holes the person made larger take larger screws
        let reply = update_fields("create", &json!({"board": s2, "board_screw": "M3", "hole_diameter": 3.2}), &json!(null));
        assert_eq!(reply["board_screw"], json!({"default": "M3"}));
        // Edit Case from a Pi 4 case (M2.5): to the S2 mini, M2; the Pico's holes are left out
        // for its headers and the Nano Every's take pins, so the board's own, M2, holds the
        // cover's columns, and every screw is offered
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({"board": "raspberry-pi-4b"})).unwrap();
        let storage = storage(&mut host);
        for (board, choices) in [(s2, Some(json!(["M2"]))), ("Custom (from Raspberry Pi Pico, Pico W, Pico 2)", None), ("Custom (from Arduino Nano Every)", None)] {
            for values in [json!({"case": "c1", "board": board}), json!({"case": "c1", "board": board, "board_screw": "M2.5"})] {
                let reply = checked("edit", &values, &storage);
                assert_eq!(reply["board_screw"]["default"], "M2", "{values}");
                assert_eq!(reply["board_screw"].get("choices"), choices.as_ref(), "{values}");
            }
        }
    }

    /// The outside of a reply's `outside`, as the live line gives it.
    fn outside_shown(reply: &Value) -> String {
        let o = &reply["outside"];
        let n = |k: &str| shown(o[k].as_f64().unwrap());
        format!("Outside {} x {} x {} mm", n("length"), n("width"), n("height"))
    }

    /// Edit Case of a Custom (from <board>) case with the board unchanged keeps the case's screw,
    /// and its size, as 0.1.0 did (the review of the Custom-from fix: the hook gave the board's
    /// own screw, M2, as the default for every edit, so `{case: c1}` alone shrank a Pico case
    /// with M3 from 69.8 to 68 mm). The Pico's holes are left out for its headers and the Nano
    /// Every's take pins: the case's holes pass every screw.
    #[test]
    fn edit_case_keeps_a_custom_from_case_s_screw() {
        for (board, screw) in [("Custom (from Raspberry Pi Pico, Pico W, Pico 2)", "M3"), ("Custom (from Raspberry Pi Pico, Pico W, Pico 2)", "M2.5"), ("Custom (from Arduino Nano Every)", "M2.5"), ("Custom (from Arduino Nano Every)", "M3")] {
            let mut host = FakeHost::default();
            let made = crate::entries::execute(&mut host, "create", &json!({"board": board, "board_screw": screw})).unwrap();
            let storage = storage(&mut host);
            for values in [json!({"case": "c1"}), json!({"case": "c1", "board_screw": screw}), json!({"case": "c1", "room_above": 12})] {
                let reply = checked("edit", &values, &storage);
                assert_eq!(reply["board_screw"]["default"], screw, "{board} {values}");
                let line = reply[LINE_EDIT]["hint"].as_str().unwrap();
                let length_width = outside_shown(&made).rsplit_once(" x ").unwrap().0.to_string();
                assert!(line.starts_with(&length_width), "{board} {values}: {line}, made {}", outside_shown(&made));
                assert!(line.contains(&format!("{screw} countersunk")), "{board} {values}: {line}");
            }
        }
    }

    /// Create Case's live line shows the case the run builds: a screw the person chose that the
    /// case's holes pass is kept (the review of the Custom-from fix: Custom (from Pico) with M3
    /// showed M2's outside, 68 mm, while the run built 69.8 with M3). The schema's M2.5, which
    /// the dialog shows untouched, still gives way to the board's own where its holes do not pass it.
    #[test]
    fn create_case_s_live_line_has_the_screw_the_run_builds() {
        let pico = "Custom (from Raspberry Pi Pico, Pico W, Pico 2)";
        let every = "Custom (from Arduino Nano Every)";
        for (values, screw) in [
            (json!({"board": pico, "board_screw": "M3"}), "M3"),
            (json!({"board": every, "board_screw": "M3"}), "M3"),
            (json!({"board": pico}), "M2"),
            (json!({"board": "Custom (from Raspberry Pi 4 Model B)", "board_screw": "M2"}), "M2"),
        ] {
            let reply = checked("create", &values, &json!(null));
            assert_eq!(reply["board_screw"]["default"], screw, "{values}");
            let made = crate::entries::execute(&mut FakeHost::default(), "create", &json!({"board": values["board"], "board_screw": screw})).unwrap();
            let line = reply[LINE_CREATE]["hint"].as_str().unwrap();
            assert!(line.starts_with(&outside_shown(&made)), "{values}: {line}, made {}", outside_shown(&made));
            assert!(line.contains(&format!("{screw} countersunk")), "{values}: {line}");
        }
    }

    /// Every field the hook narrows, in each entry with a hook, is one SolidCraft lets it narrow
    /// (declared with `oneOf`), and the hook's replies are ones it takes. The review of the 0.1.0
    /// release: its fields were declared with `enum`, so SolidCraft 0.56.0 threw every reply of
    /// the hook away ("hook choices need schema oneOf consts"), and this list is what it narrows.
    #[test]
    fn every_field_the_hook_narrows_is_declared_with_one_of() {
        use std::collections::BTreeSet;
        let mut narrowed = BTreeSet::new();
        let mut see = |entry: &str, reply: Value| {
            for (key, p) in reply.as_object().unwrap() {
                if p.get("choices").is_some() {
                    narrowed.insert(format!("{entry} {key}"));
                }
            }
        };
        // Create Case: every board; a cover too low for vents in the walls
        for board in case_math::catalogue::BOARDS {
            see("create", checked("create", &json!({"board": board.id}), &json!(null)));
        }
        see("create", checked("create", &json!({"room_above": 6}), &json!(null)));
        // Edit Case and Add Opening on a case of the catalogue, one started from a board, a board
        // that grows at a wall for its columns, a board of one's own
        for given in [json!({"board": "raspberry-pi-4b"}), json!({"board": "Custom (from Raspberry Pi 4 Model B)"}), json!({"board": "lolin-d1-mini"}), json!({})] {
            let mut host = FakeHost::default();
            crate::entries::execute(&mut host, "create", &given).unwrap();
            let stored = storage(&mut host);
            see("edit", checked("edit", &json!({"case": "c1"}), &stored));
            see("edit", checked("edit", &json!({"case": "c1", "room_above": 6}), &stored));
            see("opening", checked("opening", &json!({}), &stored));
            see("opening", checked("opening", &json!({"width": 12}), &stored));
        }
        let expected = [
            "create addon", "create board", "create board_screw", "create headers", "create vents",
            "edit addon", "edit board", "edit board_screw", "edit grow_at", "edit headers", "edit vents",
            "opening connector", "opening wall",
        ];
        assert_eq!(narrowed.iter().map(String::as_str).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn a_board_from_the_catalogue_greys_what_it_sets() {
        let reply = checked("create", &json!({"board": "Raspberry Pi 4 Model B (complete)"}), &json!(null));
        let why = "Set by the board, Raspberry Pi 4 Model B (complete): choose Custom (from Raspberry Pi 4 Model B) to change it.";
        assert_eq!(reply["board_length"], json!({"value": 85.0, "default": 85.0, "enabled": false, "hint": why}));
        assert_eq!(reply["hole_list"]["value"], "3.5, 3.5; 61.5, 3.5; 3.5, 52.5; 61.5, 52.5");
        assert_eq!(reply["holes"]["value"], "list");
        assert_eq!(reply["hole_spacing_along"], json!({"enabled": false, "hint": "The board's holes are given as a list."}));
        // its maker gives no thickness: the field stays the person's
        assert_eq!(reply["board_thickness"], json!({"hint": "The maker of the Raspberry Pi 4 Model B gives no thickness: measure yours."}));
        // M3 does not pass its 2.7 mm holes
        assert_eq!(reply["board_screw"], json!({"choices": ["M2", "M2.5"], "default": "M2.5", "hint": "M3 is too large for the board's 2.7 mm holes."}));
        // its header is soldered on its top
        assert_eq!(reply["headers"]["choices"], json!(["up"]));
        assert_eq!(reply["addon"]["choices"], json!(["none", "HAT", "own board on spacers", "fan or heatsink"]));
        assert_eq!(reply["room_above"]["hint"], "Raised to 18 mm for the board's parts, its openings and the add-on: the case is 91 x 62 x 28.6 mm outside.");
        assert!(reply["board"]["hint"].as_str().unwrap().starts_with("Raspberry Pi 4 Model B (complete): openings for USB-C power, micro-HDMI 0"));
        // a HAT: its spacing and parts
        let reply = checked("create", &json!({"board": "raspberry-pi-4b", "addon": "HAT"}), &json!(null));
        assert_eq!(reply["addon_spacing"], json!({"hint": "The HAT needs at least 8 mm.", "default": 11.0}));
        assert_eq!(reply["addon_height"], json!({"default": 5.0}));
        // Custom: every field free, the add-ons that need a board of their kind left out
        let reply = checked("create", &json!({"board": "Custom"}), &json!(null));
        assert!(reply.get("board_length").is_none() && reply.get("headers").is_none());
        assert_eq!(reply["addon"]["choices"], json!(["none", "own board on spacers", "fan or heatsink"]));
        // the board choices: Custom and the boards, each "Custom (from ...)" only for the board chosen
        assert_eq!(reply["board"]["choices"].as_array().unwrap().len(), 2 + case_math::catalogue::BOARDS.len());
    }

    #[test]
    fn the_live_line_gives_the_outside_and_the_screws_and_a_range_message_shows_at_its_field() {
        let reply = checked("create", &json!({}), &json!(null));
        assert_eq!(reply["extra_above"], json!({"hint": "Outside 91 x 62 x 26.6 mm; screws: 4 M2.5 countersunk screws from below, 12 or 14 mm."}));
        let reply = checked("create", &json!({"wall": 30}), &json!(null));
        let message = reply["wall"]["hint"].as_str().unwrap();
        assert!(message.starts_with("Wall 30 mm is too large: use "), "{message}");
        assert_eq!(reply["extra_above"]["hint"], message);
        // a board without holes: the corner columns' screws, on the first call (the schema's M2.5
        // untouched is not "not offered": the line has the hook's M2)
        let reply = checked("create", &json!({"board": "lolin-d1-mini", "board_screw": "M2.5"}), &json!(null));
        assert!(reply["extra_above"]["hint"].as_str().unwrap().contains("M2 countersunk screws from below"), "{}", reply["extra_above"]);
    }

    #[test]
    fn no_board_greys_what_belongs_to_a_board() {
        let reply = checked("create", &json!({"board": "No board (inside size only)"}), &json!(null));
        for key in ["clearance", "board_thickness", "holes", "headers", "addon"] {
            assert_eq!(reply[key]["enabled"], false, "{key}");
        }
        assert_eq!(reply["board_length"]["hint"], "No board: the inside length.");
        assert!(reply[LINE_CREATE]["hint"].as_str().unwrap().starts_with("Outside "), "{}", reply[LINE_CREATE]);
    }

    #[test]
    fn vents_are_offered_only_where_three_slots_fit() {
        let reply = update_fields("create", &json!({}), &json!(null));
        assert_eq!(reply["vents"], json!({"choices": ["none", "Top", "Front", "Back", "Left", "Right"]}));
        // a low cover: the Top only
        let reply = checked("create", &json!({"room_above": 6, "vents": "Front"}), &json!(null));
        assert_eq!(reply["vents"]["choices"], json!(["none", "Top"]));
        assert_eq!(reply["vents"]["default"], "none");
        // the refusal of the place asked shows at the field
        assert!(reply["vents"]["hint"].as_str().unwrap().starts_with("Vents on the Front wall have room for fewer than 3 slots"), "{}", reply["vents"]);
        let reply = update_fields("create", &json!({"room_above": 6}), &json!(null));
        assert!(reply["vents"]["hint"].as_str().unwrap().starts_with("Not offered: Front, Back, Left, Right"));
    }

    /// The review of 2026-12-05, N6: in Create Case a wall the case would grow at is offered
    /// for vents when the case then grows elsewhere and builds; each place offered builds, each
    /// left out does not.
    #[test]
    fn vents_are_offered_exactly_where_they_build() {
        for given in [json!({"holes": "none"}), json!({"holes": "none", "board_length": 30, "board_width": 20}), json!({"board": "LOLIN D1 mini V4 (size and holes)"})] {
            let reply = update_fields("create", &given, &json!(null));
            let offered = reply["vents"]["choices"].as_array().unwrap();
            for place in ["Top", "Front", "Back", "Left", "Right"] {
                let mut with = given.clone();
                with["vents"] = json!(place);
                let spec = crate::params::read_case(&with).unwrap();
                let builds = laid_out(&spec, &[], true).is_ok();
                assert_eq!(offered.contains(&json!(place)), builds, "{given} {place}");
            }
        }
    }

    #[test]
    fn custom_from_a_board_starts_from_its_values_and_leaves_them_free() {
        let reply = update_fields("create", &json!({"board": "Raspberry Pi 4 Model B (complete)"}), &json!(null));
        let choices = reply["board"]["choices"].as_array().unwrap();
        assert_eq!(choices.len(), 3 + case_math::catalogue::BOARDS.len());
        let at = choices.iter().position(|c| c == "Raspberry Pi 4 Model B (complete)").unwrap();
        assert_eq!(choices[at + 1], "Custom (from Raspberry Pi 4 Model B)");
        let reply = checked("create", &json!({"board": "Custom (from Raspberry Pi 4 Model B)", "board_length": 90}), &json!(null));
        assert_eq!(reply["board_length"], json!({"default": 85.0, "hint": "From the Raspberry Pi 4 Model B: yours to change."}));
        assert_eq!(reply["hole_list"]["default"], "3.5, 3.5; 61.5, 3.5; 3.5, 52.5; 61.5, 52.5");
        assert_eq!(reply["holes"]["default"], "list");
        assert!(reply["board"]["choices"].as_array().unwrap().contains(&json!("Custom (from Raspberry Pi 4 Model B)")));
        // nothing greyed: the fields are the person's
        assert!(reply.as_object().unwrap().values().all(|p| p.get("enabled") != Some(&json!(false)) || p["hint"] == "No add-on chosen."), "{reply}");
    }

    #[test]
    fn only_what_holds_the_board_is_offered() {
        // the ItsyBitsy's pin rows leave no end to hold with headers
        let reply = checked("create", &json!({"board": "adafruit-itsybitsy"}), &json!(null));
        assert_eq!(reply["headers"]["choices"], json!(["none"]));
        assert_eq!(reply["headers"]["default"], "none");
        assert!(reply["headers"]["hint"].as_str().unwrap().starts_with("Not offered: up: The board's holes and the corner columns leave no room"));
        // a board on pressers takes no board over it
        let reply = checked("create", &json!({"board": "esp32-devkitc-v4"}), &json!(null));
        assert_eq!(reply["addon"]["choices"], json!(["none", "fan or heatsink"]));
        assert!(reply.get("headers").is_none(), "{}", reply["headers"]);
        // headers down: the standoff the pins need
        let reply = update_fields("create", &json!({"board": "esp32-devkitc-v4", "headers": "down"}), &json!(null));
        assert_eq!(reply["standoff_height"], json!({"value": 9.0, "hint": "At least 9 mm for what hangs under the board.", "default": 9.0}));
        // the D1 mini's 2 mm holes take M2 only
        let reply = checked("create", &json!({"board": "lolin-d1-mini"}), &json!(null));
        assert_eq!(reply["board_screw"]["choices"], json!(["M2"]));
        assert_eq!(reply["board_screw"]["default"], "M2");
    }

    /// Every board of the catalogue, with each header choice and add-on the hook offers: the
    /// reply is one SolidCraft takes.
    #[test]
    fn every_board_s_reply_is_taken() {
        for board in case_math::catalogue::BOARDS {
            let reply = checked("create", &json!({"board": board.id}), &json!(null));
            let addons = reply["addon"]["choices"].as_array().cloned().unwrap_or_else(|| vec![json!("none")]);
            for addon in addons {
                // the first call, the schema's screw and headers untouched
                let reply = checked("create", &json!({"board": board.id, "addon": addon, "board_screw": "M2.5", "headers": "up"}), &json!(null));
                assert!(!reply["room_above"]["hint"].as_str().unwrap().contains("use"), "{} {addon}: {}", board.id, reply["room_above"]);
            }
        }
    }

    /// The review of 2026-12-05, N3: only connectors whose opening builds are offered; the
    /// others are named with the reason.
    #[test]
    fn add_opening_offers_only_connectors_that_build() {
        for given in [json!({"board": "Custom (from Raspberry Pi 4 Model B)", "board_length": 70, "holes": "none"}), json!({"board": "Custom (from Raspberry Pi 4 Model B)"})] {
            let mut host = FakeHost::default();
            crate::entries::execute(&mut host, "create", &given).unwrap();
            let stored = storage(&mut host);
            let reply = update_fields("opening", &json!({}), &stored);
            let offered: Vec<String> = reply["connector"]["choices"].as_array().unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
            assert!(offered.len() > 1, "{given}: {}", reply["connector"]);
            for name in offered.iter().skip(1) {
                let mut h2 = host.clone();
                assert!(crate::entries::execute(&mut h2, "opening", &json!({"connector": name})).is_ok(), "{given}: {name}");
            }
            if offered.len() < 9 {
                assert!(reply["connector"]["hint"].as_str().unwrap().contains("not offered: "), "{}", reply["connector"]);
            }
        }
    }

    /// The review of 2026-12-05, D1 mini: its reset button is not opened by Create Case and is
    /// offered by name when it builds; extra room at the Back of at least the columns' growth
    /// holds the corner columns there, so the button builds.
    #[test]
    fn the_d1_mini_s_reset_button_is_offered_when_it_builds() {
        let mut host = FakeHost::default();
        let reply = crate::entries::execute(&mut host, "create", &json!({"board": "LOLIN D1 mini V4 (size and holes)"})).unwrap();
        assert_eq!(reply["openings"].as_array().unwrap().len(), 2);
        let offer = update_fields("opening", &json!({}), &storage(&mut host));
        assert!(!offer["connector"]["choices"].as_array().unwrap().contains(&json!("Reset button")), "{}", offer["connector"]);
        assert!(offer["connector"]["hint"].as_str().unwrap().contains("Reset button: "), "{}", offer["connector"]);
        let mut host = FakeHost::default();
        let made = crate::entries::execute(&mut host, "create", &json!({"board": "LOLIN D1 mini V4 (size and holes)", "extra_left": 6, "extra_back": 6})).unwrap();
        let offer = update_fields("opening", &json!({}), &storage(&mut host));
        assert!(offer["connector"]["choices"].as_array().unwrap().contains(&json!("Reset button")), "{} {made}", offer["connector"]);
        let reply = crate::entries::execute(&mut host, "opening", &json!({"connector": "Reset button"})).unwrap();
        assert_eq!(reply["openings"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn add_opening_offers_the_board_s_connectors_not_yet_open() {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &json!({"board": "raspberry-pi-4b"})).unwrap();
        let reply = update_fields("opening", &json!({}), &storage(&mut host));
        assert_eq!(reply["connector"]["choices"], json!(["my own"]));
        assert!(reply["connector"]["hint"].as_str().unwrap().contains("already open: 3.5 mm audio/video jack (opening 4)"), "{}", reply["connector"]);
        crate::entries::execute(&mut host, "remove-opening", &json!({"opening": 2})).unwrap();
        let stored = storage(&mut host);
        let reply = update_fields("opening", &json!({}), &stored);
        assert_eq!(reply["connector"]["choices"], json!(["my own", "micro-HDMI 0"]));
        // chosen: its opening in the fields, greyed
        let reply = update_fields("opening", &json!({"connector": "micro-HDMI 0"}), &stored);
        let why = "Set by the connector, micro-HDMI 0: choose my own to change it.";
        assert_eq!(reply["wall"], json!({"value": "Front", "default": "Front", "enabled": false, "hint": why}));
        assert_eq!(reply["position"]["value"], 26.0);
        assert_eq!(reply["width"]["value"], 13.0);
        // and the run makes it as Create Case did
        let made = crate::entries::execute(&mut host, "opening", &json!({"connector": "micro-HDMI 0"})).unwrap();
        assert_eq!(made["opening"], 9);
        let o = made["openings"].as_array().unwrap().iter().find(|o| o["number"] == 9).unwrap().clone();
        assert_eq!((&o["wall"], &o["position"], &o["width"]), (&json!("Front"), &json!(26.0), &json!(13.0)));
        // a connector the board does not have; a case of one's own board
        let refused = crate::entries::execute(&mut host, "opening", &json!({"connector": "USB-B"}));
        assert!(format!("{refused:?}").contains("The Raspberry Pi 4 Model B has no USB-B: use my own or one of its connectors"), "{refused:?}");
        let mut own = FakeHost::default();
        crate::entries::execute(&mut own, "create", &json!({})).unwrap();
        let reply = update_fields("opening", &json!({}), &storage(&mut own));
        assert_eq!(reply["connector"], json!({"choices": ["my own"], "enabled": false, "hint": "The case is for a board of your own: its connectors are not known."}));
        assert!(reply.get("wall").is_none(), "every wall takes a 12 mm opening: {}", reply["wall"]);
    }

    #[test]
    fn add_opening_offers_only_walls_an_opening_has_a_place_on() {
        // the D1 mini grows at a wall for its corner columns
        let mut host = FakeHost::default();
        let made = crate::entries::execute(&mut host, "create", &json!({"board": "lolin-d1-mini"})).unwrap();
        let notes = made["notes"].to_string();
        let storage = storage(&mut host);
        let reply = update_fields("opening", &json!({"width": 12}), &storage);
        let hint = reply["wall"]["hint"].as_str().unwrap_or_else(|| panic!("{reply} {notes}"));
        assert!(hint.contains("the case grew at it for the columns in its corners"), "{hint} {notes}");
        let choices = reply["wall"]["choices"].as_array().unwrap();
        assert!(!choices.is_empty() && choices.len() < 5);
        // an opening wider than any wall: only the Top is left, if anything
        let reply = update_fields("opening", &json!({"width": 60}), &storage);
        assert!(reply["wall"]["hint"].as_str().unwrap().contains("no place for an opening 60 mm wide"), "{}", reply["wall"]);
    }
}

/// The hook's work over all its inputs that cost: every choice of board, the header choices,
/// small and large clearances, every place for vents, with and without extra room and an add-on,
/// for Create Case, and Edit Case from four cases to every board (the tenth review: small
/// clearances ran the hook over its fuel). Each hook stays within its budget (`HOOK_BUDGET`, and
/// what finishing the step it was in costs); the dearest inputs are printed, for
/// `just hook-check` (run with `--nocapture`).
#[cfg(test)]
mod budget_sweep {
    use super::*;
    use crate::host::{FakeHost, Host};

    /// What finishing the step the budget ran out in may cost, and the reply's own making (the
    /// most found: about 300).
    const SLACK: u64 = 400;

    thread_local! {
        static UNKNOWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    fn hook_work(entry: &str, values: &Value, storage: &Value) -> u64 {
        let (reply, work) = case_math::budget::within(u64::MAX, || update_fields(entry, values, storage));
        let line = if entry == "edit" { LINE_EDIT } else { LINE_CREATE };
        if reply[line]["hint"].as_str().is_some_and(|h| h == case_math::budget::refusal().message) {
            UNKNOWN.with(|u| u.set(u.get() + 1));
        }
        work
    }

    fn report(name: &str, mut found: Vec<(u64, String)>) {
        eprintln!("{name}: the live line left to the run in {} of {}", UNKNOWN.with(std::cell::Cell::get), found.len());
        found.sort_by_key(|f| std::cmp::Reverse(f.0));
        if let Ok(dir) = std::env::var("SWEEP_OUT") {
            std::fs::write(format!("{dir}/{name}.json"), serde_json::to_string(&found).expect("json")).expect("written");
        }
        for at in [1000, 2000, 3000, 4000, 5000] {
            eprintln!("{name}: {} of {} over {at}", found.iter().filter(|f| f.0 > at).count(), found.len());
        }
        for (work, what) in found.iter().take(5) {
            eprintln!("{name}: {work} {what}");
        }
        assert!(found[0].0 <= HOOK_BUDGET + SLACK, "{name}: {} units: {}", found[0].0, found[0].1);
    }

    #[test]
    fn the_hook_keeps_its_budget_in_create_case() {
        let mut found = Vec::new();
        for board in case_math::catalogue::Board::choices() {
            for headers in ["none", "up", "down"] {
                for clearance in [0.2, 0.3, 0.5, 0.68, 1.0, 3.0] {
                    for vents in ["none", "Top", "Front", "Back", "Left", "Right"] {
                        for more in [json!({}), json!({"addon": "fan or heatsink", "addon_height": 10.4, "extra_front": 29.1, "extra_left": 27.16}), json!({"extra_back": 10})] {
                            let mut values = json!({"board": board, "headers": headers, "clearance": clearance, "vents": vents});
                            for (k, v) in more.as_object().expect("an object") {
                                values[k] = v.clone();
                            }
                            found.push((hook_work("create", &values, &Value::Null), values.to_string()));
                        }
                    }
                }
            }
        }
        assert!(found.len() > 19_000);
        report("create", found);
    }

    #[test]
    fn the_hook_keeps_its_budget_in_edit_case() {
        let starts = [
            json!({}),
            json!({"board": "Arduino Nano Every (size and holes)"}),
            json!({"board": "Raspberry Pi 4 Model B (complete)"}),
            json!({"board": "Raspberry Pi Pico, Pico W, Pico 2 (complete)", "headers": "none", "addon": "fan or heatsink", "addon_height": 10.4, "clearance": 0.75, "extra_front": 29.1, "extra_left": 27.16, "vents": "Top"}),
        ];
        let mut found = Vec::new();
        for start in &starts {
            let mut host = FakeHost::default();
            crate::entries::execute(&mut host, "create", start).expect("the case builds");
            let storage = host.run("storage.get", json!({})).expect("storage");
            for clearance in [0.3, 0.5, 3.0] {
                let values = json!({"case": "c1", "clearance": clearance});
                found.push((hook_work("edit", &values, &storage), format!("{start} then {values}")));
                for board in case_math::catalogue::Board::choices() {
                    let values = json!({"case": "c1", "board": board, "clearance": clearance});
                    found.push((hook_work("edit", &values, &storage), format!("{start} then {values}")));
                }
            }
        }
        report("edit", found);
    }

    /// Create Case, then Add Opening step by step, on the two cases of the general campaign (seed 31, at e624ee9)
    /// whose hook went over its fuel: a Custom board's case with nine openings, and one with four
    /// and vents.
    #[test]
    fn the_hook_keeps_its_budget_in_campaign_cases() {
        let cases: [Value; 2] = [
            serde_json::from_str(r#"{"case": {"addon": "none", "addon_height": 5.0, "addon_spacing": 8.0, "board": "Custom", "board_length": 37.87, "board_screw": "M2", "board_thickness": 1.6, "board_width": 86.3, "clearance": 5.9, "corner_radius": 6.01, "extra_above": 0.0, "extra_back": 0.0, "extra_front": 13.62, "extra_left": 12.03, "extra_right": 0.0, "floor": 2.65, "headers": "up", "hole_diameter": 3.2, "hole_list": "32.11, 80.83; 24.01, 17.11", "hole_offset_across": 6.06, "hole_offset_along": 7.57, "hole_spacing_across": 74.14, "hole_spacing_along": 25.53, "holes": "list", "joint_gap": 0.2, "overhang": 0.0, "pos_x": 53.12, "pos_y": 24.94, "room_above": 25.12, "standoff_height": 4.86, "top": 1.2, "vents": "none", "wall": 2.06}, "openings": [{"above": 6.03, "height": 17.76, "position": 37.04, "rounding": 0.7, "shape": "slot", "wall": "Back", "width": 1.39}, {"above": 0.25, "height": 2.35, "position": 43.07, "rounding": 0.0, "shape": "rectangle", "wall": "Left", "width": 9.76}, {"above": 1.92, "height": 2.94, "position": 74.26, "rounding": 0.0, "shape": "rectangle", "wall": "Left", "width": 12.17}, {"across": 0.67, "height": 11.8, "position": 24.87, "rounding": 2.25, "shape": "slot", "wall": "Top", "width": 4.5}, {"above": -0.37, "height": 6.25, "position": 18.15, "rounding": 1.11, "shape": "rounded rectangle", "wall": "Left", "width": 24.11}, {"above": -0.43, "height": 1.46, "position": 2.51, "rounding": 0.21, "shape": "rounded rectangle", "wall": "Left", "width": 4.89}, {"above": 5.83, "height": 6.11, "position": 59.54, "rounding": 0.0, "shape": "rectangle", "wall": "Right", "width": 15.2}, {"across": 5.09, "height": 4.58, "position": 19.97, "rounding": 2.29, "shape": "round", "wall": "Top", "width": 4.58}, {"across": 27.6, "height": 2.36, "position": 23.83, "rounding": 1.18, "shape": "slot", "wall": "Top", "width": 5.01}]}"#).expect("json"),
            serde_json::from_str(r#"{"case": {"addon": "none", "addon_height": 5.0, "addon_spacing": 8.0, "board": "Custom", "board_length": 100.62, "board_screw": "M3", "board_thickness": 1.6, "board_width": 35.39, "clearance": 2.44, "corner_radius": 7.08, "extra_above": 0.0, "extra_back": 24.36, "extra_front": 21.82, "extra_left": 0.0, "extra_right": 0.0, "floor": 2.89, "headers": "up", "hole_diameter": 3.2, "hole_list": "", "hole_offset_across": 6.79, "hole_offset_along": 6.89, "hole_spacing_across": 24.7, "hole_spacing_along": 87.83, "holes": "list", "joint_gap": 0.2, "overhang": 0.0, "pos_x": -52.19, "pos_y": 12.78, "room_above": 29.9, "standoff_height": 6.73, "top": 2.67, "vents": "Back", "wall": 2.16}, "openings": [{"above": 4.13, "height": 12.98, "position": 50.76, "rounding": 6.49, "shape": "round", "wall": "Right", "width": 12.98}, {"above": 4.04, "height": 5.31, "position": 15.7, "rounding": 0.18, "shape": "rounded rectangle", "wall": "Front", "width": 26.39}, {"above": 5.52, "height": 2.77, "position": 5.8, "rounding": 0.78, "shape": "rounded rectangle", "wall": "Right", "width": 9.75}, {"above": 13.63, "height": 3.47, "position": 7.16, "rounding": 1.74, "shape": "slot", "wall": "Right", "width": 7.69}]}"#).expect("json"),
        ];
        let mut found = Vec::new();
        for item in &cases {
            let mut host = FakeHost::default();
            found.push((hook_work("create", &item["case"], &Value::Null), item["case"].to_string()));
            crate::entries::execute(&mut host, "create", &item["case"]).expect("the case builds");
            for o in item["openings"].as_array().expect("openings") {
                let storage = host.run("storage.get", json!({})).expect("storage");
                found.push((hook_work("opening", o, &storage), format!("{} then {o}", item["case"])));
                let _ = crate::entries::execute(&mut host, "opening", o);
            }
        }
        report("opening", found);
    }
}


/// The three rules the hook's defaults keep (the review of 0.1.1, 2026-12-06), on SolidCraft
/// 0.56.0's handling of its reply, simulated as its plugin reference states it ("Computed fields
/// with an optional dialog hook"): a script's run calls the hook once, defaults fill the keys it
/// leaves out, values it gives are kept, a value outside narrowed choices is refused; the dialog
/// never overwrites a field the person edited with the hook's `value` or `default`.
///
/// - Rule A, Edit Case: a default the hook gives is the case's stored value, unless the board
///   was changed in this dialog, or the stored value no longer works (and the hint says why).
/// - Rule B, Create Case: a default replaces only a value the person has not chosen.
/// - Rule C: the live line describes the case the run builds.
#[cfg(test)]
mod rules {
    use super::*;
    use crate::host::{FakeHost, Host};
    use case_math::catalogue::BOARDS;

    fn schema(entry: &str) -> Value {
        let manifest: Value = serde_json::from_str(include_str!("../../../casewright/plugin.json")).unwrap();
        manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == entry).unwrap()["input_schema"]["properties"].clone()
    }

    fn storage(host: &mut FakeHost) -> Value {
        host.run("storage.get", json!({})).unwrap()
    }

    /// The values a dialog opens with: each field's schema default.
    pub(super) fn schema_defaults(entry: &str) -> Value {
        let properties = schema(entry);
        let mut values = Map::new();
        for (key, p) in properties.as_object().unwrap() {
            if !p["default"].is_null() {
                values.insert(key.clone(), p["default"].clone());
            }
        }
        Value::Object(values)
    }

    /// A script's run: the hook's reply to the parameters the plugin's run gets (whose live line
    /// Rule C holds to the run), and those parameters; or the field SolidCraft refuses (outside
    /// the choices the hook narrowed).
    pub(super) fn script(entry: &str, given: &Value, storage: &Value) -> Result<(Value, Value), String> {
        let properties = schema(entry);
        let mut values = Map::new();
        for (key, p) in properties.as_object().unwrap() {
            if !p["default"].is_null() {
                values.insert(key.clone(), p["default"].clone());
            }
        }
        for (key, v) in given.as_object().unwrap() {
            values.insert(key.clone(), v.clone());
        }
        let reply = update_fields(entry, &Value::Object(values.clone()), storage);
        // a reply SolidCraft takes (else it throws it away whole, and none of this holds)
        super::tests::check_reply(entry, &Value::Object(values.clone()), storage, &reply);
        let mut run = values;
        for (key, p) in reply.as_object().unwrap() {
            match given.get(key) {
                Some(v) => {
                    if let Some(choices) = p.get("choices").and_then(Value::as_array) {
                        if !choices.contains(v) {
                            return Err(format!("`{key}` is outside the dialog hook's available choices"));
                        }
                    }
                }
                None => {
                    if let Some(default) = p.get("default") {
                        run.insert(key.clone(), default.clone());
                    }
                }
            }
        }
        // a script's run shows no live line: the one checked against the run (Rule C) is the
        // dialog's for the values the run gets (the hook's one call may show a value it leaves
        // out, such as the schema's M2.5 for the Pico's 2.1 mm holes, which its default replaces)
        let shown = update_fields(entry, &Value::Object(run.clone()), storage);
        super::tests::check_reply(entry, &Value::Object(run.clone()), storage, &shown);
        Ok((shown, Value::Object(run)))
    }

    /// The dialog: opened with the schema's defaults (and `start`), then each of the person's
    /// edits in turn; after each, the hook's reply is taken (a field's `value` and `default`, for
    /// the fields the person has not edited) and the hook called again until the values stay.
    /// The last reply and the values Run sends.
    pub(super) fn dialog(entry: &str, start: &Value, edits: &[(&str, Value)], storage: &Value) -> (Value, Value) {
        let properties = schema(entry);
        let mut values = Map::new();
        for (key, p) in properties.as_object().unwrap() {
            if !p["default"].is_null() {
                values.insert(key.clone(), p["default"].clone());
            }
        }
        let mut edited: Vec<String> = Vec::new();
        for (key, v) in start.as_object().unwrap() {
            values.insert(key.clone(), v.clone());
            edited.push(key.clone());
        }
        let settle = |values: &mut Map<String, Value>, edited: &[String]| -> Value {
            for _ in 0..8 {
                let reply = update_fields(entry, &Value::Object(values.clone()), storage);
                super::tests::check_reply(entry, &Value::Object(values.clone()), storage, &reply);
                let mut changed = false;
                for (key, p) in reply.as_object().unwrap() {
                    if edited.contains(key) {
                        continue;
                    }
                    for what in ["value", "default"] {
                        if let Some(v) = p.get(what) {
                            if values.get(key) != Some(v) {
                                values.insert(key.clone(), v.clone());
                                changed = true;
                            }
                            break;
                        }
                    }
                }
                if !changed {
                    return reply;
                }
            }
            panic!("{entry}: the dialog's values do not settle: {values:?}");
        };
        let mut reply = settle(&mut values, &edited);
        for (key, v) in edits {
            values.insert(key.to_string(), v.clone());
            edited.push(key.to_string());
            reply = settle(&mut values, &edited);
        }
        (reply, Value::Object(values))
    }

    /// The outside and the screws of the case a run built, as the live line gives them.
    fn built_line(host: &mut FakeHost, made: &Value) -> String {
        let o = &made["outside"];
        let n = |k: &str| shown(o[k].as_f64().unwrap());
        let store = Store::read(&storage(host)).unwrap();
        let id = made["case"].as_str().unwrap();
        let (_, case, _) = find_case(&store, &json!({"case": id})).unwrap();
        format!("Outside {} x {} x {} mm; {}.", n("length"), n("width"), n("height"), case.spec.screws_text())
    }

    /// A value of `run` outside the choices the reply narrowed its field to: SolidCraft refuses
    /// the run before the plugin runs (a field the person chose before the board changed keeps
    /// their value, the review of 0.1.1, 2026-12-06).
    fn outside_choices(reply: &Value, run: &Value) -> Option<String> {
        reply.as_object().unwrap().iter().find_map(|(key, p)| {
            let choices = p.get("choices").and_then(Value::as_array)?;
            run.get(key).filter(|v| !choices.contains(v)).map(|v| format!("{key} {v}"))
        })
    }

    /// Runs the entry on (a copy of) the host with `run`, and holds its case to the live line:
    /// the case the run builds, or a refusal where SolidCraft or the run refuses.
    fn line_is_the_run_s(entry: &str, host: &FakeHost, reply: &Value, run: &Value, what: &str) {
        let line = reply[if entry == "edit" { LINE_EDIT } else { LINE_CREATE }]["hint"].as_str().unwrap_or("");
        if let Some(outside) = outside_choices(reply, run) {
            assert!(!line.is_empty() && !line.starts_with("Outside"), "{what}: SolidCraft refuses {outside}, the live line shows a case: {line}");
            return;
        }
        let mut host = host.clone();
        match crate::entries::execute(&mut host, entry, run) {
            Ok(made) => assert_eq!(line, built_line(&mut host, &made), "{what}: the live line is not the run's case"),
            Err(e) => assert!(!line.starts_with("Outside"), "{what}: the live line shows a case, the run refused: {e:?}"),
        }
    }

    /// The stored fields of case c1.
    fn stored(host: &mut FakeHost) -> Value {
        let store = Store::read(&storage(host)).unwrap();
        let (_, case, _) = find_case(&store, &json!({"case": "c1"})).unwrap();
        case_params(&case.spec)
    }

    /// The cases the sweeps start from: ten boards of the catalogue and ten Custom (from <board>),
    /// each with one board field of the person's own (the review of 0.1.1, 2026-12-06).
    fn starts() -> Vec<Value> {
        let mut out = Vec::new();
        let ids = ["raspberry-pi-4b", "raspberry-pi-pico", "uno-r3", "nano-classic", "nano-every", "lolin-d1-mini", "esp32-devkitc-v4", "adafruit-feather", "seeed-xiao", "beaglebone-black"];
        for (i, id) in ids.iter().enumerate() {
            let board = Board::find(id).unwrap_or_else(|| panic!("{id}"));
            let own = [json!({"standoff_height": 7}), json!({"clearance": 1.5}), json!({"board_thickness": 1.2}), json!({"room_above": 20})][i % 4].clone();
            let mut v = json!({"board": board.choice()});
            for (k, x) in own.as_object().unwrap() {
                v[k] = x.clone();
            }
            out.push(v);
        }
        let changes = [
            json!({"board_length": 90}),
            json!({"board_width": 60}),
            json!({"hole_diameter": 3.4, "board_screw": "M3"}),
            json!({"board_length": 90}),
            json!({"board_width": 30}),
            json!({"overhang": 2}),
            json!({"board_screw": "M2"}),
            json!({"board_length": 60}),
            json!({"hole_diameter": 3.4, "board_screw": "M3"}),
            json!({"board_width": 58}),
        ];
        for (i, id) in ids.iter().enumerate() {
            let board = Board::find(id).unwrap();
            let mut v = json!({"board": board.custom_from()});
            for (k, x) in changes[i].as_object().unwrap() {
                v[k] = x.clone();
            }
            out.push(v);
        }
        out.push(json!({"board": board_choice("nodemcu"), "board_screw": "M2"}));
        out
    }

    fn board_choice(part: &str) -> String {
        BOARDS.iter().find(|b| b.id.contains(part)).unwrap().custom_from()
    }

    /// Create Case through a script, as SolidCraft runs it.
    fn created(given: &Value) -> (FakeHost, Value, Value) {
        let mut host = FakeHost::default();
        let (reply, run) = script("create", given, &Value::Null).unwrap_or_else(|e| panic!("{given}: {e}"));
        line_is_the_run_s("create", &host, &reply, &run, &format!("create {given}"));
        let made = crate::entries::execute(&mut host, "create", &run).unwrap_or_else(|e| panic!("{given}: {e:?}"));
        (host, made, run)
    }

    /// Rule A: Edit Case with the board unchanged gives the case's stored values as defaults,
    /// and a script's Edit with nothing (or only Room above) changed keeps every stored field.
    /// The review of 0.1.1 (2026-12-06): a Custom (from Raspberry Pi 4 Model B) case with Board
    /// length 90 became 91 x 62 (0.1.0: 96 x 62); from the Pico with 90, 68 long (0.1.0: 107);
    /// from the Uno with Board width 60, 59.34 wide (0.1.0: 66); from the Pi 4 with holes 3.4 and
    /// M3, refused.
    #[test]
    fn edit_case_keeps_every_stored_value() {
        for given in starts() {
            let (mut host, _, _) = created(&given);
            let before = stored(&mut host);
            let at = storage(&mut host);
            for edit in [json!({"case": "c1"}), json!({"case": "c1", "room_above": 12})] {
                let reply = update_fields("edit", &edit, &at);
                for (key, value) in before.as_object().unwrap() {
                    if let Some(default) = reply.get(key).and_then(|p| p.get("default")) {
                        if edit.get(key).is_none() {
                            assert_eq!(default, value, "{given} then {edit}: the default of {key}");
                        }
                    }
                }
                let (reply, run) = script("edit", &edit, &at).unwrap_or_else(|e| panic!("{given} then {edit}: {e}"));
                line_is_the_run_s("edit", &host, &reply, &run, &format!("{given} then {edit}"));
                let mut after_host = host.clone();
                crate::entries::execute(&mut after_host, "edit", &run).unwrap_or_else(|e| panic!("{given} then {edit}: {e:?}"));
                let after = stored(&mut after_host);
                for (key, value) in before.as_object().unwrap() {
                    // (Room above given: the run raises it to what the board needs)
                    if edit.get(key).is_none() {
                        assert_eq!(&after[key], value, "{given} then {edit}: {key}");
                    }
                }
            }
        }
    }

    /// Rule C in a script's Create Case: the hook's live line is the case the run builds (the
    /// review of 0.1.1: Custom (from NodeMCU V2 (Amica)) with M2 showed 54.26 x 36.9, the case
    /// 0.1.0 built, while the run built 54.26 x 31.4 from the hook's own hole list).
    #[test]
    fn create_case_s_live_line_is_the_run_s_case() {
        for given in starts() {
            created(&given);
        }
        let (_, made, _) = created(&json!({"board": board_choice("nodemcu"), "board_screw": "M2"}));
        assert_eq!(made["component"], "c1 Case 54.26 x 36.9 x 26.6");
    }

    /// Rule C and B in the dialog: Create Case of Custom (from Raspberry Pi Pico, Pico W, Pico 2),
    /// the person picks M2.5: the live line shows M2.5's case, which the run builds (the review of
    /// 0.1.1: it showed M2's 68 mm while the run built M2.5's 68.9); untouched, the board's M2.
    #[test]
    fn create_case_s_dialog_shows_the_screw_chosen() {
        let pico = board_choice("pico");
        for (edits, screw, length) in [
            (vec![("board", json!(pico))], "M2", "68"),
            (vec![("board", json!(pico)), ("board_screw", json!("M2.5"))], "M2.5", "68.9"),
            (vec![("board", json!(pico)), ("board_screw", json!("M3"))], "M3", "69.8"),
        ] {
            let (reply, run) = dialog("create", &json!({}), &edits, &Value::Null);
            assert_eq!(run["board_screw"], screw, "{edits:?}");
            line_is_the_run_s("create", &FakeHost::default(), &reply, &run, &format!("{edits:?}"));
            let line = reply[LINE_CREATE]["hint"].as_str().unwrap();
            assert!(line.starts_with(&format!("Outside {length} x ")), "{edits:?}: {line}");
        }
        // from one Custom (from <board>) to another: the fields the person left take the new board's
        let (reply, run) = dialog("create", &json!({}), &[("board", json!(pico)), ("board", json!(board_choice("raspberry-pi-4b")))], &Value::Null);
        assert_eq!((&run["board_length"], &run["board_width"], &run["board_screw"]), (&json!(85.0), &json!(56.0), &json!("M2")));
        line_is_the_run_s("create", &FakeHost::default(), &reply, &run, "Pico, then Pi 4");
        // a script's M2.5 given for the Pico is built as given, not replaced (its hook's one call
        // cannot tell it from the schema's M2.5 SolidCraft fills in, `host_filled`, and shows M2;
        // only a script's run sees that, and no live line)
        let (_, run) = script("create", &json!({"board": pico, "board_screw": "M2.5"}), &Value::Null).unwrap();
        let made = crate::entries::execute(&mut FakeHost::default(), "create", &run).unwrap();
        assert_eq!((run["board_screw"].as_str(), made["component"].as_str()), (Some("M2.5"), Some("c1 Case 68.9 x 27 x 26")));
    }

    /// Rule C in the dialog, for every start: the live line is the run's case after the hook's
    /// reply is taken; and a field the person changes stays theirs (Rule B).
    #[test]
    fn the_dialog_s_live_line_is_the_run_s_case() {
        for given in starts() {
            let edits: Vec<(&str, Value)> = given.as_object().unwrap().iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            let (reply, run) = dialog("create", &json!({}), &edits, &Value::Null);
            for (k, v) in &edits {
                assert_eq!(&run[*k], v, "{given}: {k} not the person's");
            }
            line_is_the_run_s("create", &FakeHost::default(), &reply, &run, &format!("dialog {given}"));
            // Edit Case of it, opened and run with nothing changed: the case as it is
            let (mut host, _, _) = created(&given);
            let at = storage(&mut host);
            let before = stored(&mut host);
            let (reply, run) = dialog("edit", &json!({"case": "c1"}), &[], &at);
            line_is_the_run_s("edit", &host, &reply, &run, &format!("edit dialog {given}"));
            let mut after = host.clone();
            crate::entries::execute(&mut after, "edit", &run).unwrap();
            assert_eq!(stored(&mut after), before, "{given}: Edit Case's dialog run with nothing changed");
        }
    }

    /// Edit Case to another board: the fields still at the old case's values take the new
    /// board's (the dialog refills them), a field the person changed stays theirs, and the live
    /// line is the run's case; from a script too.
    #[test]
    fn edit_case_to_another_board_starts_from_it() {
        // (from No board: 0.1.1 until 2026-12-06 gave the case's headers, none, as the default where
        // the Pi 4 offers up only, and SolidCraft threw that reply away whole)
        for start in [json!({"board": "raspberry-pi-4b"}), json!({"board": board_choice("raspberry-pi-4b"), "board_length": 90}), json!({}), json!({"board": "No board (inside size only)", "board_length": 100, "board_width": 70})] {
            let mut host = FakeHost::default();
            crate::entries::execute(&mut host, "create", &start).unwrap();
            let at = storage(&mut host);
            for to in [board_choice("pico"), board_choice("lolin-s2"), "Arduino Nano Every (size and holes)".to_string(), board_choice("uno-r3"), "Custom".to_string(), "Raspberry Pi 4 Model B (complete)".to_string()] {
                let (reply, run) = dialog("edit", &json!({"case": "c1"}), &[("board", json!(to))], &at);
                line_is_the_run_s("edit", &host, &reply, &run, &format!("{start} edit dialog to {to}"));
                let (reply, run) = script("edit", &json!({"case": "c1", "board": to}), &at).unwrap();
                line_is_the_run_s("edit", &host, &reply, &run, &format!("{start} edit script to {to}"));
                // a field the person changes after the board stays theirs
                let (_, run) = dialog("edit", &json!({"case": "c1"}), &[("board", json!(to)), ("wall", json!(3))], &at);
                assert_eq!(run["wall"], json!(3), "{start} to {to}");
            }
        }
    }

    /// Rule C for a choice the person made before choosing another board (the review of 0.1.1,
    /// 2026-12-06): SolidCraft keeps the person's choice, and the new board's hook does not offer
    /// it. The dialog settles, and its live line says that the choice is not offered and why, as
    /// the run is refused; it used to show the case built with the hook's default instead, and
    /// Headers down kept for a Raspberry Pi 4 gave Standoff height `{value: 9, default: 5}`, the
    /// standoff going 9, 5, 9 for ever.
    #[test]
    fn a_choice_the_new_board_does_not_offer_is_named_in_the_live_line() {
        let choice = |id: &str| Board::find(id).unwrap_or_else(|| panic!("{id}")).choice();
        let (nano, pi4, uno, xiao) = (choice("nano-classic"), choice("raspberry-pi-4b"), choice("uno-r3"), choice("seeed-xiao"));
        // (the person's steps, the field, what the live line says)
        type Case<'a> = (Vec<(&'a str, Value)>, &'a str, &'a str);
        let cases: Vec<Case> = vec![
            (vec![("board", json!(nano)), ("headers", json!("down")), ("board", json!(pi4))], "headers", "Headers down is not offered for the Raspberry Pi 4 Model B: its headers are soldered on its top by its maker: use up."),
            (vec![("board", json!(pi4)), ("addon", json!("HAT")), ("board", json!(uno))], "addon", "Add-on HAT is not offered for the Arduino Uno R3"),
            (vec![("board", json!(uno)), ("board_screw", json!("M3")), ("board", json!(pi4))], "board_screw", "Board screw M3 is not offered: M3 is too large for the board's 2.7 mm holes: use M2 or M2.5."),
            (vec![("board", json!(board_choice("uno-r3"))), ("board_screw", json!("M3")), ("board", json!(board_choice("raspberry-pi-4b")))], "board_screw", "Board screw M3 is not offered: M3 is too large for the board's 2.7 mm holes: use M2 or M2.5."),
            (vec![("board", json!(pi4)), ("vents", json!("Left")), ("board", json!(xiao))], "vents", "Vents on the Left wall"),
        ];
        for (edits, key, said) in cases {
            let (reply, run) = dialog("create", &json!({}), &edits, &Value::Null);
            let chosen = &edits[1].1;
            assert_eq!(&run[key], chosen, "{edits:?}: the person's choice is kept");
            assert!(!reply[key]["choices"].as_array().unwrap_or_else(|| panic!("{edits:?}: {reply}")).contains(chosen), "{edits:?}: {}", reply[key]);
            let line = reply[LINE_CREATE]["hint"].as_str().unwrap();
            assert!(line.starts_with(said), "{edits:?}: {line}");
            line_is_the_run_s("create", &FakeHost::default(), &reply, &run, &format!("{edits:?}"));
            // the person takes the hook's choice: the case as the run builds it
            let mut more = edits.clone();
            more.push((key, reply[key]["choices"][0].clone()));
            let (reply, run) = dialog("create", &json!({}), &more, &Value::Null);
            assert!(reply[LINE_CREATE]["hint"].as_str().unwrap().starts_with("Outside"), "{more:?}: {}", reply[LINE_CREATE]);
            line_is_the_run_s("create", &FakeHost::default(), &reply, &run, &format!("{more:?}"));
        }
        // Edit Case: a Nano case, Headers down, then the Pi 4; a Pi 4 case, the HAT, then the Uno
        for (start, edits, said) in [
            (json!({"board": nano}), vec![("headers", json!("down")), ("board", json!(pi4))], "Headers down is not offered"),
            (json!({"board": pi4}), vec![("addon", json!("HAT")), ("board", json!(uno))], "Add-on HAT is not offered"),
        ] {
            let mut host = FakeHost::default();
            crate::entries::execute(&mut host, "create", &start).unwrap();
            let at = storage(&mut host);
            let (reply, run) = dialog("edit", &json!({"case": "c1"}), &edits, &at);
            let line = reply[LINE_EDIT]["hint"].as_str().unwrap();
            assert!(line.starts_with(said), "{start} {edits:?}: {line}");
            line_is_the_run_s("edit", &host, &reply, &run, &format!("{start} {edits:?}"));
        }
    }

    /// Every board of the catalogue, each choice it offers in each narrowed field made by the
    /// person, then five other boards: the dialog settles (`dialog`, `check_reply`), and its
    /// live line is what the run comes to (the review of 0.1.1, 2026-12-06).
    #[test]
    fn every_choice_then_another_board_settles() {
        let keys = [Pins::KEY, Addon::KEY, BOARD_SCREW_KEY, VENTS_KEY];
        let options = |key: &str| -> Vec<Value> { schema("create")[key]["oneOf"].as_array().unwrap().iter().map(|o| o["const"].clone()).collect() };
        let n = BOARDS.len();
        let mut tried = 0;
        for (i, b) in BOARDS.iter().enumerate() {
            let (first, _) = dialog("create", &json!({}), &[("board", json!(b.choice()))], &Value::Null);
            for key in keys {
                let offered = first[key]["choices"].as_array().cloned().unwrap_or_else(|| options(key));
                for v in offered {
                    for k in 1..=5 {
                        let other = BOARDS[(i + k * 17) % n].choice();
                        let edits = [("board", json!(b.choice())), (key, v.clone()), ("board", json!(other))];
                        let (reply, run) = dialog("create", &json!({}), &edits, &Value::Null);
                        // The one exemption (the review of 0.1.1, 2026-12-06): the schema's own
                        // screw or headers, chosen by the person and kept by SolidCraft where the
                        // new board does not offer it, cannot be told from the value untouched, so
                        // the line shows the case with the hook's default (as 0.1.0 did) while
                        // SolidCraft refuses the run. The first call's line is right on its own
                        // for every untouched field (`the_first_call_s_line_is_the_run_s`).
                        let at_default = (key == BOARD_SCREW_KEY && v == json!(Screw::DEFAULT.name())) || (key == Pins::KEY && v == json!(Pins::DEFAULT.name()));
                        let left_out = reply[key]["choices"].as_array().is_some_and(|c| !c.contains(&v));
                        if at_default && left_out {
                            let mut shown = run.clone();
                            shown[key] = reply[key]["default"].clone();
                            assert!(!shown[key].is_null(), "{edits:?}: {}", reply[key]);
                            line_is_the_run_s("create", &FakeHost::default(), &reply, &shown, &format!("{edits:?} (as the hook's default)"));
                        } else {
                            line_is_the_run_s("create", &FakeHost::default(), &reply, &run, &format!("{edits:?}"));
                        }
                        tried += 1;
                    }
                }
            }
        }
        assert!(tried > 5 * n * 10, "{tried}");
    }

    /// The first call alone (the review of 0.1.1, 2026-12-06): every board of the catalogue picked
    /// in Create Case, every other field at the schema's default. SolidCraft's reference promises
    /// a second call after the defaults are filled in only for importer hooks, so the first line
    /// must be the run's outcome: the dialog's run once it settles, and a script's run of the
    /// board alone. (It said "M2.5 is not offered ... use M2" for the Pico, LOLIN D1 mini, S2
    /// mini, MKR and ItsyBitsy, whose runs build M2.)
    #[test]
    fn the_first_call_s_line_is_the_run_s() {
        let mut stacked = 0;
        for b in BOARDS {
            let mut opened = schema_defaults("create");
            opened["board"] = json!(b.choice());
            let first = update_fields("create", &opened, &Value::Null);
            super::tests::check_reply("create", &opened, &Value::Null, &first);
            let (_, run) = dialog("create", &json!({}), &[("board", json!(b.choice()))], &Value::Null);
            line_is_the_run_s("create", &FakeHost::default(), &first, &run, &format!("{} (dialog)", b.id));
            let (_, run) = script("create", &json!({"board": b.choice()}), &Value::Null).unwrap_or_else(|e| panic!("{}: {e}", b.id));
            line_is_the_run_s("create", &FakeHost::default(), &first, &run, &format!("{} (script)", b.id));
            // each add-on offered whose least spacing is above the schema's 8 (the first line used
            // the least: 8.5 for a shield where the field got 11, 15 for the HAT+ over the Active
            // Cooler where it got 16). (Not yet the others: their own spacing or height differs
            // from the schema's 8 and 5, which the first call cannot tell from a value typed.)
            let raised = |a: &Value| Addon::ALL.iter().any(|x| a == x.name() && x.least_spacing() > field::ADDON_SPACING.default && x.parts() == field::ADDON_HEIGHT.default);
            for addon in first["addon"]["choices"].as_array().cloned().unwrap_or_default().into_iter().filter(raised) {
                let mut with = opened.clone();
                with["addon"] = addon.clone();
                let first = update_fields("create", &with, &Value::Null);
                let (_, run) = dialog("create", &json!({}), &[("board", json!(b.choice())), ("addon", addon.clone())], &Value::Null);
                line_is_the_run_s("create", &FakeHost::default(), &first, &run, &format!("{} {addon} (dialog)", b.id));
                stacked += 1;
            }
        }
        assert!(stacked >= 4, "{stacked}");
    }

    /// The plugin's own refusals of the eleven plugin cases whose scripts SolidCraft refuses
    /// first since 0.1.1 (outside the choices the hook narrowed): the run, called without the
    /// hook as a reply SolidCraft does not take would leave it, still refuses each with its own
    /// message (each the message the case expected at c27ae71, 0.1.0).
    #[test]
    fn the_plugin_s_refusals_behind_the_hook_s_choices() {
        let d1 = json!({"board_length": 34.3, "board_width": 25.4, "holes": "list", "hole_list": "31.01, 2.5; 31.01, 22.9", "hole_diameter": 2.0, "board_screw": "M2"});
        let xiao = json!({"board_length": 20.955, "board_width": 17.78, "holes": "none", "board_screw": "M2"});
        let devkitc = json!({"board_length": 54.3, "board_width": 27.94, "overhang": 6.04, "holes": "none", "board_screw": "M2.5"});
        let narrow = json!({"holes": "none", "clearance": 10, "board_length": 21.2, "board_width": 59.86});
        // (the case, the steps before it (the plugin cases' designs, tools/fixtures.py), its entry and parameters, the message)
        type Case<'a> = (&'a str, Vec<(&'a str, Value)>, &'a str, Value, &'a str);
        let cases: Vec<Case> = vec![
            ("catalogue-refuses-hat-on-uno", vec![], "create", json!({"board": "Arduino Uno R3 (size and holes)", "addon": "HAT"}),
             "Add-on HAT is not offered for the Arduino Uno R3 (HAT: a HAT fits a Raspberry Pi with the 40-pin header and the HAT's holes (3 B+, 3 A+, 4 B, 5)): use none, shield, own board on spacers, fan or heatsink."),
            ("catalogue-refuses-headers-down-on-pi", vec![], "create", json!({"board": "Raspberry Pi 4 Model B (complete)", "headers": "down", "standoff_height": 10}),
             "Headers down is not offered for the Raspberry Pi 4 Model B: its headers are soldered on its top by its maker: use up."),
            ("d1-mini-usb-opening", vec![("create", d1)], "opening", json!({"wall": "Left", "position": 12.7, "width": 11, "above": -0.5, "height": 5}),
             "Opening 1 on the Left wall is on a wall the case grew at for the columns in its corners (the Left wall): put it on another wall, or choose other walls with Edit Case's Grow at."),
            ("devkitc-pin-opening", vec![("create", devkitc), ("opening", json!({"wall": "Left", "position": 13.97, "width": 10, "above": -0.5, "height": 5}))], "opening",
             json!({"wall": "Front", "position": 27, "width": 20, "above": 2, "height": 4}),
             "Opening 2 on the Front wall is on a wall the case grew at for the columns in its corners (the Front wall): put it on another wall, or choose other walls with Edit Case's Grow at."),
            ("hook-feather-fan-extra-room-vents-left", vec![], "create",
             json!({"addon": "fan or heatsink", "addon_height": 10.4, "board": "Adafruit Feather (size and holes)", "clearance": 0.68, "extra_front": 29.1, "extra_left": 27.16, "headers": "down", "vents": "Left"}),
             "Vents on the Left wall have room for fewer than 3 slots (2 mm wide, 2 mm apart) clear of the columns, webs, pressers and openings there: put them on the Top, the Front wall, the Back wall or the Right wall, or choose none."),
            ("hook-nano-33-ble-vents-front", vec![], "create", json!({"board": "Arduino Nano 33 BLE (size and holes)", "clearance": 0.68, "headers": "none", "vents": "Front"}),
             "Opening 1 on the Left wall leaves no wall for the case to grow at for the columns in its corners, which hold the cover where the board's holes do not (the case never grows at a wall with openings): remove an opening from another wall first."),
            ("hook-nano-every-vents-left", vec![], "create", json!({"board": "Arduino Nano Every (size and holes)", "clearance": 1.0, "vents": "Left"}),
             "Vents on the Left wall have room for fewer than 3 slots (2 mm wide, 2 mm apart) clear of the columns, webs, pressers and openings there: put them on the Top or the Back wall, or choose none."),
            ("opening-narrow-no-holes-clearance-10", vec![("create", narrow), ("opening", json!({"wall": "Left", "position": 30, "width": 8, "above": 4, "height": 4}))], "opening",
             json!({"wall": "Front", "position": 10, "width": 6, "above": 4, "height": 4}),
             "Opening 2 on the Front wall is on a wall the case grew at for the columns in its corners (the Front wall): put it on another wall, or choose other walls with Edit Case's Grow at."),
            ("vents-refused-low-cover", vec![], "create", json!({"room_above": 6, "vents": "Front"}),
             "Vents on the Front wall have room for fewer than 3 slots (2 mm wide, 2 mm apart) clear of the columns, webs, pressers and openings there: put them on the Top, or choose none."),
            ("xiao-front-opening-at-the-usb-end", vec![("create", xiao), ("opening", json!({"wall": "Left", "position": 8.89, "width": 12.5, "above": -1.9, "height": 7}))], "opening",
             json!({"wall": "Front", "position": 6, "width": 8, "above": 2, "height": 3}),
             "Opening 2 on the Front wall is on a wall the case grew at for the columns in its corners (the Front wall): put it on another wall."),
            ("hook-pico-clearance-0.68-headers-none-not-offered", vec![], "create", json!({"board": "Raspberry Pi Pico, Pico W, Pico 2 (complete)", "clearance": 0.68, "headers": "none", "vents": "none"}),
             "Clearance round the board 0.68 mm is too small for the holes of the Raspberry Pi Pico, Pico W, Pico 2 (hole 1 along 2 mm is too small for M2 screws on the board's 51 mm length (the standoff and column beside the wall)): use 0.85 to 10 mm."),
        ];
        assert_eq!(cases.len(), 11);
        for (name, before, entry, params, message) in cases {
            let mut host = FakeHost::default();
            for (e, p) in before {
                crate::entries::execute(&mut host, e, &p).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            }
            let at = storage(&mut host);
            // SolidCraft refuses the script's run first, on the hook's choices
            assert!(script(entry, &params, &at).is_err(), "{name}: the hook offers it");
            match crate::entries::execute(&mut host, entry, &params) {
                Err(crate::entries::EntryError::Refused(r)) => assert_eq!(r.message, message, "{name}"),
                other => panic!("{name}: {other:?}"),
            }
        }
    }
}
