//! Checks of the manifest `casewright/plugin.json` against the code: the dialog's fields are
//! case-math's, and the commands listed are the ones the plugin runs.

use crate::host::FakeHost;
use case_math::field::{BOARD_SCREW_KEY, BOARD_SCREW_TITLE, HOLES_KEY, HOLES_TITLE, HOLE_LIST_KEY, HOLE_LIST_TITLE};
use case_math::catalogue::{Addon, Board, Pins, BOARD_KEY, BOARD_TITLE, CUSTOM};
use case_math::opening::{Shape, Wall, OPENING_FIELDS};
use case_math::{HoleKind, Screw, FIELDS};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const TEXT: &str = include_str!("../../../casewright/plugin.json");

fn manifest() -> Value {
    serde_json::from_str(TEXT).unwrap()
}

fn entry<'a>(manifest: &'a Value, name: &str) -> &'a Value {
    let entries = manifest["runtime"]["entries"].as_array().unwrap();
    entries.iter().find(|e| e["name"] == name).unwrap_or_else(|| panic!("no entry {name}"))
}

/// The text of one entry in the manifest, so that the order of its fields can be read (serde_json
/// keeps an object's keys sorted).
fn entry_text(name: &str) -> &'static str {
    let at = |entry: &str| TEXT.find(&format!("\"name\": \"{entry}\""));
    let start = at(name).unwrap_or_else(|| panic!("no entry {name}"));
    let end = ["create", "edit", "opening", "remove-opening", "list", "manual"]
        .iter()
        .filter_map(|e| at(e))
        .filter(|&place| place > start)
        .min()
        .unwrap_or(TEXT.len());
    &TEXT[start..end]
}

/// The order the fields of an entry are declared in.
fn declared(name: &str, keys: &[&str]) -> bool {
    let text = entry_text(name);
    let places: Vec<usize> =
        keys.iter().map(|k| text.find(&format!("\"{k}\": {{")).unwrap_or_else(|| panic!("{name}: no field {k}"))).collect();
    places.windows(2).all(|pair| pair[0] < pair[1])
}

/// The values of a choice field: its `oneOf` options' consts. SolidCraft narrows a field's
/// choices from the dialog hook only when they are declared so; a hook reply that narrows a field
/// declared with `enum` is thrown away whole (0.1.0 on SolidCraft 0.56.0: "hook choices need
/// schema oneOf consts").
fn choices(property: &Value) -> Value {
    assert!(property.get("enum").is_none(), "a choice field declared with enum: {property}");
    let options = property["oneOf"].as_array().unwrap_or_else(|| panic!("no oneOf: {property}"));
    Value::Array(options.iter().map(|o| o["const"].clone()).collect())
}

#[test]
fn the_plugin_is_casewright_at_the_crates_version() {
    let manifest = manifest();
    assert_eq!((&manifest["id"], &manifest["name"]), (&json!("casewright"), &json!("Casewright")));
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(manifest["runtime"]["module"], "casewright.wasm");
    // SolidCraft's limits for what a person reads: name 80, version 32, description 240 characters
    let description = manifest["description"].as_str().unwrap();
    assert!(!description.is_empty() && description.chars().count() <= 240, "{} characters", description.chars().count());
}

#[test]
fn the_entries_are_create_edit_opening_remove_opening_list_and_manual() {
    let manifest = manifest();
    let names: Vec<&str> = manifest["runtime"]["entries"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["create", "edit", "opening", "remove-opening", "list", "manual"]);
    for name in ["create", "edit", "opening", "remove-opening", "manual"] {
        assert_eq!(entry(&manifest, name)["effect"], "edit", "{name}");
    }
    assert_eq!(entry(&manifest, "list")["effect"], "read");
    // the hook fills Edit Case with the case's values and Add Opening's wall from the pick
    let hooked: Vec<&str> = names.iter().copied().filter(|n| entry(&manifest, n)["dialog_hook"] == true).collect();
    assert_eq!(hooked, ["create", "edit", "opening"]);
    let titles: Vec<&str> = names.iter().map(|n| entry(&manifest, n)["input_schema"]["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Create Case", "Edit Case", "Add Opening", "Remove Opening", "List Cases", "Manual"]);
}

#[test]
fn the_manifest_lists_the_commands_the_plugin_runs_and_no_more() {
    let manifest = manifest();
    let listed: BTreeSet<&str> = manifest["runtime"]["commands"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    assert_eq!(listed, BTreeSet::from(crate::build::COMMANDS));
    // each of them is run by some entry: a case with a floor of its own, an opening, an edit that
    // changes its size (the component is renamed), List Cases
    let mut host = FakeHost::default();
    let mut run = |entry: &str, params: Value| crate::entries::execute(&mut host, entry, &params).unwrap();
    run("create", json!({"floor": 3}));
    run("opening", json!({"wall": "Front", "position": 30}));
    run("edit", json!({"board_length": 90}));
    run("list", json!({}));
    run("manual", json!({"topic": "openings"}));
    run("manual", json!({"topic": "close"}));
    // a case whose component was moved is built with its placement at the origin for a while
    host.placed.insert(1, (0, json!([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [5.0, 0.0, 0.0, 1.0]])));
    crate::entries::execute(&mut host, "edit", &json!({})).unwrap();
    let run: BTreeSet<&str> = host.calls.iter().map(|(command, _)| command.as_str()).collect();
    assert_eq!(run, listed);
}

#[test]
fn the_manifest_asks_for_commands_storage_and_the_dialog_hook_only() {
    let manifest = manifest();
    assert_eq!(manifest["capabilities"], json!(["commands@0.2", "storage@0.1", "dialog@0.1"]));
    assert_eq!(manifest["runtime"]["data_format"], json!(crate::store::DATA_FORMAT));
    assert!(manifest["runtime"].get("permissions").is_none(), "no permission beyond the open design");
}

#[test]
fn a_run_s_budgets_are_within_the_project_s() {
    let limits = &manifest()["runtime"]["limits"];
    // the heaviest run makes 185 host calls (entries::the_heaviest_run_takes_185_host_calls: eight
    // holes with columns, twenty openings, an edit that changes the size; a case that was moved
    // adds two); the limit is that and a twentieth more, under the project's 200 (SolidCraft
    // allows 256)
    assert_eq!(limits["host_calls"], 196);
    assert_eq!(limits["deadline_ms"], 5000);
    // the heaviest run used between 18 and 21 million (stopped at 18, through at 21), an edit of
    // the Pi 4 case with all its openings between 4 and 6 million: the limit is the heaviest and
    // more than as much again (docs/development.md, "The plugin run")
    assert_eq!(limits["fuel"], 50_000_000);
    assert!(limits["memory_mib"].as_u64().unwrap() <= 64);
}

/// A number field of an entry: its type, title, unit and the range its description ends with.
fn number_field(entry: &str, property: &Value, field: &case_math::Field, with_default: bool) {
    assert_eq!(property["type"], "number", "{entry} {}", field.key);
    assert_eq!(property["title"], field.title, "{entry} {}", field.key);
    assert_eq!(property["unit"], "mm", "{entry} {}", field.key);
    if with_default {
        assert_eq!(property["default"].as_f64(), Some(field.default), "{entry} {}", field.key);
    } else {
        assert!(property.get("default").is_none(), "{entry} {}: the case's own value is the default", field.key);
    }
    let description = property["description"].as_str().unwrap();
    let ending = format!(" ({}{}).", field.range(), field.range_note);
    assert!(description.ends_with(&ending), "{entry} {}: `{description}` does not end with `{ending}`", field.key);
}

#[test]
fn create_case_shows_case_math_s_fields_in_order() {
    let manifest = manifest();
    let schema = &entry(&manifest, "create")["input_schema"];
    assert_eq!(schema["x-solidcraft-field-order"], "declared");
    let keys: Vec<&str> = FIELDS.iter().map(|f| f.key).collect();
    assert!(declared("create", &keys), "the fields are not in case-math's order");
    let properties = schema["properties"].as_object().unwrap();
    assert_eq!(properties.len(), FIELDS.len() + 7, "the number fields, the board, the board screw, the holes, the hole list, the headers, the add-on, the vents");
    assert_eq!(choices(&properties["vents"]), json!(crate::params::vent_choices()));
    assert_eq!(properties["vents"]["default"], "none");
    for field in &FIELDS {
        number_field("create", &properties[field.key], field, true);
    }
    // the board screw is a choice, after the hole fields and before the standoff height
    let screw = &properties[BOARD_SCREW_KEY];
    assert_eq!((&screw["type"], &screw["title"]), (&json!("string"), &json!(BOARD_SCREW_TITLE)));
    assert_eq!(choices(screw), json!(Screw::ALL.map(|s| s.name())));
    assert_eq!(screw["default"], Screw::DEFAULT.name());
    assert!(declared("create", &["board_thickness", HOLES_KEY, "hole_spacing_along", "hole_offset_across", HOLE_LIST_KEY, "hole_diameter", BOARD_SCREW_KEY, "standoff_height"]));
    let holes = &properties[HOLES_KEY];
    assert_eq!((&holes["type"], &holes["title"]), (&json!("string"), &json!(HOLES_TITLE)));
    assert_eq!(choices(holes), json!(HoleKind::ALL.map(|k| k.name())));
    assert_eq!(holes["default"], HoleKind::Pattern.name());
    let list = &properties[HOLE_LIST_KEY];
    assert_eq!((&list["type"], &list["title"], &list["default"]), (&json!("string"), &json!(HOLE_LIST_TITLE), &json!("")));
    assert!(screw["description"].as_str().unwrap().ends_with(" (M2, M2.5 or M3)."));
    // the board first, the headers before the standoff, the add-on after the room above
    let board = &properties[BOARD_KEY];
    assert_eq!((&board["type"], &board["title"], &board["default"]), (&json!("string"), &json!(BOARD_TITLE), &json!(CUSTOM)));
    assert_eq!(choices(board), json!(Board::choices()));
    assert!(declared("create", &[BOARD_KEY, "board_length"]));
    assert!(declared("create", &["overhang", Pins::KEY, "standoff_height", "room_above", Addon::KEY, "addon_spacing", "addon_height", "clearance"]));
    let headers = &properties[Pins::KEY];
    assert_eq!((&headers["title"], &choices(headers), &headers["default"]), (&json!(Pins::TITLE), &json!(Pins::ALL.map(|p| p.name())), &json!(Pins::DEFAULT.name())));
    let addon = &properties[Addon::KEY];
    assert_eq!((&addon["title"], &choices(addon), &addon["default"]), (&json!(Addon::TITLE), &json!(Addon::ALL.map(|a| a.name())), &json!("none")));
}

/// Edit Case: the case, then every field of Create Case without a default (the hook fills in
/// the case's own values), then Rebuild anyway.
#[test]
fn edit_case_shows_every_field_of_create_case() {
    let manifest = manifest();
    let schema = &entry(&manifest, "edit")["input_schema"];
    assert_eq!(schema["x-solidcraft-field-order"], "declared");
    let properties = schema["properties"].as_object().unwrap();
    assert_eq!(properties.len(), FIELDS.len() + 11, "body, case, the board, the fields, the board screw, the holes, the hole list, the headers, the add-on, the vents, grow at, rebuild anyway");
    // the board: Create Case's choices, without a default (the review of 2026-12-05, N7)
    let create_board = &entry(&manifest, "create")["input_schema"]["properties"][BOARD_KEY];
    assert_eq!(properties[BOARD_KEY]["oneOf"], create_board["oneOf"]);
    assert!(properties[BOARD_KEY].get("default").is_none());
    let mut keys = vec!["body", "case", BOARD_KEY];
    keys.extend(FIELDS.iter().map(|f| f.key));
    keys.push("vents");
    keys.push("grow_at");
    keys.push("rebuild_anyway");
    assert!(declared("edit", &keys));
    // Grow at: Edit Case's own (the review of 2026-12-05, F2), every set of walls
    let grow = &properties["grow_at"];
    assert_eq!((&grow["title"], &choices(grow)), (&json!(case_math::layout::GROW_TITLE), &json!(case_math::layout::grow_choices())));
    assert!(grow.get("default").is_none());
    for field in &FIELDS {
        number_field("edit", &properties[field.key], field, false);
    }
    let create = &entry(&manifest, "create")["input_schema"]["properties"];
    for key in FIELDS.iter().map(|f| f.key).filter(|k| *k != "pos_x").chain([BOARD_SCREW_KEY, HOLES_KEY, HOLE_LIST_KEY, Pins::KEY, Addon::KEY]) {
        let mut theirs = create[key].clone();
        theirs.as_object_mut().unwrap().remove("default");
        assert_eq!(properties[key], theirs, "edit {key} is not create's without its default");
    }
    assert_eq!(properties["body"]["x-solidcraft-selection"], json!({"version": 1, "accept": ["body"]}));
    assert_eq!(properties["body"]["maxItems"], 1);
    assert_eq!(properties["rebuild_anyway"]["default"], false);
}

#[test]
fn add_opening_shows_the_opening_s_fields() {
    let manifest = manifest();
    let schema = &entry(&manifest, "opening")["input_schema"];
    let properties = schema["properties"].as_object().unwrap();
    let mut keys = vec!["face", "case", case_math::catalogue::CONNECTOR_KEY, "wall", "shape"];
    keys.extend(["width", "height", "position", "above", "across", "rounding"]);
    keys.push("rebuild_anyway");
    assert_eq!(properties.len(), keys.len());
    assert!(declared("opening", &keys));
    for field in &OPENING_FIELDS {
        number_field("opening", &properties[field.key], field, true);
    }
    assert_eq!(choices(&properties["connector"]), json!(case_math::catalogue::connector_choices()));
    assert_eq!(properties["connector"]["default"], case_math::catalogue::OWN);
    assert_eq!(choices(&properties["wall"]), json!(Wall::ALL.map(|w| w.name())));
    assert!(properties["wall"].get("default").is_none(), "the wall is chosen or read from the pick");
    assert_eq!(choices(&properties["shape"]), json!(Shape::ALL.map(|s| s.name())));
    assert_eq!(properties["shape"]["default"], Shape::Rounded.name());
    assert_eq!(properties["face"]["x-solidcraft-selection"], json!({"version": 1, "accept": ["face"]}));
    assert_eq!(properties["across"]["x-solidcraft-visible-when"], json!({"field": "wall", "eq": "Top"}));
}

#[test]
fn remove_opening_and_list_cases() {
    let manifest = manifest();
    let properties = entry(&manifest, "remove-opening")["input_schema"]["properties"].as_object().unwrap();
    assert!(declared("remove-opening", &["body", "case", "opening", "rebuild_anyway"]));
    assert_eq!(properties.len(), 4);
    assert_eq!(properties["opening"]["type"], "integer");
    assert!(entry(&manifest, "list")["input_schema"]["properties"].as_object().is_none_or(|p| p.is_empty()));
}

/// The plugin refuses a value out of range itself, so that the person reads its message; a
/// bound in the schema would have SolidCraft stop the value first.
#[test]
fn the_schema_sets_no_bounds() {
    let manifest = manifest();
    for entry in manifest["runtime"]["entries"].as_array().unwrap() {
        for (key, property) in entry["input_schema"]["properties"].as_object().into_iter().flatten() {
            for bound in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"] {
                assert!(property.get(bound).is_none(), "{} {key} has `{bound}`", entry["name"]);
            }
        }
    }
}

/// The numbers the descriptions of Wall and Floor give in words are the code's: the joint's two
/// thinnest walls, and each screw's countersink depth (the review: they were copied by hand).
#[test]
fn the_wall_and_floor_descriptions_give_the_code_s_numbers() {
    use case_math::case::THINNEST;
    use case_math::shown;
    let manifest = manifest();
    for entry_name in ["create", "edit"] {
        let properties = &entry(&manifest, entry_name)["input_schema"]["properties"];
        let wall = properties["wall"]["description"].as_str().unwrap();
        let joint = format!("the joint between base and cover needs {} mm and the joint gap", shown(2.0 * THINNEST));
        assert!(wall.contains(&joint), "{entry_name}: `{wall}` lacks `{joint}`");
        let floor = properties["floor"]["description"].as_str().unwrap();
        let depth = |s: Screw| shown(case_math::CaseSpec { screw: s, ..Default::default() }.countersink_depth().max(0.0));
        let needs = format!("so M2 needs {} mm, M2.5 {} mm and M3 {} mm", depth(Screw::M2), depth(Screw::M2_5), depth(Screw::M3));
        assert!(floor.contains(&needs), "{entry_name}: `{floor}` lacks `{needs}`");
    }
}

/// Every entry has its icon in the package, in SolidCraft's icon palette only (else the app
/// shows the generic icon), and the ribbon group holds every entry under the plugin's icon.
#[test]
fn every_entry_has_an_icon_of_the_apps_palette() {
    let manifest = manifest();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../casewright");
    let palette = [
        "#b9ddf8", "#328bd3", "#236ead", "#f1d2af", "#c06f00", "#a45000", "#e5d99b", "#a28200", "#826700", "#ffffff", "#6f879c",
        "#34465b", "#e2e8ef", "#b8c3cf", "#8e9faf",
    ];
    let mut names = Vec::new();
    for e in manifest["runtime"]["entries"].as_array().unwrap() {
        names.push(e["name"].as_str().unwrap());
        let icon = e["input_schema"]["x-solidcraft-icon"].as_str().unwrap_or_else(|| panic!("{} has no icon", e["name"]));
        let svg = std::fs::read_to_string(dir.join(icon)).unwrap();
        for colour in svg.match_indices('#').map(|(i, _)| svg[i..i + 7].to_lowercase()) {
            assert!(palette.contains(&colour.as_str()), "{icon}: {colour}");
        }
    }
    let group = &manifest["runtime"]["ribbon_groups"][0];
    assert_eq!(group["icon"], "icons/casewright.svg");
    assert!(dir.join("icons/casewright.svg").is_file());
    let mut grouped: Vec<&str> = group["entries"].as_array().unwrap().iter().map(|e| e.as_str().unwrap()).collect();
    grouped.sort();
    names.sort();
    assert_eq!(grouped, names);
}

/// Every choice field of every entry is declared with `oneOf`, each option `{"const", "title"}`,
/// the values unique; no field uses `enum`. The title is the value itself, as `enum` showed it,
/// except the manual's topics, which have words of their own. SolidCraft takes a hook's narrowed
/// choices only for a field declared so.
#[test]
fn every_choice_field_is_declared_with_one_of() {
    let manifest = manifest();
    let mut fields = Vec::new();
    for e in manifest["runtime"]["entries"].as_array().unwrap() {
        let name = e["name"].as_str().unwrap();
        for (key, property) in e["input_schema"]["properties"].as_object().into_iter().flatten() {
            assert!(property.get("enum").is_none(), "{name} {key} is declared with enum");
            let Some(options) = property.get("oneOf") else { continue };
            fields.push(format!("{name} {key}"));
            assert_eq!(property["type"], "string", "{name} {key}");
            let mut seen = BTreeSet::new();
            for o in options.as_array().unwrap() {
                let value = o["const"].as_str().unwrap_or_else(|| panic!("{name} {key}: {o}"));
                let title = if name == "manual" { o["title"].clone() } else { json!(value) };
                assert_eq!(o, &json!({"const": value, "title": title}), "{name} {key}");
                assert!(seen.insert(value), "{name} {key}: {value} twice");
            }
            if let Some(default) = property.get("default") {
                assert!(seen.contains(default.as_str().unwrap()), "{name} {key}: default {default}");
            }
        }
    }
    // Create Case 6, Edit Case 7, Add Opening 3, the manual's topic
    assert_eq!(fields.len(), 17, "{fields:?}");
}

/// SolidCraft refuses a manifest over 64 KiB; `oneOf` takes more room than `enum` did.
#[test]
fn the_manifest_is_within_64_kib() {
    assert!(TEXT.len() <= 64 * 1024, "{} bytes", TEXT.len());
}
