use super::*;
use girabrani_platform::services::YouTubeImport;

#[derive(Default)]
pub(super) enum Panel {
    #[default]
    Closed,
    Open,
    NoLinks,
    AlreadyPresent,
    Inaccessible,
    Skipped(usize),
}

pub(in crate::pages::services) fn toggle_import(s: &mut State, _: &mut Tx) {
    let form = &mut s.pages.accounts.form;
    form.error = None;
    form.saved = match form.saved {
        Panel::Closed | Panel::Skipped(_) => Panel::Open,
        _ => Panel::Closed,
    };
}

fn paste(s: &mut State, tx: &mut Tx) {
    let service = Service::YouTube;
    let Some(account) = s.pages.accounts.get(service).cloned() else {
        return;
    };
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let pending = Arc::new(());
    let job = Arc::downgrade(&pending);
    s.pages.playlist_transfer = Transfer::Busy(pending);
    s.pages.accounts.form.error = None;
    s.pages.services.failed = false;
    tx.read_clipboard(move |s: &mut State, clipboard, _| {
        if !job.upgrade().is_some_and(|job| active(s, service, &job)) {
            return;
        }
        let clipboard = clipboard.clone();
        std::thread::spawn(move || {
            let text = if clipboard.text().is_empty() {
                clipboard.url().unwrap_or_default()
            } else {
                clipboard.text()
            };
            let result = account.import_youtube_playlists(
                text,
                clipboard.html().unwrap_or_default(),
                || job.strong_count() != 0,
            );
            handle.clone().update(move |s, tx| {
                let Some(job) = job.upgrade() else { return };
                if !active(s, service, &job) {
                    return;
                }
                s.pages.playlist_transfer = Transfer::Idle;
                s.pages.accounts.form.saved = match result {
                    Ok(YouTubeImport::NoLinks) => Panel::NoLinks,
                    Ok(YouTubeImport::AlreadyPresent) => Panel::AlreadyPresent,
                    Ok(YouTubeImport::Inaccessible) => Panel::Inaccessible,
                    Ok(YouTubeImport::Added { account, skipped }) => {
                        install_account(s, handle, account);
                        tx.scroll_to_instant("page-body", 0., 0.);
                        if skipped > 0 {
                            Panel::Skipped(skipped)
                        } else {
                            Panel::Closed
                        }
                    }
                    Err(error) => {
                        s.pages.accounts.form.error = Some(error);
                        Panel::Open
                    }
                };
            });
        });
    });
}

fn web_link(key: &str, title: &str, url: &'static str, l: Layout) -> El {
    entry(key, title, l)
        .tab_always(true)
        .press_on_return()
        .child(rune::icon(&videos::EXTERNAL, 16.).color(l.secondary))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            s.pages.services.failed = tx
                .open_url_then(url, |s: &mut State, result, _| {
                    if s.pages.current() == Some(Route::Account(Service::YouTube)) {
                        s.pages.services.failed = result.is_err();
                    }
                })
                .is_err();
        })
}

pub(in crate::pages::services) fn web_library(l: Layout, t: &Strings) -> El {
    commands(
        vec![
            web_link(
                "youtube-collection",
                t.youtube_library,
                "https://music.youtube.com/library/playlists",
                l,
            ),
            web_link(
                "youtube-mixes",
                t.youtube_mixes,
                "https://music.youtube.com/mixed_for_you",
                l,
            ),
            web_link(
                "youtube-history",
                t.youtube_history,
                "https://music.youtube.com/history",
                l,
            ),
        ],
        l,
    )
}

pub(super) fn panel(panel: &Panel, l: Layout, t: &Strings) -> Option<El> {
    let message = match panel {
        Panel::Closed => return None,
        Panel::Skipped(n) => {
            return Some(note(&t.youtube_skipped.replace("%d", &n.to_string()), l));
        }
        Panel::Open => t.youtube_import_hint,
        Panel::NoLinks => t.youtube_no_links,
        Panel::AlreadyPresent => t.youtube_already_added,
        Panel::Inaccessible => t.youtube_inaccessible,
    };
    Some(
        col()
            .w_full()
            .gap(6.)
            .child(note(message, l))
            .child(commands(
                vec![
                    web_link(
                        "youtube-library",
                        t.youtube_library,
                        "https://music.youtube.com/library/playlists",
                        l,
                    ),
                    entry("youtube-paste", t.youtube_paste, l)
                        .on_press(paste)
                        .child(rune::icon(&crate::pages::COPY, 17.).color(l.accent)),
                ],
                l,
            )),
    )
}
