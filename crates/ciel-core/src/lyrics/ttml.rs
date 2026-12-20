//! Reads TTML, the format Apple times its lyrics in.

use std::collections::HashMap;

use roxmltree::{Document, Node};

use super::model::{Line, Part, Word, sides, with_gaps};

/// 27.395, 1:05.20, 1:02:03.4, or a number with s or ms.
fn time(text: &str) -> Option<i64> {
    let text = text.trim();
    if let Some(ms) = text.strip_suffix("ms") {
        return ms.parse::<f64>().ok().map(|ms| ms as i64);
    }
    let text = text.strip_suffix('s').unwrap_or(text);
    if text.is_empty() || text.split(':').count() > 3 {
        return None;
    }
    let seconds = text.split(':').try_fold(0.0, |all, part| {
        Some(all * 60.0 + part.parse::<f64>().ok()?)
    })?;
    Some((seconds * 1000.0 + 0.001) as i64)
}

/// Whichever way the file writes the attribute's prefix.
fn attribute<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    let found = node.attributes().find(|found| found.name() == name);
    found.map(|found| found.value())
}

enum Piece {
    Text(String),
    Timed(Part),
}

fn all_text(node: Node) -> String {
    let texts = node.descendants().filter(Node::is_text);
    texts.filter_map(|text| text.text()).collect()
}

/// The stamped pieces of a line, the answering vocal's apart from the rest.
fn collect(node: Node, main: &mut Vec<Piece>, backing: &mut Vec<Piece>, in_backing: bool) {
    for child in node.children() {
        if let Some(text) = child.text().filter(|_| child.is_text()) {
            let sink = if in_backing {
                &mut *backing
            } else {
                &mut *main
            };
            sink.push(Piece::Text(text.to_owned()));
        }
        if !child.is_element() {
            continue;
        }
        let role = attribute(child, "role").unwrap_or_default();
        if matches!(role, "x-translation" | "x-roman") {
            continue;
        }
        let in_backing = in_backing || role == "x-bg";
        let stamp = |name| attribute(child, name).and_then(time);
        let mut inside = child.descendants().skip(1);
        let holds_stamps = inside.any(|inner| attribute(inner, "begin").is_some());
        match (stamp("begin"), stamp("end")) {
            (Some(from), Some(to)) if !holds_stamps => {
                let sink = if in_backing {
                    &mut *backing
                } else {
                    &mut *main
                };
                let text = all_text(child);
                sink.push(Piece::Timed(Part { from, to, text }));
            }
            _ => collect(child, main, backing, in_backing),
        }
    }
}

/// Glues syllables into words: a space ends a word, the end of a syllable doesn't.
fn glue(pieces: Vec<Piece>) -> Vec<Word> {
    let mut words = Vec::new();
    let mut parts: Vec<Part> = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) if text.trim().is_empty() => words.push(std::mem::take(&mut parts)),
            // Unstamped signs, such as a dash, belong to the syllable before them.
            Piece::Text(text) => {
                if let Some(last) = parts.last_mut() {
                    last.text.push_str(text.trim_end());
                    if text.ends_with(char::is_whitespace) {
                        words.push(std::mem::take(&mut parts));
                    }
                }
            }
            Piece::Timed(part) if part.text.trim().is_empty() => {}
            Piece::Timed(mut part) => {
                if part.text.starts_with(char::is_whitespace) {
                    words.push(std::mem::take(&mut parts));
                }
                let ends = part.text.ends_with(char::is_whitespace);
                part.text = part.text.trim().to_owned();
                parts.push(part);
                if ends {
                    words.push(std::mem::take(&mut parts));
                }
            }
        }
    }
    words.push(parts);
    words.retain(|parts| !parts.is_empty());
    words.into_iter().map(Word).collect()
}

fn line(paragraph: Node) -> Option<Line> {
    let (mut main, mut backing) = (Vec::new(), Vec::new());
    collect(paragraph, &mut main, &mut backing, false);
    let (words, backing) = (glue(main), glue(backing));
    let from = attribute(paragraph, "begin").and_then(time);
    if words.is_empty() {
        let text = all_text(paragraph).trim().to_owned();
        let from = from.filter(|_| !text.is_empty())?;
        let end = attribute(paragraph, "end").and_then(time);
        return Some(Line {
            until: end.filter(|end| *end > from),
            ..Line::plain(from, text)
        });
    }
    let mut line = Line::sung(from.unwrap_or(i64::MAX), words);
    if !backing.is_empty() {
        line.backing = Some(Box::new(Line::sung(i64::MAX, backing)));
    }
    Some(line)
}

/// No lines when it isn't TTML.
pub fn read(text: &str) -> Vec<Line> {
    let Ok(document) = Document::parse(text.trim()) else {
        return Vec::new();
    };
    let named = |name: &'static str| {
        let nodes = document.descendants();
        nodes.filter(move |node| node.tag_name().name() == name)
    };
    let types: HashMap<String, String> = named("agent")
        .filter_map(|agent| {
            let id = attribute(agent, "id")?;
            Some((id.to_owned(), attribute(agent, "type")?.to_owned()))
        })
        .collect();
    let mut sung: Vec<(Line, Option<String>)> = named("p")
        .filter_map(|p| Some((line(p)?, attribute(p, "agent").map(str::to_owned))))
        .collect();
    sung.sort_by_key(|(line, _)| line.from);
    let (lines, singers): (Vec<Line>, Vec<_>) = sung.into_iter().unzip();
    let sides = sides(&singers, &types);
    let placed = lines.into_iter().zip(sides);
    with_gaps(placed.map(|(line, right)| Line { right, ..line }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPLE: &str = r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
<head><metadata><ttm:agent type="person" xml:id="v1"/><ttm:agent type="person" xml:id="v2"/></metadata></head>
<body><div>
<p begin="27.395" end="29.0" ttm:agent="v1"><span begin="27.395" end="27.549">I</span> <span begin="27.549" end="27.740">been</span> <span begin="27.8" end="28.0">e</span><span begin="28.0" end="28.6">nough</span><span ttm:role="x-bg"><span begin="28.6" end="29.0">(ooh)</span></span></p>
<p begin="31.0" end="32.0" ttm:agent="v2"><span begin="31.0" end="32.0">Hey</span></p>
</div></body></tt>"#;

    #[test]
    fn reads_syllables_answers_and_sides() {
        let lines = read(APPLE);
        assert!(lines[0].is_gap());
        assert_eq!(lines[1].text, "I been enough");
        assert_eq!(lines[1].from, 27395);
        let enough = &lines[1].words[2];
        assert_eq!((enough.from(), enough.to()), (27800, 28600));
        let parts: Vec<_> = enough.0.iter().map(|part| part.text.as_str()).collect();
        assert_eq!(parts, ["e", "nough"]);
        assert_eq!(lines[1].backing.as_ref().unwrap().text, "(ooh)");
        assert_eq!((lines[1].right, lines[2].right), (false, true));
    }

    #[test]
    fn reads_every_way_of_writing_a_time() {
        let times = ["27.395", "1:05.20", "1:02:03.4", "500ms", "2s"].map(time);
        assert_eq!(times, [27395, 65200, 3_723_400, 500, 2000].map(Some));
        assert_eq!(time("soon"), None);
    }
}
