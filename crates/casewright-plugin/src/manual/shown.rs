//! The page in the design: the manual draws it in the design itself and records its sketches'
//! timeline ids and names in the plugin's document (`manual_page`); the next manual run and
//! "Close the manual" remove it. Nothing the person made is ever deleted.
//!
//! A sketch is the manual's only if the record says so, and then only while the design holds it
//! under the recorded id and name (`document.inspect`). Without a record nothing is removed,
//! whatever the sketches are called. A page something of the person's is built on is kept, and
//! the manual says what (each sketch's `timeline.dependents`). As in Gearwright's manual, whose
//! rules these are.
//!
//! A sketch's name is unique in the whole design, so the page is drawn under the first series of
//! names none of which another sketch or feature holds: "Manual Picture", "Manual Text",
//! "Manual Text 2", … or, when one is taken, the same with " (2)", " (3)", … after it.

use serde_json::{json, Value};

use crate::host::{Host, HostError};

/// The key of the record in the plugin's document.
pub const RECORD_KEY: &str = "manual_page";
pub const PICTURE_SKETCH: &str = "Manual Picture";
pub const TEXT_SKETCH: &str = "Manual Text";

/// A sketch the manual drew: its timeline id and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnSketch {
    pub id: u64,
    pub name: String,
}

/// The record of a page made of `sketches`, as the document holds it.
pub fn record(sketches: &[DrawnSketch]) -> Value {
    json!({"sketches": sketches.iter().map(|s| json!({"id": s.id, "name": s.name})).collect::<Vec<_>>()})
}

fn read_record(record: Option<&Value>) -> Vec<DrawnSketch> {
    record
        .and_then(|r| r["sketches"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|s| Some(DrawnSketch { id: s["id"].as_u64()?, name: s["name"].as_str()?.to_string() }))
        .collect()
}

/// Whether there is a page to look for: a readable record of some sketches.
pub fn recorded(record: Option<&Value>) -> bool {
    !read_record(record).is_empty()
}

/// The names of one page's sketches in naming series `series` (1: the plain names).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageNames {
    pub series: u32,
}

impl PageNames {
    fn suffix(self) -> String {
        if self.series <= 1 {
            String::new()
        } else {
            format!(" ({})", self.series)
        }
    }

    pub fn picture(self) -> String {
        format!("{PICTURE_SKETCH}{}", self.suffix())
    }

    /// The `n`-th text sketch (1: "Manual Text", then "Manual Text 2", …).
    pub fn text(self, n: usize) -> String {
        if n <= 1 {
            format!("{TEXT_SKETCH}{}", self.suffix())
        } else {
            format!("{TEXT_SKETCH} {n}{}", self.suffix())
        }
    }

    /// The first series none of whose first `sketches` names is in `taken`.
    pub fn free(taken: &[String], sketches: usize) -> PageNames {
        (1..)
            .map(|series| PageNames { series })
            .find(|names| {
                let mine = std::iter::once(names.picture()).chain((1..sketches).map(|n| names.text(n)));
                mine.into_iter().all(|n| !taken.contains(&n))
            })
            .expect("an endless list of series has a free one")
    }
}

/// What `document.inspect {"timeline": "summary", "bodies": false}` says: every sketch and every
/// timeline feature, by id and name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inspected {
    pub sketches: Vec<(u64, String)>,
    pub timeline: Vec<(u64, String)>,
}

impl Inspected {
    pub fn read(host: &mut dyn Host) -> Result<Inspected, HostError> {
        let reply = host.run("document.inspect", json!({"timeline": "summary", "bodies": false}))?;
        let pairs = |key: &str| -> Vec<(u64, String)> {
            reply[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| Some((s["id"].as_u64()?, s["name"].as_str()?.to_string())))
                .collect()
        };
        Ok(Inspected { sketches: pairs("sketches"), timeline: pairs("timeline") })
    }

    /// Every name a sketch or feature holds.
    pub fn names(&self) -> Vec<String> {
        self.sketches.iter().chain(&self.timeline).map(|(_, n)| n.clone()).collect()
    }
}

/// The page's sketches the design holds: the recorded ones still held under their id and name.
pub fn page_sketches(record: Option<&Value>, held: &Inspected) -> Vec<DrawnSketch> {
    read_record(record).into_iter().filter(|s| held.sketches.contains(&(s.id, s.name.clone()))).collect()
}

/// What became of the page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Removal {
    /// Its sketches were deleted.
    pub removed: bool,
    /// The person's features built on it, (feature, sketch): the page was left as it is.
    pub kept_by: Vec<(String, String)>,
    /// SolidCraft did not say what is built on it: the page was left as it is.
    pub unsaid: bool,
}

impl Removal {
    pub fn kept(&self) -> bool {
        !self.kept_by.is_empty() || self.unsaid
    }

    /// Why the page was kept, in words.
    pub fn why(&self) -> String {
        match self.kept_by.as_slice() {
            [] => "SolidCraft did not say whether anything of yours is built on it".into(),
            [(f, s)] => format!("your feature \"{f}\" is built on its sketch \"{s}\""),
            many => {
                let each: Vec<String> = many.iter().map(|(f, s)| format!("\"{f}\" (on its sketch \"{s}\")")).collect();
                let (last, rest) = each.split_last().expect("at least two");
                format!("your features {} and {last} are built on it", rest.join(", "))
            }
        }
    }
}

/// Removes the page unless something of the person's is built on it: each sketch's
/// `timeline.dependents` first (a reply without its lists keeps the page: the guard fails
/// closed), then one `timeline.delete` by id.
pub fn remove(host: &mut dyn Host, record: Option<&Value>, held: &Inspected) -> Result<Removal, HostError> {
    let page = page_sketches(record, held);
    if page.is_empty() {
        return Ok(Removal::default());
    }
    let mut kept_by = Vec::new();
    let mut unsaid = false;
    for sketch in &page {
        let reply = host.run("timeline.dependents", json!({"feature": sketch.id}))?;
        if !(reply["deleted_with_it"].is_array() && reply["would_fail"].is_array()) {
            unsaid = true;
        }
        for key in ["deleted_with_it", "would_fail"] {
            for feature in reply[key].as_array().into_iter().flatten() {
                let name = feature.as_str().map(String::from).unwrap_or_else(|| feature.to_string());
                if !page.iter().any(|s| s.name == name) && !kept_by.iter().any(|(f, _)| *f == name) {
                    kept_by.push((name, sketch.name.clone()));
                }
            }
        }
    }
    if !kept_by.is_empty() || unsaid {
        return Ok(Removal { removed: false, kept_by, unsaid });
    }
    let ids: Vec<u64> = page.iter().map(|s| s.id).collect();
    host.run("timeline.delete", json!({"features": ids}))?;
    Ok(Removal { removed: true, kept_by, unsaid })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_take_the_first_free_series() {
        let one = PageNames { series: 1 };
        assert_eq!((one.picture(), one.text(1), one.text(3)), ("Manual Picture".into(), "Manual Text".into(), "Manual Text 3".into()));
        let taken = vec!["Manual Text 2".to_string()];
        assert_eq!(PageNames::free(&taken, 2), PageNames { series: 1 });
        let names = PageNames::free(&taken, 3);
        assert_eq!((names.picture(), names.text(2)), ("Manual Picture (2)".into(), "Manual Text 2 (2)".into()));
    }
}
