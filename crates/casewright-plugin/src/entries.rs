//! The plugin's entries, as SolidCraft calls them by name.

use crate::build::{self, Built};
use crate::host::{Host, HostError};
use crate::params::{fields_of, opening_json, read_edit, read_opening, read_pick, read_wall, ticked, tidy, Pick};
use crate::placement::Design;
use crate::store::{Store, StoredCase};
use case_math::field::{POS_X, POS_Y};
use case_math::opening::{Opening, Plan};
use case_math::place::{free_place, Footprint, BETWEEN};
use case_math::catalogue::{connector_choices, Addon, CONNECTOR_KEY, CONNECTOR_TITLE, OWN};
use case_math::{CaseSpec, Fix, Refusal, Wall};
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum EntryError {
    /// The plugin's own refusal, decided before any command changed the design.
    Refused(Refusal),
    Host(HostError),
}

impl From<HostError> for EntryError {
    fn from(e: HostError) -> Self {
        EntryError::Host(e)
    }
}

impl From<Refusal> for EntryError {
    fn from(e: Refusal) -> Self {
        EntryError::Refused(e)
    }
}

fn refused(field: &'static str, message: String) -> EntryError {
    EntryError::Refused(Refusal { field, message })
}

pub fn execute(host: &mut dyn Host, entry: &str, params: &Value) -> Result<Value, EntryError> {
    match entry {
        "create" => create(host, params),
        "edit" => edit(host, params),
        "opening" => opening(host, params),
        "remove-opening" => remove_opening(host, params),
        "list" => list(host),
        "manual" => crate::manual::manual(host, params),
        other => Err(refused("entry", format!("Casewright has no entry `{other}`."))),
    }
}

/// Names in a sentence: "c1", "c1 and c2", "c1, c2 and c3".
pub(crate) fn sentence(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// The design's components, with the names of their bodies (`component.list`, compact).
fn components(host: &mut dyn Host) -> Result<Value, HostError> {
    let reply = host.run("component.list", json!({"compact": true, "bodies": true}))?;
    if !reply["components"].is_array() {
        return Err(HostError::other(format!("component.list did not list the components: {reply}")));
    }
    Ok(reply)
}

/// The names of every body in a design's component list, in whichever component.
fn body_names(list: &Value) -> Vec<String> {
    list["components"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|component| component["bodies"].as_array().into_iter().flatten())
        .filter_map(|body| body.as_str().map(str::to_string))
        .collect()
}

/// How the board's holes are held, for a reply and the list: each hole with its place and how.
fn holes_reply(spec: &CaseSpec) -> Value {
    spec.holes()
        .iter()
        .map(|h| {
            let how = match h.fix {
                Fix::Column(_) => "screw from below into a column",
                Fix::FromAbove => "screw from above into the standoff",
                Fix::Pin => "locating pin",
            };
            json!({"hole": h.number, "along": tidy(h.x), "across": tidy(h.y), "held_by": how})
        })
        .collect()
}

fn hundredths(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

/// Where the board's first corner and its underside stand, in the case's own frame: from the
/// design's origin as the case was made at its Position X and Y, before any move of its
/// component (the review of 2026-12-05, F5).
const OWN_FRAME: &str = "the case's own: from the design's origin as made at Position X, Y, before any move of its component";

fn board_corner(spec: &CaseSpec) -> Value {
    let (bx, by) = spec.board_corner();
    json!({"x": tidy(bx), "y": tidy(by), "z": tidy(spec.floor() + spec.standoff_height()), "frame": OWN_FRAME})
}

/// What an entry replies about a case as it now is.
fn case_reply(id: &str, built: &Built, spec: &CaseSpec, openings: &[Opening], plan: &Plan, mut notes: Vec<String>) -> Value {
    notes.extend(spec.layout_notes());
    notes.extend(plan.notes.iter().cloned());
    let mut reply = json!({
        "case": id,
        "component": built.component,
        "base": built.base,
        "cover": built.cover,
        "position": {"x": tidy(spec.pos_x()), "y": tidy(spec.pos_y())},
        "outside": {"length": tidy(spec.outside_length()), "width": tidy(spec.outside_width()), "height": tidy(spec.outside_height())},
        "volume_mm3": {"base": tidy(spec.base_volume() - plan.base_removed), "cover": tidy(spec.cover_volume() - plan.cover_removed)}
    });
    if !openings.is_empty() {
        reply["openings"] = openings_reply(openings, plan);
    }
    if spec.holes().iter().any(|h| !matches!(h.fix, Fix::Column(_))) {
        reply["holes"] = holes_reply(spec);
    }
    // a case grown at its Left or Front wall for corner columns: where the board then stands
    let (bx, by) = spec.board_corner();
    if hundredths(bx - spec.pos_x()) != hundredths(spec.wall() + spec.clearance()) || hundredths(by - spec.pos_y()) != hundredths(spec.wall() + spec.clearance()) {
        reply["board_corner"] = board_corner(spec);
    }
    if let Some(wall) = spec.vents {
        let slots = plan.made.iter().filter(|(n, _)| *n >= case_math::opening::VENT_FROM).count();
        let lie = if wall == Wall::Top { "across the board" } else { "up the wall" };
        reply["vents"] = json!({"place": wall.name(), "slots": slots, "slot_width": tidy(case_math::opening::VENT_SLOT), "apart": tidy(case_math::opening::VENT_GAP), "lie": lie});
    }
    if !plan.merged.is_empty() {
        reply["merged"] = plan.merged.iter().map(|(wall, numbers)| json!({"wall": wall.name(), "openings": numbers})).collect();
    }
    if !notes.is_empty() {
        reply["notes"] = json!(notes);
    }
    reply
}

/// The openings as they are listed: each as it is stored, with how it comes out.
fn openings_reply(openings: &[Opening], plan: &Plan) -> Value {
    openings
        .iter()
        .map(|o| {
            let mut item = opening_json(o);
            if let Some((_, made)) = plan.made.iter().find(|(n, _)| *n == o.number) {
                item["made"] = json!(made.name());
            }
            item
        })
        .collect()
}

/// A refusal of a new opening that names an opening the case already has: the new one moved
/// what holds the board (a presser, a ledge) or the cover under it, so the new one is named, and
/// the ranges, which are the old opening's, are left out (the eighth review, O1).
fn blamed_on_the_new(refusal: Refusal, new: &Opening) -> Refusal {
    let Some(rest) = refusal.message.strip_prefix("Opening ") else { return refusal };
    let number: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if number.is_empty() || number == new.number.to_string() {
        return refusal;
    }
    let what = refusal.message.split(": use ").next().unwrap_or(&refusal.message).trim_end_matches('.');
    let place = if new.wall == Wall::Top { "the Top".to_string() } else { format!("the {} wall", new.wall.name()) };
    Refusal {
        field: "position",
        message: format!(
            "Opening {} on {place} moves what holds the board or the cover, and then {}{}: put opening {} at another place, or remove opening {number} first with Remove Opening.",
            new.number,
            "o",
            &what[1..],
            new.number
        ),
    }
}

/// Create Case: a base and a cover, `<id> Base` and `<id> Cover`, in a component of their own.
/// Everything that can be refused is refused before the first host call, since a command
/// SolidCraft refuses ends the run and cannot be caught.
fn create(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let given = crate::params::read_create(raw)?;
    let asked = given.settled()?;
    // a board from the catalogue brings an opening for each of its connectors
    let openings = asked.board.map(|b| b.openings(asked.board_thickness())).unwrap_or_default();
    // laid out before anything is built (its size with any corner columns)
    let asked = asked.layout(&openings)?.0;
    let mut store = Store::load(host)?;
    // An id whose body names other bodies have (the person's own, or a case's bodies renamed)
    // is passed over: a case's bodies are known by their names.
    let list = components(host)?;
    let taken = body_names(&list);
    let id = loop {
        let id = store.new_id();
        if !store.holds(&id) && !taken.contains(&build::base_name(&id)) && !taken.contains(&build::cover_name(&id)) {
            break id;
        }
    };
    // A case whose component and bodies the person deleted holds no place any more.
    // A case whose bodies the person removed (its component kept or not) is gone too.
    let forgotten = store.prune(|case| build::case_gone(&list, case));
    // A place another case stands on is not built on: the new case moves along X.
    let (place, owner) = free_place(asked.footprint(), &world_footprints(&store, &list));
    if let Some(owner) = &owner {
        if place.x0 > POS_X.max + 0.005 {
            return Err(Refusal {
                field: POS_X.key,
                message: format!(
                    "Case {owner} stands at the place asked for, and the next free place along X, X {} mm, is past the largest {} of {} mm: use a {} clear of the other cases.",
                    tidy(place.x0),
                    POS_X.title,
                    tidy(POS_X.max),
                    POS_Y.title
                ),
            }
            .into());
        }
    }
    let (spec, plan) = asked.with(&POS_X, place.x0).layout(&openings)?;
    // where it grew for its corner columns is kept from now on (the review of 2026-12-05, F2)
    let spec = spec.growth_kept();
    let built = build::case(host, &id, &spec, &plan, &Design { list: &list })?;
    store.put(&id, &stored(&built, spec, openings.clone(), openings.len() as u32 + 1));
    store.save(host)?;

    let mut notes: Vec<String> = room_notes(&given, &spec);
    let replaced = crate::params::from_board_replaced(raw);
    if let (Some(from), false) = (spec.from, replaced.is_empty()) {
        notes.push(format!(
            "{}: read {}, since a script's run brings every field it leaves out at Create Case's own default (SolidCraft fills them in); to build with those defaults, choose Custom instead.",
            from.custom_from(),
            sentence(&replaced)
        ));
    }
    if !forgotten.is_empty() {
        notes.push(format!(
            "{} no longer in the design (its base and cover deleted): forgotten, {} no place any more.",
            if forgotten.len() == 1 { format!("Case {} is", forgotten[0]) } else { format!("Cases {} are", forgotten.join(", ")) },
            if forgotten.len() == 1 { "it holds" } else { "they hold" }
        ));
    }
    if let Some(owner) = owner {
        notes.push(format!(
            "Case {owner} stands at the place asked for: this case was moved along X to X {} mm, {} mm clear of the other cases.",
            tidy(spec.pos_x()),
            tidy(BETWEEN)
        ));
    }
    let mut reply = case_reply(&id, &built, &spec, &openings, &plan, notes);
    if spec.board.is_some() || spec.from.is_some() || spec.no_board {
        reply["board"] = json!(spec.board_choice());
    }
    Ok(reply)
}

/// What the person should know of the board and the add-on: the room above raised to what they
/// need, a thickness the maker gives none of.
pub(crate) fn room_notes(given: &CaseSpec, spec: &CaseSpec) -> Vec<String> {
    let mut notes = Vec::new();
    if case_math::rounded(spec.room_asked()) > case_math::rounded(given.room_asked()) {
        let what = match (spec.board, spec.addon) {
            (_, Addon::None) => format!("the {}'s parts and its openings", spec.board.map_or("board", |b| b.name)),
            (_, addon) => format!("the {} and the board's openings", addon.name()),
        };
        notes.push(format!(
            "{} raised from {} to {} mm for {what}: the case is {} mm high outside.",
            case_math::field::ROOM_ABOVE.title,
            tidy(given.room_asked()),
            tidy(spec.room_asked()),
            tidy(spec.outside_height())
        ));
    }
    if case_math::rounded(spec.standoff_height()) > case_math::rounded(given.standoff_height()) {
        let what = if spec.pins == case_math::catalogue::Pins::Down { "the pins of headers that point down".to_string() } else { format!("what hangs under the {}", spec.board.map_or("board", |b| b.name)) };
        notes.push(format!(
            "{} raised from {} to {} mm for {what}.",
            case_math::field::STANDOFF_HEIGHT.title,
            tidy(given.standoff_height()),
            tidy(spec.standoff_height())
        ));
    }
    if spec.addon.stacked() && case_math::rounded(spec.addon_spacing()) > case_math::rounded(given.addon_spacing()) {
        notes.push(format!(
            "{} raised from {} to {} mm: the least a {} needs between the boards.",
            case_math::field::ADDON_SPACING.title,
            tidy(given.addon_spacing()),
            tidy(spec.addon_spacing()),
            spec.addon.name()
        ));
    }
    if let Some(board) = spec.board {
        if spec.screw != given.screw {
            notes.push(format!(
                "{} {} does not pass the {} mm holes of the {}: {} taken.",
                case_math::field::BOARD_SCREW_TITLE,
                given.screw.name(),
                tidy(board.hole_diameter),
                board.name,
                spec.screw.name()
            ));
        }
        let left: Vec<String> = board.holes.iter().enumerate().filter(|(_, h)| spec.hole_by_a_header(**h)).map(|(k, _)| (k + 1).to_string()).collect();
        if !left.is_empty() {
            notes.push(format!(
                "The {}'s hole {} has no screw: its column would come down on the header row beside it.",
                board.name,
                left.join(" and ")
            ));
        }
        if board.thickness.is_none() {
            notes.push(format!(
                "The maker of the {} gives no board thickness: the case takes {} mm; measure yours and edit the case if it differs.",
                board.name,
                tidy(spec.board_thickness())
            ));
        }
    }
    if matches!(spec.addon, Addon::ActiveCooler | Addon::HatPlusOverCooler) {
        notes.push(format!(
            "The Active Cooler is taken as its height only ({} mm above the board): the case makes no room for its fan's air and no opening for it; leave the cover's top open over it with Add Opening, or add vents.",
            tidy(Addon::ActiveCooler.parts())
        ));
    }
    if let Some(from) = spec.from {
        notes.push(format!(
            "{}: the board's fields are yours, and the case has no ready-made openings, header rows or parts of the {}; Add Opening offers its connectors by name, placed as on the {}.",
            from.custom_from(),
            from.name,
            from.name
        ));
    }
    notes
}

fn stored(built: &Built, spec: CaseSpec, openings: Vec<Opening>, next_opening: u32) -> StoredCase {
    StoredCase {
        spec,
        openings,
        next_opening,
        component: built.component.clone(),
        component_id: built.component_id,
        base: built.base.clone(),
        cover: built.cover.clone(),
        features: built.features.clone(),
    }
}

/// The case an entry is about: the one named in `case`, else the one whose base or cover was
/// picked in the view, else the design's only case. With the pick, if there was one.
pub(crate) fn find_case(store: &Store, raw: &Value) -> Result<(String, StoredCase, Option<Pick>), EntryError> {
    let ids = store.ids();
    let read = |id: &str| store.case(id).map_err(|why| refused("case", format!("Casewright cannot work on case {id}: {why}.")));
    let pick = read_pick(raw, "face").or_else(|| read_pick(raw, "body"));
    if ids.is_empty() {
        return Err(refused("case", "This design has no case yet: make one with Create Case.".into()));
    }
    let named = raw.get("case").and_then(Value::as_str).map(str::trim).filter(|id| !id.is_empty());
    if let Some(id) = named {
        return match read(id)? {
            Some(case) => Ok((id.to_string(), case, pick)),
            None => Err(refused("case", format!("There is no case {id} in this design: it has {}.", sentence(&ids)))),
        };
    }
    if let Some(picked) = &pick {
        for id in &ids {
            // a case that cannot be read is not the one picked
            if let Ok(Some(case)) = store.case(id) {
                if case.base == picked.body || case.cover == picked.body {
                    return Ok((id.clone(), case, pick));
                }
            }
        }
        return Err(refused(
            "case",
            format!(
                "The picked body {} is not the base or cover of a case: pick one of those, or give the case's id ({}).",
                picked.body,
                sentence(&ids)
            ),
        ));
    }
    match ids.as_slice() {
        [only] => Ok((only.clone(), read(only)?.expect("listed"), None)),
        _ => Err(refused("case", format!("Choose a case, by its id or by picking its base or cover: this design has {}.", sentence(&ids)))),
    }
}

/// Where a footprint of a case's component stands in the world: round the placement of its
/// component (a moved or turned case), as the box that holds it seen from above.
fn world_footprint(place: Footprint, list: &Value, component: Option<u64>) -> Footprint {
    let at = component.map(|c| Design { list }.placement(c)).unwrap_or_default();
    if at.is_identity() {
        return place;
    }
    let corners =
        [[place.x0, place.y0], [place.x1, place.y0], [place.x0, place.y1], [place.x1, place.y1]].map(|[x, y]| at.apply([x, y, 0.0]));
    let (xs, ys) = (corners.map(|c| c[0]), corners.map(|c| c[1]));
    let (lo, hi) = (|v: [f64; 4]| v.iter().copied().fold(f64::MAX, f64::min), |v: [f64; 4]| v.iter().copied().fold(f64::MIN, f64::max));
    Footprint { x0: lo(xs), y0: lo(ys), x1: hi(xs), y1: hi(ys) }
}

/// Where the stored cases stand in the world, by id.
fn world_footprints(store: &Store, list: &Value) -> Vec<(String, Footprint)> {
    store
        .footprints()
        .into_iter()
        .map(|(id, place)| {
            let component = store.case(&id).ok().flatten().and_then(|c| c.component_id);
            let at = world_footprint(place, list, component);
            (id, at)
        })
        .collect()
}

/// Builds the case again with a new specification and openings, and stores it. Every refusal
/// of the rules has been made before this; the rebuild's own (features of the person's own)
/// comes before the first command that changes the design.
#[allow(clippy::too_many_arguments)]
fn rebuild_and_store(
    host: &mut dyn Host,
    store: &mut Store,
    id: &str,
    old: &StoredCase,
    spec: CaseSpec,
    openings: Vec<Opening>,
    next_opening: u32,
    plan: &Plan,
    raw: &Value,
    list: &Value,
) -> Result<Value, EntryError> {
    let built = build::rebuild(host, id, old, &spec, plan, ticked(raw, "rebuild_anyway"), list)?;
    store.put(id, &stored(&built, spec, openings.clone(), next_opening));
    store.save(host)?;
    Ok(case_reply(id, &built, &spec, &openings, plan, built.notes.clone()))
}

/// Edit Case: the case's fields, each keeping its stored value when left out; the case is
/// built again where it stands, its openings following the new sizes.
fn edit(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    fields_of(raw, "Edit Case")?;
    let mut store = Store::load(host)?;
    let (id, old, _) = find_case(&store, raw)?;
    // an edited case takes this version's screw sizes (Add and Remove Opening keep the stored)
    let mut asked = read_edit(raw, &old.spec)?;
    let older = asked.sizes.take().filter(|sizes| *sizes != asked.screw.sizes());
    let spec = asked.settled()?;
    // another board: the old board's connector openings give way to the new one's; the
    // person's own openings stay where they are (the review of 2026-12-05, N7)
    let (openings, next, swapped) = board_openings(&old, &spec);
    let (spec, plan) = spec.layout(&openings).map_err(|r| match &swapped {
        Some((_, _, own)) if !own.is_empty() && spec.layout(&openings.iter().filter(|o| !own.contains(&o.number)).copied().collect::<Vec<_>>()).is_ok() => {
            board_refusal(&r, &spec, own)
        }
        _ => edit_refusal(&r, &spec, &openings),
    })?;
    let spec = spec.growth_kept();
    let list = host.run("component.list", json!({}))?;
    let mut reply = rebuild_and_store(host, &mut store, &id, &old, spec, openings, next, &plan, raw, &list)?;
    if let Some((gone, came, _)) = swapped {
        let mut note = format!("The case's board is now {}.", spec.board_choice());
        if !gone.is_empty() {
            note += &if gone.len() == 1 {
                format!(" Opening {} (the old board's connector) is gone.", gone[0])
            } else {
                format!(" Openings {} (the old board's connectors) are gone.", sentence(&gone))
            };
        }
        if !came.is_empty() {
            note += &if came.len() == 1 {
                format!(" Opening {} is the new board's connector.", came[0])
            } else {
                format!(" Openings {} are the new board's connectors.", sentence(&came))
            };
        }
        match reply["notes"].as_array_mut() {
            Some(notes) => notes.insert(0, json!(note)),
            None => reply["notes"] = json!([note]),
        }
    }
    if let Some(older) = older {
        let now = spec.screw_sizes();
        let changed: Vec<String> = [("countersink", now.countersink, older.countersink), ("clearance hole", now.clearance, older.clearance), ("pilot hole", now.pilot, older.pilot)]
            .into_iter()
            .filter(|(_, a, b)| (a - b).abs() > 1e-9)
            .map(|(what, a, b)| format!("{what} {} mm (was {})", tidy(a), tidy(b)))
            .collect();
        let note = format!(
            "The screw holes now have this version's sizes for {} screws: {}, so that standard countersunk heads sit flush.",
            spec.screw.name(),
            sentence(&changed)
        );
        match reply["notes"].as_array_mut() {
            Some(notes) => notes.push(json!(note)),
            None => reply["notes"] = json!([note]),
        }
    }
    // values raised to what the board and the add-on need
    for note in room_notes(&asked, &spec).into_iter().filter(|n| !n.starts_with("The maker of")) {
        match reply["notes"].as_array_mut() {
            Some(notes) => notes.push(json!(note)),
            None => reply["notes"] = json!([note]),
        }
    }
    // an edited case stays where it is; one that now reaches into another is told
    let place = world_footprint(spec.footprint(), &list, old.component_id);
    let others: Vec<String> = world_footprints(&store, &list)
        .into_iter()
        .filter(|(other, there)| *other != id && place.x0 < there.x1 && there.x0 < place.x1 && place.y0 < there.y1 && there.y0 < place.y1)
        .map(|(other, _)| other)
        .collect();
    if !others.is_empty() {
        let note = format!("Case {id} now overlaps case {}: move one of them with Position X or Y.", sentence(&others));
        match reply["notes"].as_array_mut() {
            Some(notes) => notes.insert(0, json!(note)),
            None => reply["notes"] = json!([note]),
        }
    }
    Ok(reply)
}

/// The openings after Edit Case, with the next number, and when the board changed: the numbers
/// of the old board's connector openings taken away, of the new board's added, and of the
/// person's own kept.
/// The openings taken away and added (as numbers shown) and the person's own kept.
type Swapped = (Vec<String>, Vec<String>, Vec<u32>);

fn board_openings(old: &StoredCase, spec: &CaseSpec) -> (Vec<Opening>, u32, Option<Swapped>) {
    let same = (old.spec.board.map(|b| b.id), old.spec.from.map(|b| b.id), old.spec.no_board) == (spec.board.map(|b| b.id), spec.from.map(|b| b.id), spec.no_board);
    if same {
        return (old.openings.clone(), old.next_opening, None);
    }
    let (theirs, own): (Vec<Opening>, Vec<Opening>) = old.openings.iter().partition(|o| old.spec.is_connector_opening(o));
    let mut next = old.next_opening;
    let mut openings = own.clone();
    let mut came = Vec::new();
    if let Some(board) = spec.board {
        for o in board.openings(spec.board_thickness()) {
            openings.push(Opening { number: next, ..o });
            came.push(next.to_string());
            next += 1;
        }
    }
    let gone = theirs.iter().map(|o| o.number.to_string()).collect();
    (openings, next, Some((gone, came, own.iter().map(|o| o.number).collect())))
}

/// A refusal after another board was chosen, when the case has openings of the person's own:
/// those are what may no longer fit.
fn board_refusal(refusal: &Refusal, spec: &CaseSpec, own: &[u32]) -> EntryError {
    let numbers: Vec<String> = own.iter().map(u32::to_string).collect();
    let which = if own.len() == 1 { format!("opening {} (your own)", numbers[0]) } else { format!("openings {} (your own)", sentence(&numbers)) };
    let head = refusal.message.split(": use ").next().unwrap_or(&refusal.message).trim_end_matches('.');
    EntryError::Refused(Refusal {
        field: case_math::catalogue::BOARD_KEY,
        message: format!("With the {} the case keeps {which}, and they do not fit: {head}. Remove them first with Remove Opening, or keep the board.", spec.board_choice()),
    })
}

/// An opening's refusal as Edit Case gives it: Edit has no opening fields, so what it asks for
/// is what Edit can change (a Room above the board, when that would do) or to take the
/// opening away first.
fn edit_refusal(refusal: &Refusal, spec: &CaseSpec, openings: &[Opening]) -> EntryError {
    let (head, alternatives) = refusal.message.rsplit_once(": use ").unwrap_or((refusal.message.trim_end_matches('.'), ""));
    let head = head.split(": move ").next().unwrap_or(head);
    let numbers: Vec<String> = openings
        .iter()
        .filter(|o| refusal.message.contains(&format!("pening {} ", o.number)) || refusal.message.contains(&format!("{} on ", o.number)))
        .map(|o| o.number.to_string())
        .collect();
    // no opening named: the refusal is not an opening's (the tenth review: a Custom case without
    // openings given the ItsyBitsy was told to remove "the openings named"); a board of the
    // catalogue's holes are not the person's to change in Edit Case
    if numbers.is_empty() {
        return EntryError::Refused(match spec.board {
            Some(board) if refusal.field == case_math::field::HOLE_LIST_KEY => Refusal {
                field: case_math::catalogue::BOARD_KEY,
                message: format!("{head}: the {} cannot be held this way with the case's other sizes; choose {} to change its numbers, or keep the board.", board.name, board.custom_from()),
            },
            _ => refusal.clone(),
        });
    }
    let which = if numbers.len() == 1 { format!("opening {}", numbers[0]) } else { "the openings named".to_string() };
    let room = alternatives.trim_end_matches('.').split(", or ").find(|a| a.contains("Room above the board"));
    let (field, message) = match room {
        Some(room) => {
            ("room_above", format!("{head}: use {room}, or remove {which} first with Remove Opening and add it again where it fits."))
        }
        None => {
            ("case", format!("{head}: remove {which} first with Remove Opening and add it again where it fits, or keep the sizes it fits."))
        }
    };
    EntryError::Refused(Refusal { field, message })
}

/// Add Opening: one more opening in a case's wall or top; the case is built again with it.
fn opening(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    fields_of(raw, "Add Opening")?;
    let mut store = Store::load(host)?;
    let (id, old, pick) = find_case(&store, raw)?;
    let connector = read_connector(raw, &old.spec)?;
    // the wall named, else the one the picked face is on
    let mut listed = None;
    let wall = match (connector.map(|o| Some(o.wall)).unwrap_or(read_wall(raw)?), pick.and_then(|p| p.point)) {
        (Some(wall), _) => wall,
        (None, Some(point)) => {
            let list = listed.insert(host.run("component.list", json!({}))?);
            let component = build::find_component(list, &id, &old)?;
            // the point is the world's: carried into the case's component, wherever it stands
            let at = Design { list }.placement(component["id"].as_u64().unwrap_or_default());
            old.spec.wall_at(at.inverse().apply(point))
        }
        .ok_or_else(|| {
            refused(
                "wall",
                "The picked face is on the floor or the underside, which takes no openings: pick a wall or the top, or choose the wall."
                    .into(),
            )
        })?,
        (None, None) => {
            let names: Vec<String> = Wall::ALL.iter().map(|w| w.name().to_string()).collect();
            return Err(refused(
                "wall",
                format!("Choose the wall ({}), or pick a face of the case in the view.", sentence(&names).replace(" and ", " or ")),
            ));
        }
    };
    let new = match connector {
        Some(o) => Opening { number: old.next_opening, ..o }.settled()?,
        None => read_opening(raw, old.next_opening, wall)?.settled()?,
    };
    let mut openings = old.openings.clone();
    openings.push(new);
    // an opening never moves the growth: a case stored before it was kept keeps the one its
    // openings gave it
    let kept = kept_growth(&old.spec, &old.openings);
    let (spec, plan) = kept.layout(&openings).map_err(|r| blamed_on_the_new(r, &new))?;
    let spec = spec.growth_kept();
    let list = match listed {
        Some(list) => list,
        None => host.run("component.list", json!({}))?,
    };
    let mut reply = rebuild_and_store(host, &mut store, &id, &old, spec, openings, old.next_opening + 1, &plan, raw, &list)?;
    reply["opening"] = json!(new.number);
    Ok(reply)
}

/// The opening of the connector Add Opening names, if it names one: the case's board (or the
/// board a Custom case started from) must have it.
fn read_connector(raw: &Value, spec: &CaseSpec) -> Result<Option<Opening>, EntryError> {
    let choices = connector_choices();
    let name = match raw.get(CONNECTOR_KEY) {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(name)) if name == OWN => return Ok(None),
        Some(Value::String(name)) if choices.contains(&name.as_str()) => name.as_str(),
        Some(given) => {
            let given: String = given.as_str().map(str::to_string).unwrap_or_else(|| given.to_string()).chars().take(40).collect();
            return Err(refused(CONNECTOR_KEY, format!("{CONNECTOR_TITLE} {given} is not a connector of the catalogue: use {OWN} or a connector of the case's board.")));
        }
    };
    let Some(board) = spec.board.or(spec.from) else {
        return Err(refused(CONNECTOR_KEY, format!("The case is for a board of your own, whose connectors are not known: use {CONNECTOR_TITLE} {OWN} and give the opening's place and size.")));
    };
    let opening = board.opening_of(name, 1, spec.board_thickness()).ok_or_else(|| {
        let names: Vec<String> = board.connectors.iter().map(|c| c.name.to_string()).collect();
        refused(CONNECTOR_KEY, format!("The {} has no {name}: use {OWN} or one of its connectors ({}).", board.name, sentence(&names).replace(" and ", " or ")))
    })?;
    Ok(Some(opening))
}

/// A stored case with its growth kept: as stored, or for a case stored before Grow at, the
/// walls its openings made it grow at.
pub(crate) fn kept_growth(spec: &CaseSpec, openings: &[Opening]) -> CaseSpec {
    if spec.grow_at.is_some() {
        return *spec;
    }
    match spec.arranged(openings) {
        Ok(laid) => CaseSpec { grow_at: laid.growth_kept().grow_at, ..*spec },
        Err(_) => *spec,
    }
}

/// Remove Opening: takes one opening away again, by its number; the case is built again
/// without it.
fn remove_opening(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    fields_of(raw, "Remove Opening")?;
    let mut store = Store::load(host)?;
    let (id, old, _) = find_case(&store, raw)?;
    let numbers: Vec<String> = old.openings.iter().map(|o| o.number.to_string()).collect();
    let has = if numbers.is_empty() { "it has no openings".to_string() } else { format!("it has {}", sentence(&numbers)) };
    let number = match raw.get("opening") {
        None | Some(Value::Null) => {
            return Err(refused("opening", format!("Say which opening of case {id} to remove, by its number: {has}.")))
        }
        Some(given) => given.as_u64().filter(|n| old.openings.iter().any(|o| u64::from(o.number) == *n)).ok_or_else(|| {
            let shown: String = given.to_string().chars().take(20).collect();
            refused("opening", format!("Case {id} has no opening {shown}: {has}."))
        })?,
    };
    let openings: Vec<Opening> = old.openings.iter().filter(|o| u64::from(o.number) != number).copied().collect();
    let (spec, plan) = kept_growth(&old.spec, &old.openings).layout(&openings)?;
    let spec = spec.growth_kept();
    let list = host.run("component.list", json!({}))?;
    let mut reply = rebuild_and_store(host, &mut store, &id, &old, spec, openings, old.next_opening, &plan, raw, &list)?;
    reply["removed"] = json!(number);
    Ok(reply)
}

/// List Cases: every case of the design with its id, sizes and openings. Changes nothing.
fn list(host: &mut dyn Host) -> Result<Value, EntryError> {
    let store = Store::load(host)?;
    let present = components(host)?;
    let mut cases = Vec::new();
    let mut unreadable = Vec::new();
    let mut gone = Vec::new();
    for id in store.ids() {
        match store.case(&id) {
            Ok(Some(case)) if build::case_gone(&present, &case) => {
                gone.push(json!({"case": id, "reason": format!("its base and cover ({}, {}) are no longer in the design; the next Create Case forgets it", case.base, case.cover)}));
            }
            Ok(Some(case)) => {
                // how each opening comes out; if the stored openings no longer fit, why
                let (spec, plan, refusal) = match case.spec.layout(&case.openings) {
                    Ok((spec, plan)) => (spec, plan, None),
                    Err(refusal) => (case.spec, Plan::default(), Some(refusal.message)),
                };
                let spec = &spec;
                let mut item = json!({
                    "case": id,
                    "component": case.component,
                    "base": case.base,
                    "cover": case.cover,
                    "position": {"x": tidy(spec.pos_x()), "y": tidy(spec.pos_y())},
                    "outside": {"length": tidy(spec.outside_length()), "width": tidy(spec.outside_width()), "height": tidy(spec.outside_height())},
                    "board": {"length": tidy(spec.board_length()), "width": tidy(spec.board_width()), "thickness": tidy(spec.board_thickness())},
                    "board_corner": board_corner(spec),
                    "openings": openings_reply(&case.openings, &plan),
                });
                if !plan.merged.is_empty() {
                    item["merged"] = plan.merged.iter().map(|(wall, numbers)| json!({"wall": wall.name(), "openings": numbers})).collect();
                }
                let mut notes = spec.layout_notes();
                notes.extend(plan.notes.iter().cloned());
                if !notes.is_empty() {
                    item["notes"] = json!(notes);
                }
                if spec.holes().iter().any(|h| !matches!(h.fix, Fix::Column(_))) {
                    item["holes"] = holes_reply(spec);
                }
                if let Some(message) = refusal {
                    item["error"] = json!(format!("The openings no longer fit as stored: {message}"));
                }
                cases.push(item);
            }
            Ok(None) => {}
            Err(reason) => unreadable.push(json!({"case": id, "reason": reason})),
        }
    }
    let mut reply = json!({"cases": cases});
    if !gone.is_empty() {
        reply["gone"] = json!(gone);
    }
    if !unreadable.is_empty() {
        reply["unreadable"] = json!(unreadable);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

    /// The review of 2026-12-05, N7: Edit Case's Board. Another board of the catalogue replaces
    /// the old board's connector openings with its own and keeps the person's; one of the
    /// person's that no longer fits is named.
    #[test]
    fn edit_case_changes_the_board() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"board": "raspberry-pi-4b"})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Top", "shape": "round", "width": 10, "position": 40, "across": 28})).unwrap();
        let reply = execute(&mut host, "edit", &json!({"case": "c1", "board": "Raspberry Pi 5 (complete)"})).unwrap();
        let notes = reply["notes"].as_array().unwrap();
        assert!(notes[0].as_str().unwrap().starts_with("The case's board is now Raspberry Pi 5 (complete). Openings 1, 2, 3, 4, 5, 6, 7 and 8 (the old board's connectors) are gone. Openings 10, 11"), "{}", notes[0]);
        let numbers: Vec<u64> = reply["openings"].as_array().unwrap().iter().map(|o| o["number"].as_u64().unwrap()).collect();
        assert_eq!(numbers[0], 9, "the person's own opening stays");
        assert_eq!(numbers.len(), 1 + case_math::catalogue::Board::find("raspberry-pi-5").unwrap().connectors.len());
        // the same board again changes nothing of the openings
        let again = execute(&mut host, "edit", &json!({"case": "c1", "board": "Raspberry Pi 5 (complete)", "wall": 2.5})).unwrap();
        assert_eq!(again["openings"].as_array().unwrap().len(), numbers.len());
        // to Custom (from the Pi 4): its connectors go, its values are the board's
        let reply = execute(&mut host, "edit", &json!({"case": "c1", "board": "Custom (from Raspberry Pi 4 Model B)"})).unwrap();
        assert_eq!(reply["openings"].as_array().unwrap().len(), 1);
        // a person's opening the new board leaves no place for is named
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Front", "position": 75, "width": 10, "above": 5, "height": 5})).unwrap();
        let refusal = execute(&mut host, "edit", &json!({"case": "c1", "board": "Raspberry Pi Pico, Pico W, Pico 2 (complete)"})).unwrap_err();
        let EntryError::Refused(r) = refusal else { panic!() };
        assert_eq!(r.field, "board");
        assert!(r.message.starts_with("With the Raspberry Pi Pico, Pico W, Pico 2 (complete) the case keeps opening 1 (your own), and they do not fit"), "{}", r.message);
        // a Custom (from) case with the board's holes as a pattern: the spacing's message
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"board": "Custom (from Raspberry Pi 4 Model B)", "holes": "rectangular pattern"})).unwrap();
        let EntryError::Refused(r) = execute(&mut host, "edit", &json!({"case": "c1", "board_length": 60})).unwrap_err() else { panic!() };
        assert_eq!(r.field, "hole_spacing_along");
    }

    fn created(host: &mut FakeHost, params: Value) -> Value {
        execute(host, "create", &params).unwrap()
    }

    #[test]
    fn create_replies_with_the_id_the_names_and_the_outside_size() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({}));
        assert_eq!(reply["case"], "c1");
        assert_eq!(reply["component"], "c1 Case 91 x 62 x 26.6");
        assert_eq!((&reply["base"], &reply["cover"]), (&json!("c1 Base"), &json!("c1 Cover")));
        assert_eq!(reply["position"], json!({"x": 0.0, "y": 0.0}));
        assert_eq!(reply["outside"], json!({"length": 91.0, "width": 62.0, "height": 26.6}));
        assert!((reply["volume_mm3"]["base"].as_f64().unwrap() - 15883.1575).abs() < 1e-3);
        assert!((reply["volume_mm3"]["cover"].as_f64().unwrap() - 22245.863).abs() < 1e-3);
        assert!(reply.get("notes").is_none());
        assert_eq!(&host.commands()[..3], ["storage.get", "component.list", "component.create"]);
        assert_eq!(host.commands().last(), Some(&"storage.set"));
    }

    #[test]
    fn the_whole_specification_is_stored_under_the_case_s_id() {
        let mut host = FakeHost::default();
        created(&mut host, json!({"wall": 2.5, "board_screw": "M3"}));
        assert_eq!(host.document["next_id"], 2);
        let stored = &host.document["cases"]["c1"];
        assert_eq!(stored["spec"]["wall"], 2.5);
        assert_eq!(stored["spec"]["board_screw"], "M3");
        assert_eq!(stored["spec"]["board_length"], 85.0);
        assert_eq!(stored["spec"].as_object().unwrap().len(), case_math::FIELDS.len() + 8);
        assert_eq!((&stored["spec"]["board"], &stored["spec"]["headers"], &stored["spec"]["addon"]), (&json!("Custom"), &json!("up"), &json!("none")));
        assert_eq!(
            (&stored["component"], &stored["base"], &stored["cover"]),
            (&json!("c1 Case 92 x 63 x 26.6"), &json!("c1 Base"), &json!("c1 Cover"))
        );
    }

    #[test]
    fn a_second_case_at_a_free_place_stays_there() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        let reply = created(&mut host, json!({"pos_y": 80}));
        assert_eq!((&reply["case"], &reply["base"]), (&json!("c2"), &json!("c2 Base")));
        assert_eq!(reply["position"], json!({"x": 0.0, "y": 80.0}));
        assert!(reply.get("notes").is_none());
        assert_eq!(host.document["next_id"], 3);
    }

    #[test]
    fn a_case_asked_where_another_stands_moves_along_x_and_says_so() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        let reply = created(&mut host, json!({}));
        assert_eq!(reply["case"], "c2");
        assert_eq!(reply["position"], json!({"x": 101.0, "y": 0.0}));
        assert_eq!(
            reply["notes"],
            json!(["Case c1 stands at the place asked for: this case was moved along X to X 101 mm, 10 mm clear of the other cases."])
        );
        assert_eq!(host.feature("c2 Base Block")["corner"], json!(["101 mm", "0 mm", "0 mm"]));
        assert_eq!(host.document["cases"]["c2"]["spec"]["pos_x"], 101.0);
        // and a third goes past both
        let reply = created(&mut host, json!({"pos_x": 50}));
        assert_eq!(reply["position"]["x"], 202.0);
    }

    /// The review: a case the person deleted kept its place, and the next case moved past it.
    #[test]
    fn a_deleted_case_is_forgotten_and_holds_no_place() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        // the person deletes the component and its bodies
        host.bodies.retain(|b| !b.starts_with("c1 "));
        for made in host.made.iter_mut() {
            made.1.clear();
        }
        host.document["cases"]["c1"]["component_id"] = json!(99);
        let reply = created(&mut host, json!({}));
        assert_eq!((&reply["case"], &reply["position"]), (&json!("c2"), &json!({"x": 0.0, "y": 0.0})));
        assert_eq!(
            reply["notes"],
            json!(["Case c1 is no longer in the design (its base and cover deleted): forgotten, it holds no place any more."])
        );
        assert!(host.document["cases"].get("c1").is_none());
        // a case with its bodies renamed but its component there stays
        host.bodies = host.bodies.iter().map(|b| b.replace("c2 ", "My ")).collect();
        for made in host.made.iter_mut() {
            made.1 = made.1.replace("c2 ", "My ");
        }
        let reply = created(&mut host, json!({}));
        assert_eq!(reply["position"]["x"], 101.0);
        assert!(host.document["cases"].get("c2").is_some());
        // a case whose bodies were removed (solid.remove), its component kept, is gone too
        // (the review, N2)
        host.bodies.retain(|b| !b.starts_with("c3 "));
        for made in host.made.iter_mut().filter(|m| m.1.starts_with("c3 ")) {
            made.1.clear();
        }
        let listed = run(&mut host, "list", json!({}));
        assert_eq!(listed["gone"][0]["case"], "c3");
        // List gives where each board stands, in the case's own frame (the review, F5)
        assert_eq!(listed["cases"][0]["board_corner"], json!({"x": 3.0, "y": 3.0, "z": 7.0, "frame": OWN_FRAME}));
        assert_eq!(
            refusal(&mut host, "edit", json!({"case": "c3", "wall": 3})),
            "Case c3's base and cover (c3 Base, c3 Cover) are no longer in the design, so the case is gone: make a new one with Create Case."
        );
        // the place it stood on is free again
        let reply = created(&mut host, json!({}));
        assert_eq!(reply["position"]["x"], 101.0);
        assert!(host.document["cases"].get("c3").is_none());
    }

    #[test]
    fn a_case_pushed_past_the_largest_position_x_is_refused() {
        let mut host = FakeHost::default();
        created(&mut host, json!({"pos_x": 9950}));
        let before = host.calls.len();
        assert_eq!(
            refusal(&mut host, "create", json!({"pos_x": 9950})),
            "Case c1 stands at the place asked for, and the next free place along X, X 10051 mm, is past the largest Position X of 10000 mm: use a Position Y clear of the other cases."
        );
        assert_eq!(host.since(before), ["storage.get", "component.list"]);
    }

    #[test]
    fn a_refusal_makes_no_host_call() {
        for (params, message) in [
            (json!({"wall": 0.3}), "Wall 0.3 mm is too small: use 1.8 to 10 mm."),
            (
                json!({"corner_radius": 40}),
                "Outside corner radius 40 mm is too large for the 62 mm outside width: use 0, or 0.1 to 5.41 mm.",
            ),
            (json!({"corner_radius": 0.05}), "Outside corner radius 0.05 mm is too small: use 0, or 0.1 to 5.41 mm."),
            (json!({"board_screw": "M4"}), "Board screw M4 is not offered: use M2, M2.5 or M3."),
            (json!([1, 2]), "Create Case takes its values as an object of fields, such as {\"wall\": 2}."),
            (json!({"floor": "thick"}), "Floor must be a number: use 0.8 to 10 mm."),
        ] {
            let mut host = FakeHost::default();
            match execute(&mut host, "create", &params) {
                Err(EntryError::Refused(refusal)) => assert_eq!(refusal.message, message),
                other => panic!("{params}: {other:?}"),
            }
            assert!(host.calls.is_empty(), "{params}: {:?}", host.commands());
        }
    }

    #[test]
    fn data_that_cannot_be_read_stops_the_run_before_it_builds() {
        let mut host = FakeHost { document: json!({"next_id": "many"}), ..FakeHost::default() };
        assert!(matches!(execute(&mut host, "create", &json!({})), Err(EntryError::Host(_))));
        assert_eq!(host.commands(), ["storage.get"]);
    }

    #[test]
    fn an_unknown_entry_is_refused() {
        let mut host = FakeHost::default();
        assert!(matches!(execute(&mut host, "polish", &json!({})), Err(EntryError::Refused(_))));
        assert!(host.calls.is_empty());
    }

    /// The default makes 39 host calls; the heaviest case 41: round corners inside and out, and
    /// corner blocks of two boxes in all four corners. A run may make 256.
    #[test]
    fn the_heaviest_create_takes_41_host_calls() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        assert_eq!(host.calls.len(), 39);
        let mut host = FakeHost::default();
        created(&mut host, json!({"floor": 3, "top": 1, "hole_spacing_along": 78}));
        assert_eq!(host.features.iter().filter(|f| f.contains(" Web ")).count(), 8);
        assert_eq!(host.calls.len(), 41);
    }

    fn run(host: &mut FakeHost, entry: &str, params: Value) -> Value {
        execute(host, entry, &params).unwrap_or_else(|e| panic!("{entry} {params}: {e:?}"))
    }

    fn refusal(host: &mut FakeHost, entry: &str, params: Value) -> String {
        match execute(host, entry, &params) {
            Err(EntryError::Refused(refusal)) => refusal.message,
            other => panic!("{entry} {params}: {other:?}"),
        }
    }

    /// The Pi 4's openings, as in case-math's tests and the plugin's cases: USB-C, two
    /// micro-HDMI, audio on Front; two USB stacks and Ethernet on Right; the card under the board
    /// on Left.
    fn pi_openings() -> Vec<Value> {
        vec![
            json!({"wall": "Front", "position": 11.2, "width": 13, "above": -2.15, "height": 7.5}),
            json!({"wall": "Front", "position": 26.0, "width": 13, "above": -2.5, "height": 8}),
            json!({"wall": "Front", "position": 39.5, "width": 13, "above": -2.5, "height": 8}),
            json!({"wall": "Front", "shape": "round", "position": 54, "width": 7, "above": -0.5}),
            json!({"wall": "Right", "position": 9, "width": 15.5, "above": -0.5, "height": 17}),
            json!({"wall": "Right", "position": 27, "width": 15.5, "above": -0.5, "height": 17}),
            json!({"wall": "Right", "position": 45.75, "width": 17, "above": -0.5, "height": 14.5}),
            json!({"wall": "Left", "shape": "rectangle", "position": 28, "width": 14, "above": -5.6, "height": 4}),
        ]
    }

    fn pi_case() -> FakeHost {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({"room_above": 18}));
        for o in pi_openings() {
            run(&mut host, "opening", o);
        }
        host
    }

    #[test]
    fn add_opening_builds_the_case_again_with_it() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        let before = host.calls.len();
        let reply = run(&mut host, "opening", json!({"wall": "Back", "position": 30, "width": 10, "above": 5, "height": 5}));
        assert_eq!(reply["opening"], 1);
        assert_eq!((&reply["case"], &reply["base"], &reply["cover"]), (&json!("c1"), &json!("c1 Base"), &json!("c1 Cover")));
        assert_eq!(
            reply["openings"],
            json!([{"number": 1, "wall": "Back", "shape": "rounded rectangle", "width": 10.0, "height": 5.0, "position": 30.0, "above": 5.0, "rounding": 1.0, "made": "hole in the cover"}])
        );
        // the old build's features go, the new ones come, in the case's own component
        assert_eq!(
            &host.since(before)[..6],
            ["storage.get", "component.list", "timeline.dependents", "timeline.dependents", "component.activate", "timeline.delete"]
        );
        assert_eq!(host.all("component.activate"), [&json!({"component": 1})]);
        let deleted = host.all("timeline.delete")[0]["features"].as_array().unwrap().len();
        assert_eq!(deleted, 32, "every feature Create Case made");
        assert_eq!(host.components, ["c1 Case 91 x 62 x 26.6"], "no second component");
        assert_eq!(host.bodies, ["c1 Base", "c1 Cover"]);
        assert_eq!(host.feature("c1 Cover Opening 1 Cut 1")["operation"], "cut");
        assert_eq!(host.commands().last(), Some(&"storage.set"));
        let stored = &host.document["cases"]["c1"];
        assert_eq!(stored["next_opening"], 2);
        assert_eq!(stored["openings"][0]["position"], 30.0);
        assert_eq!(stored["features"].as_array().unwrap().len(), 38);
        // the volume is the case's less the hole: 10 x 5 with corners of 1, through a wall of 2
        let less = 2.0 * (50.0 - (4.0 - std::f64::consts::PI));
        assert!((reply["volume_mm3"]["cover"].as_f64().unwrap() - (22245.863041 - less)).abs() < 1e-5);
        // and the next opening is number 2, its features deleted with the rest next time
        let reply = run(&mut host, "opening", json!({"wall": "Front", "position": 30}));
        assert_eq!(reply["opening"], 2);
        assert_eq!(host.all("timeline.delete")[1]["features"].as_array().unwrap().len(), 38);
    }

    #[test]
    fn the_pi_4_s_openings_merge_as_in_the_trial() {
        let mut host = pi_case();
        let reply = run(&mut host, "list", json!({}));
        let case = &reply["cases"][0];
        assert_eq!(case["merged"], json!([{"wall": "Front", "openings": [1, 2, 3]}, {"wall": "Right", "openings": [5, 6, 7]}]));
        assert_eq!(case["openings"].as_array().unwrap().len(), 8);
        assert_eq!(case["openings"][7]["made"], "notch in the base");
        assert_eq!(case["outside"], json!({"length": 91.0, "width": 62.0, "height": 28.6}));
        assert_eq!(case["board"], json!({"length": 85.0, "width": 56.0, "thickness": 1.6}));
        // still one component with two bodies
        assert_eq!(host.components.len(), 1);
        assert_eq!(host.bodies, ["c1 Base", "c1 Cover"]);
    }

    /// The Pi 4 case with all its openings: 56 host calls to build it again; an edit to a
    /// longer board and a thicker wall 57 (floor and top of their own, the component renamed).
    #[test]
    fn the_pi_4_case_s_host_calls() {
        let mut host = pi_case();
        let mut count = |entry: &str, params: Value| {
            let before = host.calls.len();
            run(&mut host, entry, params);
            host.calls.len() - before
        };
        assert_eq!(count("edit", json!({})), 56);
        assert_eq!(count("edit", json!({"board_length": 95, "wall": 2.5})), 57);
        assert_eq!(count("list", json!({})), 2);
    }

    /// The heaviest run: an edit that changes the size of the heaviest case (a floor and a top of
    /// their own, corner blocks of two boxes in all four corners) with twenty rounded holes, each
    /// six solids. A run may make 256; the project keeps under 200.
    #[test]
    fn the_heaviest_run_takes_185_host_calls() {
        // twenty openings, then an edit that changes the size, for each way of holding the board
        let heaviest = |case: Value| {
            let mut host = FakeHost::default();
            run(&mut host, "create", case);
            for i in 0..20 {
                let wall = if i < 10 { "Front" } else { "Back" };
                let position = 20.0 + 16.0 * (i % 10) as f64;
                run(&mut host, "opening", json!({"wall": wall, "position": position, "width": 8, "above": 5, "height": 5}));
            }
            let before = host.calls.len();
            run(&mut host, "edit", json!({"board_length": 201}));
            (host.calls.len() - before, host)
        };
        let base = json!({"board_length": 200, "floor": 3, "top": 1});
        let with = |extra: Value| {
            let mut case = base.clone();
            case.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            case
        };
        // eight holes, each with a column: four corner blocks of two boxes, four webs
        let eight = "3.5, 3.5; 3.5, 52.5; 196.5, 3.5; 196.5, 52.5; 60, 3.5; 60, 52.5; 140, 3.5; 140, 52.5";
        let (calls, mut host) = heaviest(with(json!({"holes": "list", "hole_list": eight})));
        assert_eq!(calls, 185);
        // the four rectangle's holes (until 2026-12-05 the heaviest, 165); four held from above;
        // pins with ledges and pressers; no holes, with corner columns, ledges and pressers
        assert_eq!(heaviest(with(json!({"hole_spacing_along": 193}))).0, 165);
        let far = "3.5, 3.5; 3.5, 52.5; 196.5, 3.5; 196.5, 52.5; 60, 28; 100, 28; 130, 28; 160, 28";
        assert_eq!(heaviest(with(json!({"holes": "list", "hole_list": far}))).0, 173);
        let pins = "1.5, 1.5; 1.5, 54.5; 198.5, 1.5; 198.5, 54.5; 100, 1.5; 100, 54.5; 50, 1.5; 150, 54.5";
        // (183 until the stops in the grown strips, 2026-12-05)
        assert_eq!(heaviest(with(json!({"holes": "list", "hole_list": pins, "hole_diameter": 1.5}))).0, 185);
        assert_eq!(heaviest(with(json!({"holes": "none"}))).0, 169);
        assert_eq!(
            refusal(&mut host, "opening", json!({"wall": "Top", "position": 100, "across": 28})),
            "A case takes at most 20 openings; this would be number 21: remove one first."
        );
    }

    /// The review of 2026-12-05 (F2): an opening moved the growth to another wall, the board
    /// 5.95 mm with it, and an earlier opening was refused. The growth is kept from Create Case
    /// on; an opening on its wall is refused naming it, and Edit Case's Grow at moves it.
    #[test]
    fn an_opening_never_moves_the_growth() {
        let mut host = FakeHost::default();
        created(&mut host, json!({"board_length": 47.22, "board_width": 69.24, "board_screw": "M2", "standoff_height": 4.19, "wall": 3.59, "holes": "none"}));
        let grown = host.document["cases"]["c1"]["spec"]["grow_at"].as_str().unwrap().to_string();
        let corner = |host: &mut FakeHost| run(host, "list", json!({}))["cases"][0]["board_corner"].clone();
        let before = corner(&mut host);
        run(&mut host, "opening", json!({"wall": "Right", "shape": "slot", "width": 10.38, "height": 7.54, "position": 3.1, "above": 4}));
        assert_eq!(corner(&mut host), before);
        let front = json!({"wall": "Front", "width": 9.15, "height": 5.2, "position": 8.79, "above": 4.89});
        match execute(&mut host, "opening", &front) {
            Ok(_) => assert_eq!(corner(&mut host), before),
            Err(EntryError::Refused(r)) => {
                assert_eq!(grown, "Front");
                // the dialog offers only the walls with which the case's openings fit
                let storage = json!({"document": host.document.clone()});
                let reply = crate::dialog::update_fields("edit", &json!({"case": "c1"}), &storage);
                let offered: Vec<String> = reply["grow_at"]["choices"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
                assert!(offered.contains(&"automatic".to_string()) && !offered.iter().any(|o| o.contains("Right")), "{offered:?}");
                for choice in &offered {
                    run(&mut host, "edit", json!({"grow_at": choice}));
                }
                // with the second opening, no growth lets the first one fit: put it elsewhere
                assert_eq!(r.message, "Opening 2 on the Front wall is on a wall the case grew at for the columns in its corners (the Front wall): put it on another wall.");
            }
            Err(other) => panic!("{other:?}"),
        }
    }

    /// The review of 2026-12-05 (F4): a merged group offered "a lower edge of 0 mm or more",
    /// and raising the last opening alone was refused again. The lower edge is now said for
    /// each of the group's openings, and offered only when raising them is taken.
    #[test]
    fn a_lower_edge_for_a_merged_group_is_said_for_each_of_its_openings() {
        let mut host = FakeHost::default();
        created(&mut host, json!({"board_length": 81.58, "board_width": 57.35, "board_screw": "M2", "board_thickness": 2.65, "room_above": 8.88,
            "clearance": 1.21, "hole_diameter": 3.44, "holes": "none"}));
        // the openings below are on the Left, Front and Right walls: the case grows at the Back
        run(&mut host, "edit", json!({"grow_at": "Back"}));
        for o in [json!({"wall": "Left", "shape": "rectangle", "width": 5.13, "height": 5.47, "position": 27.71, "rounding": 1, "above": 0}),
                  json!({"wall": "Front", "shape": "rectangle", "width": 7.49, "height": 1.34, "position": 49.47, "rounding": 1, "above": 0}),
                  json!({"wall": "Right", "shape": "round", "width": 1.65, "height": 3.49, "position": 29.82, "rounding": 0.37, "above": -3.04})] {
            run(&mut host, "opening", o);
        }
        let last = json!({"wall": "Right", "shape": "rectangle", "width": 30.99, "height": 6.72, "position": 44.48, "rounding": 1, "above": 0});
        let message = refusal(&mut host, "opening", last.clone());
        assert!(message.starts_with("Openings 3 and 4 on the Right wall, cut as one notch"), "{message}");
        if let Some((_, edge)) = message.split_once(", or a lower edge of ") {
            assert!(edge.ends_with("above the board for each of them."), "{message}");
            // raised, both are taken
            let top: f64 = edge.split(' ').next().unwrap().parse().unwrap();
            let mut fresh = FakeHost::default();
            created(&mut fresh, json!({"board_length": 81.58, "board_width": 57.35, "board_screw": "M2", "board_thickness": 2.65, "room_above": 8.88,
                "clearance": 1.21, "hole_diameter": 3.44, "holes": "none"}));
            run(&mut fresh, "edit", json!({"grow_at": "Back"}));
            run(&mut fresh, "opening", json!({"wall": "Left", "shape": "rectangle", "width": 5.13, "height": 5.47, "position": 27.71, "rounding": 1, "above": 0}));
            run(&mut fresh, "opening", json!({"wall": "Front", "shape": "rectangle", "width": 7.49, "height": 1.34, "position": 49.47, "rounding": 1, "above": 0}));
            run(&mut fresh, "opening", json!({"wall": "Right", "shape": "round", "width": 1.65, "height": 3.49, "position": 29.82, "rounding": 0.37, "above": top}));
            let mut raised = last.clone();
            raised["above"] = json!(top);
            run(&mut fresh, "opening", raised);
        }
    }

    /// Create Case with a board of the catalogue: its fields from the board, an opening for each
    /// connector, all in the one run; every board within the host calls of a run.
    /// A refusal that names no opening is not told as an opening's (the tenth review: a Custom
    /// case without openings given the ItsyBitsy in Edit Case was told to remove "the openings
    /// named").
    #[test]
    fn an_edit_refused_for_no_opening_names_none() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).expect("the case builds");
        let message = refusal(&mut host, "edit", json!({"case": "c1", "board": "Adafruit ItsyBitsy (size and holes)"}));
        assert!(!message.contains("openings named") && !message.contains("Remove Opening"), "{message}");
        assert!(message.contains("choose Custom (from Adafruit ItsyBitsy)"), "{message}");
    }

    #[test]
    fn a_board_from_the_catalogue_comes_with_its_openings() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({"board": "Raspberry Pi 4 Model B (complete)", "board_length": 100}));
        assert_eq!(reply["board"], "Raspberry Pi 4 Model B (complete)");
        assert_eq!(reply["outside"], json!({"length": 91.0, "width": 62.0, "height": 28.6}));
        let openings = reply["openings"].as_array().unwrap();
        assert_eq!(openings.len(), 8);
        assert_eq!(openings[0], json!({"number": 1, "wall": "Front", "shape": "rounded rectangle", "width": 12.5, "height": 7.0, "position": 11.2, "above": -1.9, "rounding": 1.0, "made": "notch in base and cover"}));
        let notes: Vec<&str> = reply["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert!(notes.contains(&"Room above the board raised from 16 to 18 mm for the Raspberry Pi 4 Model B's parts and its openings: the case is 28.6 mm high outside."), "{notes:?}");
        assert!(notes.iter().any(|n| n.starts_with("The maker of the Raspberry Pi 4 Model B gives no board thickness")));
        // the openings are the case's: a ninth gets number 9
        let reply = run(&mut host, "opening", json!({"wall": "Back", "position": 30, "width": 10, "above": 5, "height": 5}));
        assert_eq!(reply["openings"].as_array().unwrap().len(), 9);
        assert_eq!(reply["openings"][8]["number"], 9);
        // an edit keeps the board, its headers and add-on
        let reply = run(&mut host, "edit", json!({"addon": "HAT", "addon_spacing": 8, "addon_height": 12, "board_length": 50}));
        assert_eq!(reply["outside"]["height"], 32.7);
        assert_eq!(host.document["cases"]["c1"]["spec"]["board"], "Raspberry Pi 4 Model B (complete)");
        assert_eq!(host.document["cases"]["c1"]["spec"]["board_length"], 85.0);
        // every board of the catalogue, with every header choice and add-on that works: under
        // the run's host calls (the manifest's 196)
        let mut heaviest = (0, String::new());
        for board in case_math::catalogue::BOARDS {
            let reply = crate::dialog::update_fields("create", &json!({"board": board.id}), &json!(null));
            let addons = reply["addon"]["choices"].as_array().cloned().unwrap_or_else(|| vec![json!("none")]);
            let pins = reply["headers"]["choices"].as_array().cloned().unwrap_or_else(|| vec![json!("none"), json!("up"), json!("down")]);
            for addon in &addons {
                for headers in &pins {
                    let params = json!({"board": board.id, "addon": addon, "headers": headers, "board_screw": board.screw().name(),
                        "standoff_height": 9.0_f64.max(board.least_standoff(case_math::catalogue::Pins::Down, 1.6)), "addon_spacing": 16});
                    let mut host = FakeHost::default();
                    let reply = execute(&mut host, "create", &params).unwrap_or_else(|e| panic!("{params}: {e:?}"));
                    assert_eq!(reply["openings"].as_array().map_or(0, Vec::len), board.connectors.len() - board.on_request.len(), "{}", board.id);
                    if host.calls.len() > heaviest.0 {
                        heaviest = (host.calls.len(), format!("{} {headers} {addon}", board.id));
                    }
                }
            }
        }
        assert_eq!(heaviest, (58, "raspberry-pi-3a-plus \"up\" \"none\"".to_string()));
        // the heaviest run of a board: its openings and more to twenty, then an edit, for each
        // board with headers up and down and a stacked add-on where it takes one
        let mut heaviest = (0, String::new());
        for board in case_math::catalogue::BOARDS {
            for (headers, addon) in [("up", "none"), ("down", "none"), ("up", "own board on spacers"), ("up", "HAT"), ("up", "shield")] {
                let params = json!({"board": board.id, "headers": headers, "addon": addon});
                let mut host = FakeHost::default();
                if execute(&mut host, "create", &params).is_err() {
                    continue;
                }
                let mut tries = 0;
                while host.document["cases"]["c1"]["openings"].as_array().map_or(0, Vec::len) < 20 && tries < 300 {
                    tries += 1;
                    let wall = ["Front", "Back", "Left", "Right", "Top"][tries % 5];
                    let span = if ["Left", "Right"].contains(&wall) { board.width } else { board.length };
                    let position = span * ((tries * 37) % 100) as f64 / 100.0;
                    let _ = execute(&mut host, "opening", &json!({"wall": wall, "position": position, "across": board.width * ((tries * 53) % 100) as f64 / 100.0, "width": 2, "above": 6, "height": 2}));
                }
                let before = host.calls.len();
                if execute(&mut host, "edit", &json!({"wall": 2.5})).is_ok() {
                    let n = host.calls.len() - before;
                    if n > heaviest.0 {
                        let count = host.document["cases"]["c1"]["openings"].as_array().map_or(0, Vec::len);
                        heaviest = (n, format!("{} {headers} {addon}, {count} openings", board.id));
                    }
                }
            }
        }
        assert_eq!(heaviest, (74, "mega-2560-r3 up own board on spacers, 20 openings".to_string()));
    }

    /// The coordinator's decision (2026-12-05): an old case keeps its stored screw sizes
    /// through Add and Remove Opening; Edit Case takes this version's and says so.
    #[test]
    fn edit_takes_this_version_s_screw_sizes_and_openings_keep_the_stored() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({"floor": 3}));
        // stored as a case of before 2026-12-05 (countersink 5 for M2.5)
        host.document["cases"]["c1"]["screw_sizes"]["countersink"] = json!(5.0);
        run(&mut host, "opening", json!({"wall": "Back", "position": 30, "width": 10, "above": 5, "height": 5}));
        assert_eq!(host.document["cases"]["c1"]["screw_sizes"]["countersink"], 5.0);
        let reply = run(&mut host, "remove-opening", json!({"opening": 1}));
        assert!(reply.get("notes").is_none());
        assert_eq!(host.document["cases"]["c1"]["screw_sizes"]["countersink"], 5.0);
        let reply = run(&mut host, "edit", json!({"wall": 2.5}));
        assert_eq!(host.document["cases"]["c1"]["screw_sizes"]["countersink"], 5.7);
        assert_eq!(
            reply["notes"].as_array().unwrap().last().unwrap(),
            "The screw holes now have this version's sizes for M2.5 screws: countersink 5.7 mm (was 5), so that standard countersunk heads sit flush."
        );
        // a second edit has nothing to say about them
        assert!(run(&mut host, "edit", json!({"wall": 2})).get("notes").is_none());
    }

    #[test]
    fn edit_keeps_what_is_left_out_and_the_openings_follow() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({"board_screw": "M3", "pos_y": 20}));
        run(&mut host, "opening", json!({"wall": "Back", "position": 30, "width": 10, "above": 5, "height": 5}));
        let reply = run(&mut host, "edit", json!({"board_length": 95, "wall": 2.5}));
        assert_eq!(reply["outside"], json!({"length": 102.0, "width": 63.0, "height": 26.6}));
        assert_eq!(reply["position"], json!({"x": 0.0, "y": 20.0}));
        let stored = &host.document["cases"]["c1"];
        assert_eq!((&stored["spec"]["board_screw"], &stored["spec"]["wall"]), (&json!("M3"), &json!(2.5)));
        // the hole stays 30 from the board's corner, which is now 3.5 in from the outside
        assert_eq!(host.feature("c1 Cover Opening 1 Cut 1")["corner"][0], "28.5 mm");
        // the component's name follows the size
        assert_eq!(host.all("component.rename"), [&json!({"component": 1, "name": "c1 Case 102 x 63 x 26.6"})]);
        assert_eq!(reply["component"], "c1 Case 102 x 63 x 26.6");
        assert_eq!(stored["component"], "c1 Case 102 x 63 x 26.6");
        // an edit that does not change the size keeps the name
        run(&mut host, "edit", json!({"board_screw": "M2.5"}));
        assert_eq!(host.all("component.rename").len(), 1);
    }

    #[test]
    fn an_edit_the_openings_no_longer_fit_is_refused_before_anything_changes() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({"room_above": 18}));
        run(&mut host, "opening", json!({"wall": "Right", "position": 28, "width": 15.5, "above": -0.5, "height": 17}));
        let before = host.calls.len();
        assert_eq!(
            refusal(&mut host, "edit", json!({"room_above": 17})),
            "Opening 1 on the Right wall: Height 17 mm with its lower edge -0.5 mm above the board leaves less than 1.5 mm of wall under the cover's top: use a Room above the board of at least 18 mm, or remove opening 1 first with Remove Opening and add it again where it fits."
        );
        assert_eq!(host.since(before), ["storage.get"]);
        // no Room above would do: the opening is to go first
        assert_eq!(
            refusal(&mut host, "edit", json!({"board_width": 20, "hole_spacing_across": 13})),
            "Opening 1 on the Right wall: Position along the wall 28 mm leaves a corner leg under 3 mm or runs off the wall: remove opening 1 first with Remove Opening and add it again where it fits, or keep the sizes it fits."
        );
    }

    #[test]
    fn a_feature_of_the_person_s_own_is_named_and_kept_unless_rebuild_anyway() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        // the person cuts a hole of their own in the cover
        host.run("solid.hole", json!({"position": [45.5, 31.0, 26.6], "diameter": "3 mm", "targets": ["c1 Cover"], "name": "My Vent"}))
            .unwrap();
        let before = host.calls.len();
        assert_eq!(
            refusal(&mut host, "opening", json!({"wall": "Front", "position": 30})),
            "Case c1 has a feature of your own built on it (My Vent): building the case again removes it. Tick Rebuild anyway to go on, and make it again afterwards."
        );
        // nothing changed the design
        assert_eq!(host.since(before), ["storage.get", "component.list", "timeline.dependents", "timeline.dependents"]);
        assert!(host.features.contains(&"My Vent".to_string()));
        let reply = run(&mut host, "opening", json!({"wall": "Front", "position": 30, "rebuild_anyway": true}));
        assert_eq!(reply["opening"], 1);
        assert!(!host.features.contains(&"My Vent".to_string()));
        assert!(host.all("timeline.delete").last().unwrap()["features"].as_array().unwrap().contains(&json!("My Vent")));
    }

    #[test]
    fn remove_opening_takes_one_away_and_its_number_is_not_given_again() {
        let mut host = pi_case();
        let reply = run(&mut host, "remove-opening", json!({"opening": 2}));
        assert_eq!(reply["removed"], 2);
        // USB-C and the second micro-HDMI are 15.3 apart now: two notches
        assert_eq!(reply["merged"], json!([{"wall": "Right", "openings": [5, 6, 7]}]));
        assert_eq!(reply["openings"].as_array().unwrap().len(), 7);
        let reply = run(&mut host, "opening", json!({"wall": "Top", "position": 30, "across": 30}));
        assert_eq!(reply["opening"], 9);
        assert_eq!(
            refusal(&mut host, "remove-opening", json!({"opening": 2})),
            "Case c1 has no opening 2: it has 1, 3, 4, 5, 6, 7, 8 and 9."
        );
        assert_eq!(
            refusal(&mut host, "remove-opening", json!({})),
            "Say which opening of case c1 to remove, by its number: it has 1, 3, 4, 5, 6, 7, 8 and 9."
        );
    }

    #[test]
    fn the_case_is_found_by_id_by_a_picked_body_or_as_the_only_one() {
        let mut host = FakeHost::default();
        assert_eq!(refusal(&mut host, "opening", json!({"wall": "Front"})), "This design has no case yet: make one with Create Case.");
        run(&mut host, "create", json!({}));
        run(&mut host, "create", json!({}));
        assert_eq!(
            refusal(&mut host, "opening", json!({"wall": "Front"})),
            "Choose a case, by its id or by picking its base or cover: this design has c1 and c2."
        );
        assert_eq!(
            refusal(&mut host, "opening", json!({"case": "c7", "wall": "Front"})),
            "There is no case c7 in this design: it has c1 and c2."
        );
        let reply = run(&mut host, "opening", json!({"case": "c2", "wall": "Left", "position": 28, "width": 10, "above": 5, "height": 5}));
        assert_eq!((&reply["case"], &reply["opening"]), (&json!("c2"), &json!(1)));
        // the first case is untouched
        assert!(host.all("timeline.delete")[0]["features"].as_array().unwrap().iter().all(|f| f.as_str().unwrap().starts_with("c2 ")));
        assert!(host.document["cases"]["c1"]["openings"].as_array().unwrap().is_empty());
        // a picked body tells the case
        let reply = run(&mut host, "edit", json!({"body": [{"type": "body", "name": "c2 Base"}], "wall": 3}));
        assert_eq!(reply["case"], "c2");
        assert_eq!(
            refusal(&mut host, "edit", json!({"body": [{"type": "body", "name": "Bracket"}]})),
            "The picked body Bracket is not the base or cover of a case: pick one of those, or give the case's id (c1 and c2)."
        );
    }

    /// A picked face tells the case and the wall, from its point against the stored sizes: no
    /// host call is needed for it.
    #[test]
    fn a_picked_face_tells_the_wall() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        let face = |point: [f64; 3]| json!({"face": [{"type": "face", "body": "c1 Cover", "index": 4, "point": point}], "position": 28, "width": 10, "above": 5, "height": 5});
        assert_eq!(run(&mut host, "opening", face([91.0, 30.0, 15.0]))["openings"][0]["wall"], "Right");
        assert_eq!(run(&mut host, "opening", face([0.0, 30.0, 15.0]))["openings"][1]["wall"], "Left");
        let reply = run(&mut host, "opening", face([40.0, 62.0, 15.0]));
        assert_eq!(reply["openings"][2]["wall"], "Back");
        // a wall named stands over the pick
        let mut named = face([40.0, 62.0, 15.0]);
        named["wall"] = json!("Front");
        assert_eq!(run(&mut host, "opening", named)["openings"][3]["wall"], "Front");
        assert_eq!(
            refusal(&mut host, "opening", face([40.0, 30.0, 0.0])),
            "The picked face is on the floor or the underside, which takes no openings: pick a wall or the top, or choose the wall."
        );
        // the floor's upper side, inside the case (the review: it was called the underside)
        assert_eq!(
            refusal(&mut host, "opening", face([40.0, 30.0, 2.0])),
            "The picked face is on the floor or the underside, which takes no openings: pick a wall or the top, or choose the wall."
        );
        assert_eq!(
            refusal(&mut host, "opening", json!({})),
            "Choose the wall (Front, Back, Left, Right or Top), or pick a face of the case in the view."
        );
    }

    fn moved(x: f64, y: f64, z: f64) -> Value {
        json!([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [x, y, z, 1.0]])
    }

    /// The review's case: a sub-component moved by 30, 20, 5 and active. The case's component
    /// is made in the design itself, its picks are world points there, and the sub-component is
    /// active again afterwards, in its placement.
    #[test]
    fn a_case_made_while_a_moved_sub_component_is_active_stands_in_the_design() {
        let mut host = FakeHost { components: vec!["Sub".into()], depth: 1, ..FakeHost::default() };
        host.placed.insert(1, (0, moved(30.0, 20.0, 5.0)));
        let reply = run(&mut host, "create", json!({}));
        assert_eq!(host.all("component.create")[0]["parent"], 0);
        assert_eq!(host.feature("c1 Base Corners")["edges"][0], json!([0.0, 0.0, 4.3]));
        assert_eq!(host.all("component.activate").last().unwrap(), &&json!({"component": 1, "occurrence": 101, "path": [101]}));
        assert!(!host.commands().contains(&"component.activate.parent"));
        assert_eq!(host.depth, 1, "Sub is active again");
        assert_eq!(reply["position"], json!({"x": 0.0, "y": 0.0}));
    }

    /// A case whose component the person moved: building it again there would fail half way,
    /// so Edit, Add Opening (also by a picked face) and Remove Opening refuse it in words,
    /// before anything changes.
    #[test]
    fn a_moved_case_is_built_where_its_component_stands() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        run(&mut host, "opening", json!({"wall": "Front", "position": 30}));
        // turned a quarter about Z and moved by 30, 20, 5
        let turned = json!([[0.0, 1.0, 0.0, 0.0], [-1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [30.0, 20.0, 5.0, 1.0]]);
        host.placed.insert(1, (0, turned));
        // a face of the Right wall, picked in the world: (91, 30, 15) of the case
        let face = json!({"face": [{"type": "face", "body": "c1 Cover", "index": 4, "point": [0.0, 111.0, 20.0]}], "position": 28, "above": 5, "height": 5});
        for (entry, params) in [
            ("edit", json!({"wall": 2.5})),
            ("opening", json!({"wall": "Back", "position": 30})),
            ("opening", face),
            ("remove-opening", json!({"opening": 1})),
        ] {
            let before = host.calls.len();
            let reply = run(&mut host, entry, params);
            let calls = host.since(before);
            let moved = calls.iter().position(|c| *c == "occurrence.move").expect(entry);
            assert_eq!(calls[moved + 1], "component.activate", "{entry}");
            assert_eq!(calls.iter().filter(|c| **c == "component.revert_position").count(), 1, "{entry}");
            let r#move = *host.all("occurrence.move").last().unwrap();
            assert_eq!(
                r#move,
                &json!({"occurrence": 101, "to_matrix": [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], "capture": false})
            );
            assert!(host.pending.is_empty(), "{entry}");
            assert!(reply["position"].is_object(), "{entry}");
        }
        assert_eq!(host.document["cases"]["c1"]["openings"][1]["wall"], "Right");
    }

    #[test]
    fn a_case_in_a_moved_component_is_built_with_its_parent_undone() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        // the person makes a component, moves it, and puts the case in it
        host.components.push("Sub".into());
        host.placed.insert(2, (0, moved(50.0, -40.0, 10.0)));
        host.placed.insert(1, (2, moved(1.0, 2.0, 3.0)));
        run(&mut host, "edit", json!({"wall": 2.5}));
        assert_eq!(
            host.all("occurrence.move")[0],
            &json!({"occurrence": 101, "path": [102, 101], "capture": false,
                   "to_matrix": [1.0, 0.0, 0.0, -50.0, 0.0, 1.0, 0.0, 40.0, 0.0, 0.0, 1.0, -10.0]})
        );
        assert!(host.pending.is_empty());
    }

    #[test]
    fn a_new_case_keeps_clear_of_where_a_moved_case_stands() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        // c1 moved out of the way: a new case at the origin stays there
        host.placed.insert(1, (0, moved(0.0, 200.0, 0.0)));
        assert_eq!(run(&mut host, "create", json!({}))["position"], json!({"x": 0.0, "y": 0.0}));
        // moved onto (120, 0): the next case at 120 moves past it
        host.placed.insert(1, (0, moved(120.0, 0.0, 0.0)));
        assert_eq!(run(&mut host, "create", json!({"pos_x": 120}))["position"]["x"], 221.0);
    }

    #[test]
    fn a_case_with_a_move_not_captured_is_refused_before_anything_changes() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        host.pending.insert(101, json!([]));
        let before = host.calls.len();
        assert_eq!(
            refusal(&mut host, "edit", json!({"wall": 2.5})),
            "Case c1's component (c1 Case 91 x 62 x 26.6) has a move or turn that is not captured yet: capture its position (Capture Position) or revert it, then change the case."
        );
        assert_eq!(host.since(before), ["storage.get", "component.list"]);
    }

    /// The review: a body the person renamed got the case's name back on the next rebuild,
    /// without a word.
    #[test]
    fn a_rebuild_says_when_it_names_renamed_bodies_again() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        host.bodies[0] = "My Base".into();
        for made in host.made.iter_mut().filter(|m| m.1 == "c1 Base") {
            made.1 = "My Base".into();
        }
        let reply = run(&mut host, "edit", json!({"wall": 2.5}));
        assert_eq!(
            reply["notes"],
            json!(["The case's bodies had names of your own (My Base): built again, they are named c1 Base and c1 Cover; rename them again if you want yours."])
        );
        assert!(run(&mut host, "edit", json!({}))["notes"].is_null());
    }

    /// The review: List hid a plan that stopped fitting (stored by an older version, say).
    #[test]
    fn list_shows_openings_that_no_longer_fit_and_the_plan_s_notes() {
        let mut host = pi_case();
        let reply = run(&mut host, "list", json!({}));
        assert!(reply["cases"][0]["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("only the corner legs")));
        host.document["cases"]["c1"]["spec"]["room_above"] = json!(10);
        let reply = run(&mut host, "list", json!({}));
        assert!(reply["cases"][0]["error"].as_str().unwrap().starts_with("The openings no longer fit as stored: Opening"), "{reply}");
    }

    #[test]
    fn a_refused_opening_changes_nothing() {
        let mut host = FakeHost::default();
        run(&mut host, "create", json!({}));
        let before = host.calls.len();
        assert_eq!(
            refusal(&mut host, "opening", json!({"wall": "Front", "position": 60, "width": 10, "height": 5})),
            "Opening 1 on the Front wall would cut the web that holds a screw column (it joins the wall from 58.75 to 64.25 mm): use a position along the wall of 8.52 to 53.73 mm, or 69.27 to 79.98 mm."
        );
        assert_eq!(refusal(&mut host, "opening", json!({"wall": "Front", "width": 0.5})), "Width 0.5 mm is too small: use 1 to 390 mm.");
        assert_eq!(refusal(&mut host, "opening", json!({"wall": "Side"})), "Wall Side is not offered: use Front, Back, Left, Right, Top.");
        assert_eq!(host.since(before), ["storage.get", "storage.get", "storage.get"]);
    }

    /// The person's own body is named `c1 Base`, another `c3 Cover`: the first case is c2, the
    /// next c4, and the ids passed over are not used later.
    #[test]
    fn an_id_whose_body_names_are_taken_is_passed_over() {
        let mut host = FakeHost { bodies: vec!["c1 Base".into(), "c3 Cover".into()], ..FakeHost::default() };
        let reply = created(&mut host, json!({}));
        assert_eq!((&reply["case"], &reply["base"], &reply["cover"]), (&json!("c2"), &json!("c2 Base"), &json!("c2 Cover")));
        let reply = created(&mut host, json!({"pos_y": 100}));
        assert_eq!((&reply["case"], &reply["cover"]), (&json!("c4"), &json!("c4 Cover")));
        assert_eq!(host.document["next_id"], 5);
    }

    /// The counter was set back (data edited, or copied from another design): a stored case's
    /// id is not given again.
    #[test]
    fn an_id_a_stored_case_has_is_passed_over() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        host.document["next_id"] = json!(1);
        // its bodies renamed, still in its component
        host.bodies = host.bodies.iter().map(|b| b.replace("c1 ", "My ")).collect();
        for made in host.made.iter_mut() {
            made.1 = made.1.replace("c1 ", "My ");
        }
        let reply = created(&mut host, json!({"pos_y": 100}));
        assert_eq!(reply["case"], "c2");
        assert!(host.document["cases"].get("c1").is_some());
    }

    #[test]
    fn values_are_rounded_to_a_hundredth_before_they_are_built() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({"wall": 2.0002, "floor": 1.9999996, "corner_radius": 2.000001}));
        assert_eq!(reply["outside"], json!({"length": 91.0, "width": 62.0, "height": 26.6}));
        // floor and wall are the same again
        assert_eq!(host.feature("c1 Base Hollow")["corner"][2], "2 mm");
        assert_eq!(host.feature("c1 Base Corners")["radius"], "2 mm");
        assert_eq!(host.document["cases"]["c1"]["spec"]["wall"], 2.0);
    }
}
#[cfg(test)]
mod eighth_review_tests {
    use super::*;
    use crate::host::FakeHost;

    /// E1: from No board to a board, the board's thickness, clearance and overhang start from
    /// Create Case's (they were 0, refused, and the hook's clearance search ran out of fuel).
    #[test]
    fn a_board_after_no_board_builds() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"board": "No board (inside size only)", "board_length": 100, "board_width": 70})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Back", "shape": "round", "width": 6, "height": 6, "position": 50, "above": 4})).unwrap();
        let reply = execute(&mut host, "edit", &json!({"case": "c1", "board": "Raspberry Pi 4 Model B (complete)"})).unwrap();
        assert!(reply["notes"][0].as_str().unwrap().starts_with("The case's board is now Raspberry Pi 4 Model B (complete)."), "{}", reply["notes"][0]);
        // and back, and on again with a Top opening
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"board": "Raspberry Pi 4 Model B (complete)"})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Top", "shape": "round", "width": 6, "height": 6, "position": 40, "across": 28})).unwrap();
        execute(&mut host, "edit", &json!({"case": "c1", "board": "No board (inside size only)"})).unwrap();
        execute(&mut host, "edit", &json!({"case": "c1", "board": "Raspberry Pi 4 Model B (complete)"})).unwrap();
    }

    /// E2: another board's connectors decide the walls the case grows at: Grow at goes back to
    /// automatic, and the new board's own opening is not refused for the old growth.
    #[test]
    fn another_board_grows_where_its_connectors_leave_room() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Back", "shape": "round", "width": 6, "height": 6, "position": 30, "above": 4})).unwrap();
        execute(&mut host, "edit", &json!({"case": "c1", "board": "Custom (from Raspberry Pi Pico, Pico W, Pico 2)"})).unwrap();
        let reply = execute(&mut host, "edit", &json!({"case": "c1", "board": "Raspberry Pi Pico, Pico W, Pico 2 (complete)"})).unwrap();
        assert!(reply["notes"][0].as_str().unwrap().ends_with("Opening 2 is the new board's connector."), "{}", reply["notes"][0]);
    }

    /// D1 mini: extra room at the Left that holds the corner column is used, and the case does
    /// not grow at the Back, which leaves the reset button its opening.
    #[test]
    fn d1_mini_with_extra_room_at_the_left_opens_its_reset_button() {
        let mut host = FakeHost::default();
        let reply = execute(&mut host, "create", &json!({"board": "LOLIN D1 mini V4 (size and holes)", "extra_left": 10})).unwrap();
        assert_eq!(reply["outside"]["width"], 31.4, "{}", reply["outside"]);
        execute(&mut host, "opening", &json!({"case": "c1", "connector": "Reset button"})).unwrap();
        // (with M2, the only screw its 2 mm holes pass, as the dialog has it at rest)
        let hint = crate::dialog::update_fields("create", &json!({"board": "LOLIN D1 mini V4 (size and holes)", "board_screw": "M2"}), &Value::Null);
        assert!(!hint["board"]["hint"].as_str().unwrap().contains("Reset button"), "{}", hint["board"]);
    }

    /// O1: a new opening that moves a presser under an opening the case has is refused naming
    /// the new one.
    #[test]
    fn a_refusal_names_the_new_opening_not_an_earlier_one() {
        let mut host = FakeHost::default();
        execute(&mut host, "create", &json!({"board": "Arduino Nano Every (size and holes)", "headers": "none", "clearance": 5.3, "extra_front": 0.05, "extra_right": 38, "grow_at": "Front"})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Top", "width": 8.37, "height": 2.02, "position": 43.16, "across": 0.28})).unwrap();
        execute(&mut host, "opening", &json!({"case": "c1", "wall": "Right", "width": 3.98, "height": 1.15, "position": 0.09, "above": 5.93, "rounding": 0})).unwrap();
        let EntryError::Refused(r) = execute(&mut host, "opening", &json!({"case": "c1", "wall": "Right", "shape": "round", "width": 7.85, "height": 7.85, "position": 13.96, "above": -1.18})).unwrap_err() else { panic!() };
        assert_eq!(r.field, "position");
        assert!(r.message.starts_with("Opening 4 on the Right wall moves what holds the board or the cover, and then opening 2 on the Top is over"), "{}", r.message);
        assert!(!r.message.contains("use a position"), "{}", r.message);
    }

    /// The ninth review: Edit Case to "Custom (from <board>)" takes the screw the board's holes
    /// pass, as Create Case does.
    #[test]
    fn edit_to_custom_from_a_board_takes_its_screw() {
        for board in ["Custom (from LOLIN S2 mini)", "Custom (from LOLIN D1 mini V4)"] {
            let mut host = FakeHost::default();
            execute(&mut host, "create", &json!({})).unwrap();
            let reply = execute(&mut host, "edit", &json!({"case": "c1", "board": board})).unwrap_or_else(|e| panic!("{board}: {e:?}"));
            assert!(reply["notes"].to_string().contains("M2 "), "{board}: {}", reply["notes"]);
        }
    }

    /// The rest of N6: the Vents choices are exactly the places the case builds with.
    #[test]
    fn vents_offers_exactly_the_places_that_build() {
        let base = json!({"board": "LOLIN D1 mini V4 (size and holes)", "headers": "up", "extra_front": 14.18, "extra_back": 200, "extra_right": 10.33});
        let reply = crate::dialog::update_fields("create", &base, &Value::Null);
        let offered: Vec<&str> = reply["vents"]["choices"].as_array().unwrap_or_else(|| panic!("{reply}")).iter().map(|c| c.as_str().unwrap()).collect();
        for place in ["Top", "Front", "Back", "Left", "Right"] {
            let mut params = base.clone();
            params["vents"] = json!(place);
            let built = execute(&mut FakeHost::default(), "create", &params).is_ok();
            assert_eq!(built, offered.contains(&place), "{place}: offered {offered:?}");
        }
    }
}
