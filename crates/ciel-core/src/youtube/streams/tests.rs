use super::*;

fn refused(status: &str, reason: &str) -> Refusal {
    let answer = json!({ "playabilityStatus": { "status": status, "reason": reason } });
    read_stream(&answer, &WANTED).unwrap_err()
}

#[test]
fn a_video_lists_each_height_once_tallest_first() {
    let formats = json!([{ "itag": 134 }, { "itag": 299 }, { "itag": 137 }, { "itag": 251 }]);
    assert_eq!(video::heights(&formats), [1080, 360]);
}

#[test]
fn says_plainly_why_a_song_wont_play() {
    let age = refused("LOGIN_REQUIRED", "Sign in to confirm your age");
    assert!(age.settled && age.reason.contains("age-restricted"));
    let country = refused("UNPLAYABLE", "Not available in your country");
    assert!(country.settled && country.reason.contains("country"));
    // This is about the visitor, not the song, so it may be asked again.
    assert!(!refused("LOGIN_REQUIRED", "Sign in to confirm you’re not a bot").settled);
    assert!(!refused("UNPLAYABLE", "").settled);
}

#[test]
fn takes_opus_first_and_never_a_scrambled_link() {
    let format = |itag: u64, url: &str| {
        json!({ "itag": itag, url: "https://x", "contentLength": "9",
            "approxDurationMs": "1500" })
    };
    let answer = |formats: Value| {
        json!({ "playabilityStatus": { "status": "OK" },
            "streamingData": { "adaptiveFormats": formats } })
    };
    let both = answer(json!([format(140, "url"), format(251, "url")]));
    let found = read_stream(&both, &WANTED).unwrap();
    assert_eq!((found.bytes, found.seconds), (9, 1.5));
    let scrambled = answer(json!([format(251, "signatureCipher")]));
    assert!(read_stream(&scrambled, &WANTED).is_err());
}

#[test]
fn remembers_a_settled_refusal() {
    let refusals = Refusals::default();
    assert_eq!(refusals.known("a"), None);
    refusals.remember("a", &refusal("This video is private", true));
    assert_eq!(refusals.known("a").unwrap().reason, "This song is private.");
}
