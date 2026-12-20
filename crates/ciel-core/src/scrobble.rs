//! ListenBrainz scrobbling, as the phone's `ListenBrainzManager` sends it: each play
//! Replay counts goes to the listener's ListenBrainz profile, with their own token.

use anyhow::{Result, ensure};
use serde_json::{Value, json};

use crate::replay::Session;

const SUBMIT: &str = "https://api.listenbrainz.org/1/submit-listens";
const VALIDATE: &str = "https://api.listenbrainz.org/1/validate-token";

/// One finished listen, in ListenBrainz's words for it.
pub fn listen(session: &Session) -> Value {
    let mut info = json!({
        "media_player": "Ciel",
        "submission_client": "Ciel",
        "music_service": "music.youtube.com",
        "duration_ms": (session.duration_sec * 1000.0) as u64,
    });
    if session.video_id.len() == 11 {
        info["origin_url"] = json!(format!(
            "https://music.youtube.com/watch?v={}",
            session.video_id
        ));
    }
    let mut metadata = json!({
        "artist_name": session.artist,
        "track_name": session.title,
        "additional_info": info,
    });
    if let Some(album) = &session.album {
        metadata["release_name"] = json!(album);
    }
    json!({
        "listen_type": "single",
        "payload": [{ "listened_at": session.started_at / 1000, "track_metadata": metadata }],
    })
}

pub fn submit(token: &str, session: &Session) -> Result<()> {
    let answer = ureq::post(SUBMIT)
        .header("Authorization", &format!("Token {token}"))
        .header("User-Agent", "Ciel")
        .send_json(listen(session))?;
    ensure!(
        answer.status().is_success(),
        "ListenBrainz said {}",
        answer.status()
    );
    Ok(())
}

/// The ListenBrainz user a token belongs to, or why it doesn't work.
pub fn user_of(token: &str) -> Result<String> {
    let mut answer = ureq::get(VALIDATE)
        .header("Authorization", &format!("Token {token}"))
        .header("User-Agent", "Ciel")
        .call()?;
    let said: Value = answer.body_mut().read_json()?;
    ensure!(
        said["valid"] == true,
        "ListenBrainz didn’t accept this token"
    );
    Ok(said["user_name"].as_str().unwrap_or_default().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listen_reads_as_listenbrainz_wants_it() {
        let session = Session {
            video_id: "dQw4w9WgXcQ".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            album: Some("Album".into()),
            duration_sec: 213.0,
            started_at: 1_700_000_000_000,
            ..Session::default()
        };
        let sent = listen(&session);
        let first = &sent["payload"][0];
        assert_eq!(first["listened_at"], 1_700_000_000);
        assert_eq!(first["track_metadata"]["release_name"], "Album");
        assert_eq!(
            first["track_metadata"]["additional_info"]["duration_ms"],
            213_000
        );
    }
}
