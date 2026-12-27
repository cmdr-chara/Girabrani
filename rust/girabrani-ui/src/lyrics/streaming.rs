//! Stream lyrics belong to a track on the open page, never to a local library index.
use super::{
    El, FileDialogOptions, Layout, Line, State, Strings, TrackLyrics, Tx, col, online, row,
};
use girabrani_platform::{LyricsQuery, online_lyrics, services::Video};
use std::sync::{Arc, Weak};

#[derive(Default)]
pub(crate) struct Song {
    track: TrackLyrics,
    request: Arc<()>,
}

impl Song {
    pub(crate) fn lyrics(&self) -> (&TrackLyrics, &[Line]) {
        let lines = self
            .track
            .imported
            .as_deref()
            .or_else(|| self.track.online.lines());
        (&self.track, lines.unwrap_or_default())
    }

    pub(crate) fn dismiss_error(&mut self) {
        self.track.failed = false;
    }

    pub(crate) fn needs_search(&self) -> bool {
        !self.track.loading
            && self.track.imported.is_none()
            && matches!(self.track.online, online::Found::Unasked)
    }
}

fn metadata(title: &str, channel: &str) -> LyricsQuery {
    let channel = channel.strip_suffix(" - Topic").unwrap_or(channel);
    let (artist, mut title) = title
        .split_once(" - ")
        .or_else(|| title.split_once(" – "))
        .filter(|(artist, title)| !artist.trim().is_empty() && !title.trim().is_empty())
        .unwrap_or((channel, title));
    for suffix in [
        "official music video",
        "official video",
        "official audio",
        "official lyric video",
        "lyric video",
        "lyrics",
        "audio",
        "visualizer",
    ] {
        let Some((head, rest)) = title.rsplit_once(['(', '[']) else {
            break;
        };
        if rest
            .trim_end_matches([')', ']'])
            .trim()
            .eq_ignore_ascii_case(suffix)
        {
            title = head.trim_end();
            break;
        }
    }
    LyricsQuery {
        title: title.trim().to_owned(),
        artist: artist.trim().to_owned(),
        album: None,
        duration_ms: 0,
    }
}

fn query(video: &Video) -> LyricsQuery {
    let mut query = metadata(&video.title, &video.channel);
    // Use the stable catalogue duration even when the player is still starting up.
    query.duration_ms = video
        .duration
        .filter(|seconds| *seconds <= 3600)
        .unwrap_or_default() as u32
        * 1000;
    query
}

fn matching<'a>(s: &'a mut State, request: &Weak<()>) -> Option<&'a mut TrackLyrics> {
    let song = s
        .player
        .youtube
        .as_mut()?
        .songs
        .iter_mut()
        .find(|song| request.ptr_eq(&Arc::downgrade(&song.request)))?;
    Some(&mut song.track)
}

pub(crate) fn search(s: &mut State) {
    if s.settings.private_session {
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let Some(session) = &mut s.player.youtube else {
        return;
    };
    let query = query(session.current_video());
    let song = session.current_lyrics();
    if song.track.online.searching() || song.track.loading || song.track.imported.is_some() {
        return;
    }
    song.track.online = online::Found::Searching;
    song.track.failed = false;
    let request = Arc::downgrade(&song.request);
    std::thread::spawn(move || {
        if request.strong_count() == 0 {
            return;
        }
        let answer = online::find(&query, None, online_lyrics);
        handle.update(move |s, _| {
            let Some(track) = matching(s, &request) else {
                return;
            };
            track.online = match answer {
                Some(Some(lines)) => online::Found::Lines(lines),
                Some(None) => online::Found::Nothing,
                None => online::Found::Failed,
            };
            track.revision += 1;
        });
    });
}

pub(crate) fn open(s: &mut State, tx: &mut Tx, title: &'static str) {
    let Some(session) = &mut s.player.youtube else {
        return;
    };
    let song = session.current_lyrics();
    if song.track.loading {
        return;
    }
    let request = Arc::downgrade(&song.request);
    let options = FileDialogOptions {
        title: title.into(),
        ..Default::default()
    }
    .filter("LRC / TXT", &["lrc", "txt"]);
    tx.pick_file(options, move |s: &mut State, result, _| {
        let Some(handle) = s.handle.clone() else {
            return;
        };
        let Some(track) = matching(s, &request) else {
            return;
        };
        let file = match result {
            Ok(None) => return,
            Ok(Some(file))
                if file.extension().is_none_or(|ext| {
                    ext.eq_ignore_ascii_case("lrc") || ext.eq_ignore_ascii_case("txt")
                }) =>
            {
                file
            }
            _ => {
                track.failed = true;
                return;
            }
        };
        track.loading = true;
        track.failed = false;
        std::thread::spawn(move || {
            let document = file.reader().ok().and_then(girabrani_lyrics::read_document);
            handle.update(move |s, _| {
                let Some(track) = matching(s, &request) else {
                    return;
                };
                if let Some(document) = document {
                    track.replace(Some(document));
                } else {
                    track.failed = true;
                    track.loading = false;
                }
            });
        });
    });
}

pub(crate) fn action(key: &str, name: &str, l: Layout) -> El {
    row()
        .key(key)
        .w_full()
        .min_h(48.)
        .px(12.)
        .center_y()
        .role("button")
        .label(name)
        .focusable(true)
        .press_on_return()
        .radius(12.)
        .fill(l.primary.alpha(0.055))
        .press_fill(l.accent.alpha(0.14))
        .child(
            l.home_label(name, 15., 570., l.primary)
                .w_full()
                .max_lines(2),
        )
}

pub(super) fn empty(
    s: &State,
    track: &TrackLyrics,
    l: Layout,
    t: &Strings,
    width: f32,
    height: f32,
) -> El {
    let busy = track.loading || track.online.searching();
    let message = if track.loading {
        t.loading
    } else if track.failed {
        t.lyrics_failed
    } else if track.online.searching() {
        t.searching_lyrics
    } else if matches!(track.online, online::Found::Failed) {
        t.youtube_lyrics_error
    } else {
        t.no_lyrics
    };
    let mut body = col().w_full().min_h(height).center().gap(10.).child(
        l.home_label(message, 16., 560., l.secondary)
            .w_full()
            .max_lines(3),
    );
    if !busy {
        if !s.settings.private_session {
            body = body.child(action("youtube-find-lyrics", t.youtube_lyrics, l).on_press(search));
        }
        let title = t.open_lyrics;
        body = body.child(
            action("youtube-open-lyrics", title, l)
                .on_press(move |s: &mut State, tx: &mut Tx| open(s, tx, title)),
        );
    }
    col()
        .size(width, height)
        .scroll(rune::ScrollSpec {
            stick_bottom: false,
        })
        .child(body)
}

#[test]
fn uses_the_artist_and_title_without_youtube_presentation_labels() {
    let official = metadata("Artist - Song (Official Video)", "ArtistVEVO");
    assert_eq!(
        (official.artist.as_str(), official.title.as_str()),
        ("Artist", "Song")
    );
    let topic = metadata("Song (Live)", "Artist - Topic");
    assert_eq!(
        (topic.artist.as_str(), topic.title.as_str()),
        ("Artist", "Song (Live)")
    );
}
