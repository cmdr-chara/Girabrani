use girabrani_audio::{Loop, fixture_wav};
use std::{hint::black_box, time::Instant};

fn main() {
    let wav = fixture_wav();
    if let Some(path) = std::env::args_os().nth(1) {
        std::fs::write(path, wav).expect("write probe WAV");
        return;
    }
    let mut player = Loop::decode_fixture(wav).expect("decode probe WAV");
    let mut buffer = [0.0; 960];
    for i in 0..6100 {
        let start = Instant::now();
        player.render(black_box(&mut buffer));
        let nanos = start.elapsed().as_nanos();
        black_box(&buffer);
        if i >= 100 {
            println!("audio,48000,480,{nanos},{}", buffer.len());
        }
    }
}
