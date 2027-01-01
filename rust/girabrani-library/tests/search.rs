use girabrani_library::{Catalog, TextIndex};
use std::hint::black_box;
use std::time::{Duration, Instant};

fn median<T>(runs: usize, mut run: impl FnMut() -> T) -> Duration {
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let start = Instant::now();
        black_box(run());
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    samples[runs / 2]
}

/// cargo test --release -p girabrani-library --test search -- --ignored --nocapture
#[test]
#[ignore = "manual timings on a large library"]
fn large_library() {
    let catalog = Catalog::fixture(50_000);
    let cold = median(7, || TextIndex::new(&catalog, &[], &[]).matches("auorra"));
    println!("first fuzzy search including index construction: {cold:?} (50k tracks)");
    let index = TextIndex::new(&catalog, &[], &[]);
    for query in ["aurora", "auorra", "trio auorra", "unmatched"] {
        let time = median(51, || index.matches(black_box(query)));
        println!("{query}: {time:?} median search (50k tracks)");
    }

    // Visit every ID in a deterministic order unrelated to the title sort.
    let ids = (0..10_000).map(|id| id * 37 % 10_000);
    let time = median(5, || catalog.possible_duplicates(ids.clone()));
    println!("duplicates: {time:?} median scan (10k tracks)");
}

#[test]
#[ignore = "manual timings while typing"]
fn typing() {
    let catalog = Catalog::fixture(50_000);
    let cold = median(21, || {
        TextIndex::new(&catalog, &[], &[]).matches_incremental("a")
    });
    println!("first character including index construction: {cold:?}");
    let mut index = TextIndex::new(&catalog, &[], &[]);
    let queries = ["a", "au", "aur", "auro", "auror", "aurora"];
    let full = median(51, || {
        for query in queries {
            black_box(index.matches(query));
        }
    });
    let incremental = median(51, || {
        for query in queries {
            black_box(index.matches_incremental(query));
        }
    });
    println!("typing aurora on 50k tracks: full scans {full:?}, incremental {incremental:?}");
}
