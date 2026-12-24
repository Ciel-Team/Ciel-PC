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

    /// Renames a playlist of the account's own, or changes its words. `None` leaves one as it is.
    pub fn describe_playlist(
        &self,
        playlist_id: &str,
        name: Option<&str>,
        about: Option<&str>,
    ) -> Result<()> {
        self.edit(playlist_id, described(name, about))
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        self.must_be_signed_in()?;
        let id = playlist_id.strip_prefix("VL").unwrap_or(playlist_id);
        self.call("playlist/delete", json!({ "playlistId": id }))?;
        Ok(())
    }

    /// Puts a row before another, or at the end.
    pub fn move_in_playlist(
        &self,
        playlist_id: &str,
        row: &str,
        before: Option<&str>,
    ) -> Result<()> {
        self.edit(playlist_id, vec![moved(row, before)])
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

fn moved(row: &str, before: Option<&str>) -> Value {
    let mut action = json!({ "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": row });
    if let Some(before) = before {
        action["movedSetVideoIdSuccessor"] = before.into();
    }
    action
}

fn described(name: Option<&str>, about: Option<&str>) -> Vec<Value> {
    let name =
        name.map(|name| json!({ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": name }));
    let about = about.map(|about| {
        json!({ "action": "ACTION_SET_PLAYLIST_DESCRIPTION", "playlistDescription": about })
    });
    name.into_iter().chain(about).collect()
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
    fn an_unchanged_description_is_never_sent() {
        let actions = described(Some("Mine"), None);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0]["playlistName"], "Mine");
    }

    #[test]
    fn a_row_moved_to_the_end_names_no_successor() {
        assert_eq!(moved("a", Some("b"))["movedSetVideoIdSuccessor"], "b");
        assert!(moved("a", None).get("movedSetVideoIdSuccessor").is_none());
    }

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
