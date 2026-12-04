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
/// SolidCraft it refuses a command on a body or feature that is not there.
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
    /// The names of the design's components (a name may be used twice).
    pub components: Vec<String>,
    /// The names of the features made.
    pub features: Vec<String>,
    /// How many components deep the active one is (0: the design itself).
    pub depth: usize,
    /// The bodies with a print face.
    pub print_faces: Vec<String>,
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

    /// The parameters of the call that made the feature of this name.
    pub fn feature(&self, name: &str) -> &Value {
        let mut found = self.calls.iter().filter(|(_, params)| params["name"] == name);
        let (_, params) = found.next().unwrap_or_else(|| panic!("no feature {name}"));
        assert!(found.next().is_none(), "more than one feature {name}");
        params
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
}

#[cfg(test)]
impl Host for FakeHost {
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
        use serde_json::json;
        self.calls.push((command.to_string(), params.clone()));
        let feature = |host: &mut FakeHost, changed: Vec<String>, created: Vec<String>| {
            let name = params["name"].as_str().map(str::to_string).unwrap_or_else(|| format!("Feature{}", host.features.len() + 1));
            host.features.push(name.clone());
            json!({"name": name, "bodies": host.bodies, "created_bodies": created, "changed_bodies": changed, "warning": null})
        };
        match command {
            "storage.get" => {
                let format = self.saved_format.or((!self.document.is_null()).then_some(crate::store::DATA_FORMAT));
                Ok(json!({
                    "plugin": "casewright", "name": "Casewright", "plugin_version": "0.1.0", "format": format,
                    "plugin_format": crate::store::DATA_FORMAT, "read_only": format > Some(crate::store::DATA_FORMAT),
                    "document": self.document, "blobs": []
                }))
            }
            "storage.set" => {
                self.document = params["document"].clone();
                Ok(json!({"plugin": "casewright", "format": crate::store::DATA_FORMAT, "bytes": self.document.to_string().len()}))
            }
            "component.list" => {
                assert_eq!(params, json!({"compact": true, "bodies": true}), "the fake host lists names only this way");
                // every body is listed in the design itself here: the plugin reads names, not places
                let mut components = vec![json!({"id": 0, "name": "Untitled", "bodies": self.bodies})];
                components.extend(self.components.iter().enumerate().map(|(i, name)| json!({"id": 2 * i + 2, "name": name, "bodies": []})));
                Ok(json!({"active": 0, "components": components}))
            }
            "component.create" => {
                let name = params["name"].as_str().unwrap_or("Component").to_string();
                self.components.push(name.clone());
                self.depth += 1;
                let id = 2 * self.components.len();
                Ok(json!({"component": id, "occurrence": id + 1, "name": name, "parent": 0}))
            }
            "component.activate.parent" => {
                if self.depth == 0 {
                    return Err(Self::failed(command, "the design itself is active".into()));
                }
                self.depth -= 1;
                Ok(json!({"active": 0}))
            }
            // a new body takes the name asked unless another has it: then Body1, Body2 ...
            "solid.box" | "solid.cylinder" if params.get("operation").is_none() => {
                let asked = params["body_name"].as_str().unwrap_or("Body").to_string();
                let name = if self.bodies.contains(&asked) {
                    (1..).map(|n| format!("Body{n}")).find(|name| !self.bodies.contains(name)).unwrap()
                } else {
                    asked
                };
                self.bodies.push(name.clone());
                Ok(feature(self, vec![], vec![name]))
            }
            "solid.box" | "solid.cylinder" | "solid.hole" => {
                let targets = params["targets"].as_array().cloned().unwrap_or_default();
                if targets.len() != 1 {
                    return Err(Self::failed(command, "the plugin names the one body it works on".into()));
                }
                let body = self.need_body(command, &targets[0])?;
                Ok(feature(self, vec![body], vec![]))
            }
            "solid.fillet" | "solid.shell" | "solid.offset_face" | "plastic.lip" => {
                let body = self.need_body(command, &params["body"])?;
                Ok(feature(self, vec![body], vec![]))
            }
            "solid.pattern.rectangular" => {
                for name in params["features"].as_array().cloned().unwrap_or_default() {
                    if !self.features.iter().any(|f| name == f.as_str()) {
                        return Err(Self::failed(command, format!("no feature named {name}")));
                    }
                }
                Ok(feature(self, vec![], vec![]))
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
