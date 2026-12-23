use super::*;

#[test]
fn codes_and_invites_read_as_in_two_point_x() {
    assert_eq!(clean_code(" ab-12 c3 ").as_deref(), Some("AB12C3"));
    assert_eq!(clean_code("AB12C"), None);
    assert_eq!(
        read_invite("https://ciel.party/invite/ab12c3"),
        Some(("AB12C3".into(), None))
    );
    assert_eq!(
        read_invite("ciel://party/AB12C3?server=party.example.com"),
        Some(("AB12C3".into(), Some("https://party.example.com".into())))
    );
    assert_eq!(
        read_invite("ciel://party?code=ab12c3"),
        Some(("AB12C3".into(), None))
    );
    assert_eq!(read_invite("https://ciel.party/invite/AB12"), None);
    assert_eq!(invite("ab12c3", None), "https://ciel.party/invite/AB12C3");
    assert_eq!(
        invite("AB12C3", Some(SERVER)),
        "https://ciel.party/invite/AB12C3"
    );
    assert_eq!(
        invite("AB12C3", Some("https://party.example.com/")),
        "https://party.example.com/invite/AB12C3"
    );
    assert_eq!(
        clean_server("party.example.com/"),
        Some("https://party.example.com".into())
    );
}

#[test]
fn the_clock_trusts_the_quickest_round_trip() {
    let mut clock = Clock::default();
    clock.record(1000, 50_000, 1200);
    assert_eq!((clock.offset, clock.round_trip), (Some(48_900), 200));
    clock.record(2000, 51_030, 2040);
    assert_eq!((clock.offset, clock.round_trip), (Some(49_010), 40));
    clock.record(3000, 60_000, 3500);
    assert_eq!(clock.offset, Some(49_010));
}

fn track(id: &str) -> PartyTrack {
    PartyTrack {
        video_id: id.into(),
        duration_ms: Some(200_000),
        ..PartyTrack::default()
    }
}

#[test]
fn the_party_song_counts_on_from_its_anchor() {
    let mut playback = Playback {
        track: Some(track("a")),
        position_ms: 10_000,
        anchor_ms: 1_000_000,
        effective_position_ms: 12_000,
        ..Playback::default()
    };
    assert_eq!(
        playback.position_at(Some(1_005_000)),
        Some(10_000),
        "paused"
    );
    playback.is_playing = true;
    assert_eq!(playback.position_at(Some(1_005_000)), Some(15_000));
    assert_eq!(
        playback.position_at(Some(999_000)),
        Some(10_000),
        "starts at a moment to come"
    );
    assert_eq!(
        playback.position_at(Some(2_000_000)),
        Some(200_000),
        "never past the end"
    );
    assert_eq!(playback.position_at(None), Some(12_000));
}

#[test]
fn a_song_is_found_where_the_party_says_or_nearest_after() {
    let queue = PartyQueue {
        seq: 3,
        index: 1,
        items: vec![track("a"), track("b"), track("a"), track("c")],
    };
    let playback = Playback {
        queue_seq: 3,
        queue_index: 2,
        ..Playback::default()
    };
    assert_eq!(queue_index(&queue, &playback, "a"), Some(2));
    assert_eq!(queue_index(&queue, &playback, "b"), Some(1));
    assert_eq!(queue_index(&queue, &playback, "z"), None);
    let behind = Playback {
        queue_seq: 2,
        ..playback
    };
    assert_eq!(
        queue_index(&queue, &behind, "a"),
        Some(2),
        "after the queue's own index"
    );
}

#[test]
#[ignore = "opens a party on Ciel's server"]
fn a_party_opens_goes_live_and_is_left() {
    let client = Client::new(|| {});
    let me = Identity {
        user_id: format!("{:032x}", fastrand::u128(..)),
        device_id: format!("{:032x}", fastrand::u128(..)),
        display_name: "Ciel test".into(),
        avatar_url: None,
    };
    let code = client.create(&me, false).unwrap();
    assert_eq!(code.len(), CODE_LENGTH);
    for _ in 0..100 {
        let state = client.state();
        if state.connection == Connection::Live && state.clock_synced {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let state = client.state();
    assert_eq!(
        (state.connection, state.clock_synced),
        (Connection::Live, true)
    );
    assert!(state.you.is_some_and(|you| you.is_host));
    let preview = client.preview(&code, None).unwrap();
    assert_eq!(preview.member_count, 1);
    client.leave();
    assert_eq!(client.state().code, None);
}

#[test]
fn a_member_is_known_by_a_hash_of_login_and_channel() {
    // sha256("0:0:own"), cut to 32 hex digits, as version 2 sends it.
    let id = user_id("0:own");
    assert_eq!(id, "2e1f432501bad2eb2d8c0fe7064ebb25");
    assert_ne!(id, user_id("1:own"));
}
