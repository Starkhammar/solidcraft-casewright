//! The plugin's view of SolidCraft, so the logic can be tested without a host.

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostErrorKind {
    CommandFailed,
    InvalidInput,
    /// The host does not offer this here (WIT `unsupported`).
    Unsupported,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostError {
    pub kind: HostErrorKind,
    pub message: String,
}

impl HostError {
    pub fn other(message: String) -> HostError {
        HostError { kind: HostErrorKind::Other, message }
    }
}

pub trait Host {
    /// Runs a SolidCraft command and returns its reply.
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError>;
}

/// A host that records every call and answers with replies shaped like SolidCraft's. It knows
/// only the commands the plugin's manifest lists, as SolidCraft refuses any other, and like
/// SolidCraft it refuses a command on a body, feature or component that is not there.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct FakeHost {
    /// Every command run, with its parameters, in order.
    pub calls: Vec<(String, Value)>,
    /// The plugin's main document in the design (`storage.get` / `storage.set`); null: none.
    pub document: Value,
    /// The format the stored data was saved in, when a test sets one (`storage.get`'s `format`).
    pub saved_format: Option<u64>,
    /// The names of the design's bodies (a name is used once in a design).
    pub bodies: Vec<String>,
    /// The names of the design's components (a name may be used twice); a component's id is
    /// its place here, counted from 1.
    pub components: Vec<String>,
    /// The names of the features there are, in the order they were made.
    pub features: Vec<String>,
    /// The id of the active component (0: the design itself).
    pub depth: usize,
    /// Components a test placed elsewhere than in the design at the origin: by id, the
    /// component it is placed in and its occurrence's transform (`component.list`'s shape).
    pub placed: std::collections::BTreeMap<usize, (usize, Value)>,
    /// Placements moved for a while, as moves not captured: occurrence id and its matrix.
    pub pending: std::collections::BTreeMap<u64, Value>,
    /// The bodies with a print face.
    pub print_faces: Vec<String>,
    /// For each feature there is: its name, the body it made or changed (empty: none), the
    /// component it is in, and whether it made the body.
    pub made: Vec<(String, String, usize, bool)>,
    /// The sketches there are (the manual's pages), by timeline id and name, and the one being
    /// drawn in.
    pub sketches: Vec<(u64, String)>,
    pub drawing: Option<u64>,
    /// Features of the person's own built on a sketch: (sketch's name, feature's name).
    pub built_on: Vec<(String, String)>,
}

#[cfg(test)]
impl FakeHost {
    pub fn commands(&self) -> Vec<&str> {
        self.calls.iter().map(|(command, _)| command.as_str()).collect()
    }

    /// The parameters of every call of a command, in order.
    pub fn all(&self, command: &str) -> Vec<&Value> {
        self.calls.iter().filter(|(c, _)| c == command).map(|(_, params)| params).collect()
    }

    /// The parameters of the last call that made a feature of this name.
    pub fn feature(&self, name: &str) -> &Value {
        let found = self.calls.iter().rev().find(|(_, params)| params["name"] == name);
        &found.unwrap_or_else(|| panic!("no feature {name}")).1
    }

    /// The calls made after the first `skip`.
    pub fn since(&self, skip: usize) -> Vec<&str> {
        self.calls[skip..].iter().map(|(command, _)| command.as_str()).collect()
    }

    /// Whether the active component stands away from the design's origin (a placement of it or
    /// of a component it is in was moved) and no move not captured put it back there.
    fn misplaced(&self) -> bool {
        let mut at = self.depth;
        let mut moved = false;
        while at != 0 {
            let (parent, transform) = self.placed.get(&at).cloned().unwrap_or((0, Value::Null));
            if self.pending.contains_key(&((self.depth + 100) as u64)) {
                return false;
            }
            moved |= !transform.is_null();
            at = parent;
        }
        moved
    }

    fn failed(command: &str, why: String) -> HostError {
        HostError { kind: HostErrorKind::CommandFailed, message: format!("{command}: {why}") }
    }

    fn need_body(&self, command: &str, body: &Value) -> Result<String, HostError> {
        let name = body.as_str().unwrap_or_default();
        if self.bodies.iter().any(|b| b == name) {
            Ok(name.to_string())
        } else {
            Err(Self::failed(command, format!("no body named `{name}`")))
        }
    }

    /// Records a feature and gives the reply SolidCraft gives for one.
    fn feature_made(&mut self, params: &Value, body: &str, new_body: bool) -> Value {
        use serde_json::json;
        let name = params["name"].as_str().map(str::to_string).unwrap_or_else(|| format!("Feature{}", self.calls.len()));
        self.features.push(name.clone());
        self.made.push((name.clone(), body.to_string(), self.depth, new_body));
        let (created, changed) = if new_body { (vec![body], vec![]) } else { (vec![], vec![body]) };
        json!({"name": name, "feature": self.calls.len(), "bodies": self.bodies, "created_bodies": created, "changed_bodies": changed, "warning": null})
    }
}

#[cfg(test)]
impl Host for FakeHost {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        use serde_json::json;
        self.calls.push((command.to_string(), params.clone()));
        match command {
            "storage.get" => {
                let format = self.saved_format.or((!self.document.is_null()).then_some(crate::store::DATA_FORMAT));
                Ok(json!({
                    "plugin": "casewright", "name": "Casewright", "plugin_version": "0.1.1", "format": format,
                    "plugin_format": crate::store::DATA_FORMAT, "read_only": format > Some(crate::store::DATA_FORMAT),
                    "document": self.document, "blobs": []
                }))
            }
            "storage.set" => {
                self.document = params["document"].clone();
                Ok(json!({"plugin": "casewright", "format": crate::store::DATA_FORMAT, "bytes": self.document.to_string().len()}))
            }
            "component.list" => {
                let compact = params == json!({"compact": true, "bodies": true});
                assert!(compact || params == json!({}), "the fake host lists components in these two ways only");
                let component = |id: usize, name: &str| {
                    let features: Vec<&str> = self.made.iter().filter(|m| m.2 == id).map(|m| m.0.as_str()).collect();
                    // a body is listed where the feature that made it is; one the test put
                    // there itself, in the design
                    let bodies: Vec<&String> = self
                        .bodies
                        .iter()
                        .filter(|b| self.made.iter().find(|m| m.3 && &m.1 == *b).map_or(id == 0, |m| m.2 == id))
                        .collect();
                    let features = if compact { json!(features.len()) } else { json!(features) };
                    let (parent, transform) = self.placed.get(&id).cloned().unwrap_or((0, Value::Null));
                    let mut occurrence = json!({"id": id + 100, "parent": parent});
                    if !transform.is_null() {
                        occurrence["transform"] = transform;
                    }
                    let parent = if id == 0 { Value::Null } else { json!(parent) };
                    let occurrences = if id == 0 { json!([]) } else { json!([occurrence]) };
                    json!({"id": id, "name": name, "bodies": bodies, "features": features, "parent": parent, "occurrences": occurrences})
                };
                let mut components = vec![component(0, "Untitled")];
                components.extend(self.components.iter().enumerate().map(|(i, name)| component(i + 1, name)));
                // the placements from the design down to the active component
                let mut path = Vec::new();
                let mut at = self.depth;
                while at != 0 {
                    path.insert(0, at + 100);
                    at = self.placed.get(&at).map_or(0, |p| p.0);
                }
                let pending: Vec<u64> = self.pending.keys().copied().collect();
                Ok(json!({"active": self.depth, "active_path": path, "components": components, "pending_moves": pending}))
            }
            "component.create" => {
                let name = params["name"].as_str().unwrap_or("Component").to_string();
                // in the component named, else in the active one
                let parent = params["parent"].as_u64().map_or(self.depth, |p| p as usize);
                self.components.push(name.clone());
                let id = self.components.len();
                if parent != 0 {
                    self.placed.insert(id, (parent, Value::Null));
                }
                self.depth = id;
                Ok(json!({"component": id, "occurrence": id + 100, "name": name, "parent": parent}))
            }
            "component.activate" => match params["component"].as_u64() {
                Some(id) if id as usize <= self.components.len() => {
                    self.depth = id as usize;
                    Ok(json!({"active": id}))
                }
                _ => Err(Self::failed(command, format!("no component {}", params["component"]))),
            },
            "component.activate.parent" => {
                if self.depth == 0 {
                    return Err(Self::failed(command, "the design itself is active".into()));
                }
                self.depth = self.placed.get(&self.depth).map_or(0, |p| p.0);
                Ok(json!({"active": self.depth}))
            }
            "occurrence.move" => {
                let occurrence = params["occurrence"].as_u64().unwrap_or_default();
                if params["capture"] != json!(false) || params["to_matrix"].as_array().map(Vec::len) != Some(12) {
                    return Err(Self::failed(command, "the fake host takes only a move not captured, to a matrix".into()));
                }
                self.pending.insert(occurrence, params["to_matrix"].clone());
                Ok(json!({"occurrence": occurrence, "pending": true}))
            }
            "component.revert_position" => {
                let occurrences: Vec<u64> = params["occurrences"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                let reverted = occurrences.iter().filter(|o| self.pending.remove(o).is_some()).count();
                Ok(json!({"reverted": reverted, "joints": 0}))
            }
            "component.rename" => match params["component"].as_u64() {
                Some(id) if id >= 1 && id as usize <= self.components.len() => {
                    let name = params["name"].as_str().unwrap_or_default().to_string();
                    self.components[id as usize - 1] = name.clone();
                    Ok(json!({"component": id, "name": name}))
                }
                _ => Err(Self::failed(command, format!("no component {}", params["component"]))),
            },
            "timeline.dependents" if params["feature"].is_u64() => {
                let id = params["feature"].as_u64().unwrap_or_default();
                let Some((_, sketch)) = self.sketches.iter().find(|(s, _)| *s == id) else {
                    return Err(Self::failed(command, format!("no feature {id}")));
                };
                let on: Vec<&String> = self.built_on.iter().filter(|(s, _)| s == sketch).map(|(_, f)| f).collect();
                Ok(json!({"deleted_with_it": on, "would_fail": []}))
            }
            "timeline.delete" if params["features"].as_array().is_some_and(|f| f.iter().all(Value::is_u64)) => {
                let ids: Vec<u64> = params["features"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                if let Some(missing) = ids.iter().find(|id| !self.sketches.iter().any(|(s, _)| s == *id)) {
                    return Err(Self::failed(command, format!("no feature {missing}")));
                }
                self.sketches.retain(|(s, _)| !ids.contains(s));
                Ok(json!({"deleted": ids.len()}))
            }
            "sketch.create" => {
                if self.drawing.is_some() {
                    return Err(Self::failed(command, "a sketch is being edited".into()));
                }
                if !params["plane"].is_object() {
                    return Err(Self::failed(command, "the manual gives its plane in world coordinates".into()));
                }
                let name = params["name"].as_str().unwrap_or("Sketch").to_string();
                if self.sketches.iter().any(|(_, n)| *n == name) || self.features.contains(&name) {
                    return Err(Self::failed(command, format!("the name `{name}` is taken")));
                }
                let id = 5000 + self.calls.len() as u64;
                self.sketches.push((id, name));
                self.drawing = Some(id);
                Ok(json!({"sketch": id}))
            }
            "sketch.line" | "sketch.circle.center" | "sketch.arc.center_point" | "sketch.text" => {
                if self.drawing.is_none() {
                    return Err(Self::failed(command, "no sketch is being edited".into()));
                }
                Ok(json!({"created": {"curves": []}}))
            }
            "sketch.finish" => match self.drawing.take() {
                Some(id) => Ok(json!({"profiles": 0, "sketch": id})),
                None => Err(Self::failed(command, "no sketch is being edited".into())),
            },
            "document.inspect" => {
                let sketches: Vec<Value> = self.sketches.iter().map(|(id, name)| json!({"id": id, "name": name})).collect();
                let mut timeline = sketches.clone();
                timeline.extend(self.features.iter().enumerate().map(|(i, name)| json!({"id": 1 + i, "name": name})));
                Ok(json!({"sketches": sketches, "timeline": timeline}))
            }
            "view.apply" | "view.home" => Ok(json!({})),
            "timeline.dependents" => {
                let name = params["feature"].as_str().unwrap_or_default();
                let Some(at) = self.made.iter().position(|m| m.0 == name) else {
                    return Err(Self::failed(command, format!("no feature `{name}`")));
                };
                let body = self.made[at].1.clone();
                let later: Vec<&str> = self.made[at + 1..].iter().filter(|m| m.1 == body).map(|m| m.0.as_str()).collect();
                Ok(json!({"deleted_with_it": [], "would_fail": later}))
            }
            "timeline.delete" => {
                let names: Vec<String> =
                    params["features"].as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect();
                if let Some(missing) = names.iter().find(|n| !self.features.contains(n)) {
                    return Err(Self::failed(command, format!("no feature `{missing}`")));
                }
                // a body goes with the feature that made it
                let gone: Vec<String> = self.made.iter().filter(|m| m.3 && names.contains(&m.0)).map(|m| m.1.clone()).collect();
                self.bodies.retain(|b| !gone.contains(b));
                self.print_faces.retain(|b| !gone.contains(b));
                self.made.retain(|m| !names.contains(&m.0));
                self.features.retain(|f| !names.contains(f));
                Ok(json!({"deleted": names.len()}))
            }
            // a new body takes the name asked unless another has it: then Body1, Body2 ...
            "solid.box" | "solid.cylinder" | "solid.hole" | "solid.fillet" | "plastic.lip" | "body.print_face" if self.misplaced() => {
                Err(Self::failed(command, "built in a component placed away from the origin: SolidCraft misses its picks there".into()))
            }
            "solid.box" | "solid.cylinder" if params.get("operation").is_none() => {
                let asked = params["body_name"].as_str().unwrap_or("Body").to_string();
                let name = if self.bodies.contains(&asked) {
                    (1..).map(|n| format!("Body{n}")).find(|name| !self.bodies.contains(name)).unwrap()
                } else {
                    asked
                };
                self.bodies.push(name.clone());
                Ok(self.feature_made(&params, &name, true))
            }
            "solid.box" | "solid.cylinder" | "solid.hole" => {
                let targets = params["targets"].as_array().cloned().unwrap_or_default();
                if targets.len() != 1 {
                    return Err(Self::failed(command, "the plugin names the one body it works on".into()));
                }
                let body = self.need_body(command, &targets[0])?;
                Ok(self.feature_made(&params, &body, false))
            }
            "solid.fillet" | "plastic.lip" => {
                let body = self.need_body(command, &params["body"])?;
                Ok(self.feature_made(&params, &body, false))
            }
            "body.print_face" => {
                let body = self.need_body(command, &params["body"])?;
                self.print_faces.push(body.clone());
                Ok(json!({"body": body, "face": "F1"}))
            }
            other => Err(HostError::other(format!("the plugin may not call `{other}`: it is not in the manifest's runtime.commands"))),
        }
    }
}
