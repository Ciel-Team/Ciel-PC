//! Each service's script, run under Node against canned replies shaped like the site's.

use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use serde_json::{Value, json};

use super::{apple, deezer, qobuz};

/// Runs `script` as `origin`'s page, after `page` has set up that site's globals, asks it
/// `asks` in turn, and gives what it posted back. Nothing, with a note, without Node.
fn run(origin: &str, page: &str, script: &str, asks: &[(&str, Value)]) -> Option<Vec<Value>> {
    static RUNS: AtomicU32 = AtomicU32::new(0);
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: Node isn't installed");
        return None;
    }
    let origin = json!(origin);
    let asks: Value = asks
        .iter()
        .map(|(name, with)| json!([name, with]))
        .collect();
    let program = format!(
        "globalThis.window = globalThis;\n\
         globalThis.location = {{ origin: {origin} }};\n\
         const out = [];\n\
         window.ipc = {{ postMessage: (said) => out.push(JSON.parse(said)) }};\n\
         {page}\n{script}\n\
         (async () => {{\n\
           let number = 0;\n\
           for (const [name, variables] of {asks}) await window.ciel(number++, name, variables);\n\
           console.log(JSON.stringify(out));\n\
           process.exit(0);\n\
         }})();\n"
    );
    let number = RUNS.fetch_add(1, Relaxed);
    let file = std::env::temp_dir().join(format!("ciel-script-{}-{number}.js", std::process::id()));
    fs::write(&file, program).unwrap();
    let ran = Command::new("node").arg(&file).output().unwrap();
    fs::remove_file(&file).unwrap();
    let problem = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{problem}");
    let said = String::from_utf8_lossy(&ran.stdout);
    Some(serde_json::from_str(said.lines().last().unwrap()).unwrap())
}

/// The message answering the question numbered `number`.
fn reply(said: &[Value], number: u64) -> &Value {
    let found = said
        .iter()
        .find(|one| one["number"].as_u64() == Some(number));
    found.unwrap_or_else(|| panic!("no reply {number} in {said:?}"))
}

fn body(said: &[Value], number: u64) -> &Value {
    &reply(said, number)["body"]
}

fn ids(list: &Value) -> Vec<&str> {
    let rows = list
        .as_array()
        .unwrap_or_else(|| panic!("not a list: {list}"));
    rows.iter().map(|row| row["id"].as_str().unwrap()).collect()
}

/// Deezer's gateway, with `user` signed in (0 is nobody). Loved Tracks is playlist 99.
fn deezer_page(user: u32) -> String {
    format!(
        r#"
const USER_ID = {user};
window.fetch = async (url, init) => {{
  const method = new URL(url, 'https://www.deezer.com').searchParams.get('method');
  const asked = init.body ? JSON.parse(init.body) : {{}};
  const results = {{
    'deezer.getUserData': {{ checkForm: 't', USER: {{ USER_ID, BLOG_NAME: 'Sam', LOVEDTRACKS_ID: '99' }} }},
    'deezer.pageProfile': {{ TAB: {{ playlists: {{ data: [
      {{ PLAYLIST_ID: '99', TITLE: 'Loved Tracks' }},
      {{ PLAYLIST_ID: '7', TITLE: 'Road', PLAYLIST_PICTURE: 'abc' }}] }} }} }},
    'deezer.pagePlaylist': {{ DATA: {{ TITLE: 'Road' }}, SONGS: {{ total: 2, data: [
      {{ SNG_ID: asked.playlist_id + '-' + asked.start, SNG_TITLE: 'A', VERSION: asked.start ? '(Live)' : '', ART_NAME: 'X', ALB_TITLE: 'L', DURATION: '200' }}] }} }},
  }}[method];
  return {{ ok: true, status: 200, json: async () => ({{ error: [], results }}) }};
}};
"#
    )
}

fn ask_deezer(user: u32, asks: &[(&str, Value)]) -> Option<Vec<Value>> {
    let origin = "https://www.deezer.com";
    run(origin, &deezer_page(user), deezer::SITE.script, asks)
}

#[test]
fn deezer_gives_the_loved_songs_first_and_only_once() {
    let asks = [("me", json!({})), ("lists", json!({}))];
    let Some(said) = ask_deezer(5, &asks) else {
        return;
    };
    assert_eq!(body(&said, 0)["name"], "Sam");
    assert_eq!(ids(&body(&said, 1)["lists"]), ["liked", "7"]);
    assert_eq!(
        body(&said, 1)["lists"][1]["picture"],
        "https://cdn-images.dzcdn.net/images/playlist/abc/250x250-000000-80-0-0.jpg"
    );
}

#[test]
fn deezer_reads_a_list_a_page_at_a_time() {
    let asks = [
        ("songs", json!({"id": "liked", "from": 0})),
        ("songs", json!({"id": "7", "from": 1})),
    ];
    let Some(said) = ask_deezer(5, &asks) else {
        return;
    };
    let song = &body(&said, 0)["songs"][0];
    assert_eq!(song["id"], "99-0"); // the loved playlist was asked for
    assert_eq!(
        (&song["artist"], &song["album"]),
        (&json!("X"), &json!("L"))
    );
    assert_eq!(song["seconds"], 200); // a number, though Deezer sends text
    assert_eq!(song["title"], "A");
    assert_eq!(body(&said, 1)["songs"][0]["title"], "A (Live)");
    assert_eq!(body(&said, 0)["next"], 1);
    assert!(body(&said, 1)["next"].is_null());
}

#[test]
fn deezer_says_when_nobody_is_signed_in() {
    let Some(said) = ask_deezer(0, &[("lists", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 401);
}

/// Apple's MusicKit, `signed` in or not. Playlist `p.empty` isn't found.
fn apple_page(signed: bool) -> String {
    format!(
        r#"
globalThis.setTimeout = (done) => Promise.resolve().then(done);
const song = (id) => ({{ id, attributes: {{ name: 'A', artistName: 'X', albumName: 'L', durationInMillis: 200000 }} }});
const road = {{ id: 'p.1', attributes: {{ name: 'Road', artwork: {{ url: 'a/{{w}}x{{h}}.jpg' }} }} }};
window.MusicKit = {{ getInstance: () => ({{
  isAuthorized: {signed},
  api: {{ music: async (path, asked) => {{
    if (path.includes('p.empty')) throw {{ status: 404 }};
    if (path.endsWith('/playlists')) return {{ data: {{ data: [road] }} }};
    return {{ data: {{ data: [song(path)], next: asked.offset ? undefined : '/more' }} }};
  }} }},
}}) }};
"#
    )
}

fn ask_apple(signed: bool, asks: &[(&str, Value)]) -> Option<Vec<Value>> {
    let origin = "https://music.apple.com";
    run(origin, &apple_page(signed), apple::SITE.script, asks)
}

#[test]
fn apple_gives_the_library_first_and_reads_its_songs() {
    let asks = [
        ("lists", json!({})),
        ("songs", json!({"id": "p.empty", "from": 0})),
        ("songs", json!({"id": "library", "from": 0})),
    ];
    let Some(said) = ask_apple(true, &asks) else {
        return;
    };
    assert_eq!(ids(&body(&said, 0)["lists"]), ["library", "p.1"]);
    assert_eq!(body(&said, 0)["lists"][1]["picture"], "a/300x300.jpg");
    let empty = body(&said, 1);
    assert_eq!(ids(&empty["songs"]).len(), 0);
    assert!(empty["next"].is_null());
    let song = &body(&said, 2)["songs"][0];
    assert_eq!(song["id"], "/v1/me/library/songs");
    assert_eq!(song["artist"], "X");
    assert_eq!(song["seconds"], 200);
    assert_eq!(body(&said, 2)["next"], 1);
}

#[test]
fn apple_says_when_nobody_is_signed_in() {
    let Some(said) = ask_apple(false, &[("lists", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 401);
}

/// Qobuz's API, which wants both headers. Its `player` is signed in, signed out, holding
/// a token that ran out, or never loads.
fn qobuz_page(player: &str) -> String {
    let id = "new XMLHttpRequest().setRequestHeader('X-App-Id', 'app');";
    let token = |token| {
        format!(
            "window.fetch(API + 'user/login', {{ headers: {{ 'X-User-Auth-Token': '{token}' }} }});"
        )
    };
    let quick = "globalThis.setTimeout = (done) => Promise.resolve().then(done);";
    let player = match player {
        "in" => format!(
            "setTimeout(() => {{ {id} {} }}, 10);",
            token("secret-token")
        ),
        "stale" => format!("setTimeout(() => {{ {id} {} }}, 10);", token("old-token")),
        "out" => format!("{quick}\nsetTimeout(() => {{ {id} }});"),
        _ => quick.to_owned(),
    };
    format!(
        r#"
const API = 'https://www.qobuz.com/api.json/0.2/';
window.XMLHttpRequest = class {{ setRequestHeader() {{}} }};
const track = {{ id: 5, title: 'A', duration: 200, album: {{ title: 'L', artist: {{ name: 'X' }} }} }};
window.fetch = async (url, init) => {{
  const sent = init?.headers ?? {{}};
  const ok = sent['X-User-Auth-Token'] === 'secret-token' && sent['X-App-Id'] === 'app';
  const json = async () => url.includes('getUserPlaylists')
    ? {{ playlists: {{ items: [{{ id: 7, name: 'Road', images300: ['p.jpg'] }}] }} }}
    : {{ tracks: {{ total: 2, items: [track] }} }};
  return {{ ok, status: ok ? 200 : 401, json }};
}};
{player}
"#
    )
}

fn ask_qobuz(player: &str, asks: &[(&str, Value)]) -> Option<Vec<Value>> {
    let origin = "https://play.qobuz.com";
    run(origin, &qobuz_page(player), qobuz::SITE.script, asks)
}

#[test]
fn qobuz_reads_with_the_headers_its_own_page_sends() {
    let asks = [
        ("lists", json!({})),
        ("songs", json!({"id": "7", "from": 0})),
        ("songs", json!({"id": "liked", "from": 1})),
    ];
    let Some(said) = ask_qobuz("in", &asks) else {
        return;
    };
    assert_eq!(ids(&body(&said, 0)["lists"]), ["liked", "7"]);
    assert_eq!(body(&said, 0)["lists"][1]["picture"], "p.jpg");
    let song = &body(&said, 1)["songs"][0];
    assert_eq!(
        (&song["id"], &song["artist"], &song["album"]),
        (&json!("5"), &json!("X"), &json!("L"))
    );
    assert_eq!(song["seconds"], 200);
    assert_eq!(body(&said, 1)["next"], 1);
    assert!(body(&said, 2)["next"].is_null());
    // The token stays in the page.
    assert!(!json!(said).to_string().contains("secret-token"));
}

#[test]
fn qobuz_says_when_no_sign_in_was_seen() {
    let Some(said) = ask_qobuz("out", &[("lists", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 401);
}

#[test]
fn a_qobuz_that_never_loaded_is_not_signed_out() {
    let Some(said) = ask_qobuz("silent", &[("lists", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 0);
}

#[test]
fn a_qobuz_token_that_ran_out_is_not_a_sign_in() {
    let Some(said) = ask_qobuz("stale", &[("me", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 401);
}

/// Apple's page with `change` made to the fake, asked `asks`.
fn ask_apple_but(change: &str, asks: &[(&str, Value)]) -> Option<Vec<Value>> {
    let page = format!(
        "{}\nconst kit = window.MusicKit.getInstance();\n\
         window.MusicKit.getInstance = () => kit;\n{change}",
        apple_page(true)
    );
    run("https://music.apple.com", &page, apple::SITE.script, asks)
}

#[test]
fn a_slow_apple_music_is_waited_for() {
    // MusicKit turns up late, and reads the sign-in later still.
    let slow = "let looks = 0, seen = 0;\n\
        window.MusicKit.getInstance = () => (++looks < 18 ? undefined\n\
          : { api: kit.api, get isAuthorized() { return ++seen > 6; } });";
    let Some(said) = ask_apple_but(slow, &[("lists", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 200);
}

#[test]
fn apple_is_asked_before_it_counts_as_signed_in() {
    let refused = "kit.api.music = async () => { throw { status: 401 }; };";
    let Some(said) = ask_apple_but(refused, &[("me", json!({}))]) else {
        return;
    };
    assert_eq!(reply(&said, 0)["status"], 401);
}

#[test]
fn an_odd_apple_row_does_not_lose_the_others() {
    let odd = "kit.api.music = async (path) => ({ data: { data: path.endsWith('/playlists')\n\
        ? [{ id: 'p.0' }, { id: 'p.1', attributes: { name: 'Road', artwork: {} } }]\n\
        : [{ id: 's.0' }] } });";
    let asks = [
        ("lists", json!({})),
        ("songs", json!({"id": "p.1", "from": 0})),
    ];
    let Some(said) = ask_apple_but(odd, &asks) else {
        return;
    };
    assert_eq!(ids(&body(&said, 0)["lists"]), ["library", "p.0", "p.1"]);
    assert_eq!(ids(&body(&said, 1)["songs"]), ["s.0"]);
}
