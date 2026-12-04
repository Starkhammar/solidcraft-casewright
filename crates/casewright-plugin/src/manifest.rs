//! Checks of the manifest `casewright/plugin.json` against the code: the dialog's fields are
//! case-math's, and the commands listed are the ones the plugin runs.

use crate::host::FakeHost;
use case_math::FIELDS;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn manifest() -> Value {
    serde_json::from_str(include_str!("../../../casewright/plugin.json")).unwrap()
}

fn create_entry(manifest: &Value) -> &Value {
    let entries = manifest["runtime"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "one entry for now: create");
    assert_eq!(entries[0]["name"], "create");
    &entries[0]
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
fn the_manifest_lists_the_commands_the_plugin_runs_and_no_more() {
    let manifest = manifest();
    let listed: BTreeSet<&str> = manifest["runtime"]["commands"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect();
    assert_eq!(listed, BTreeSet::from(crate::build::COMMANDS));
    // each of them is run by some Create Case: the default, square corners, a floor of its own
    let mut run = BTreeSet::new();
    for params in [json!({}), json!({"corner_radius": 0}), json!({"floor": 3})] {
        let mut host = FakeHost::default();
        crate::entries::execute(&mut host, "create", &params).unwrap();
        run.extend(host.calls.into_iter().map(|(command, _)| command));
    }
    assert_eq!(run.iter().map(String::as_str).collect::<BTreeSet<_>>(), listed);
}

#[test]
fn the_manifest_asks_for_commands_and_storage_only() {
    let manifest = manifest();
    assert_eq!(manifest["capabilities"], json!(["commands@0.2", "storage@0.1"]));
    assert_eq!(manifest["runtime"]["data_format"], json!(crate::store::DATA_FORMAT));
    assert!(manifest["runtime"].get("permissions").is_none(), "no permission beyond the open design");
}

#[test]
fn a_run_s_budgets_are_within_the_project_s() {
    let limits = &manifest()["runtime"]["limits"];
    // the heaviest run makes 7 host calls (entries::the_heaviest_create_takes_seven_host_calls)
    let host_calls = limits["host_calls"].as_u64().unwrap();
    assert!((7..=256).contains(&host_calls), "{host_calls}");
    assert_eq!(limits["deadline_ms"], 5000);
    assert!(limits["memory_mib"].as_u64().unwrap() <= 64);
}

#[test]
fn create_case_shows_case_math_s_fields_in_order() {
    let manifest = manifest();
    let schema = &create_entry(&manifest)["input_schema"];
    assert_eq!(schema["title"], "Create Case");
    assert_eq!(schema["x-solidcraft-field-order"], "declared");
    // serde_json keeps an object's keys sorted, so the order is read from the text itself
    let text = include_str!("../../../casewright/plugin.json");
    let places: Vec<usize> = FIELDS.iter().map(|f| text.find(&format!("\"{}\": {{", f.key)).unwrap_or_else(|| panic!("no field {}", f.key))).collect();
    assert!(places.windows(2).all(|pair| pair[0] < pair[1]), "the fields are not in case-math's order");
    let properties = schema["properties"].as_object().unwrap();
    assert_eq!(properties.len(), FIELDS.len());
    for field in &FIELDS {
        let property = &properties[field.key];
        assert_eq!(property["type"], "number", "{}", field.key);
        assert_eq!(property["title"], field.title, "{}", field.key);
        assert_eq!(property["default"].as_f64(), Some(field.default), "{}", field.key);
        assert_eq!(property["unit"], "mm", "{}", field.key);
    }
}

/// The plugin refuses a value out of range itself, so that the person reads its message; a
/// bound in the schema would have SolidCraft stop the value first.
#[test]
fn the_schema_sets_no_bounds() {
    let manifest = manifest();
    for (key, property) in create_entry(&manifest)["input_schema"]["properties"].as_object().unwrap() {
        for bound in ["minimum", "maximum", "exclusiveMinimum", "exclusiveMaximum", "multipleOf"] {
            assert!(property.get(bound).is_none(), "{key} has `{bound}`");
        }
    }
}

#[test]
fn every_field_s_description_ends_with_its_range() {
    let manifest = manifest();
    let properties = &create_entry(&manifest)["input_schema"]["properties"];
    for field in &FIELDS {
        let description = properties[field.key]["description"].as_str().unwrap();
        let ending = format!(" ({}{}).", field.range(), field.range_note);
        assert!(description.ends_with(&ending), "{}: `{description}` does not end with `{ending}`", field.key);
    }
}
