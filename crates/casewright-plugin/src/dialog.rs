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
/// Edit Case: every field's default is the chosen case's stored value, so that the dialog opens
/// showing the case as it is, and a value left out keeps what the case has.
/// Create Case and Edit Case: what a board of the catalogue sets is greyed with the board's
/// value; the headers, the add-ons and the board screws are narrowed to those that work with
/// the board, the others named in the field's hint with the reason; the hint of Room above the
/// board gives the outside size as it would be built.
/// Add Opening: nothing but the hint. The wall a picked face is on is read by the run itself:
/// the hook knows only the stored data, not where the case's component stands, and SolidCraft
/// takes a default the hook gives as the value of a script's run (a case moved by 30, 20, 5 got
/// its opening in the Top that way, the picked point read as the case's own).
pub fn update_fields(entry: &str, values: &Value, storage: &Value) -> Value {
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
        ("edit", Some((_, case, _))) => read_edit(values, &case.spec).ok().map(|spec| {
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
        catalogue_patches(&mut reply, &spec, &openings, entry == "edit");
        if entry == "edit" {
            grow_patch(&mut reply, &spec, &openings);
        }
    }
    Value::Object(reply)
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
            Ok(o) if !laid.wall_fits(&o, &case.openings) => reasons.push(format!("{}: no place for an opening {} mm wide", wall.name(), shown(o.width))),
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
    let Ok(settled) = spec.settled() else { return };
    let offered = settled.grow_offered(openings);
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
fn works(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool) -> Result<CaseSpec, String> {
    laid_out(spec, openings, lay_out).map_err(|r| r.message)
}

type Trial = (CaseSpec, Vec<case_math::Opening>, bool, Result<CaseSpec, Refusal>);

thread_local! {
    /// The trials of one run of the hook: the same case is often tried twice (a header choice
    /// and the live line, Grow at's automatic), and a layout of a board on pressers is dear in
    /// fuel (the ninth review: Edit Case to the Pico ran out of the hook's 10 million).
    static TRIALS: std::cell::RefCell<Vec<Trial>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn laid_out(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool) -> Result<CaseSpec, Refusal> {
    if let Some(found) = TRIALS.with(|t| t.borrow().iter().find(|(s, o, l, _)| s == spec && o.as_slice() == openings && *l == lay_out).map(|(_, _, _, r)| r.clone())) {
        return found;
    }
    let result = lay_out_once(spec, openings, lay_out);
    TRIALS.with(|t| t.borrow_mut().push((*spec, openings.to_vec(), lay_out, result.clone())));
    result
}

fn lay_out_once(spec: &CaseSpec, openings: &[case_math::Opening], lay_out: bool) -> Result<CaseSpec, Refusal> {
    let spec = spec.with(&field::STANDOFF_HEIGHT, spec.standoff_height().max(spec.board_applied().standoff_needed()));
    let settled = spec.settled()?;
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
fn live_line(reply: &mut Map<String, Value>, spec: &CaseSpec, openings: &[case_math::Opening], edit: bool) -> Result<CaseSpec, case_math::Refusal> {
    let line = if edit { LINE_EDIT } else { LINE_CREATE };
    let result = laid_out(spec, openings, true);
    // the places vents have room on, on the case as laid out (without vents, if they are what is refused)
    let for_vents = match &result {
        Ok(laid) => Some(*laid),
        Err(r) if r.field == VENTS_KEY => laid_out(&CaseSpec { vents: None, ..*spec }, openings, true).ok(),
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
                    return result.is_ok();
                }
                let side = [Wall::Front, Wall::Back, Wall::Left, Wall::Right].iter().position(|w| *w == place);
                // a wall outside the walls the way grows at (those it grew by nothing at included)
                let settled = match side {
                    None => true,
                    Some(i) => !columns || laid.layout.mask & (1 << i) == 0,
                };
                if settled {
                    return counted.contains(&place);
                }
                laid_out(&CaseSpec { vents: Some(place), ..*spec }, openings, true).is_ok()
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

fn catalogue_patches(reply: &mut Map<String, Value>, asked: &CaseSpec, openings: &[case_math::Opening], edit: bool) {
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
        let _ = live_line(reply, asked, openings, edit);
        return;
    }
    // below the least an add-on or the board needs, a value is raised to it (the field's `value`)
    let mut spec = *asked;
    if spec.addon.stacked() && spec.addon_spacing() < spec.addon.least_spacing() {
        spec = spec.with(&field::ADDON_SPACING, spec.addon.least_spacing());
        patch(reply, field::ADDON_SPACING.key, json!({"value": spec.addon_spacing()}));
    }
    // a screw the board's holes do not pass: the hook narrows the choice to the ones they do
    if let Some(b) = spec.board {
        let fit = b.screws_that_fit();
        if !fit.is_empty() && !fit.contains(&spec.screw) && !spec.board_applied().pins() {
            spec.screw = b.screw();
            spec.sizes = None;
        }
    }
    let needed = spec.board_applied().standoff_needed();
    if spec.standoff_height() < needed {
        spec = spec.with(&field::STANDOFF_HEIGHT, needed);
        patch(reply, field::STANDOFF_HEIGHT.key, json!({"value": needed}));
    }
    let board = spec.board;
    let applied = spec.board_applied();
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
            lock(reply, field::HOLE_DIAMETER.key, json!(b.hole_diameter));
        }
        match b.thickness {
            Some(t) => lock(reply, field::BOARD_THICKNESS.key, json!(t)),
            None => patch(reply, field::BOARD_THICKNESS.key, json!({"hint": format!("The maker of the {} gives no thickness: measure yours.", b.name)})),
        }
        let fit = b.screws_that_fit();
        if !b.holes.is_empty() && !applied.pins() && fit.len() < Screw::ALL.len() && !fit.is_empty() {
            let names: Vec<&str> = fit.iter().map(Screw::name).collect();
            let left: Vec<&str> = Screw::ALL.iter().filter(|s| !fit.contains(s)).map(Screw::name).collect();
            let default = if fit.contains(&spec.screw) { spec.screw } else { b.screw() };
            let mut screw = json!({"choices": names, "hint": format!("{} too large for the board's {} mm holes.", left.join(" and ") + if left.len() == 1 { " is" } else { " are" }, shown(b.hole_diameter))});
            if !edit || !fit.contains(&spec.screw) {
                screw["default"] = json!(default.name());
            }
            patch(reply, BOARD_SCREW_KEY, screw);
        }
    }
    // Custom (from a board): the board's values to start from, each the person's to change
    if let (None, Some(f)) = (board, spec.from) {
        let start = CaseSpec { board: Some(f), from: None, ..spec }.board_applied();
        let hint = json!({"hint": format!("From the {}: yours to change.", f.name)});
        let from = |reply: &mut Map<String, Value>, key: &str, value: Value| {
            patch(reply, key, json!({"default": value}));
            patch(reply, key, hint.clone());
        };
        from(reply, field::BOARD_LENGTH.key, json!(start.board_length()));
        from(reply, field::BOARD_WIDTH.key, json!(start.board_width()));
        from(reply, field::OVERHANG.key, json!(start.overhang()));
        from(reply, HOLES_KEY, json!(start.kind.name()));
        from(reply, HOLE_LIST_KEY, json!(start.list.text()));
        from(reply, field::HOLE_DIAMETER.key, json!(start.hole_diameter()));
        if f.thickness.is_some() {
            from(reply, field::BOARD_THICKNESS.key, json!(start.board_thickness()));
        }
    }
    patch(reply, BOARD_KEY, json!({"choices": Board::choices_shown(board.or(spec.from))}));
    // the headers that work
    let mut offered = Vec::new();
    let mut reasons = Vec::new();
    // without a board of the catalogue the headers have no rows: every choice works, untried
    for pins in Pins::ALL.into_iter().filter(|_| board.is_some()) {
        let allowed = board.is_none_or(|b| b.pins_offered().contains(&pins));
        let result = if allowed { works(&CaseSpec { pins, ..spec }, openings, on_pressers).map(|_| ()) } else { Err("its headers are soldered on its top by its maker".into()) };
        match result {
            Ok(()) => offered.push(pins.name()),
            Err(why) => reasons.push(format!("{}: {}", pins.name(), first_sentence(&why))),
        }
    }
    if !offered.is_empty() && offered.len() < Pins::ALL.len() {
        let default = if offered.contains(&spec.pins.name()) { spec.pins.name() } else if offered.contains(&"up") { "up" } else { offered[0] };
        let mut headers = json!({"choices": offered, "hint": cut(&format!("Not offered: {}.", reasons.join(" · ")))});
        if !edit || default != spec.pins.name() {
            headers["default"] = json!(default);
        }
        patch(reply, Pins::KEY, headers);
        spec.pins = Pins::from_name(default).expect("a name");
    }
    // the add-ons that fit
    let mut offered = Vec::new();
    let mut reasons = Vec::new();
    for addon in Addon::ALL {
        let trial = CaseSpec { addon, ..spec }.with(&field::ADDON_SPACING, if spec.addon == addon { spec.addon_spacing() } else { addon.spacing() });
        let result = addon.fits(board, applied.board_screws() >= 2).and_then(|_| works(&trial, openings, false).map(|_| ()));
        match result {
            Ok(()) => offered.push(addon.name()),
            Err(why) => reasons.push(first_sentence(&why).to_string()),
        }
    }
    if offered.len() < Addon::ALL.len() && offered.contains(&"none") {
        let mut addon = json!({"choices": offered, "hint": cut(&format!("Not offered: {}.", reasons.join(" · ")))});
        if !offered.contains(&spec.addon.name()) || !edit {
            addon["default"] = json!(if offered.contains(&spec.addon.name()) { spec.addon.name() } else { "none" });
        }
        if !offered.contains(&spec.addon.name()) {
            spec.addon = Addon::None;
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
            patch(reply, field::ADDON_SPACING.key, json!({"hint": format!("The {} needs at least {} mm.", addon.name(), shown(addon.least_spacing()))}));
            if !edit {
                patch(reply, field::ADDON_SPACING.key, json!({"default": addon.spacing()}));
            }
        } else {
            patch(reply, field::ADDON_SPACING.key, json!({"enabled": false, "hint": format!("The {} stands on the board.", addon.name())}));
        }
        if !edit {
            patch(reply, field::ADDON_HEIGHT.key, json!({"default": addon.parts()}));
        }
    }
    // the standoff the board needs, the room above, the outside size
    let needed = applied.standoff_needed();
    if needed > field::STANDOFF_HEIGHT.min {
        patch(reply, field::STANDOFF_HEIGHT.key, json!({"hint": format!("At least {} mm for what hangs under the board.", shown(needed))}));
        if !edit {
            patch(reply, field::STANDOFF_HEIGHT.key, json!({"default": needed.max(field::STANDOFF_HEIGHT.default)}));
        }
    }
    let result = live_line(reply, &spec, openings, edit);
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
    /// bytes, choices that are among the field's options in their order, a default among them.
    fn check_reply(reply: &Value) {
        let manifest: Value = serde_json::from_str(include_str!("../../../casewright/plugin.json")).unwrap();
        let create = manifest["runtime"]["entries"].as_array().unwrap().iter().find(|e| e["name"] == "create").unwrap();
        let properties = &create["input_schema"]["properties"];
        for (key, p) in reply.as_object().unwrap() {
            if key == "case" {
                continue;
            }
            assert!(properties.get(key).is_some(), "{key} is no field");
            if let Some(hint) = p.get("hint").and_then(Value::as_str) {
                assert!(hint.len() <= 1024 && !hint.contains('\n') && !hint.contains('\t'), "{key}: {hint}");
            }
            if let Some(choices) = p.get("choices").and_then(Value::as_array) {
                let options = properties[key]["enum"].as_array().unwrap();
                let places: Vec<usize> = choices.iter().map(|c| options.iter().position(|o| o == c).unwrap_or_else(|| panic!("{key}: {c} is no option"))).collect();
                assert!(places.windows(2).all(|w| w[0] < w[1]), "{key}: {choices:?}");
                assert!(!choices.is_empty());
                if let Some(default) = p.get("default") {
                    assert!(choices.contains(default), "{key}: default {default} not among {choices:?}");
                }
            }
        }
    }

    #[test]
    fn a_board_from_the_catalogue_greys_what_it_sets() {
        let reply = update_fields("create", &json!({"board": "Raspberry Pi 4 Model B (complete)"}), &json!(null));
        check_reply(&reply);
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
        let reply = update_fields("create", &json!({"board": "raspberry-pi-4b", "addon": "HAT"}), &json!(null));
        check_reply(&reply);
        assert_eq!(reply["addon_spacing"], json!({"hint": "The HAT needs at least 8 mm.", "default": 11.0}));
        assert_eq!(reply["addon_height"], json!({"default": 5.0}));
        // Custom: every field free, the add-ons that need a board of their kind left out
        let reply = update_fields("create", &json!({"board": "Custom"}), &json!(null));
        check_reply(&reply);
        assert!(reply.get("board_length").is_none() && reply.get("headers").is_none());
        assert_eq!(reply["addon"]["choices"], json!(["none", "own board on spacers", "fan or heatsink"]));
        // the board choices: Custom and the boards, each "Custom (from ...)" only for the board chosen
        assert_eq!(reply["board"]["choices"].as_array().unwrap().len(), 2 + case_math::catalogue::BOARDS.len());
    }

    #[test]
    fn the_live_line_gives_the_outside_and_the_screws_and_a_range_message_shows_at_its_field() {
        let reply = update_fields("create", &json!({}), &json!(null));
        check_reply(&reply);
        assert_eq!(reply["extra_above"], json!({"hint": "Outside 91 x 62 x 26.6 mm; screws: 4 M2.5 countersunk screws from below, 12 or 14 mm."}));
        let reply = update_fields("create", &json!({"wall": 30}), &json!(null));
        check_reply(&reply);
        let message = reply["wall"]["hint"].as_str().unwrap();
        assert!(message.starts_with("Wall 30 mm is too large: use "), "{message}");
        assert_eq!(reply["extra_above"]["hint"], message);
        // a board without holes: the corner columns' screws
        let reply = update_fields("create", &json!({"board": "lolin-d1-mini"}), &json!(null));
        assert!(reply["extra_above"]["hint"].as_str().unwrap().contains("M2 countersunk screws from below"), "{}", reply["extra_above"]);
    }

    #[test]
    fn no_board_greys_what_belongs_to_a_board() {
        let reply = update_fields("create", &json!({"board": "No board (inside size only)"}), &json!(null));
        check_reply(&reply);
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
        let reply = update_fields("create", &json!({"room_above": 6, "vents": "Front"}), &json!(null));
        check_reply(&reply);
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
        let reply = update_fields("create", &json!({"board": "Custom (from Raspberry Pi 4 Model B)", "board_length": 90}), &json!(null));
        check_reply(&reply);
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
        let reply = update_fields("create", &json!({"board": "adafruit-itsybitsy"}), &json!(null));
        check_reply(&reply);
        assert_eq!(reply["headers"]["choices"], json!(["none"]));
        assert_eq!(reply["headers"]["default"], "none");
        assert!(reply["headers"]["hint"].as_str().unwrap().starts_with("Not offered: up: The board's holes and the corner columns leave no room"));
        // a board on pressers takes no board over it
        let reply = update_fields("create", &json!({"board": "esp32-devkitc-v4"}), &json!(null));
        check_reply(&reply);
        assert_eq!(reply["addon"]["choices"], json!(["none", "fan or heatsink"]));
        assert!(reply.get("headers").is_none(), "{}", reply["headers"]);
        // headers down: the standoff the pins need
        let reply = update_fields("create", &json!({"board": "esp32-devkitc-v4", "headers": "down"}), &json!(null));
        assert_eq!(reply["standoff_height"], json!({"value": 9.0, "hint": "At least 9 mm for what hangs under the board.", "default": 9.0}));
        // the D1 mini's 2 mm holes take M2 only
        let reply = update_fields("create", &json!({"board": "lolin-d1-mini"}), &json!(null));
        check_reply(&reply);
        assert_eq!(reply["board_screw"]["choices"], json!(["M2"]));
        assert_eq!(reply["board_screw"]["default"], "M2");
    }

    /// Every board of the catalogue, with each header choice and add-on the hook offers: the
    /// reply is one SolidCraft takes.
    #[test]
    fn every_board_s_reply_is_taken() {
        for board in case_math::catalogue::BOARDS {
            let reply = update_fields("create", &json!({"board": board.id}), &json!(null));
            check_reply(&reply);
            let addons = reply["addon"]["choices"].as_array().cloned().unwrap_or_else(|| vec![json!("none")]);
            for addon in addons {
                let reply = update_fields("create", &json!({"board": board.id, "addon": addon}), &json!(null));
                check_reply(&reply);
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
