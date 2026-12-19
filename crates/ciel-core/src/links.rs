//! `ciel://` and `ciel.party` links, turned into pages of the app.

use url::{Url, form_urlencoded::byte_serialize};

/// The page a link opens, such as `/album/MPREb_123`, or `None` for anything not Ciel's.
pub fn resolve(link: &str) -> Option<String> {
    let url = Url::parse(link).ok()?;
    match (url.scheme(), url.host_str()?) {
        ("ciel", "party") => {
            let path = url.path().trim_matches('/');
            let code = match path {
                "" => query(&url, "code")?,
                _ => path.to_owned(),
            };
            invite(&url, &code)
        }
        ("ciel", "open") => {
            let target = Url::parse(&query(&url, "url")?).ok()?;
            (target.scheme() == "https").then(|| site(&target))?
        }
        ("https", _) => site(&url),
        _ => None,
    }
}

fn site(url: &Url) -> Option<String> {
    let ours = matches!(url.host_str()?, "ciel.party" | "web.ciel.party")
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    if !ours {
        return None;
    }
    let parts: Vec<&str> = url
        .path()
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    match parts[..] {
        ["invite", code] => invite(url, code),
        ["browse" | "channel", id] if !is_id(id) => None,
        ["channel", id] => Some(format!("/artist/{id}")),
        ["browse", id] => {
            let kind = match id {
                _ if id.starts_with("UC") => "artist",
                _ if id.starts_with("MPREb_") => "album",
                _ if id.starts_with("VL") => "playlist",
                _ => "browse",
            };
            Some(format!("/{kind}/{id}"))
        }
        ["playlist"] => {
            let list = query(url, "list")?;
            let list = list.strip_prefix("VL").unwrap_or(&list);
            is_id(list).then(|| format!("/playlist/{list}"))
        }
        ["watch"] => {
            let video = query(url, "v")?;
            (video.len() == 11 && is_id(&video)).then(|| format!("/watch?v={video}"))
        }
        ["search"] => {
            let words: String = query(url, "q")?.trim().chars().take(200).collect();
            (!words.is_empty()).then(|| format!("/search?q={}", encode(&words)))
        }
        _ => None,
    }
}

fn invite(url: &Url, code: &str) -> Option<String> {
    if code.len() != 6 || !code.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let server = query(url, "server")
        .filter(|server| !server.is_empty())
        .map(|server| format!("?server={}", encode(&server)))
        .unwrap_or_default();
    Some(format!("/invite/{}{server}", code.to_ascii_uppercase()))
}

fn query(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn is_id(text: &str) -> bool {
    (1..=200).contains(&text.len())
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

/// The words of a search address, `/search?q=…`, as a link gives it.
pub fn searched(page: &str) -> Option<String> {
    let query = page.strip_prefix("/search?")?;
    let mut pairs = url::form_urlencoded::parse(query.as_bytes());
    pairs
        .find(|(key, _)| key == "q")
        .map(|(_, words)| words.into_owned())
}

fn encode(text: &str) -> String {
    byte_serialize(text.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

#[cfg(test)]
mod tests {
    use super::resolve;

    /// From `shared/src/cielLinks.test.ts` in Ciel-Desktop.
    #[test]
    fn a_search_link_gives_its_words() {
        let page = resolve("https://ciel.party/search?q=hello%20world").unwrap();
        assert_eq!(super::searched(&page).as_deref(), Some("hello world"));
        assert_eq!(super::searched("/search"), None);
    }

    #[test]
    fn opens_the_same_pages_as_today() {
        for (link, page) in [
            (
                "https://ciel.party/watch?v=abcdefghijk",
                "/watch?v=abcdefghijk",
            ),
            ("https://ciel.party/browse/MPREb_123", "/album/MPREb_123"),
            ("https://ciel.party/channel/UC123", "/artist/UC123"),
            ("https://ciel.party/browse/other", "/browse/other"),
            ("https://ciel.party/playlist?list=PL123", "/playlist/PL123"),
            (
                "https://ciel.party/playlist?list=VLPL123",
                "/playlist/PL123",
            ),
            (
                "https://web.ciel.party/browse/VLPL123/",
                "/playlist/VLPL123",
            ),
            (
                "https://ciel.party/search?q=hello%20world",
                "/search?q=hello%20world",
            ),
            (
                "https://ciel.party/invite/ab12cd?server=https%3A%2F%2Fexample.com",
                "/invite/AB12CD?server=https%3A%2F%2Fexample.com",
            ),
            ("ciel://party/ab12cd", "/invite/AB12CD"),
            ("ciel://party?code=ab12cd", "/invite/AB12CD"),
            (
                "ciel://open?url=https%3A%2F%2Fciel.party%2Fwatch%3Fv%3Dabcdefghijk",
                "/watch?v=abcdefghijk",
            ),
        ] {
            assert_eq!(resolve(link).as_deref(), Some(page), "{link}");
        }
    }

    #[test]
    fn refuses_everything_else() {
        for link in [
            "",
            "--mini-player",
            "https://ciel.party/",
            "https://ciel.party/watch?v=bad",
            "https://ciel.party/browse/..%2Fother",
            "https://ciel.party/invite/ab12c!",
            "https://ciel.party:8080/watch?v=abcdefghijk",
            "https://user:pass@ciel.party/watch?v=abcdefghijk",
            "https://ciel.party.evil.example/watch?v=abcdefghijk",
            "http://ciel.party/watch?v=abcdefghijk",
            "ciel://open?url=https%3A%2F%2Fevil.example%2Fwatch%3Fv%3Dabcdefghijk",
            "ciel://open?url=ciel%3A%2F%2Fparty%2Fab12cd",
            "ciel://settings",
        ] {
            assert_eq!(resolve(link), None, "{link}");
        }
    }
}
