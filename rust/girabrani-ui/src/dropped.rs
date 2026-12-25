//! Music dragged in from Finder, Explorer or a file manager.
use crate::{Layout, State, desktop, pages::Route, strings::Strings, welcome};
use girabrani_platform::music;
use rune::{El, Tx, col, icon};
use std::path::PathBuf;

/// A modal hides the window's own drop target, so each large one needs this too.
pub(super) fn target(el: El) -> El {
    el.accepts_files(music::openable)
        .on_drop_hover(|s: &mut State, over, _| s.dropping = over)
        .on_drop_files(|s: &mut State, files, tx| receive(s, files.to_vec(), tx))
}

fn receive(s: &mut State, files: Vec<PathBuf>, tx: &mut Tx) {
    s.dropping = false;
    if s.welcome.is_some() {
        welcome::finish(s, tx);
    }
    s.player.open = false;
    desktop::show(s, Route::OpenMusic, tx);
    s.scan_music(files);
}

pub(super) fn layer(root: El, s: &State, l: Layout, t: &Strings) -> El {
    target(root).children(s.dropping.then(|| {
        col()
            .key("drop-veil")
            .absolute(0., 0.)
            .w_full()
            .h_full()
            .center()
            .gap(18.)
            .fill(l.background.alpha(0.88))
            .transition(rune::Transition::opacity())
            .inert()
            .child(icon(&crate::pages::FOLDER, 52. * l.scale).color(l.accent))
            .child(crate::label(t.drop_music, 22. * l.scale, 650., l.primary))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[test]
    fn a_drop_opens_the_picker_from_the_library_and_the_player() {
        for player in [false, true] {
            let mut rt = album_runtime(1250., 840., 1.);
            rt.update(move |s, _| s.player.open = player);
            rt.frame(1.);
            let at = Some((600., 400.));
            rt.drag_files(vec!["Song.flac".into()], at);
            rt.frame(0.016);
            assert!(rt.state.dropping);
            rt.frame(0.016);
            assert!(rt.find("drop-veil").is_some());
            rt.drop_files(vec!["Song.flac".into()], at);
            rt.frame(0.016);
            assert!(!rt.state.dropping);
            assert!(!rt.state.player.open);
            assert_eq!(rt.state.pages.current(), Some(Route::OpenMusic));
            assert_eq!(rt.state.selected, 1);
        }
    }

    #[test]
    fn a_drop_reaches_the_open_picker_and_ignores_other_files() {
        let mut rt = album_runtime(1250., 840., 1.);
        let at = Some((600., 400.));
        rt.drag_files(vec!["Cover.jpg".into()], at);
        rt.frame(0.016);
        assert!(!rt.state.dropping);
        rt.drop_files(vec!["Cover.jpg".into()], at);
        rt.frame(0.016);
        assert_eq!(rt.state.pages.current(), None);

        tap(&mut rt, "open-music");
        rt.frame(1.);
        rt.drag_files(vec!["Song.flac".into()], at);
        rt.frame(0.016);
        assert!(rt.state.dropping);
        rt.drag_files_leave();
        rt.frame(0.016);
        assert!(!rt.state.dropping);
    }
}
