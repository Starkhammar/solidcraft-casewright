//! The plugin's entries, as SolidCraft calls them by name.

use crate::build::{self, Built};
use crate::host::{Host, HostError};
use crate::params::{fields_of, opening_json, read_case, read_case_over, read_opening, read_pick, read_wall, ticked, tidy, Pick};
use crate::store::{Store, StoredCase};
use case_math::field::POS_X;
use case_math::opening::{Opening, Plan};
use case_math::place::{free_place, BETWEEN};
use case_math::{CaseSpec, Refusal, Wall};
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

/// The names of every body in the design, in whichever component.
fn body_names(host: &mut dyn Host) -> Result<Vec<String>, HostError> {
    let reply = host.run("component.list", json!({"compact": true, "bodies": true}))?;
    let components =
        reply["components"].as_array().ok_or_else(|| HostError::other(format!("component.list did not list the components: {reply}")))?;
    Ok(components
        .iter()
        .flat_map(|component| component["bodies"].as_array().into_iter().flatten())
        .filter_map(|body| body.as_str().map(str::to_string))
        .collect())
}

/// What an entry replies about a case as it now is.
fn case_reply(id: &str, built: &Built, spec: &CaseSpec, openings: &[Opening], plan: &Plan, mut notes: Vec<String>) -> Value {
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

/// Create Case: a base and a cover, `<id> Base` and `<id> Cover`, in a component of their own.
/// Everything that can be refused is refused before the first host call, since a command
/// SolidCraft refuses ends the run and cannot be caught.
fn create(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    let asked = read_case(raw)?.settled()?;
    let mut store = Store::load(host)?;
    // An id whose body names other bodies have (the person's own, or a case's bodies renamed)
    // is passed over: a case's bodies are known by their names.
    let taken = body_names(host)?;
    let id = loop {
        let id = store.new_id();
        if !store.holds(&id) && !taken.contains(&build::base_name(&id)) && !taken.contains(&build::cover_name(&id)) {
            break id;
        }
    };
    // A place another case stands on is not built on: the new case moves along X.
    let (place, owner) = free_place(asked.footprint(), &store.footprints());
    let spec = asked.with(&POS_X, place.x0);
    let plan = Plan::default();
    let built = build::case(host, &id, &spec, &plan)?;
    store.put(&id, &stored(&built, spec, Vec::new(), 1));
    store.save(host)?;

    let mut notes: Vec<String> = Vec::new();
    if let Some(owner) = owner {
        notes.push(format!(
            "Case {owner} stands at the place asked for: this case was moved along X to X {} mm, {} mm clear of the other cases.",
            tidy(spec.pos_x()),
            tidy(BETWEEN)
        ));
    }
    Ok(case_reply(&id, &built, &spec, &[], &plan, notes))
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
) -> Result<Value, EntryError> {
    let built = build::rebuild(host, id, old, &spec, plan, ticked(raw, "rebuild_anyway"))?;
    store.put(id, &stored(&built, spec, openings.clone(), next_opening));
    store.save(host)?;
    Ok(case_reply(id, &built, &spec, &openings, plan, Vec::new()))
}

/// Edit Case: the case's fields, each keeping its stored value when left out; the case is
/// built again where it stands, its openings following the new sizes.
fn edit(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    fields_of(raw, "Edit Case")?;
    let mut store = Store::load(host)?;
    let (id, old, _) = find_case(&store, raw)?;
    let spec = read_case_over(raw, &old.spec)?.settled()?;
    let plan = spec.openings_plan(&old.openings)?;
    let mut reply = rebuild_and_store(host, &mut store, &id, &old, spec, old.openings.clone(), old.next_opening, &plan, raw)?;
    // an edited case stays where it is; one that now reaches into another is told
    let place = spec.footprint();
    let others: Vec<String> = store
        .footprints()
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

/// Add Opening: one more opening in a case's wall or top; the case is built again with it.
fn opening(host: &mut dyn Host, raw: &Value) -> Result<Value, EntryError> {
    fields_of(raw, "Add Opening")?;
    let mut store = Store::load(host)?;
    let (id, old, pick) = find_case(&store, raw)?;
    // the wall named, else the one the picked face is on
    let wall = match (read_wall(raw)?, pick.and_then(|p| p.point)) {
        (Some(wall), _) => wall,
        (None, Some(point)) => old.spec.wall_at(point).ok_or_else(|| {
            refused("wall", "The picked face is the case's underside: pick a wall or the top, or choose the wall.".into())
        })?,
        (None, None) => {
            let names: Vec<String> = Wall::ALL.iter().map(|w| w.name().to_string()).collect();
            return Err(refused(
                "wall",
                format!("Choose the wall ({}), or pick a face of the case in the view.", sentence(&names).replace(" and ", " or ")),
            ));
        }
    };
    let new = read_opening(raw, old.next_opening, wall)?.settled()?;
    let mut openings = old.openings.clone();
    openings.push(new);
    let plan = old.spec.openings_plan(&openings)?;
    let mut reply = rebuild_and_store(host, &mut store, &id, &old, old.spec, openings, old.next_opening + 1, &plan, raw)?;
    reply["opening"] = json!(new.number);
    Ok(reply)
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
    let plan = old.spec.openings_plan(&openings)?;
    let mut reply = rebuild_and_store(host, &mut store, &id, &old, old.spec, openings, old.next_opening, &plan, raw)?;
    reply["removed"] = json!(number);
    Ok(reply)
}

/// List Cases: every case of the design with its id, sizes and openings. Changes nothing.
fn list(host: &mut dyn Host) -> Result<Value, EntryError> {
    let store = Store::load(host)?;
    let mut cases = Vec::new();
    let mut unreadable = Vec::new();
    for id in store.ids() {
        match store.case(&id) {
            Ok(Some(case)) => {
                let spec = &case.spec;
                // how each opening comes out; left out if the stored openings no longer fit
                let plan = spec.openings_plan(&case.openings).unwrap_or_default();
                let mut item = json!({
                    "case": id,
                    "component": case.component,
                    "base": case.base,
                    "cover": case.cover,
                    "position": {"x": tidy(spec.pos_x()), "y": tidy(spec.pos_y())},
                    "outside": {"length": tidy(spec.outside_length()), "width": tidy(spec.outside_width()), "height": tidy(spec.outside_height())},
                    "board": {"length": tidy(spec.board_length()), "width": tidy(spec.board_width()), "thickness": tidy(spec.board_thickness())},
                    "openings": openings_reply(&case.openings, &plan),
                });
                if !plan.merged.is_empty() {
                    item["merged"] = plan.merged.iter().map(|(wall, numbers)| json!({"wall": wall.name(), "openings": numbers})).collect();
                }
                cases.push(item);
            }
            Ok(None) => {}
            Err(reason) => unreadable.push(json!({"case": id, "reason": reason})),
        }
    }
    let mut reply = json!({"cases": cases});
    if !unreadable.is_empty() {
        reply["unreadable"] = json!(unreadable);
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FakeHost;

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
        assert!((reply["volume_mm3"]["base"].as_f64().unwrap() - 15905.4273).abs() < 1e-3);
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
        assert_eq!(stored["spec"].as_object().unwrap().len(), 18);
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

    #[test]
    fn a_refusal_makes_no_host_call() {
        for (params, message) in [
            (json!({"wall": 0.3}), "Wall 0.3 mm is too small: use 1.7 to 10 mm."),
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

    /// The default makes 37 host calls; the heaviest case 41: a floor and a top of their own,
    /// round corners, and corner blocks of two boxes in all four corners. A run may make 256.
    #[test]
    fn the_heaviest_create_takes_41_host_calls() {
        let mut host = FakeHost::default();
        created(&mut host, json!({}));
        assert_eq!(host.calls.len(), 37);
        let mut host = FakeHost::default();
        created(&mut host, json!({"floor": 3, "top": 1, "hole_spacing_along": 78}));
        assert_eq!(host.features.iter().filter(|f| f.contains(" Web ")).count(), 8);
        assert_eq!(host.calls.len(), 41);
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
        host.bodies.clear();
        let reply = created(&mut host, json!({"pos_y": 100}));
        assert_eq!(reply["case"], "c2");
        assert!(host.document["cases"].get("c1").is_some());
    }

    #[test]
    fn values_are_rounded_to_a_hundredth_before_they_are_built() {
        let mut host = FakeHost::default();
        let reply = created(&mut host, json!({"wall": 2.0002, "floor": 1.9999996, "corner_radius": 2.000001}));
        assert_eq!(reply["outside"], json!({"length": 91.0, "width": 62.0, "height": 26.6}));
        // floor and wall are the same again: no floor of its own
        assert!(host.all("solid.offset_face").is_empty());
        assert_eq!(host.feature("c1 Base Corners")["radius"], "2 mm");
        assert_eq!(host.document["cases"]["c1"]["spec"]["wall"], 2.0);
    }
}
