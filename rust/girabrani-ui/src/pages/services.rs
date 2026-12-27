use super::*;
use girabrani_platform::services::Stream;
use playlists::Transfer;

pub(super) mod accounts;
pub(crate) mod sources;
pub(super) mod videos;

#[derive(Default)]
pub(super) struct Panel {
    link: TextEdit,
    pub(super) failed: bool,
}

fn match_playlist(s: &mut State, tx: &mut Tx) {
    let Some(stream) = Stream::parse(&s.pages.services.link.text) else {
        return;
    };
    let Some(playlist) = stream.playlist().cloned() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    tx.blur();
    let token = std::sync::Arc::new(());
    s.pages.playlist_transfer = Transfer::Busy(token.clone());
    std::thread::spawn(move || {
        let matches = playlist
            .tracks()
            .map(|rows| girabrani_library::playlist::match_tracks(&rows));
        handle.update(move |s, tx| {
            if s.pages.current() != Some(Route::Services)
                || !s.pages.playlist_transfer.active(&token)
            {
                return;
            }
            s.pages.playlist_transfer = match matches {
                Some(matches) => s.review_playlist(stream.name(), matches, tx),
                None => Transfer::Inaccessible,
            };
        });
    });
}

fn open(s: &mut State, tx: &mut Tx, embedded: bool) {
    let Some(stream) = Stream::parse(&s.pages.services.link.text) else {
        return;
    };
    play(s, tx, stream.link(), embedded);
}

fn play(s: &mut State, tx: &mut Tx, link: &str, embedded: bool) {
    play_stream(s, tx, link, embedded.then(|| Stream::parse(link)).flatten());
}

fn pause_local(s: &mut State, tx: &mut Tx) -> bool {
    tx.blur();
    if s.status.active() {
        s.request(s.selected, false);
        if s.status != girabrani_platform::Status::Paused {
            s.pages.services.failed = true;
            return false;
        }
    }
    true
}

fn play_stream(s: &mut State, tx: &mut Tx, link: &str, embedded: Option<Stream>) {
    #[cfg(target_os = "android")]
    if let Some(id) = embedded.as_ref().and_then(Stream::youtube_id) {
        let track = girabrani_platform::services::Video {
            id: Some(id.to_owned()),
            playlist_item: None,
            title: id.to_owned(),
            channel: "YouTube Music".to_owned(),
            duration: None,
            thumbnail: None,
            embeddable: true,
        };
        let page = girabrani_platform::services::VideoPage {
            videos: vec![track],
            next: None,
        };
        return videos::play_in_player(s, tx, std::sync::Arc::new(page), 0, vec![None]);
    }
    if !pause_local(s, tx) {
        return;
    }
    s.pages.services.failed = if let Some(_stream) = embedded {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        {
            !_stream.open()
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "android")))]
        true
    } else {
        let url = link.to_owned();
        tx.open_url_redacted_then(link, move |s: &mut State, result, _| {
            let current = match s.pages.current() {
                Some(Route::YouTube) => s.pages.videos.current_link() == Some(url.as_str()),
                Some(Route::Account(service)) => {
                    s.pages.accounts.selected_link(service) == Some(&url)
                }
                Some(Route::Services) => {
                    Stream::parse(&s.pages.services.link.text).is_some_and(|it| it.link() == url)
                }
                None if s.tab == crate::Tab::Library => {
                    s.pages.artist_sources.current_link() == Some(url.as_str())
                }
                None => s.pages.sources.current_link() == Some(url.as_str()),
                _ => false,
            };
            if result.is_err() && current {
                s.pages.services.failed = true;
            }
        })
        .is_err()
    };
}

pub(super) fn page(s: &State, l: Layout, t: &Strings) -> El {
    let panel = &s.pages.services;
    let input = rune::text_input(&panel.link, l.search_font())
        .key("service-link")
        .label(t.shared_link)
        .single_line()
        .color(l.primary)
        .placeholder("https://", l.secondary)
        .on_edit(|s: &mut State| {
            s.pages.services.failed = false;
            s.pages.playlist_transfer = Transfer::Idle;
            &mut s.pages.services.link
        });
    let mut body = col()
        .w_full()
        .gap(12.)
        .child(section(t.accounts, l))
        .child(accounts::links(s, l, t))
        .child(section(t.shared_link, l))
        .child(l.input_field(input, false).w_full());
    let stream = Stream::parse(&panel.link.text);
    if let Some(stream) = &stream {
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "android"))]
        {
            body = body.child(
                action("service-play", t.embed_player, l)
                    .on_press(|s: &mut State, tx: &mut Tx| open(s, tx, true)),
            );
        }
        let name = t.external_player.replace("%s", stream.name());
        body = body.child(
            action("service-external", &name, l)
                .on_press(|s: &mut State, tx: &mut Tx| open(s, tx, false)),
        );
        if panel.failed {
            body = body.child(note(t.service_failed, l));
        }
    } else if !panel.link.text.trim().is_empty() {
        body = body.child(note(t.invalid_link, l).key("service-invalid"));
    }
    body = body
        .child(note(t.service_hint, l))
        .child(section(t.playlists, l));
    if girabrani_library::local_count() == 0 {
        return body.child(note(t.playlist_needs_music, l));
    }
    if let Some(playlist) = stream.as_ref().and_then(Stream::playlist) {
        body = if playlist.configured() {
            body.child(
                action("service-match", t.match_link, l)
                    .disabled(matches!(s.pages.playlist_transfer, Transfer::Busy(_)))
                    .on_press(match_playlist),
            )
        } else {
            body.child(note(t.match_unconfigured, l))
        };
    }
    body = body
        .child(note(t.playlist_hint, l))
        .child(commands(vec![playlists::playlist_action(s, l, t, None)], l));
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        body = body.child(note(&message, l));
    }
    body
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn opening_another_player_requires_local_pause() {
        use girabrani_platform::{Output, Status};
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| {
            s.show(Route::Services, tx);
            s.pages.services.link = TextEdit::new("https://music.youtube.com/playlist?list=PL123");
            s.queue = vec![2, 1, 0];
            s.status = Status::Playing;
            open(s, tx, false);
        });
        assert!(rt.state.pages.services.failed);
        assert!(rt.take_url_requests().is_empty());
        rt.update(|s, tx| {
            s.output = Some(Output::new(std::sync::Arc::new(|_, _, _| {})));
            s.status = Status::Buffering;
            open(s, tx, false);
        });
        assert_eq!(rt.state.status, Status::Paused);
        assert_eq!(rt.state.queue, [2, 1, 0]);
        assert_eq!(
            rt.take_url_requests(),
            ["https://music.youtube.com/playlist?list=PL123"]
        );
    }

    #[test]
    fn review_keeps_the_source_order_and_does_not_save() {
        let mut rt = album_runtime(390., 844., 1.);
        let count = rt.state.pages.lists.len();
        rt.update(|s, tx| {
            s.show(Route::Services, tx);
            assert!(matches!(
                s.review_playlist("Empty", (vec![], 2), tx),
                Transfer::NoMatch
            ));
            assert_eq!(s.pages.current(), Some(Route::Services));
            s.pages.playlist_transfer = s.review_playlist("Music", (vec![2, 0], 3), tx);
        });
        assert_eq!(rt.state.pages.current(), Some(Route::Editor(None)));
        assert_eq!(rt.state.pages.draft.tracks, [2, 0]);
        assert_eq!(rt.state.pages.name.text, "Music");
        assert!(matches!(
            rt.state.pages.playlist_transfer,
            Transfer::Skipped(3)
        ));
        assert_eq!(rt.state.pages.lists.len(), count);
    }

    #[test]
    fn sharing_is_explicit_and_does_not_replace_the_queue() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            for (width, height) in [(320., 700.), (1280., 820.)] {
                let mut rt = album_runtime(width, height, 1.);
                rt.update(move |s, tx| {
                    s.style = style;
                    s.queue = vec![3, 1, 4];
                    s.show(Route::Lists, tx);
                });
                rt.frame(0.016);
                tap(&mut rt, "page-Services");
                rt.update(|s, _| s.pages.services.link = TextEdit::new("https://example.com"));
                rt.frame(0.016);
                assert!(rt.find("service-invalid").is_some());
                assert!(rt.find("service-external").is_none());
                rt.update(|s, _| {
                    s.pages.services.link = TextEdit::new("https://tidal.com/track/123?u")
                });
                rt.frame(0.016);
                assert!(rt.take_url_requests().is_empty());
                tap(&mut rt, "service-external");
                assert_eq!(
                    rt.take_url_requests(),
                    ["https://tidal.com/browse/track/123"]
                );
                assert_eq!(rt.state.queue, [3, 1, 4]);
                tap(&mut rt, "page-back");
                assert!(rt.state.pages.services.link.text.is_empty());
            }
        }
    }
}
