//! Keep artwork downloads in the probe's private cache, outside backups.
use super::*;
mod missing;
pub(super) use missing::missing_covers;
use rune::prefs::{FromPrefsValue, Prefs};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

struct Release {
    artist: String,
    title: String,
    album: String,
    url: String,
}

struct Candidate {
    release: Release,
    thumb: rune::Pixels,
}

#[derive(Default)]
enum Results {
    #[default]
    Idle,
    Loading,
    Ready(String, Vec<Candidate>),
    Failed,
}

#[derive(Default)]
pub(crate) struct Picker {
    grid_requested: bool,
    pub(super) grid_ready: bool,
    pub(super) directory: Option<PathBuf>,
    pub saved: crate::PerTrack<Option<String>>,
    query: TextEdit,
    results: Results,
    revision: u64,
    batch: Option<missing::Batch>,
}

const MAX_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) fn read(input: impl Read) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_BYTES).then_some(bytes)
}

impl Picker {
    pub(crate) fn load(prefs: &Prefs, data: &crate::settings::Snapshot) -> Self {
        let directory = prefs
            .path()
            .and_then(Path::parent)
            .map(|path| path.join("covers"));
        let mut picker = Self {
            directory,
            ..Self::default()
        };
        if let Some(dir) = &picker.directory
            && let Some(names) = data
                .get("cover-cache")
                .and_then(Vec::<Option<String>>::from_prefs_value)
        {
            for (i, name) in names
                .into_iter()
                .take(girabrani_library::track_count())
                .enumerate()
            {
                if let Some(name) = name
                    && name.len() == 16
                    && name.bytes().all(|byte| byte.is_ascii_hexdigit())
                    && let Ok(file) = fs::File::open(dir.join(&name))
                    && let Some(bytes) = read(file)
                    && let Some(cover) = art::decode_cover(&bytes)
                {
                    art::install_cover(i, &cover);
                    picker.saved[i] = Some(name);
                }
            }
        }
        picker
    }

    pub(crate) fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    pub(crate) fn clear(&mut self, index: Option<usize>) {
        self.batch = None;
        self.revision += 1;
        if let Some(i) = index {
            self.saved[i] = None;
        } else {
            self.saved.fill(None);
        }
    }
}

fn releases(query: &str, album: bool) -> Option<Vec<Release>> {
    let json = girabrani_platform::artwork_search(query, album)?;
    let root = rune::rune_json::parse_owned(&json).ok()?;
    let results = root.get("results")?.as_array()?;
    let mut items = Vec::new();
    for item in results.iter().take(6) {
        let field = |key| item.get(key)?.as_str();
        if let (Some(artist), Some(url)) = (field("artistName"), field("artworkUrl100")) {
            items.push(Release {
                artist: artist.to_owned(),
                title: field("trackName").unwrap_or_default().to_owned(),
                album: field("collectionName").unwrap_or_default().to_owned(),
                url: url.to_owned(),
            });
        }
    }
    (results.is_empty() || !items.is_empty()).then_some(items)
}

fn preview(release: Release) -> Option<Candidate> {
    let bytes = girabrani_platform::artwork_image(&release.url, false)?;
    let rgba = rune::image::raster_rgba_cover(
        &bytes,
        100,
        rune::image::ImageLimits::new().with_max_source_pixels(1_048_576),
    )
    .ok()?;
    Some(Candidate {
        release,
        thumb: rune::Pixels::from_rgba(100, 100, rgba),
    })
}

fn candidates(query: &str, album: bool) -> Option<Vec<Candidate>> {
    let mut releases = releases(query, album)?;
    let mut seen = std::collections::HashSet::new();
    releases.retain(|r| seen.insert(r.url.clone()));
    if releases.is_empty() {
        return Some(Vec::new());
    }
    // Fetch at most six distinct previews concurrently, keeping iTunes' order.
    let items: Vec<_> = std::thread::scope(|scope| {
        let jobs: Vec<_> = releases
            .into_iter()
            .map(|r| scope.spawn(move || preview(r)))
            .collect();
        jobs.into_iter()
            .filter_map(|job| job.join().ok().flatten())
            .collect()
    });
    (!items.is_empty()).then_some(items)
}

fn cache(dir: &Path, bytes: &[u8]) -> Option<(String, art::Cover)> {
    let decoded = art::decode_cover(bytes)?;
    Some((store(dir, bytes)?, decoded))
}

/// Keeps an image under the hash of its bytes.
pub(super) fn store(dir: &Path, bytes: &[u8]) -> Option<String> {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(bytes);
    let name = format!("{:016x}", hash.finish());
    fs::create_dir_all(dir).ok()?;
    let file = dir.join(&name);
    let tmp = dir.join(format!("{name}.{:?}.tmp", std::thread::current().id()));
    if fs::write(&tmp, bytes)
        .and_then(|_| fs::rename(&tmp, &file))
        .is_err()
    {
        let _ = fs::remove_file(tmp);
        return None;
    }
    Some(name)
}

impl State {
    fn install_artwork(&mut self, i: usize, name: &str, cover: &art::Cover) {
        art::install_cover(i, cover);
        self.pages.covers[i] = None;
        self.pages.artwork.saved[i] = Some(name.to_owned());
    }

    pub(super) fn prepare_cover_grid(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.pages.artwork.grid_requested {
            return;
        }
        self.pages.artwork.grid_requested = true;
        // Present cached thumbnails immediately. Decode larger images once,
        // away from the first frame and the input event handler.
        std::thread::spawn(move || {
            for i in 0..girabrani_library::track_count() {
                art::large(i);
            }
            handle.update(|s, tx| {
                tx.instant();
                s.pages.artwork.grid_ready = true;
            });
        });
    }

    pub(super) fn prepare_artwork(&mut self, index: Option<usize>) {
        let query = index.map_or_else(
            || match girabrani_library::local_track(0) {
                Some(track) => track.album.clone().unwrap_or_else(|| track.title.clone()),
                None => library::ALBUM_TITLE.to_owned(),
            },
            |i| {
                let artist = self.catalog.artist(i);
                let title = &self.catalog.tracks()[i].title;
                if artist == "—" {
                    title.clone()
                } else {
                    format!("{artist} {title}")
                }
            },
        );
        let picker = &mut self.pages.artwork;
        picker.batch = None;
        picker.query = TextEdit::new(&query);
        picker.results = Results::Idle;
        picker.revision += 1;
    }

    fn search_artwork(&mut self, index: Option<usize>, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let picker = &mut self.pages.artwork;
        let query = picker.query.text.trim().to_owned();
        if query.is_empty() || matches!(picker.results, Results::Loading) {
            return;
        }
        tx.blur();
        tx.scroll_to_instant("page-body", 0., 0.);
        picker.revision += 1;
        let revision = picker.revision;
        picker.results = Results::Loading;
        std::thread::spawn(move || {
            let results = candidates(&query, index.is_none())
                .map_or(Results::Failed, |items| Results::Ready(query, items));
            handle.update(move |s, _| {
                if s.pages.artwork.revision == revision {
                    s.pages.artwork.results = results;
                }
            });
        });
    }

    fn import_artwork(
        &mut self,
        index: Option<usize>,
        fetch: impl FnOnce() -> Option<Vec<u8>> + Send + 'static,
    ) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let picker = &mut self.pages.artwork;
        picker.revision += 1;
        let revision = picker.revision;
        let directory = picker.directory.clone();
        picker.results = Results::Loading;
        std::thread::spawn(move || {
            let result = directory.and_then(|dir| cache(&dir, &fetch()?));
            handle.update(move |s, tx| {
                if s.pages.artwork.revision != revision
                    || s.pages.current() != Some(Route::Online(index))
                {
                    return;
                }
                let Some((name, cover)) = result else {
                    s.pages.artwork.results = Results::Failed;
                    return;
                };
                for i in 0..girabrani_library::track_count() {
                    if index.is_none_or(|id| id == i) {
                        s.install_artwork(i, &name, &cover);
                    }
                }
                #[cfg(target_os = "android")]
                s.publish_artwork();
                s.save_settings();
                // Reveal the selected image when returning to the grid.
                if let Some((Route::Artwork(_), offset)) = s.pages.stack.iter_mut().rev().nth(1) {
                    *offset = 0.;
                }
                s.leave(tx);
            });
        });
    }
}

pub(super) fn page(s: &State, index: Option<usize>, l: Layout, t: &Strings, width: f32) -> El {
    let picker = &s.pages.artwork;
    let search = move |s: &mut State, tx: &mut Tx| s.search_artwork(index, tx);
    let input = rune::text_input(&picker.query, l.search_font())
        .key("art-query")
        .single_line()
        .label(t.online)
        .placeholder(t.search_short, l.secondary)
        .color(l.primary)
        .on_edit(|s: &mut State| &mut s.pages.artwork.query)
        .on_submit(search);
    let loading = matches!(picker.results, Results::Loading);
    let query = picker.query.text.trim();
    let submit = inline_action("search-art", t.search_short, l)
        .disabled(loading || query.is_empty())
        .on_press(search);
    let field = l.search_field(input);
    let controls = if width >= 330. * l.scale {
        row()
            .w_full()
            .gap(8.)
            .center_y()
            .child(field.w(0.).min_w(0.).grow(1.))
            .child(submit)
    } else {
        col()
            .w_full()
            .gap(8.)
            .child(field.w_full())
            .child(submit.w_full())
    };
    let mut body = col().w_full().gap(10.).child(controls);
    if loading {
        return body.child(note(t.loading, l));
    }
    if index.is_none() {
        body = body.child(note(t.art_all, l));
    }
    match &picker.results {
        Results::Ready(term, items) if term == query => {
            if items.is_empty() {
                body = body.child(note(t.empty, l));
            }
            for (i, item) in items.iter().enumerate() {
                let release = &item.release;
                let album = if release.album.is_empty() {
                    &release.title
                } else {
                    &release.album
                };
                let url = release.url.clone();
                body = body.child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(14.)
                        .px(8.)
                        .py(8.)
                        .radius(14.)
                        .key(format!("art-result-{i}"))
                        .role("button")
                        .focusable(true)
                        .press_on_return()
                        .hover_fill(l.primary.alpha(0.06))
                        .label(format!("{} · {album}", release.artist))
                        .press_fill(l.accent.alpha(0.14))
                        .child(el().size(84., 84.).radius(10.).pixels(&item.thumb))
                        .child(
                            col()
                                .grow(1.)
                                .min_w(0.)
                                .gap(4.)
                                .child(l.preference_label(album, 16., 590., l.primary).max_lines(2))
                                .child(
                                    l.preference_label(&release.artist, 14., 450., l.secondary)
                                        .max_lines(2),
                                ),
                        )
                        .on_press(move |s: &mut State| {
                            let url = url.clone();
                            s.import_artwork(index, move || {
                                girabrani_platform::artwork_image(&url, true)
                            });
                        }),
                );
            }
        }
        Results::Failed => body = body.child(note(t.art_failed, l)),
        _ => body = body.child(note(t.art_search, l)),
    }
    body.child(
        entry("pick-art", t.pick_art, l).on_press(move |_: &mut State, tx: &mut Tx| {
            let options =
                rune::FileDialogOptions::default().filter("JPEG / PNG", &["jpg", "jpeg", "png"]);
            tx.pick_file(options, move |s: &mut State, result, _| match result {
                Ok(Some(file)) => s.import_artwork(index, move || read(file.reader().ok()?)),
                Ok(None) => {}
                Err(_) => s.pages.artwork.results = Results::Failed,
            });
        }),
    )
}
