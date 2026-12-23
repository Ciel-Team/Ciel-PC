use serde_json::json;

use super::*;

fn base() -> Url {
    Url::parse("https://a.example/song/list").unwrap()
}

fn here(piece: &str) -> String {
    format!("https://a.example/song/{piece}")
}

#[test]
fn knows_what_comes_in_pieces() {
    let said = json!({ "manifest": "DASH" });
    assert_eq!(kind(&said, "https://a.example/a"), Some(Kind::Dash));
    let ends = "https://a.example/a.m3u8?token=1";
    assert_eq!(kind(&Value::Null, ends), Some(Kind::Hls));
    assert_eq!(kind(&Value::Null, "https://a.example/a.flac"), None);
}

#[test]
fn reads_an_hls_playlist_and_refuses_a_locked_one() {
    let list = "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:4,\n1.m4s\n#EXTINF:4,\n2.m4s\n";
    let pieces = ["init.mp4", "1.m4s", "2.m4s"].map(here).to_vec();
    assert_eq!(hls(list, Some(&base())).unwrap(), Plan::Pieces(pieces));
    let locked = list.replace("#EXTINF", "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\n#EXTINF");
    assert_eq!(hls(&locked, Some(&base())).unwrap_err().to_string(), LOCKED);
    let qualities = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow\n\
                     #EXT-X-STREAM-INF:CODECS=\"a,b\",BANDWIDTH=9\nhigh\n";
    assert_eq!(
        hls(qualities, Some(&base())).unwrap(),
        Plan::List(here("high"))
    );
    let ranges = "#EXTM3U\n#EXT-X-MAP:URI=\"a.mp4\",BYTERANGE=\"9@0\"\n\
                  #EXT-X-BYTERANGE:5@9\na.mp4\n";
    assert_eq!(
        hls(ranges, Some(&base())).unwrap(),
        Plan::Whole(here("a.mp4"))
    );
    // Only web addresses may be requested.
    let file = list.replace("init.mp4", "file:///C:/a.mp4");
    assert!(hls(&file, Some(&base())).is_err());
}

#[test]
fn reads_a_dash_list_and_refuses_a_locked_one() {
    let list = r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011"><Period><AdaptationSet>
        <Representation id="low" bandwidth="1"/>
        <Representation id="hi" bandwidth="9">
          <SegmentTemplate initialization="$RepresentationID$/init.mp4" media="$RepresentationID$/$Number%03d$-$Time$.m4s" startNumber="5">
            <SegmentTimeline><S t="0" d="10" r="1"/><S d="4"/></SegmentTimeline>
          </SegmentTemplate>
        </Representation>
    </AdaptationSet></Period></MPD>"#;
    let pieces = [
        "hi/init.mp4",
        "hi/005-0.m4s",
        "hi/006-10.m4s",
        "hi/007-20.m4s",
    ];
    assert_eq!(
        dash(list, Some(&base())).unwrap(),
        Plan::Pieces(pieces.map(here).to_vec())
    );
    let locked = list.replace("<Period>", "<Period><ContentProtection/>");
    assert_eq!(
        dash(&locked, Some(&base())).unwrap_err().to_string(),
        LOCKED
    );
    let one = r#"<MPD><Period><AdaptationSet><Representation><BaseURL>a.flac</BaseURL>
        </Representation></AdaptationSet></Period></MPD>"#;
    assert_eq!(
        dash(one, Some(&base())).unwrap(),
        Plan::Whole(here("a.flac"))
    );
    assert_eq!(seconds("PT1H2M3.5S"), 3723.5);
}

fn part(kind: &str, held: &[&[u8]]) -> Vec<u8> {
    let held = held.concat();
    let mut out = (held.len() as u32 + 8).to_be_bytes().to_vec();
    out.extend(kind.as_bytes());
    out.extend(held);
    out
}

fn words(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_be_bytes()).collect()
}

/// The header of a 44.1 kHz FLAC sent in MP4 pieces.
fn flac_header() -> Vec<u8> {
    let mut info = [0_u8; 34];
    info[10..14].copy_from_slice(&[0x0a, 0xc4, 0x42, 0xf0]);
    let dfla = part("dfLa", &[&words(&[0, 0x8000_0022]), &info]);
    let entry = part("fLaC", &[&[0; 28], &dfla]);
    let stsd = part("stsd", &[&words(&[0, 1]), &entry]);
    let minf = part("minf", &[&part("stbl", &[&stsd])]);
    let mdhd = part("mdhd", &[&words(&[0, 0, 0, 44_100, 0, 0])]);
    let mdia = part("mdia", &[&mdhd, &minf]);
    let tkhd = part("tkhd", &[&words(&[1, 0, 0, 1])]);
    let trak = part("trak", &[&tkhd, &mdia]);
    let trex = part("trex", &[&words(&[0, 1, 1, 4096, 0, 0])]);
    part("moov", &[&trak, &part("mvex", &[&trex])])
}

/// One piece holding two frames of the given bytes.
fn flac_piece(first: &[u8], second: &[u8]) -> Vec<u8> {
    let moof = |data_at: u32| {
        let tfhd = part("tfhd", &[&words(&[0x02_0000, 1])]);
        let sizes = [first.len() as u32, second.len() as u32];
        let trun = part("trun", &[&words(&[0x201, 2, data_at, sizes[0], sizes[1]])]);
        part("moof", &[&part("traf", &[&tfhd, &trun])])
    };
    // The sound starts after the `moof` and the `mdat`'s own header.
    let at = moof(0).len() as u32 + 8;
    [moof(at), part("mdat", &[first, second])].concat()
}

#[test]
fn flac_in_pieces_becomes_a_flac_file() {
    let pieces = [
        flac_header(),
        flac_piece(b"ab", b"cde"),
        flac_piece(b"f", b"gh"),
    ];
    let out = assemble(&pieces).unwrap();
    assert!(out.starts_with(b"fLaC"));
    assert!(out.ends_with(b"abcdefgh"));
    // STREAMINFO, then the seek table as the last block.
    assert_eq!(out[4], 0);
    assert_eq!(
        u32::from_be_bytes(out[22..26].try_into().unwrap()),
        4 * 4096
    );
    assert_eq!(out[42], 0x83);
}

#[test]
fn other_pieces_stay_mp4_without_their_indexes() {
    let header = part("moov", &[]);
    let piece = [
        part("styp", &[b"x"]),
        part("moof", &[]),
        part("mdat", &[b"s"]),
    ]
    .concat();
    let out = assemble(&[header.clone(), piece]).unwrap();
    assert_eq!(
        out,
        [header, part("moof", &[]), part("mdat", &[b"s"])].concat()
    );
}
