//! Each service's script, run under Node against canned replies shaped like the site's.

use std::{
    fs,
    process::Command,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use serde_json::{Value, json};

use super::deezer;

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
