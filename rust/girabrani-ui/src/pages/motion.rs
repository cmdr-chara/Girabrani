//! Local silent loops are bound to the collection, independent of track and lock-screen art.
use super::*;
use crate::settings::Snapshot;
use rune::prefs::{FromPrefsValue, ToPrefsValue};
use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hasher},
    io::Read,
    path::Path,
};

const STORE: &str = "video-covers-v1";
const LIMIT: u64 = 32_000_000;
const ANCHORS: [rune::Align; 3] = [rune::Align::Start, rune::Align::Center, rune::Align::End];

struct Clip {
    name: String,
    anchor: usize,
    centered: bool,
}

#[derive(Default)]
pub(crate) struct Covers {
    clips: BTreeMap<String, Clip>,
    banner: Playback,
    pub(super) logo: Playback,
    revision: u64,
    loading: bool,
    pub(super) failed: bool,
}

impl Covers {
    pub(crate) fn save(&self, data: &mut Snapshot) {
        if !self.clips.is_empty() {
            let entries: Vec<_> = self
                .clips
                .iter()
                .map(|(id, clip)| (id.clone(), clip.name.clone(), clip.anchor, clip.centered))
                .collect();
            data.insert(STORE.into(), entries.to_prefs_value().unwrap());
        }
    }

    pub(crate) fn load(&mut self, data: &Snapshot) {
        let Some(entries) = data
            .get(STORE)
            .and_then(Vec::<(String, String, usize, bool)>::from_prefs_value)
        else {
            return;
        };
        for (id, name, anchor, centered) in entries {
            if name.len() == 16
                && name.bytes().all(|b| b.is_ascii_hexdigit())
                && anchor < ANCHORS.len()
            {
                self.clips.insert(
                    id,
                    Clip {
                        name,
                        anchor,
                        centered,
                    },
                );
            }
        }
    }

    /// Titles were centered per clip before pages had their own design.
    pub(crate) fn take_centered(&mut self) -> Vec<String> {
        self.clips
            .iter_mut()
            .filter_map(|(id, clip)| std::mem::take(&mut clip.centered).then(|| id.clone()))
            .collect()
    }

    pub(super) fn cancel(&mut self) {
        self.revision += 1;
        self.loading = false;
    }

    pub(super) fn remove_list(&mut self, index: usize, remaining: usize) {
        self.clips.remove(&format!("list-{index}"));
        for i in index..remaining {
            if let Some(clip) = self.clips.remove(&format!("list-{}", i + 1)) {
                self.clips.insert(format!("list-{i}"), clip);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Playback {
    active: Option<(String, rune::Player)>,
}

/// The page an editor was opened from, or `None` when it is the library's own page.
pub(super) fn subject(s: &State) -> Option<Route> {
    s.pages
        .stack
        .iter()
        .rev()
        .map(|&(route, _)| route)
        .find(|route| !matches!(route, Route::Motion | Route::Design | Route::Fonts(_)))
}

pub(super) fn route_key(route: Route) -> Option<String> {
    match route {
        Route::List(i) => Some(format!("list-{i}")),
        Route::Release(i) => Some(format!(
            "release-{}",
            art::release_tracks(i).first().copied().unwrap_or(i)
        )),
        _ => None,
    }
}

pub(super) fn page_key(page: library::Page) -> String {
    match page {
        library::Page::Artist(name) => format!("artist-{name}"),
        library::Page::AlbumArtist(name) => format!("album-artist-{name}"),
        _ => "album".into(),
    }
}

pub(super) fn collection(s: &State) -> String {
    subject(s)
        .and_then(route_key)
        .unwrap_or_else(|| page_key(s.collection))
}

pub(super) const AVAILABLE: bool = cfg!(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "android",
    target_os = "windows"
));

pub(crate) fn layer(s: &State, cx: &rune::Cx<State>) -> El {
    banner(s, cx).unwrap_or_else(empty_layer)
}

fn empty_layer() -> El {
    el().absolute(0., 0.).w_full().h_full().inert()
}

// A configured loop is live even while its decoder starts. Its first frame
// must be able to replace the still underneath without a layout change.
pub(super) fn banner(s: &State, cx: &rune::Cx<State>) -> Option<El> {
    let covers = &s.pages.motion;
    if covers.clips.is_empty()
        || s.settings.reduce_motion
        || cx.is_reduced_motion()
        || (s.pages.current().is_none() && (s.player.open || s.settings.open))
    {
        return None;
    }
    let clip = covers.clips.get(&collection(s))?;
    let directory = s.pages.artwork.directory.as_ref()?;
    let path = directory.join(format!("{}.mp4", clip.name));
    let key = format!(
        "loop-{}-{}",
        clip.name,
        s.pages.current() == Some(Route::Motion)
    );
    let anchor = ANCHORS[clip.anchor];
    let video = covers
        .banner
        .surface(empty_layer(), key, path, rune::SurfaceFit::Fill, |covers| {
            &mut covers.banner
        });
    Some(video.surface_anchor(anchor, anchor))
}

#[test]
fn playlist_loop_is_live_before_the_first_decoded_frame() {
    // Inspect the decision without mounting a player or opening a file.
    let mut rt = rune::Runtime::new(
        State::default(),
        |s: &State, cx: &mut rune::Cx<State>| {
            el().key(if banner(s, cx).is_some() {
                "live"
            } else {
                "still"
            })
        },
        (390., 844.),
        rune::Env::default(),
    );
    rt.set_system_reduced_motion(false);
    rt.update(|s, _| {
        s.pages.stack.push((Route::List(0), 0.));
        s.pages.artwork.directory = Some(std::env::temp_dir());
    });
    rt.frame(0.);
    assert!(rt.find("still").is_some());
    rt.update(|s, _| {
        s.pages.motion.clips.insert(
            collection(s),
            Clip {
                name: "test".into(),
                anchor: 1,
                centered: false,
            },
        );
    });
    rt.frame(0.016);
    assert!(rt.find("live").is_some());
    rt.update(|s, _| s.settings.reduce_motion = true);
    rt.frame(0.016);
    assert!(rt.find("still").is_some());
}

impl Playback {
    fn stop(&mut self, key: &str) {
        if self.active.as_ref().is_some_and(|(id, _)| id == key) {
            self.active = None;
        }
    }

    pub(super) fn surface(
        &self,
        base: El,
        key: String,
        path: std::path::PathBuf,
        fit: rune::SurfaceFit,
        slot: fn(&mut Covers) -> &mut Playback,
    ) -> El {
        let id = key.clone();
        let mut layer = base.key(&key).on_visible(move |s: &mut State, visible, _| {
            let playback = slot(&mut s.pages.motion);
            if visible {
                let player = rune::Player::video_only(rune::MediaSource::File(path.clone()));
                player.set_looping(true);
                player.play();
                playback.active = Some((id.clone(), player));
            } else {
                playback.stop(&id);
            }
        });
        if let Some((id, player)) = &self.active
            && *id == key
            && !matches!(player.state(), rune::PlayerState::Failed(_))
        {
            layer = layer.video(player, fit);
        }
        layer.on_unmount(move |s: &mut State, _| slot(&mut s.pages.motion).stop(&key))
    }

    pub(super) fn failed(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|(_, player)| matches!(player.state(), rune::PlayerState::Failed(_)))
    }
}

pub(super) fn cache(directory: &Path, file: rune::FileHandle) -> Option<String> {
    let mut data = Vec::new();
    file.reader()
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() as u64 > LIMIT || data.is_empty() {
        return None;
    }
    let mut hash = DefaultHasher::new();
    hash.write(&data);
    let name = format!("{:016x}", hash.finish());
    fs::create_dir_all(directory).ok()?;
    let final_path = directory.join(format!("{name}.mp4"));
    if !final_path.exists() {
        let tmp = directory.join(format!(
            "{name}.{}.{:?}.mp4",
            std::process::id(),
            std::thread::current().id()
        ));
        if fs::write(&tmp, data).is_err()
            || !rune::probe_media(rune::MediaSource::File(tmp.clone()))
                .is_ok_and(|info| info.natural_size.is_some())
            || fs::rename(&tmp, &final_path).is_err()
        {
            let _ = fs::remove_file(tmp);
            return None;
        }
    }
    Some(name)
}

fn choose(s: &mut State, tx: &mut Tx, title: &'static str) {
    let Some((handle, directory)) = s.handle.clone().zip(s.pages.artwork.directory.clone()) else {
        s.pages.motion.failed = true;
        return;
    };
    let key = collection(s);
    let covers = &mut s.pages.motion;
    covers.cancel();
    let revision = covers.revision;
    covers.failed = false;
    covers.loading = true;
    let options = rune::FileDialogOptions {
        title: title.into(),
        ..Default::default()
    }
    .filter("Video", &["mp4", "mov"]);
    tx.pick_file(options, move |s: &mut State, result, _| {
        if s.pages.motion.revision != revision {
            return;
        }
        let Ok(Some(file)) = result else {
            s.pages.motion.loading = false;
            s.pages.motion.failed = result.is_err();
            return;
        };
        std::thread::spawn(move || {
            let name = cache(&directory, file);
            handle.update(move |s, _| {
                if s.pages.motion.revision != revision || s.pages.current() != Some(Route::Motion) {
                    return;
                }
                let covers = &mut s.pages.motion;
                covers.loading = false;
                if let Some(name) = name {
                    covers.clips.insert(
                        key,
                        Clip {
                            name,
                            anchor: 1,
                            centered: false,
                        },
                    );
                    s.save_settings();
                } else {
                    covers.failed = true;
                }
            });
        });
    });
}

fn cover(s: &State) -> usize {
    subject(s)
        .and_then(|route| route.cover(s))
        .unwrap_or_else(|| s.collection.cover(s))
}

pub(super) fn palette(s: &State, l: Layout) -> Layout {
    let tint = match subject(s) {
        Some(route) => design::tint(s, route),
        None => design::page_tint(s),
    };
    tint.map_or_else(|| l.song_sheet(cover(s)), |color| l.tinted(color))
}

pub(super) fn editor(s: &State, l: Layout, t: &Strings, cx: &rune::Cx<State>) -> El {
    let covers = &s.pages.motion;
    let key = collection(s);
    let pick = t.pick_clip;
    let label = if covers.loading { t.loading } else { pick };
    let choose_video = if l.style == crate::Style::Liquid {
        crate::player::video::pick_button("choose-video", label, l)
    } else {
        action("choose-video", label, l)
    };
    let title = match subject(s) {
        Some(Route::List(i)) => s.pages.lists[i].name.as_str(),
        Some(Route::Release(i)) => library::album_key(i).title,
        _ => s.collection.title(t),
    };
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(
            el().w_full()
                .h(192.)
                .clip_rounded(22.)
                .pixels_fit(art::large(cover(s)), rune::SurfaceFit::Fill)
                .child(layer(s, cx))
                .child(
                    el().absolute(0., 0.)
                        .w_full()
                        .h_full()
                        .gradient(rune::Color::BLACK.alpha(0.), rune::Color::BLACK.alpha(0.72)),
                )
                .child(
                    l.preference_label(title, 22., 700., rune::Color::WHITE)
                        .w_full()
                        .px(18.)
                        .truncate()
                        .pin(Some(0.), None, None, Some(16.)),
                ),
        )
        .child(
            choose_video
                .disabled(covers.loading)
                .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, pick)),
        )
        .child(note(t.clip_hint, l).py(0.).align(rune::Align::Center));
    if s.settings.reduce_motion || cx.is_reduced_motion() {
        body = body.child(
            note(t.still_video_hint, l)
                .py(0.)
                .align(rune::Align::Center),
        );
    }
    if covers.failed || covers.banner.failed() {
        body = body.child(note(t.clip_error, l));
    }
    if let Some(clip) = covers.clips.get(&key) {
        let wide = cx.window_width() >= 50. + 172. * l.scale;
        let mut anchors = if wide { row() } else { col() }.w_full().gap(6.);
        for (i, label) in t.anchors.iter().enumerate() {
            anchors = anchors.child(
                crate::settings::button(&format!("crop-{i}"), label, l, rune::Align::Center)
                    .min_w(0.)
                    .px(4.)
                    .grow(if wide { 1. } else { 0. })
                    .role("radio")
                    .checked(i == clip.anchor)
                    .fill(l.accent.alpha(if i == clip.anchor { 0.22 } else { 0.06 }))
                    .on_press(move |s: &mut State| {
                        let key = collection(s);
                        if let Some(clip) = s.pages.motion.clips.get_mut(&key) {
                            clip.anchor = i;
                            s.save_settings();
                        }
                    }),
            );
        }
        body = body
            .child(
                l.preference_label(t.crop, 15., 610., l.secondary)
                    .w_full()
                    .px(10.),
            )
            .child(anchors)
            .child(
                action("remove-video", t.remove, l).on_press(move |s: &mut State| {
                    s.pages.motion.cancel();
                    s.pages.motion.clips.remove(&key);
                    s.save_settings();
                }),
            );
    }
    body
}

#[cfg(feature = "capture")]
pub(crate) fn preview(s: &mut State, path: &Path) {
    let directory = std::env::temp_dir().join("girabrani-cover-preview");
    let name = cache(&directory, rune::FileHandle::from_path(path)).expect("invalid capture video");
    let key = collection(s);
    s.pages.artwork.directory = Some(directory);
    s.pages.motion.clips.insert(
        key,
        Clip {
            name,
            anchor: 1,
            centered: false,
        },
    );
}
