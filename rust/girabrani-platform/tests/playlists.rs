#![cfg(not(any(target_os = "ios", target_os = "android")))]

use girabrani_platform::music::{export_playlist, import_playlist};
use std::fs;

#[test]
fn relative_playlists_round_trip_by_path_and_keep_the_previous_file_on_error() {
    let root = std::env::temp_dir().join(format!("girabrani-m3u-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    fs::create_dir(root.join("Live")).unwrap();
    let wav = girabrani_audio::fixture_wav();
    let tracks = ["#01.wav", " Caffè.wav", "Live/#01.wav"].map(|name| {
        let path = root.join(name);
        fs::write(&path, &wav).unwrap();
        girabrani_audio::inspect(&path).unwrap()
    });
    girabrani_library::start_session(tracks.into()).unwrap();
    fs::write(root.join("outside.wav"), &wav).unwrap();
    let file = root.join("Sera.m3u8");
    fs::write(&file, "\u{feff}#EXTM3U\r\nLive\\#01.wav\r\n./#01.wav\nLive/#01.wav\nmissing.wav\noutside.wav\nhttps://example.invalid/clip.wav\n").unwrap();
    assert_eq!(import_playlist(&file).unwrap(), (vec![2, 0], 3));
    for destination in [file, root.join("Live/Sera.m3u")] {
        export_playlist(&destination, &[2, 1, 0]).unwrap();
        let text = fs::read_to_string(&destination).unwrap();
        assert!(!text.contains("girabrani-m3u"));
        assert_eq!(import_playlist(&destination).unwrap(), (vec![2, 1, 0], 0));
        assert!(export_playlist(&destination, &[1, 300]).is_err());
        assert_eq!(fs::read_to_string(destination).unwrap(), text);
    }
    fs::remove_dir_all(root).unwrap();
}
