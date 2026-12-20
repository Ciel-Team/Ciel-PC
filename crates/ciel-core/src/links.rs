//! `ciel://` and `ciel.party` links, turned into pages of the app.

use url::{Url, form_urlencoded::byte_serialize};

/// What a shared link's preview shows. Never anything private to the person sharing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Preview<'a> {
    pub title: &'a str,
    pub by: &'a str,
    pub art: &'a str,
    /// The album a song is on.
    pub album: &'a str,
}

const SITE: &str = "https://ciel.party";
const ART_HOSTS: [&str; 7] = [
    "lh3.googleusercontent.com",
    "yt3.googleusercontent.com",
    "yt3.ggpht.com",
    "i.ytimg.com",
    "img.youtube.com",
    "i.scdn.co",
    "resources.tidal.com",
];

/// The link to share for a "song", "album", "artist" or "playlist".
pub fn share(kind: &str, id: &str, about: Preview<'_>) -> Option<String> {
    if !is_id(id) {
        return None;
    }
    let bare = id.strip_prefix("VL").unwrap_or(id);
    let address = match kind {
        "song" if id.len() != 11 => return None,
        "song" => format!("{SITE}/watch?v={id}"),
        "playlist" => format!("{SITE}/playlist?list={bare}"),
        "artist" if id.starts_with("UC") => format!("{SITE}/channel/{id}"),
        _ => format!("{SITE}/browse/{id}"),
    };
    let (title, by) = (label(about.title), label(about.by));
    let album = about.album;
    let hint = kind == "song" && album.len() > 6 && album.starts_with("MPREb_") && is_id(album);
    let parts = [
        ("title", title),
        ("by", if kind == "artist" { String::new() } else { by }),
        ("art", public_art(about.art).unwrap_or_default()),
        ("album", if hint { album } else { "" }.to_owned()),
    ];
    let mut url = Url::parse(&address).ok()?;
    let told: Vec<_> = parts.iter().filter(|(_, text)| !text.is_empty()).collect();
    if !told.is_empty() {
        let clear = match kind {
            "album" => id.starts_with("MPREb_"),
            "artist" => id.starts_with("UC"),
            _ => true,
        };
        let mut query = url.query_pairs_mut();
        query.extend_pairs(told);
        if !clear {
            query.append_pair("kind", kind);
        }
    }
    Some(url.into())
}

/// On one line, and no longer than 120.
fn label(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let mut room = 120;
    let fits = |c: &char| {
        let width = c.len_utf16();
        let fits = width <= room;
        room -= width.min(room);
        fits
    };
    words.join(" ").chars().take_while(fits).collect()
}

/// A cover anyone may open, without the parts of its address that could say who shared it.
pub fn public_art(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    let host = url.host_str()?;
    let apple = host
        .strip_prefix("is")
        .and_then(|rest| rest.strip_suffix("-ssl.mzstatic.com"));
    let apple = apple.is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
    let known = apple || ART_HOSTS.contains(&host);
    let plain = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none();
    let shown = format!("https://{host}{}", url.path());
    let picture = !url.path().ends_with(".mp4") && !shown.contains("i.ytimg.com/pl_c/");
    (known && plain && picture && shown.len() <= 512).then_some(shown)
}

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
    use std::collections::HashMap;

    use super::*;

    /// From `shared/src/cielLinks.test.ts` in Ciel-Desktop, like the two below.
    #[test]
    fn shares_links_that_open_the_same_page() {
        for (kind, id, page) in [
            ("song", "abcdefghijk", "/watch?v=abcdefghijk"),
            ("album", "MPREb_123", "/album/MPREb_123"),
            ("artist", "UC123", "/artist/UC123"),
            ("playlist", "VLPL123", "/playlist/PL123"),
        ] {
            let link = share(kind, id, Preview::default()).unwrap();
            assert_eq!(resolve(&link).as_deref(), Some(page));
        }
        assert_eq!(share("song", "src:local", Preview::default()), None);
        assert_eq!(share("album", "../other", Preview::default()), None);
    }

    #[test]
    fn a_shared_link_tells_only_what_is_public() {
        let cover = "https://lh3.googleusercontent.com/cover=w544-h544-l90-rj";
        let parts = |kind, id, about| -> HashMap<String, String> {
            let link = Url::parse(&share(kind, id, about).unwrap()).unwrap();
            link.query_pairs().into_owned().collect()
        };
        let song = Preview {
            title: " R&B + 🎧 ",
            by: "Duo #1",
            art: &format!("{cover}?token=secret#fragment"),
            album: "MPREb_12",
        };
        let told = parts("song", "abcdefghijk", song);
        assert_eq!(told["title"], "R&B + 🎧");
        assert_eq!(
            (told["by"].as_str(), told["album"].as_str()),
            ("Duo #1", "MPREb_12")
        );
        assert_eq!(told["art"], cover);

        let title = |title| Preview {
            title,
            ..Preview::default()
        };
        assert_eq!(parts("artist", "other", title("A"))["kind"], "artist");
        assert_eq!(parts("album", "VLOLAK5uy_1", title("A"))["kind"], "album");
        assert!(!parts("album", "MPREb_1", title("A")).contains_key("kind"));
        let long = format!("{}🎧", "A".repeat(119));
        assert_eq!(
            parts("song", "abcdefghijk", title(&long))["title"].len(),
            119
        );

        for art in [
            "data:image/png;base64,xx",
            "http://lh3.googleusercontent.com/a",
            "https://lh3.googleusercontent.com.evil.example/a",
            "https://user:pass@yt3.ggpht.com/a",
            "https://i.ytimg.com:8080/a",
            "https://i.scdn.co/clip.mp4",
            "https://i.ytimg.com/pl_c/PL123/studio_square_thumbnail.jpg?sqp=a",
        ] {
            let about = Preview {
                art,
                by: "   ",
                album: "MPREb_bad&by=other",
                ..Preview::default()
            };
            let plain = "https://ciel.party/watch?v=abcdefghijk";
            assert_eq!(share("song", "abcdefghijk", about).as_deref(), Some(plain));
        }
    }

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
