//! Export the native demo studies for the Girabrani web player.
use std::{env, fs, io, path::PathBuf};

fn main() -> io::Result<()> {
    let output = PathBuf::from(env::args_os().nth(1).expect("missing output directory"));
    for (id, (title, artist)) in girabrani_library::ALBUM.iter().enumerate() {
        fs::write(
            output.join(format!("{id}.wav")),
            girabrani_audio::study_wav(id),
        )?;
        let peaks = girabrani_audio::waveform(id).map(|peak| (peak * 100.0).round() as u8);
        let duration = girabrani_library::study_duration_ms(id);
        println!("{id}\t{title}\t{artist}\t{duration}\t{peaks:?}");
    }
    Ok(())
}
