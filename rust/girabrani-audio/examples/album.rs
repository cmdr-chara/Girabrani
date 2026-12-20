use std::{fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    let raw = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/android/res/raw"));
    fs::create_dir_all(&raw)?;
    let mut manifest = String::new();
    for (index, (title, artist)) in girabrani_library::ALBUM.into_iter().enumerate() {
        fs::write(
            raw.join(format!("study_{index}.wav")),
            girabrani_audio::study_wav(index),
        )?;
        manifest.push_str(&format!("{title}\t{artist}\n"));
    }
    fs::write(raw.join("album.tsv"), manifest)
}
