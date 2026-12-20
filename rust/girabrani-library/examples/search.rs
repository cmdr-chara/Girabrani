use girabrani_library::Catalog;
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let queries = ["  AUROra ", "0042", "Trio 12", "absent"];
    for size in [10_000, 50_000] {
        let library = Catalog::fixture(size);
        for iteration in 0..220 {
            let query = iteration % queries.len();
            let start = Instant::now();
            let results = black_box(library.search(black_box(queries[query])));
            let nanos = start.elapsed().as_nanos();
            if iteration < queries.len() {
                let ids: Vec<_> = results
                    .tracks
                    .iter()
                    .map(|&i| library.tracks()[i].id.to_string())
                    .collect();
                eprintln!(
                    "{size},{query},{},{}",
                    results.artists.join("|"),
                    ids.join(",")
                );
            }
            if iteration >= 120 {
                println!("rust,{size},{query},{nanos},{}", results.tracks.len());
            }
        }
    }
}
