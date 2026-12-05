//! Casewright: a SolidCraft command plugin that makes 3D-printable cases for electronics boards.

/// Every allocation counted: the dialog hook's budget of work (`case_math::budget`).
#[global_allocator]
static ALLOCATOR: case_math::budget::Counting = case_math::budget::Counting;
pub mod build;
#[cfg(test)]
mod campaign;
pub mod dialog;
pub mod entries;
pub mod host;
pub mod manual;
#[cfg(test)]
mod manifest;
pub mod params;
pub mod placement;
pub mod store;

#[cfg(target_arch = "wasm32")]
mod wasm {
    use super::entries::{self, EntryError};
    use super::host::{Host, HostError, HostErrorKind};
    use serde_json::Value;

    wit_bindgen::generate!({ path: "wit", world: "command-dialog-plugin" });

    use craft::plugin::commands;
    use craft::plugin::types::{CommandFailure, FieldFailure, PluginError};
    use exports::craft::plugin::entry::Guest;

    fn to_host_error(error: PluginError) -> HostError {
        match error {
            PluginError::CommandFailed(f) => {
                HostError { kind: HostErrorKind::CommandFailed, message: format!("{}: {}", f.command, f.reason) }
            }
            PluginError::InvalidInput(f) => HostError { kind: HostErrorKind::InvalidInput, message: format!("{}: {}", f.field, f.reason) },
            PluginError::Unsupported(reason) => HostError { kind: HostErrorKind::Unsupported, message: reason },
            other => HostError { kind: HostErrorKind::Other, message: format!("{other:?}") },
        }
    }

    fn to_plugin_error(error: HostError) -> PluginError {
        match error.kind {
            HostErrorKind::CommandFailed => PluginError::CommandFailed(CommandFailure { command: String::new(), reason: error.message }),
            HostErrorKind::InvalidInput => PluginError::InvalidInput(FieldFailure { field: String::new(), reason: error.message }),
            HostErrorKind::Unsupported => PluginError::Unsupported(error.message),
            HostErrorKind::Other => PluginError::Trap(error.message),
        }
    }

    struct WasmHost;

    impl Host for WasmHost {
        fn run(&mut self, command: &str, params: Value) -> Result<Value, HostError> {
            let reply = commands::run(command, &params.to_string()).map_err(to_host_error)?;
            serde_json::from_str(&reply)
                .map_err(|e| HostError { kind: HostErrorKind::Other, message: format!("reply of {command} is not JSON: {e}") })
        }
    }

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value = serde_json::from_str(&params)
                .map_err(|e| PluginError::InvalidInput(FieldFailure { field: "params".into(), reason: e.to_string() }))?;
            entries::execute(&mut WasmHost, &entry, &params).map(|reply| reply.to_string()).map_err(|e| match e {
                // SolidCraft shows the reason, so the message names the field itself, by its title.
                EntryError::Refused(refusal) => {
                    PluginError::InvalidInput(FieldFailure { field: refusal.field.into(), reason: refusal.message })
                }
                EntryError::Host(e) => to_plugin_error(e),
            })
        }
    }

    impl exports::craft::plugin::dialog_provider::Guest for Plugin {
        /// The dialog hook (`crate::dialog`): never an error, since SolidCraft fails a script's
        /// whole run on one.
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            // the reading of the design's data counted in the hook's budget too
            let (reply, _) = case_math::budget::within(crate::dialog::HOOK_BUDGET, || {
                let values = serde_json::from_str::<Value>(&values).unwrap_or(Value::Null);
                let storage = commands::run("storage.get", "{}").ok().and_then(|reply| serde_json::from_str::<Value>(&reply).ok());
                crate::dialog::update_fields(&entry, &values, &storage.unwrap_or(Value::Null)).to_string()
            });
            Ok(reply)
        }
    }

    export!(Plugin);
}
