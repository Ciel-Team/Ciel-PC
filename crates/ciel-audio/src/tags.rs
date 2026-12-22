//! What a song file says about itself: its name, singer, album, length and cover.

use std::{fs::File, path::Path};

use anyhow::Result;
use symphonia::core::{
    formats::{FormatReader, TrackType},
    io::MediaSourceStream,
    meta::{MetadataRevision, StandardTag, StandardVisualKey},
};

use crate::decode::read_container;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tags {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub number: Option<u32>,
    pub comment: Option<String>,
    pub seconds: f64,
    pub has_cover: bool,
}

/// Reads only the start of the file, and its index.
pub fn tags(path: &Path) -> Result<Tags> {
    let mut reader = open(path)?;
    let mut tags = Tags::default();
    if let Some(track) = reader.default_track(TrackType::Audio)
        && let (Some(base), Some(length)) = (track.time_base, track.duration)
    {
        tags.seconds = base.calc_duration_saturating(length).as_secs_f64();
    }
    for revision in revisions(reader.as_mut()) {
        read(&revision, &mut tags);
    }
    Ok(tags)
}

/// The front cover's file, PNG or JPEG as it was put in.
pub fn cover(path: &Path) -> Result<Option<Vec<u8>>> {
    let mut reader = open(path)?;
    let pictures: Vec<_> = revisions(reader.as_mut())
        .into_iter()
        .flat_map(|revision| {
            let tracks = revision.per_track.into_iter().map(|t| t.metadata);
            [revision.media].into_iter().chain(tracks)
        })
        .flat_map(|container| container.visuals)
        .collect();
    let front = pictures
        .iter()
        .find(|picture| picture.usage == Some(StandardVisualKey::FrontCover));
    Ok(front
        .or(pictures.first())
        .map(|picture| picture.data.to_vec()))
}

fn open(path: &Path) -> Result<Box<dyn FormatReader>> {
    let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    read_container(stream)
}

/// Every revision, oldest first: `pop` never gives up the last one, so it comes from `current`.
fn revisions(reader: &mut dyn FormatReader) -> Vec<MetadataRevision> {
    let mut metadata = reader.metadata();
    let mut all: Vec<_> = std::iter::from_fn(|| metadata.pop()).collect();
    all.extend(metadata.current().cloned());
    all
}

/// The first value found wins, as in 2.x.
fn read(revision: &MetadataRevision, tags: &mut Tags) {
    let tracks = revision.per_track.iter().map(|t| &t.metadata);
    for container in [&revision.media].into_iter().chain(tracks) {
        tags.has_cover |= !container.visuals.is_empty();
        for tag in &container.tags {
            let text = |value: &str| Some(value.trim().to_owned()).filter(|v| !v.is_empty());
            match &tag.std {
                Some(StandardTag::TrackTitle(v)) if tags.title.is_none() => tags.title = text(v),
                Some(StandardTag::Artist(v)) if tags.artist.is_none() => tags.artist = text(v),
                Some(StandardTag::Album(v)) if tags.album.is_none() => tags.album = text(v),
                Some(StandardTag::AlbumArtist(v)) if tags.album_artist.is_none() => {
                    tags.album_artist = text(v);
                }
                Some(StandardTag::Genre(v)) if tags.genre.is_none() => tags.genre = text(v),
                Some(StandardTag::Comment(v)) if tags.comment.is_none() => tags.comment = text(v),
                Some(StandardTag::TrackNumber(n)) if tags.number.is_none() => {
                    tags.number = u32::try_from(*n).ok();
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Half a second of silence in the simplest WAV there is.
    fn wav() -> Vec<u8> {
        let (rate, data) = (8000u32, 8000u32);
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend(1u16.to_le_bytes()); // PCM
        file.extend(1u16.to_le_bytes()); // one channel
        file.extend(rate.to_le_bytes());
        file.extend((rate * 2).to_le_bytes());
        file.extend(2u16.to_le_bytes());
        file.extend(16u16.to_le_bytes());
        file.extend(b"data");
        file.extend(data.to_le_bytes());
        file.extend(vec![0; data as usize]);
        file
    }

    #[test]
    fn a_file_without_tags_still_has_a_length() {
        let path = std::env::temp_dir().join("ciel-tags-test.wav");
        std::fs::write(&path, wav()).unwrap();
        let tags = tags(&path).unwrap();
        assert!((tags.seconds - 0.5).abs() < 0.01, "{tags:?}");
        assert_eq!((tags.title, tags.has_cover), (None, false));
        assert_eq!(cover(&path).unwrap(), None);
        std::fs::remove_file(path).unwrap();
    }
}
