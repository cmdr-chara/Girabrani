//! Keep artwork downloads in the probe's private cache, outside backups.
use super::*;
mod missing;
use missing::missing_covers;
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
    pub(super) fn reset_results(&mut self) {
        // A missing-covers batch can keep running after the picker closes.
        if self.batch.is_none() {
            self.revision += 1;
        }
        self.results = Results::Idle;
    }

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
        self.reset_results();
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

    fn select_cover(&mut self, index: Option<usize>, cover: Option<usize>) {
        self.pages.artwork.clear(index);
        if let Some(id) = index {
            self.pages.covers[id] = cover;
        } else {
            self.pages.covers.fill(cover);
        }
        #[cfg(target_os = "android")]
        self.publish_artwork();
        self.save_settings();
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
        picker.reset_results();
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
        let origin = self.pages.current();
        if !matches!(origin, Some(Route::Online(i) | Route::Artwork(i)) if i == index) {
            return;
        }
        let picker = &mut self.pages.artwork;
        picker.batch = None;
        picker.revision += 1;
        let revision = picker.revision;
        let directory = picker.directory.clone();
        picker.results = Results::Loading;
        std::thread::spawn(move || {
            let result = directory.and_then(|dir| cache(&dir, &fetch()?));
            handle.update(move |s, tx| {
                if s.pages.artwork.revision != revision || s.pages.current() != origin {
                    return;
                }
                let Some((name, cover)) = result else {
                    s.pages.artwork.results = Results::Failed;
                    return;
                };
                if let Some(id) = index {
                    s.install_artwork(id, &name, &cover);
                } else {
                    for id in 0..girabrani_library::track_count() {
                        s.install_artwork(id, &name, &cover);
                    }
                }
                s.pages.artwork.results = Results::Idle;
                #[cfg(target_os = "android")]
                s.publish_artwork();
                s.save_settings();
                if origin == Some(Route::Artwork(index)) {
                    tx.scroll_to_instant("page-body", 0., 0.);
                    return;
                }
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
    let disabled = loading || query.is_empty();
    let submit = l
        .pill("search-art", t.search_short)
        .px(16.)
        .disabled(disabled)
        .opacity(if disabled { 0.55 } else { 1. })
        .on_press(search);
    let field = l.search_field(input).px(14.).gap(8.);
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
    let mut body = col()
        .w_full()
        .gap(14.)
        .children(index.map(|id| track_context(s, id, l).pb(4.)))
        .child(controls);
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
        _ => body = body.child(field_hint(t.art_search, l)),
    }
    body.child(commands(vec![pick_image(index, l, t)], l))
}

fn pick_image(index: Option<usize>, l: Layout, t: &Strings) -> El {
    command(row().key("pick-art"), &PICTURE, t.pick_art, l).on_press(
        move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            let revision = s.pages.artwork.revision;
            let origin = s.pages.current();
            let options =
                rune::FileDialogOptions::default().filter("JPEG / PNG", &["jpg", "jpeg", "png"]);
            tx.pick_file(options, move |s: &mut State, result, _| {
                if s.pages.current() != origin || s.pages.artwork.revision != revision {
                    return;
                }
                match result {
                    Ok(Some(file)) => s.import_artwork(index, move || read(file.reader().ok()?)),
                    Ok(None) => {}
                    Err(_) => s.pages.artwork.results = Results::Failed,
                }
            });
        },
    )
}

pub(super) fn grid(s: &State, index: Option<usize>, l: Layout, t: &Strings, width: f32) -> El {
    let picker = &s.pages.artwork;
    let loading = matches!(picker.results, Results::Loading);
    let mut body = col().w_full().gap(12.);
    let reset = index.map_or_else(
        || picker.saved.iter().any(Option::is_some) || s.pages.covers.iter().any(Option::is_some),
        |id| picker.saved[id].is_some() || s.pages.covers[id].is_some(),
    );
    let reset = el()
        .key("original")
        .role("button")
        .label(t.original)
        .help(t.original)
        .size(48., 48.)
        .center()
        .radius(24.)
        .focusable(true)
        .press_on_return()
        .disabled(!reset || loading)
        .opacity(if reset && !loading { 1. } else { 0.35 })
        .hover_fill(l.primary.alpha(0.08))
        .press_fill(l.accent.alpha(0.14))
        .on_press(move |s: &mut State| s.select_cover(index, None))
        .child(rune::icon(&RESTORE, 21.).color(l.accent));
    let context = match index {
        Some(id) => track_context(s, id, l),
        None => field_hint(t.art_all, l),
    };
    body = body.child(
        row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(col().w(0.).min_w(0.).grow(1.).child(context))
            .child(reset),
    );
    if loading {
        return body.child(note(t.loading, l));
    }
    let online = command(row().key("online"), &crate::navigation::SEARCH, t.online, l)
        .on_press(move |s: &mut State, tx: &mut Tx| s.show(Route::Online(index), tx))
        .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary));
    body = body.child(commands(vec![pick_image(index, l, t), online], l));
    if matches!(picker.results, Results::Failed) {
        body = body.child(note(t.art_failed, l));
    }
    if index.is_none() && girabrani_library::local_track(0).is_some() {
        body = body.child(missing_covers(s, l, t));
    }

    let id = index.unwrap_or(0);
    if picker.saved.get(id).is_some_and(Option::is_some)
        && (index.is_some() || picker.saved.iter().all(|name| name == &picker.saved[id]))
    {
        body = body.child(
            row()
                .w_full()
                .role("radio")
                .label(t.custom_cover)
                .checked(true)
                .center_y()
                .gap(12.)
                .px(8.)
                .child(
                    el().size(56., 56.)
                        .radius(12.)
                        .pixels(art::sleeve(s.cover_id(id))),
                )
                .child(
                    l.preference_label(t.custom_cover, 16., 560., l.primary)
                        .grow(1.)
                        .min_w(0.),
                )
                .child(l.radio(true)),
        );
    }

    let selected = match index {
        Some(id) => Some(s.cover_id(id)),
        None => s
            .pages
            .covers
            .first()
            .copied()
            .flatten()
            .filter(|&id| s.pages.covers.iter().all(|&v| v == Some(id))),
    };
    let total = s.catalog.tracks().len().min(s.pages.covers.len());
    let gap = 10.;
    let columns = (((width + gap) / (132. + gap)) as usize).clamp(2, 5);
    let side = ((width + gap) / columns as f32 - gap).max(48.);
    let rows = total.div_ceil(columns);
    let line = move |s: &State, at: usize| {
        let start = at * columns;
        let mut line = row().w_full().gap(gap).pb(gap);
        for i in start..(start + columns).min(total) {
            let checked = selected == Some(i);
            let mut item = el()
                .size(side, side)
                .radius(16.)
                .continuous_corners()
                .pixels(art::tile(i))
                .key(format!("cover-{i}"))
                .label(&s.catalog.tracks()[i].title)
                .role("radio")
                .focusable(true)
                .press_on_return()
                .checked(checked)
                .on_press(move |s: &mut State| s.select_cover(index, Some(i)));
            if checked {
                item = item.border(3., l.accent).child(
                    el().absolute(side - 40., 8.)
                        .size(32., 32.)
                        .radius(16.)
                        .center()
                        .fill(l.accent)
                        .child(rune::icon(&crate::look::CHECK, 20.).color(l.on_accent())),
                );
            }
            line = line.child(item);
        }
        line
    };
    let grid = col().key("cover-grid").w_full();
    let grid = if rows <= 12 {
        grid.children((0..rows).map(|at| line(s, at)))
    } else {
        // Only visible covers and their neighbours request a larger tile.
        grid.virtual_rows_version((total, columns, side.to_bits(), index))
            .virtual_rows_key_with(
                rows,
                side + gap,
                |_: &State, at, emit| crate::row_key(format_args!("cover-row-{at}"), emit),
                line,
            )
            .virtual_overscan(0.5, 0.25)
    };
    body.child(section(t.from_library, l)).child(grid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn returning_from_online_search_discards_pending_results() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| {
            tx.instant();
            s.show(Route::Artwork(Some(1)), tx);
            s.show(Route::Online(Some(1)), tx);
            s.pages.artwork.results = Results::Loading;
        });
        rt.frame(0.016);
        let revision = rt.state.pages.artwork.revision;
        tap(&mut rt, "page-back");
        rt.frame(0.016);
        assert_ne!(rt.state.pages.artwork.revision, revision);
        assert!(matches!(rt.state.pages.artwork.results, Results::Idle));
        assert!(rt.find("cover-0").is_some());
        assert!(rt.find("pick-art").is_some());
    }

    #[test]
    fn search_keeps_room_for_the_query_and_submit_button() {
        for style in crate::settings::STYLES {
            for (width, scale) in [(320., 2.), (390., 1.), (1440., 1.)] {
                let mut rt = album_runtime(width, 844., scale);
                rt.update(move |s, tx| {
                    tx.instant();
                    s.style = style;
                    s.show(Route::Online(Some(1)), tx);
                });
                rt.frame(0.016);
                let [x, y, w, h] = rt.presented("art-query").unwrap().0;
                let [left, top, button, _] = rt.presented("search-art").unwrap().0;
                assert!(w >= 120., "{style:?} {width} {scale}: query width {w}");
                assert!(x + w <= left || y + h <= top);
                assert!(button >= 44. && left + button <= width);
                assert!(rt.find("pick-art").is_some());
                assert!(rt.take_url_requests().is_empty());
            }
        }
    }

    #[test]
    fn only_nearby_cover_rows_mount_and_the_choice_survives_scrolling() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| {
            s.catalog = girabrani_library::Catalog::fixture(1000);
            s.ratings.items.resize(1000, 0);
            s.favorites.items.resize(1000, false);
            s.pages.covers.items.resize(1000, None);
            s.pages.artwork.saved.items.resize(1000, None);
            s.query = Default::default();
            s.tab = crate::Tab::Library;
            s.collection = library::Page::Songs;
            s.show(Route::Artwork(Some(1)), tx);
        });
        rt.frame(0.016);
        assert!(rt.find("cover-999").is_none());
        tap(&mut rt, "cover-0");
        assert_eq!(rt.state.cover_id(1), 0);
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 200_000.));
        rt.frame(0.016);
        assert!(rt.find("cover-0").is_none());
        assert!(rt.find("cover-999").is_some());
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 0.));
        rt.frame(0.016);
        assert_eq!(rt.state.cover_id(1), 0);
        tap(&mut rt, "original");
        assert_eq!(rt.state.cover_id(1), 1);
    }
}
