//! What an add-on says about itself, for the Add-ons page.

use serde_json::Value;

use super::{Addon, Addons, address, filled, text, tidy};

#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    /// With its version, or what worked.
    Working(Option<String>),
    /// It refuses this copy of Ciel.
    Rejected(String),
    Silent(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub health: Health,
    /// The quality options it offers, as value then name. Empty if only one.
    pub qualities: Vec<(String, String)>,
    pub verified: bool,
}

fn qualities(manifest: &Value) -> Vec<(String, String)> {
    let settings = manifest["settings"].as_array().into_iter().flatten();
    let options = settings
        .filter(|setting| text(&setting["key"]) == "quality")
        .flat_map(|setting| setting["options"].as_array().into_iter().flatten());
    let mut all: Vec<(String, String)> = Vec::new();
    for option in options {
        let Some(value) = filled(&option["value"]) else {
            continue;
        };
        if all.iter().all(|(known, _)| *known != value) {
            let label = filled(&option["label"]).unwrap_or_else(|| value.clone());
            all.push((value, label));
        }
    }
    if all.len() < 2 {
        all.clear();
    }
    all
}

impl Addons {
    /// Whether the add-on allows saving its songs. Assumed yes if it cannot be asked.
    pub fn may_download(&self, addon: &Addon) -> bool {
        let Ok(base) = tidy(&addon.base_url) else {
            return false;
        };
        match self.ask(&address(&base, &["manifest.json"], &[])) {
            Ok(manifest) => text(&manifest["allowDownloads"]) != "false",
            Err(_) => true,
        }
    }

    pub fn check(&self, addon: &Addon) -> Checked {
        let checked = |health| Checked {
            health,
            qualities: Vec::new(),
            verified: false,
        };
        let base = match tidy(&addon.base_url) {
            Ok(base) => base,
            Err(problem) => return checked(Health::Silent(problem.to_string())),
        };
        match self.ask(&address(&base, &["manifest.json"], &[])) {
            Ok(manifest) => Checked {
                health: Health::Working(filled(&manifest["version"]).map(|v| format!("v{v}"))),
                qualities: qualities(&manifest),
                verified: text(&manifest["cielAuth"]) == "true",
            },
            Err(problem) => {
                if self.search(addon, super::COMMON).is_ok() {
                    return checked(Health::Working(Some("no manifest, search works".into())));
                }
                let reason = problem.to_string();
                checked(match reason.contains("sign-in") {
                    true => Health::Rejected(reason),
                    false => Health::Silent(reason),
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn offers_a_quality_choice_only_when_there_is_one() {
        let two = json!({ "settings": [{ "key": "quality", "options": [
            { "value": "a", "label": "Lossless" }, { "value": "a" }, { "value": "b" },
        ] }] });
        let names: Vec<String> = qualities(&two).into_iter().map(|(_, name)| name).collect();
        assert_eq!(names, ["Lossless", "b"]);
        let one = json!({ "settings": [{ "key": "quality", "options": [{ "value": "a" }] }] });
        assert!(qualities(&one).is_empty());
    }
}
