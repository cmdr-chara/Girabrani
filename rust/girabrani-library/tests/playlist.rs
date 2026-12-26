use girabrani_library::{LocalTrack, playlist, start_session};
use std::io::{self, ErrorKind};
use std::sync::Once;

// The process-wide music session is isolated in this integration test binary.
fn init_catalog() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let tracks = [
            ("Luna", "Luce"),
            ("Luna", "Eco"),
            ("Città blu", "Luce"),
            ("L’acqua, \"live\"", "Eco"),
            ("Già", "Luce"),
            ("Gia", "LUCE"),
            ("Nuvole", "—"),
        ];
        start_session(
            tracks
                .into_iter()
                .map(|(title, artist)| LocalTrack {
                    title: title.to_owned(),
                    artist: artist.to_owned(),
                    ..Default::default()
                })
                .collect(),
        )
        .unwrap();
    });
}

fn import(bytes: &[u8]) -> io::Result<(Vec<usize>, usize)> {
    init_catalog();
    playlist::import(bytes)
}

#[test]
fn matches_only_unique_pairs_and_counts_skips_including_repeats() {
    init_catalog();
    let rows = [
        ("  CITTA   blu ", "LUCE"),
        ("Già", "Luce"),
        ("Luna", "Eco"),
        ("Luna", ""),
        ("Luna", "Luce"),
        ("Luna", "Luce"),
        ("Nuvole", "—"),
        ("Luna (Live)", "Eco"),
        ("Città blu", "Eco"),
        ("Lun", "Luce"),
    ]
    .map(|(title, artist)| (title.to_owned(), artist.to_owned()));
    assert_eq!(playlist::match_tracks(&rows), (vec![2, 1, 0], 7));
}

#[test]
fn apple_music_utf16_tabs_italian_and_english() {
    let italian = "\u{feff}Nome\tArtista\tArtista album\tAlbum\rCittà blu\tLuce\tEco\tA\r";
    let english = "\u{feff}Name\tArtist\tComposer\r\nCittà blu\tLuce\t\r\n";
    for bytes in [
        italian
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>(),
        english.encode_utf16().flat_map(u16::to_be_bytes).collect(),
        english
            .trim_start_matches('\u{feff}')
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect(),
    ] {
        assert_eq!(import(&bytes).unwrap(), (vec![2], 0));
    }
}

#[test]
fn quoted_csv_handles_embedded_newlines_commas_and_quotes() {
    let text = concat!(
        "\u{feff}\"Artist Name(s)\",\"Track Name\",Album,URL\r\n",
        "\"Eco\",\"L'acqua, \"\"live\"\"\",\"a\r\nb\",https://example.org\r\n",
        "Luce,\"Città\nblu\",,\n",
        "Luce,Luna,extra,field,here\n",
        ",,,\n",
        "Eco,Luna,,"
    );
    assert_eq!(import(text.as_bytes()).unwrap(), (vec![3, 2, 1], 2));
}

#[test]
fn third_party_csv_uses_track_metadata_not_playlist_or_album_names() {
    for text in [
        "sep=;\r\nTitolo;Artista;Album\r\nLuna;Eco;Città blu",
        "Track title,Artist name,Playlist name\nLuna,Eco,Già",
        "title,artist,album,isrc\nLuna,Eco,Già,123",
        "videoId,Video Title,Artists\nabc,Luna,Eco",
    ] {
        assert_eq!(import(text.as_bytes()).unwrap(), (vec![1], 0));
    }
}

#[test]
fn takeout_ids_and_album_credits_cannot_identify_tracks() {
    for text in [
        "Video ID,Time Added\nabc,2025",
        "Title,Album Artist\nLuna,Eco",
    ] {
        assert_eq!(
            import(text.as_bytes()).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
}

#[test]
fn rejects_invalid_encoding_unclosed_quotes_and_oversized_files() {
    for input in [&[0xff, 0xfe, 0x41][..], &[0xff, 0xfe, 0, 0xd8], &[0xff]] {
        assert_eq!(import(input).unwrap_err().kind(), ErrorKind::InvalidData);
    }
    let text = "Title,Artist\nLuna,Eco\n\"broken,Luce";
    assert_eq!(
        import(text.as_bytes()).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
    assert_eq!(
        playlist::import(io::repeat(0)).unwrap_err().kind(),
        ErrorKind::InvalidData
    );
}
