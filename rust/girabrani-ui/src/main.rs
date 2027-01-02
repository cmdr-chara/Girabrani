// Only development and capture builds need a Windows console.
#![cfg_attr(
    all(windows, not(debug_assertions), not(feature = "capture")),
    windows_subsystem = "windows"
)]

fn main() {
    #[cfg(all(target_os = "linux", not(target_env = "ohos")))]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--youtube-webkit")) {
        return girabrani_platform::services::youtube_player::run_webkit();
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if girabrani_platform::setup::is_setup() {
        return girabrani_ui::start_setup();
    }
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--open"))
        && let Err(error) = open_files()
    {
        eprintln!("Girabrani: {error}");
        std::process::exit(2);
    }
    #[cfg(feature = "capture")]
    match std::env::args().nth(1).as_deref() {
        Some("--bench-scroll") => return girabrani_ui::measure_scroll(),
        Some("--bench-phone") => return girabrani_ui::measure_phone(),
        Some("--bench-settings") => return girabrani_ui::measure_settings(),
        Some("--bench-dock") => return girabrani_ui::measure_dock(),
        Some("--bench-library") => return girabrani_ui::measure_library(),
        Some("--bench-120") => return girabrani_ui::measure_120(),
        _ => {}
    }
    girabrani_ui::start();
}

#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
fn open_files() -> Result<(), String> {
    let paths: Vec<_> = if girabrani_platform::music::launched_window() {
        girabrani_platform::music::read_selection(std::io::stdin().lock())
            .map_err(|e| e.to_string())?
    } else {
        std::env::args_os()
            .skip(2)
            .map(std::path::PathBuf::from)
            .collect()
    };
    if paths.is_empty() {
        return Err("usage: girabrani-ui --open <audio files>".into());
    }
    girabrani_ui::load_tracks(&paths).map_err(|(index, error)| {
        girabrani_platform::music::invalid_track(index);
        format!("{}: {error}", paths[index].display())
    })
}
