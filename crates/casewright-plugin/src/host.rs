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

pub trait Host {
    /// Runs a SolidCraft command and returns its reply.
    fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError>;
}

/// A host that records every call and answers with replies shaped like SolidCraft's. It knows
/// only the commands the plugin's manifest lists, as SolidCraft refuses any other.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct FakeHost {
    /// Every command run, with its parameters, in order.
    pub calls: Vec<(String, Value)>,
    /// The plugin's main document in the design (`storage.get` / `storage.set`); null: none.
    pub document: Value,
    /// The format the stored data was saved in, when a test sets one (`storage.get`'s `format`).
    pub saved_format: Option<u64>,
    /// The names of the design's bodies.
    pub bodies: Vec<String>,
}

#[cfg(test)]
impl FakeHost {
    pub fn commands(&self) -> Vec<&str> {
        self.calls.iter().map(|(command, _)| command.as_str()).collect()
    }

    /// The parameters of the one call of a command.
    pub fn params_of(&self, command: &str) -> &Value {
        let mut found = self.calls.iter().filter(|(c, _)| c == command);
        let (_, params) = found.next().unwrap_or_else(|| panic!("no call of {command}"));
        assert!(found.next().is_none(), "more than one call of {command}");
        params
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
                    "plugin": "casewright", "name": "Casewright", "plugin_version": "0.1.0", "format": format,
                    "plugin_format": crate::store::DATA_FORMAT, "read_only": format > Some(crate::store::DATA_FORMAT),
                    "document": self.document, "blobs": []
                }))
            }
            "storage.set" => {
                self.document = params["document"].clone();
                Ok(json!({"plugin": "casewright", "format": crate::store::DATA_FORMAT, "bytes": self.document.to_string().len()}))
            }
            "inspect.measure" => {
                assert_eq!(params, json!({"names_only": true}), "the fake host only lists names");
                let bodies: Vec<Value> = self.bodies.iter().map(|name| json!({"definition": name, "name": name})).collect();
                Ok(json!({"body_count": bodies.len(), "bodies": bodies}))
            }
            // a new body takes the name asked unless another has it: then Body1, Body2 ...
            "solid.box" => {
                let asked = params["body_name"].as_str().unwrap_or("Body").to_string();
                let name = if self.bodies.contains(&asked) {
                    (1..).map(|n| format!("Body{n}")).find(|name| !self.bodies.contains(name)).unwrap()
                } else {
                    asked
                };
                self.bodies.push(name.clone());
                Ok(json!({"name": params["name"], "bodies": self.bodies, "created_bodies": [name], "changed_bodies": [], "warning": null}))
            }
            "solid.fillet" | "solid.shell" | "solid.offset_face" => {
                let body = params["body"].as_str().unwrap_or_default();
                if !self.bodies.iter().any(|name| name == body) {
                    return Err(HostError { kind: HostErrorKind::CommandFailed, message: format!("{command}: no body named `{body}`") });
                }
                Ok(json!({"name": params["name"], "bodies": self.bodies, "created_bodies": [], "changed_bodies": [body], "warning": null}))
            }
            other => Err(HostError {
                kind: HostErrorKind::Other,
                message: format!("the plugin may not call `{other}`: it is not in the manifest's runtime.commands"),
            }),
        }
    }
}
