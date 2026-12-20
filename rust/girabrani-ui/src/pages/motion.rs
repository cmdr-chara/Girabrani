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

const VIDEO: rune::Icon = rune::Icon {
    name: "song-video-cover",
    view: 24.,
    body: r#"<rect x="3" y="4" width="18" height="16" rx="4" fill="none" stroke="currentColor" stroke-width="1.8"/><path d="M10 8.5v7l6-3.5z" fill="currentColor"/>"#,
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
    active: Option<(String, rune::Player)>,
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

    fn stop(&mut self, key: &str) {
        if self.active.as_ref().is_some_and(|(id, _)| id == key) {
            self.active = None;
        }
    }
}

fn collection(s: &State) -> String {
    match s
        .pages
        .stack
        .iter()
        .rev()
        .find(|(route, _)| *route != Route::Motion)
        .map(|v| v.0)
    {
        Some(Route::List(i)) => format!("list-{i}"),
        Some(Route::Release(i)) => format!(
            "release-{}",
            art::release_tracks(i).first().copied().unwrap_or(i)
        ),
        _ => match s.collection {
            library::Page::Artist(name) => format!("artist-{name}"),
            library::Page::AlbumArtist(name) => format!("album-artist-{name}"),
            _ => "album".into(),
        },
    }
}

pub(crate) fn centered(s: &State) -> bool {
    s.pages
        .motion
        .clips
        .get(&collection(s))
        .is_some_and(|clip| clip.centered)
}

pub(crate) fn button(l: Layout, t: &Strings) -> El {
    if !cfg!(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "android",
        target_os = "windows"
    )) {
        return el().inert();
    }
    l.cover_action(&VIDEO, t.motion_cover)
        .key("edit-motion")
        .on_press(|s: &mut State, tx: &mut Tx| s.show(Route::Motion, tx))
}

// The image stays underneath the native surface while the decoder opens or fails.
// Only the visible banner owns a player, including during editor/page transitions.
pub(crate) fn layer(s: &State, cx: &rune::Cx<State>) -> El {
    let empty = el().absolute(0., 0.).w_full().h_full().inert();
    if s.settings.reduce_motion
        || cx.is_reduced_motion()
        || (s.pages.current().is_none() && (s.player.open || s.settings.open))
    {
        return empty;
    }
    let covers = &s.pages.motion;
    let Some(clip) = covers.clips.get(&collection(s)) else {
        return empty;
    };
    let Some(directory) = &s.pages.artwork.directory else {
        return empty;
    };
    let path = directory.join(format!("{}.mp4", clip.name));
    let key = format!(
        "loop-{}-{}",
        clip.name,
        s.pages.current() == Some(Route::Motion)
    );
    let id = key.clone();
    let mut layer = empty
        .key(&key)
        .on_visible(move |s: &mut State, visible, _| {
            let covers = &mut s.pages.motion;
            if visible {
                let player = rune::Player::video_only(rune::MediaSource::File(path.clone()));
                player.set_looping(true);
                player.play();
                covers.active = Some((id.clone(), player));
            } else {
                covers.stop(&id);
            }
        });
    if let Some((id, player)) = &covers.active
        && *id == key
        && !matches!(player.state(), rune::PlayerState::Failed(_))
    {
        let anchor = ANCHORS[clip.anchor];
        layer = layer
            .video(player, rune::SurfaceFit::Fill)
            .surface_anchor(anchor, anchor);
    }
    layer.on_unmount(move |s: &mut State, _| s.pages.motion.stop(&key))
}

fn cache(directory: &Path, file: rune::FileHandle) -> Option<String> {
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

pub(super) fn editor(s: &State, l: Layout, t: &Strings, cx: &rune::Cx<State>) -> El {
    let covers = &s.pages.motion;
    let key = collection(s);
    let pick = t.pick_clip;
    let parent = s.pages.stack.iter().rev().nth(1).map(|&(route, _)| route);
    let cover = parent
        .and_then(|route| route.cover(s))
        .unwrap_or_else(|| s.collection.cover(s));
    let title = match parent {
        Some(Route::List(i)) => s.pages.lists[i].name.as_str(),
        Some(Route::Release(i)) => library::album_key(i).title,
        _ => s.collection.title(t),
    };
    let centered = centered(s);
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(
            el().w_full()
                .h(192.)
                .clip_rounded(22.)
                .pixels_fit(art::large(cover), rune::SurfaceFit::Fill)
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
                        .align(if centered {
                            rune::Align::Center
                        } else {
                            rune::Align::Start
                        })
                        .pin(Some(0.), None, None, Some(16.)),
                ),
        )
        .child(
            action(
                "choose-video",
                if covers.loading { t.loading } else { pick },
                l,
            )
            .disabled(covers.loading)
            .on_press(move |s: &mut State, tx: &mut Tx| choose(s, tx, pick)),
        )
        .child(note(t.clip_hint, l));
    if covers.failed
        || covers
            .active
            .as_ref()
            .is_some_and(|(_, player)| matches!(player.state(), rune::PlayerState::Failed(_)))
    {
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
                entry("center-title", t.center_title, l)
                    .role("switch")
                    .checked(clip.centered)
                    .child(l.switch(clip.centered))
                    .on_press(|s: &mut State| {
                        let key = collection(s);
                        if let Some(clip) = s.pages.motion.clips.get_mut(&key) {
                            clip.centered ^= true;
                            s.save_settings();
                        }
                    }),
            )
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
