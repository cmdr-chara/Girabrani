//! Read lyrics on demand, not on startup or during ordinary title searches.
use super::{Filter, index::RowStamp, phrase};
use crate::{State, Tab, lyrics::OfflineLyrics, track_reader::TrackReader};
use std::{
    borrow::Cow,
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(PartialEq)]
struct Source {
    index: usize,
    revision: u64,
    imported: Option<Arc<str>>,
    title: Cow<'static, str>,
}

struct Request {
    id: usize,
    query: String,
    sources: Arc<[Source]>,
}

struct Worker {
    reader: TrackReader,
    pending: Arc<Mutex<Option<Request>>>,
    catalog: u64,
    options: OfflineLyrics,
}

#[derive(Default)]
pub(crate) struct LyricSearch {
    worker: Option<Worker>,
    stamp: Option<(RowStamp, u64)>,
    sources: Arc<[Source]>,
    query: String,
    pub(super) id: usize,
    pub(super) hits: Vec<(usize, phrase::Snippet)>,
    pub(super) scanning: bool,
}

impl State {
    // Offscreen captures have no AppHandle. The demo verses are already local.
    #[cfg(feature = "capture")]
    pub(crate) fn preview_lyric_search(&mut self, phrase: &str) {
        self.tab = Tab::Search;
        self.search_filter = Filter::Lyrics;
        self.search_query = rune::TextEdit::new(phrase);
        let query = phrase::normalize(phrase);
        self.lyric_search.hits = self
            .library_ids()
            .filter_map(|i| {
                let lines = crate::lyrics::demo_lines(i);
                Some((i, phrase::Verse::new(lines).snippet(&query)?))
            })
            .collect();
    }

    pub(crate) fn poll_lyric_search(&mut self) -> bool {
        if self.tab != Tab::Search
            || self.search_filter != Filter::Lyrics
            || self.search_query.text.trim().is_empty()
        {
            if self.lyric_search.worker.is_some() {
                self.lyric_search = LyricSearch::default();
            }
            return false;
        }
        let query = self.search_query.text.trim();
        let Some(handle) = &self.handle else {
            return false;
        };
        let stamp = (self.row_stamp(), self.lyrics.revision());
        let catalog = self.catalog.revision();
        let options = OfflineLyrics::new(self);
        let search = &self.lyric_search;
        let reset = search
            .worker
            .as_ref()
            .is_none_or(|w| w.catalog != catalog || w.options != options);
        if !reset && search.stamp == Some(stamp) && search.query == query {
            return false;
        }
        if reset {
            self.lyric_search.worker = Some(Worker::new(handle.clone(), catalog, options));
        }
        // Reuse this snapshot across keystrokes. Only renamed titles need a copy.
        if self.lyric_search.stamp != Some(stamp) {
            let sources: Arc<[Source]> = self
                .matching_rows("")
                .iter()
                .map(|&index| {
                    let track = &self.lyrics[index];
                    let title = &self.catalog.tracks()[index].title;
                    Source {
                        index,
                        revision: track.revision,
                        imported: track.source.clone(),
                        title: match girabrani_library::local_track(index) {
                            Some(local) if local.title == *title => Cow::Borrowed(&local.title),
                            _ => Cow::Owned(title.clone()),
                        },
                    }
                })
                .collect();
            self.lyric_search.stamp = Some(stamp);
            if !reset && self.lyric_search.query == query && self.lyric_search.sources == sources {
                return false;
            }
            self.lyric_search.sources = sources;
        }
        let search = &mut self.lyric_search;
        let worker = search.worker.as_ref().unwrap();
        search.id = girabrani_library::next_revision() as usize;
        search.query = query.into();
        search.hits.clear();
        let query = phrase::normalize(query);
        search.scanning = !query.is_empty() && !search.sources.is_empty();
        if search.scanning {
            *worker.pending.lock().unwrap() = Some(Request {
                id: search.id,
                query,
                sources: search.sources.clone(),
            });
            worker.reader.request(search.id);
        } else {
            worker.reader.cancel();
        }
        true
    }
}

impl Worker {
    fn new(handle: rune::AppHandle<State>, catalog: u64, options: OfflineLyrics) -> Self {
        let pending = Arc::new(Mutex::new(None::<Request>));
        let latest = pending.clone();
        let offline = options.clone();
        let mut cache = Cache::default();
        let reader = TrackReader::new(move |id, current| {
            let Some(job) = latest.lock().unwrap().take_if(|job| job.id == id) else {
                return;
            };
            let publish = |batch: Vec<_>, scanning| {
                handle.update(move |s, _| {
                    if s.lyric_search.id == id {
                        s.lyric_search.hits.extend(batch);
                        s.lyric_search.scanning = scanning;
                    }
                });
            };
            let mut batch = Vec::new();
            let mut last = Instant::now();
            for source in job.sources.iter() {
                if !current() {
                    return;
                }
                if let Some(snippet) = cache.find(source, &offline, &job.query) {
                    batch.push((source.index, snippet));
                    if last.elapsed() >= Duration::from_millis(150) {
                        publish(std::mem::take(&mut batch), true);
                        last = Instant::now();
                    }
                }
            }
            publish(batch, false);
        });
        Self {
            reader,
            pending,
            catalog,
            options,
        }
    }
}

// Keep only searchable text, never audio handles or word timing. Above the
// budget we still search every remaining track without retaining its text.
#[derive(Default)]
struct Cache {
    tracks: HashMap<usize, (u64, phrase::Verse)>,
    bytes: usize,
}

impl Cache {
    fn find(
        &mut self,
        source: &Source,
        offline: &OfflineLyrics,
        query: &str,
    ) -> Option<phrase::Snippet> {
        if let Some((revision, verse)) = self.tracks.get(&source.index)
            && *revision == source.revision
        {
            return verse.snippet(query);
        }
        if let Some((_, old)) = self.tracks.remove(&source.index) {
            self.bytes -= old.bytes();
        }
        let lines = offline.read(source.index, source.imported.as_deref(), &source.title);
        let verse = phrase::Verse::new(&lines);
        let hit = verse.snippet(query);
        if self.tracks.len() < 65_536 && self.bytes + verse.bytes() <= 32 * 1024 * 1024 {
            self.bytes += verse.bytes();
            self.tracks.insert(source.index, (source.revision, verse));
        }
        hit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::tap;
    use rune::{App, AppSpec, TextEdit};

    fn search() -> rune::Runtime<State> {
        let size = (430., 840.);
        let app = App::new(AppSpec {
            poll: Some(crate::poll),
            ..AppSpec::new("Girabrani", size, State::default, crate::view)
        });
        let handle = app.handle();
        let mut rt = app.headless_runtime(size, rune::Env::default());
        rt.set_system_reduced_motion(true);
        rt.state.handle = Some(handle);
        rt.state.catalog = girabrani_library::Catalog::album();
        rt.state.tab = Tab::Search;
        rt.state.search_query = TextEdit::new("caffe senza");
        rt.state.lyrics[2].replace(girabrani_lyrics::read_document(
            "[00:01]Caffè,\n[00:02]senza zucchero".as_bytes(),
        ));
        rt.frame(0.);
        assert!(rt.state.lyric_search.worker.is_none());
        tap(&mut rt, "filter-Lyrics");
        rt
    }

    fn finish(rt: &mut rune::Runtime<State>) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            rt.frame(0.016);
            assert!(rt.panic_report().is_none());
            if !rt.state.lyric_search.scanning {
                break;
            }
            assert!(Instant::now() < deadline);
            std::thread::yield_now();
        }
    }

    #[test]
    fn imported_lyrics_override_the_demo_and_refresh_after_edits() {
        let mut rt = search();
        finish(&mut rt);
        assert!(rt.find("found-lyric-2").is_some());
        assert!(rt.state.lyric_search.hits[0].1.text.contains("Caffè"));
        rt.update(|s, _| s.lyrics[2].replace(None));
        finish(&mut rt);
        assert!(rt.state.lyric_search.hits.is_empty());
        rt.update(|s, _| s.search_query = TextEdit::new("resta la cenere"));
        finish(&mut rt);
        assert!(rt.find("found-lyric-2").is_some());
        tap(&mut rt, "clear-search");
        assert!(rt.state.lyric_search.worker.is_none());
        assert!(rt.state.lyric_search.hits.is_empty());
    }

    #[test]
    fn latest_phrase_wins_and_only_visible_matches_enter_the_queue() {
        let mut rt = search();
        rt.update(|s, _| {
            s.search_query = TextEdit::new("train cuts");
            s.settings.filter.minimum_rating = 1;
            s.ratings[1] = 5;
            s.lyrics[3].replace(girabrani_lyrics::read_document("train cuts".as_bytes()));
        });
        finish(&mut rt);
        assert_eq!(rt.state.lyric_search.hits.len(), 1);
        assert!(rt.find("found-lyric-1").is_some());
        rt.state.output = Some(crate::Output::new(Arc::new(|_, _, _| {})));
        tap(&mut rt, "found-lyric-1");
        assert_eq!(rt.state.queue, [1]);
        assert_eq!(rt.state.selected, 1);
        assert_eq!(rt.state.pages.searches, ["train cuts"]);
    }
}
