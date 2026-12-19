//! Small helpers for reading YouTube's replies. A missing part reads as empty, never as a fault.

use serde_json::Value;

use crate::model::Link;

pub fn list(node: &Value) -> &[Value] {
    node.as_array().map_or(&[], Vec::as_slice)
}

pub fn runs(node: &Value) -> &[Value] {
    list(&node["runs"])
}

/// A text's pieces joined, exactly as sent.
pub fn raw_text(node: &Value) -> String {
    match node["runs"].as_array() {
        Some(runs) => runs.iter().filter_map(|run| run["text"].as_str()).collect(),
        None => string(&node["simpleText"]).unwrap_or_default(),
    }
}

pub fn text(node: &Value) -> String {
    raw_text(node).trim().to_owned()
}

pub fn filled(text: String) -> Option<String> {
    (!text.is_empty()).then_some(text)
}

pub fn string(node: &Value) -> Option<String> {
    node.as_str().map(str::to_owned)
}

/// Everything stored under `key`, anywhere inside, in order.
pub fn find_all<'a>(root: &'a Value, key: &str) -> Vec<&'a Value> {
    let mut found = Vec::new();
    walk(root, key, &mut found);
    found
}

fn walk<'a>(node: &'a Value, key: &str, found: &mut Vec<&'a Value>) {
    match node {
        Value::Array(items) => items.iter().for_each(|item| walk(item, key, found)),
        Value::Object(entries) => {
            for (name, value) in entries {
                if name == key {
                    found.push(value);
                } else {
                    walk(value, key, found);
                }
            }
        }
        _ => {}
    }
}

/// The first thing stored under `key`, or nothing.
pub fn find<'a>(root: &'a Value, key: &str) -> &'a Value {
    find_all(root, key).first().copied().unwrap_or(&Value::Null)
}

/// Where a tap leads, when it is a page.
pub fn link(endpoint: &Value) -> Option<Link> {
    let page = &endpoint["browseEndpoint"];
    Some(Link {
        browse_id: string(&page["browseId"])?,
        params: string(&page["params"]),
    })
}

/// What asks for the rest of a list, whichever way YouTube words it.
pub fn continuation(list_node: &Value) -> Option<String> {
    let next = &list_node["continuations"][0];
    string(&next["nextContinuationData"]["continuation"])
        .or_else(|| string(&next["reloadContinuationData"]["continuation"]))
        .or_else(|| {
            let last = ["contents", "items", "continuationItems"]
                .iter()
                .find_map(|key| list(&list_node[*key]).last())?;
            string(&find(&last["continuationItemRenderer"], "continuationCommand")["token"])
        })
}

/// "3:45" as seconds; `None` unless the text is a length and nothing else.
pub fn seconds(text: &str) -> Option<f64> {
    let parts: Vec<u32> = text
        .split(':')
        .map(|part| {
            let digits = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect::<Option<_>>()?;
    let total = parts.iter().fold(0.0, |sum, n| sum * 60.0 + f64::from(*n));
    (2..=3).contains(&parts.len()).then_some(total)
}

/// The artwork's sizes, wherever the node keeps them.
fn pictures(node: &Value) -> &[Value] {
    let holder = ["thumbnail", "thumbnailRenderer"]
        .iter()
        .find_map(|key| node.get(key));
    holder.map_or(&[], |holder| list(find(holder, "thumbnails")))
}

fn largest(node: &Value) -> Option<&Value> {
    let width = |picture: &Value| picture["width"].as_u64().unwrap_or(0);
    pictures(node).iter().reduce(|best, next| {
        if width(next) > width(best) {
            next
        } else {
            best
        }
    })
}

pub fn artwork(node: &Value) -> Option<String> {
    string(&largest(node)?["url"])
}

pub fn is_wide(node: &Value) -> bool {
    largest(node).is_some_and(|picture| {
        let side = |key: &str| picture[key].as_f64().unwrap_or(0.0);
        side("width") > side("height") * 1.2
    })
}

pub fn is_explicit(badges: &Value) -> bool {
    list(badges).iter().any(|badge| {
        let badge = &badge["musicInlineBadgeRenderer"];
        let icon = badge["icon"]["iconType"].as_str().unwrap_or_default();
        let label = find(&badge["accessibilityData"], "label").as_str();
        icon.contains("EXPLICIT")
            || label.is_some_and(|label| label.to_lowercase().contains("explicit"))
    })
}
