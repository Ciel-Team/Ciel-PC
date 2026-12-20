//! Changes to the account's own playlists and listening history.

use anyhow::{Result, bail, ensure};
use serde_json::{Value, json};

use super::{
    YouTube,
    read::{find_all, string, text},
};
use crate::model::{Named, Removal};

impl YouTube {
    /// The playlists a song can be added to.
    pub fn own_playlists(&self, video_id: &str) -> Result<Vec<Named>> {
        self.must_be_signed_in()?;
        let body = json!({ "videoIds": [video_id] });
        Ok(options(&self.call("playlist/get_add_to_playlist", body)?))
    }

    pub fn add_to_playlist(&self, playlist_id: &str, video_ids: &[String]) -> Result<()> {
        let add = |id| {
            json!({
                "action": "ACTION_ADD_VIDEO",
                "addedVideoId": id,
                "dedupeOption": "DEDUPE_OPTION_SKIP",
            })
        };
        self.edit(playlist_id, video_ids.iter().map(add).collect())
    }

    /// A new private playlist. Gives its id, without the VL.
    pub fn create_playlist(&self, title: &str, about: &str, ids: &[String]) -> Result<String> {
        self.must_be_signed_in()?;
        let body = json!({
            "title": title,
            "description": about,
            "privacyStatus": "PRIVATE",
            "videoIds": ids,
        });
        let reply = self.call("playlist/create", body)?;
        match reply["playlistId"].as_str() {
            Some(id) => Ok(id.to_owned()),
            None => bail!("YouTube Music didn’t make the playlist"),
        }
    }

    pub fn remove_from_playlist(&self, video_id: &str, row: &Removal) -> Result<()> {
        let remove = json!({
            "action": "ACTION_REMOVE_VIDEO",
            "setVideoId": row.set_video_id,
            "removedVideoId": video_id,
        });
        self.edit(&row.playlist_id, vec![remove])
    }

    fn edit(&self, playlist_id: &str, actions: Vec<Value>) -> Result<()> {
        self.must_be_signed_in()?;
        let id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        let body = json!({ "playlistId": id, "actions": actions });
        let reply = self.call("browse/edit_playlist", body)?;
        match reply["status"].as_str() {
            Some("STATUS_SUCCEEDED") | None => Ok(()),
            _ => bail!("YouTube Music didn’t change the playlist"),
        }
    }

    pub fn remove_from_history(&self, token: &str) -> Result<()> {
        self.must_be_signed_in()?;
        let reply = self.call("feedback", json!({ "feedbackTokens": [token] }))?;
        let done = find_all(&reply, "isProcessed");
        ensure!(
            !done.is_empty() && done.iter().all(|done| **done == true),
            "YouTube Music didn’t remove it"
        );
        Ok(())
    }

    pub(super) fn must_be_signed_in(&self) -> Result<()> {
        ensure!(self.is_signed_in(), "sign in to YouTube Music first");
        Ok(())
    }
}

/// Songs get into "Liked Music" by being liked, so it isn't offered.
fn options(reply: &Value) -> Vec<Named> {
    let rows = find_all(reply, "playlistAddToOptionRenderer").into_iter();
    rows.filter_map(|row| {
        let id = string(&row["playlistId"]).filter(|id| id != "LM")?;
        let name = text(&row["title"]);
        Some(Named { name, id: Some(id) })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offers_every_playlist_but_liked_music() {
        let row = |id: &str, title: &str| {
            json!({ "playlistAddToOptionRenderer": {
                "playlistId": id, "title": { "runs": [{ "text": title }] },
            }})
        };
        let reply = json!({ "contents": [{ "addToPlaylistRenderer": {
            "playlists": [row("LM", "Liked Music"), row("PL1", "Drive")],
        }}]});
        let name = "Drive".to_owned();
        let id = Some("PL1".to_owned());
        assert_eq!(options(&reply), [Named { name, id }]);
    }
}
