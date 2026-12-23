//! Translates lyrics to English, or writes them as they sound, using Google Translate.

use std::collections::HashMap;

use anyhow::{Result, bail};
use serde_json::Value;

use super::web::{Web, address};

/// About as much as fits in one request.
const MOST: usize = 1500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Translate,
    Pronounce,
}

/// Returns each changed line, or empty where the change adds nothing. Takes seconds, so
/// call it off the interface thread.
pub fn change(lines: &[String], how: Change) -> Result<Vec<String>> {
    let web = Web::new();
    let mut wanted: Vec<&str> = Vec::new();
    for line in lines {
        let line = line.trim();
        let needless = line.is_empty() || (how == Change::Pronounce && is_latin(line));
        if !needless && !wanted.contains(&line) {
            wanted.push(line);
        }
    }
    let mut known: HashMap<&str, String> = HashMap::new();
    for group in groups(&wanted, how) {
        let kind = if how == Change::Translate { "t" } else { "rm" };
        let question = group.join("\n");
        let url = address(
            "https://translate.googleapis.com/translate_a/single",
            &[
                ("client", "gtx"),
                ("sl", "auto"),
                ("tl", "en"),
                ("dt", kind),
                ("q", &question),
            ],
        );
        let reply = url.and_then(|url| web.text(&url));
        let reply = reply.and_then(|text| serde_json::from_str(&text).ok());
        let Some(reply) = reply else {
            bail!("Google Translate isn’t answering right now.");
        };
        known.extend(group.into_iter().zip(read(&reply, how)));
    }
    let changed = lines.iter().map(|line| {
        let found = known.get(line.trim()).map(|found| found.trim());
        let news = found.filter(|found| !found.eq_ignore_ascii_case(line.trim()));
        news.unwrap_or_default().to_owned()
    });
    Ok(changed.collect())
}

/// Sounds come back one line at a time, translations many.
fn groups<'a>(lines: &[&'a str], how: Change) -> Vec<Vec<&'a str>> {
    let mut groups: Vec<Vec<&str>> = Vec::new();
    let mut size = 0;
    for line in lines {
        size += line.len();
        match groups.last_mut() {
            Some(group) if how == Change::Translate && size <= MOST => group.push(line),
            _ => {
                size = line.len();
                groups.push(vec![line]);
            }
        }
    }
    groups
}

fn read(reply: &Value, how: Change) -> Vec<String> {
    let pieces = reply[0].as_array().into_iter().flatten();
    match how {
        Change::Translate => {
            let whole: String = pieces.filter_map(|piece| piece[0].as_str()).collect();
            whole.split('\n').map(str::to_owned).collect()
        }
        Change::Pronounce => {
            let mut sounds = pieces.filter_map(|piece| piece[3].as_str());
            vec![sounds.next().unwrap_or_default().to_owned()]
        }
    }
}

fn is_latin(text: &str) -> bool {
    let letters = text.chars().filter(|c| c.is_alphabetic());
    letters.into_iter().all(|c| c <= '\u{24f}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_each_line_in_its_place() {
        let reply = json!([[["Hello\n", "你好\n"], ["thank you", "谢谢你"]], null, "zh"]);
        assert_eq!(read(&reply, Change::Translate), ["Hello", "thank you"]);
        let reply = json!([[[null, null, null, "Nǐ hǎo"]], null, "zh"]);
        assert_eq!(read(&reply, Change::Pronounce), ["Nǐ hǎo"]);
        let long = "a".repeat(MOST);
        assert_eq!(groups(&["a", "b", &long], Change::Translate).len(), 2);
        assert_eq!(groups(&["a", "b"], Change::Pronounce).len(), 2);
    }
}
