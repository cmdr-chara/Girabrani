use super::*;
use girabrani_platform::services::{Account, AccountError};
use std::sync::Arc;

pub(crate) mod edits;
mod saved;
pub(super) use saved::toggle_import;
pub(super) use saved::web_library;

const PAGE: usize = 10;

#[derive(Default)]
pub(in crate::pages) struct Sessions {
    connected: Vec<Arc<Account>>,
    pub(super) shelves: Vec<Shelf>,
    form: Form,
    editor: Option<Arc<girabrani_platform::services::YouTubeEditor>>,
    saving: bool,
}

pub(super) struct Shelf {
    pub service: Service,
    pub items: Vec<(String, Option<art::Sleeve>)>,
}

#[derive(Default)]
struct Form {
    manual: bool,
    developer: rune::SecretInput,
    token: rune::SecretInput,
    selected: Option<usize>,
    start: usize,
    error: Option<AccountError>,
    saved: saved::Panel,
    edit: edits::Draft,
}

impl Sessions {
    pub(in crate::pages) fn reset_form(&mut self) {
        self.form = Form::default();
    }

    pub(super) fn get(&self, service: Service) -> Option<&Arc<Account>> {
        self.connected.iter().find(|it| it.service() == service)
    }

    pub(super) fn selected_link(&self, service: Service) -> Option<&str> {
        self.get(service)?.link(self.form.selected?)
    }

    fn disconnect(&mut self, service: Service) {
        if service == Service::YouTube {
            self.editor = None;
            self.saving = false;
        }
        self.connected.retain(|it| it.service() != service);
        self.shelves.retain(|it| it.service != service);
        self.reset_form();
    }
}

pub(super) fn links(s: &State, l: Layout, t: &Strings) -> El {
    commands(
        [Service::YouTube, Service::Apple, Service::Tidal]
            .into_iter()
            .map(|service| {
                let route = Route::Account(service);
                let mut row = entry(&format!("account-{service:?}"), service.name(), l).on_press(
                    move |s: &mut State, tx: &mut Tx| {
                        s.pages.services.failed = false;
                        s.pages.accounts.reset_form();
                        s.show(route, tx);
                    },
                );
                if s.pages.accounts.get(service).is_some() {
                    row = row.child(l.preference_label(t.connected, 13., 560., l.secondary));
                }
                row.child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
            })
            .collect(),
        l,
    )
}

fn active(s: &State, service: Service, job: &Arc<()>) -> bool {
    s.pages.current() == Some(Route::Account(service)) && s.pages.playlist_transfer.active(job)
}

fn open_browser(s: &mut State, tx: &mut Tx, url: &str, job: std::sync::Weak<()>) {
    let current = move |s: &State| {
        job.upgrade()
            .is_some_and(|job| active(s, Service::YouTube, &job))
    };
    if !current(s) {
        return;
    }
    let failed = move |s: &mut State| {
        if current(s) {
            s.pages.playlist_transfer = Transfer::Idle;
            s.pages.accounts.form.error = Some(AccountError::Unavailable);
        }
    };
    let later = failed.clone();
    if tx
        .open_url_redacted_then(url, move |s: &mut State, result, _| {
            if result.is_err() {
                later(s);
            }
        })
        .is_err()
    {
        failed(s);
    }
}

fn connect(s: &mut State, tx: &mut Tx, service: Service, native: bool) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    tx.blur();
    let form = &mut s.pages.accounts.form;
    let token = form.token.take_secret();
    let developer = form.developer.take_secret();
    form.error = None;
    let pending = Arc::new(());
    let job = Arc::downgrade(&pending);
    s.pages.playlist_transfer = Transfer::Busy(pending);
    std::thread::spawn(move || {
        let result = if native {
            let browser = handle.clone();
            let pending = job.clone();
            service.authorize(
                move |url| browser.update(move |s, tx| open_browser(s, tx, &url, pending)),
                || job.strong_count() != 0,
            )
        } else {
            service.connect(
                token.expose_secret(|v| v.trim().to_owned()),
                (service == Service::Apple)
                    .then(|| developer.expose_secret(|v| v.trim().to_owned())),
            )
        };
        handle.clone().update(move |s, _| {
            let Some(job) = job.upgrade() else { return };
            if !active(s, service, &job) {
                return;
            }
            s.pages.playlist_transfer = Transfer::Idle;
            match result {
                Ok(account) => {
                    if service == Service::YouTube {
                        s.pages.youtube_home = Default::default();
                    }
                    install_account(s, handle, account);
                    s.pages.artist_sources.reset_results();
                    sources::load_artist(s);
                }
                Err(error) => s.pages.accounts.form.error = Some(error),
            }
        });
    });
}

fn install_account(s: &mut State, handle: rune::AppHandle<State>, account: Account) {
    let service = account.service();
    s.pages.accounts.disconnect(service);
    let account = Arc::new(account);
    let items: Vec<_> = account
        .playlists()
        .take(6)
        .map(|name| (name.to_owned(), None))
        .collect();
    let count = items.len();
    s.pages.accounts.shelves.push(Shelf { service, items });
    let weak = Arc::downgrade(&account);
    s.pages.accounts.connected.push(account);
    std::thread::spawn(move || {
        for i in 0..count {
            let Some(bytes) = weak.upgrade().and_then(|a| a.playlist_artwork(i)) else {
                continue;
            };
            let Some(image) = art::Sleeve::decode(&bytes).map(art::Sleeve::new) else {
                continue;
            };
            let source = weak.clone();
            handle.update(move |s, _| {
                let accounts = &mut s.pages.accounts;
                if accounts
                    .get(service)
                    .is_some_and(|a| source.ptr_eq(&Arc::downgrade(a)))
                    && let Some(shelf) = accounts.shelves.iter_mut().find(|p| p.service == service)
                {
                    shelf.items[i].1 = Some(image);
                }
            });
        }
    });
}

pub(super) fn match_local(s: &mut State, tx: &mut Tx, service: Service, index: usize) {
    let route = s.pages.current();
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let Some(account) = s.pages.accounts.get(service).cloned() else {
        return;
    };
    let Some(name) = account.playlists().nth(index).map(str::to_owned) else {
        return;
    };
    tx.blur();
    s.pages.accounts.form.error = None;
    let job = Arc::new(());
    s.pages.playlist_transfer = Transfer::Busy(job.clone());
    std::thread::spawn(move || {
        let result = account
            .tracks(index)
            .map(|rows| girabrani_library::playlist::match_tracks(&rows));
        handle.update(move |s, tx| {
            if s.pages.current() != route || !s.pages.playlist_transfer.active(&job) {
                return;
            }
            s.pages.playlist_transfer = match result {
                Ok(matched) => s.review_playlist(&name, matched, tx),
                Err(error) => {
                    if route == Some(Route::YouTube) {
                        s.pages.videos.error = Some(error);
                    } else {
                        s.pages.accounts.form.error = Some(error);
                    }
                    Transfer::Idle
                }
            };
        });
    });
}

fn sign_in(form: &Form, service: Service, l: Layout, t: &Strings) -> El {
    let desktop_google = cfg!(not(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos"
    ))) && service == Service::YouTube;
    let available = service.native_available();
    let native = (desktop_google || available) && !form.manual;
    let mut body = col().w_full().gap(12.).child(note(t.account_hint, l));
    if native && !available {
        body = body.child(note(t.google_unavailable, l));
    }
    if !native {
        let (hint, label) = match service {
            Service::YouTube => (0, "YouTube OAuth"),
            Service::Apple => (1, "Music User Token"),
            Service::Tidal => (2, "TIDAL OAuth"),
        };
        body = body.child(note(t.account_tokens[hint], l));
        if service == Service::Apple {
            let input = rune::secret_input(&form.developer, l.search_font())
                .key("account-developer")
                .label("Developer Token")
                .color(l.primary)
                .placeholder("Developer Token", l.secondary)
                .on_secret_edit(|s: &mut State| &mut s.pages.accounts.form.developer);
            body = body.child(l.input_field(input, false).w_full());
        }
        let input = rune::secret_input(&form.token, l.search_font())
            .key("account-token")
            .label(label)
            .color(l.primary)
            .placeholder(label, l.secondary)
            .on_secret_edit(|s: &mut State| &mut s.pages.accounts.form.token);
        body = body.child(l.input_field(input, false).w_full());
    }
    let title = if native && service == Service::YouTube {
        t.google_login
    } else {
        t.connect
    };
    body = body.child(
        action("account-connect", title, l)
            .disabled(if native {
                !available
            } else {
                form.token.is_empty() || (service == Service::Apple && form.developer.is_empty())
            })
            .on_press(move |s: &mut State, tx: &mut Tx| {
                connect(s, tx, service, native);
            }),
    );
    if available || desktop_google {
        body = body.child(
            action(
                "account-toggle",
                if native { t.use_token } else { t.use_login },
                l,
            )
            .on_press(move |s: &mut State, tx: &mut Tx| {
                tx.blur();
                s.pages.accounts.reset_form();
                s.pages.accounts.form.manual = native;
            }),
        );
    }
    body
}

pub(super) fn select(s: &mut State, tx: &mut Tx, selected: Option<usize>, start: usize) {
    s.pages.accounts.form = Form {
        selected,
        start,
        ..Default::default()
    };
    s.pages.playlist_transfer = Transfer::Idle;
    s.pages.services.failed = false;
    tx.scroll_to_instant("page-body", 0., 0.);
}

fn library_page(s: &State, account: &Account, l: Layout, t: &Strings) -> El {
    let service = account.service();
    let form = &s.pages.accounts.form;
    let start = form.start;
    let mut body = col().w_full().gap(12.);
    if service == Service::YouTube {
        body = body
            .child(videos::destinations(l, t))
            .child(
                entry("youtube-create", t.youtube_private, l)
                    .tab_always(true)
                    .press_on_return()
                    .on_press(edits::create),
            )
            .children(saved::panel(&form.saved, l, t));
        if s.pages.services.failed {
            body = body.child(note(t.service_failed, l));
        }
    }
    if let Some(index) = form.selected
        && let Some(name) = account.playlists().nth(index)
        && let Some(link) = account.link(index)
    {
        body = body
            .child(
                entry("account-lists", t.playlists, l)
                    .on_press(move |s: &mut State, tx: &mut Tx| select(s, tx, None, start)),
            )
            .child(section(name, l));
        let play_list = move |embedded| {
            move |s: &mut State, tx: &mut Tx| {
                if let Some(link) = s.pages.accounts.selected_link(service).map(str::to_owned) {
                    play(s, tx, &link, embedded);
                }
            }
        };
        if cfg!(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "android"
        )) && Stream::parse(link).is_some()
        {
            body = body.child(action("account-play", t.embed_player, l).on_press(play_list(true)));
        }
        body = body.child(
            action(
                "account-external",
                &t.external_player.replace("%s", service.name()),
                l,
            )
            .on_press(play_list(false)),
        );
        if s.pages.services.failed {
            body = body.child(note(t.service_failed, l));
        }
        if service != Service::Tidal {
            body =
                if girabrani_library::local_count() > 0 {
                    body.child(action("account-match", t.account_match, l).on_press(
                        move |s: &mut State, tx: &mut Tx| match_local(s, tx, service, index),
                    ))
                } else {
                    body.child(note(t.playlist_needs_music, l))
                };
        }
        return body;
    }
    let count = account.playlists().len();
    if count == 0 {
        return body.child(note(t.account_empty, l));
    }
    let saved = account.saved_playlist_count();
    let end = (start + PAGE).min(count);
    for (range, title) in [
        (start..end.min(saved), t.youtube_saved),
        (start.max(saved)..end, t.playlists),
    ] {
        if range.is_empty() {
            continue;
        }
        let total = if range.start < saved {
            saved
        } else {
            count - saved
        };
        let rows = account
            .playlists()
            .enumerate()
            .skip(range.start)
            .take(range.len())
            .map(|(i, name)| {
                entry(&format!("account-list-{i}"), name, l)
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        if service == Service::YouTube {
                            videos::playlist(s, tx, i);
                        } else {
                            select(s, tx, Some(i), start);
                        }
                    })
                    .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
            })
            .collect();
        body = body
            .child(section(&format!("{title} · {total}"), l))
            .child(commands(rows, l));
    }
    if start > 0 {
        body = body.child(action("account-previous", t.back, l).on_press(
            move |s: &mut State, tx: &mut Tx| select(s, tx, None, start.saturating_sub(PAGE)),
        ));
    }
    if start + PAGE < count {
        body = body.child(
            action("account-more", t.account_more, l)
                .on_press(move |s: &mut State, tx: &mut Tx| select(s, tx, None, start + PAGE)),
        );
    }
    body
}

pub(in crate::pages) fn page(s: &State, service: Service, l: Layout, t: &Strings) -> El {
    let accounts = &s.pages.accounts;
    let mut body = col().w_full().gap(12.);
    if let Some(error) = accounts.form.error {
        body = body.child(note(
            match error {
                AccountError::AlreadyAdded => t.youtube_present,
                AccountError::Unauthorized if accounts.form.edit.active() => t.youtube_channel,
                AccountError::Unavailable if accounts.form.edit.active() => t.youtube_update_error,
                AccountError::Unauthorized => t.account_failed,
                AccountError::Unavailable => t.account_unavailable,
                AccountError::Limit => t.account_limit,
                AccountError::Quota => t.youtube_quota,
            },
            l,
        ));
    }
    if let Some(message) = s.pages.playlist_transfer.message(t) {
        body = body.child(note(&message, l));
    }
    if matches!(s.pages.playlist_transfer, Transfer::Busy(_)) {
        return body;
    }
    if let Some(account) = accounts.get(service) {
        if service == Service::YouTube {
            if accounts.saving {
                return body.child(note(t.loading, l));
            }
            if accounts.form.edit.active() {
                return body.child(edits::view(accounts, account, l, t));
            }
        }
        let disconnect = action("account-disconnect", t.disconnect, l).on_press(
            move |s: &mut State, tx: &mut Tx| {
                s.pages.accounts.disconnect(service);
                if service == Service::YouTube {
                    s.pages.youtube_home = Default::default();
                }
                s.pages.sources.reset_results();
                s.pages.artist_sources.reset_results();
                sources::load_artist(s);
                select(s, tx, None, 0);
            },
        );
        let library = library_page(s, account, l, t);
        if service == Service::YouTube {
            body.child(library)
                .child(saved::web_library(l, t))
                .child(disconnect)
        } else {
            body.child(disconnect).child(library)
        }
    } else {
        body.child(sign_in(&accounts.form, service, l, t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{album_runtime, tap};

    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    #[test]
    fn unconfigured_google_sign_in_does_not_start_a_transfer() {
        if Service::YouTube.native_available() {
            return;
        }
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| s.show(Route::Services, tx));
        rt.frame(0.016);
        tap(&mut rt, "account-YouTube");
        rt.frame(0.016);
        tap(&mut rt, "account-connect");
        rt.frame(0.016);
        assert!(matches!(rt.state.pages.playlist_transfer, Transfer::Idle));
        assert!(rt.find("account-token").is_none());
        assert!(rt.take_url_requests().is_empty());
    }

    #[test]
    fn manual_apple_credentials_are_not_reused_for_youtube() {
        let mut rt = album_runtime(390., 844., 1.);
        rt.update(|s, tx| s.show(Route::Services, tx));
        rt.frame(0.016);
        tap(&mut rt, "account-Apple");
        rt.frame(0.016);
        if rt.find("account-token").is_none() {
            tap(&mut rt, "account-toggle");
            rt.frame(0.016);
        }
        assert!(rt.find("account-developer").is_some());
        rt.update(|s, tx| {
            s.pages.accounts.form.developer.insert("sample");
            s.pages.accounts.form.token.insert("sample");
            s.leave(tx);
        });
        rt.frame(0.016);
        tap(&mut rt, "account-YouTube");
        rt.frame(0.016);
        assert_eq!(
            rt.state.pages.current(),
            Some(Route::Account(Service::YouTube))
        );
        assert!(rt.state.pages.accounts.form.token.is_empty());
        assert!(rt.state.pages.accounts.form.developer.is_empty());
        assert!(rt.find("account-developer").is_none());
        assert!(rt.find("account-token").is_none());
        tap(&mut rt, "account-toggle");
        rt.frame(0.016);
        assert!(rt.find("account-token").is_some());
        assert!(rt.take_url_requests().is_empty());
    }

    #[test]
    fn leaving_token_form_clears_it_and_rejects_late_results() {
        for style in [
            crate::Style::Liquid,
            crate::Style::Material,
            crate::Style::Miuix,
        ] {
            let mut rt = album_runtime(320., 700., 1.);
            rt.update(move |s, tx| {
                s.style = style;
                s.show(Route::Services, tx);
            });
            rt.frame(0.016);
            tap(&mut rt, "account-Tidal");
            rt.frame(0.016);
            assert!(rt.find("account-token").is_some());
            assert!(rt.find("account-developer").is_none());
            let job = Arc::new(());
            let pending = job.clone();
            rt.update(move |s, tx| {
                s.pages.accounts.form.token = rune::SecretInput::new("example");
                s.pages.playlist_transfer = Transfer::Busy(pending);
                s.leave(tx);
            });
            assert!(rt.state.pages.accounts.form.token.is_empty());
            assert!(!active(&rt.state, Service::Tidal, &job));
            assert!(rt.take_url_requests().is_empty());
        }
    }
}
