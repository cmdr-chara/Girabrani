use super::*;
use girabrani_platform::services::{Account, AccountError};
use std::sync::Arc;

mod collection;
pub(crate) mod edits;
mod saved;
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

    pub(in crate::pages) fn leave_form(&mut self) {
        // The YouTube editor shares the account route. Only restore the page index.
        let start = self.form.edit.return_start;
        self.reset_form();
        self.form.start = start;
    }

    pub(in crate::pages) fn get(&self, service: Service) -> Option<&Arc<Account>> {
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

const DISC: rune::Icon = rune::Icon {
    name: "service-disc",
    view: 24.,
    body: r#"<circle cx="12" cy="12" r="10.5" stroke="currentColor" stroke-width="1.25" fill="none"/><path d="M9 6.8 17.5 12 9 17.2Z" fill="currentColor"/>"#,
};
const DIAMONDS: rune::Icon = rune::Icon {
    name: "service-diamonds",
    view: 24.,
    body: r#"<path d="m0 8 4-4 4 4-4 4Zm8 0 4-4 4 4-4 4Zm8 0 4-4 4 4-4 4Zm-8 8 4-4 4 4-4 4Z" fill="currentColor"/>"#,
};
const KEY: rune::Icon = rune::Icon {
    name: "account-key",
    view: 24.,
    body: r#"<path d="M14 13a6 6 0 1 0-3-3l-8 8v3h4v-3h3v-2Z" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linejoin="round"/><circle cx="17" cy="7" r="1.3" fill="currentColor"/>"#,
};

/// Use the same service mark in the chooser and the sign-in form.
fn mark(service: Service, side: f32) -> El {
    use rune::Color;
    let tile = el()
        .size(side, side)
        .center()
        .radius(side * 0.24)
        .continuous_corners()
        .inert();
    let (tile, glyph) = match service {
        Service::YouTube => (tile.radius(side / 2.).fill(Color::srgb(0xf50924)), &DISC),
        Service::Apple => (
            tile.gradient(Color::srgb(0xff6174), Color::srgb(0xf3224c)),
            &library::NOTE,
        ),
        Service::Tidal => (
            tile.fill(Color::srgb(0x08090a))
                .border(1., Color::WHITE.alpha(0.13)),
            &DIAMONDS,
        ),
    };
    tile.child(rune::icon(glyph, side * 0.73).color(Color::WHITE))
}

pub(super) fn links(s: &State, l: Layout, t: &Strings) -> El {
    let services = [Service::YouTube, Service::Apple, Service::Tidal];
    let rows = services.map(|service| {
        let button = row().key(format!("account-{service:?}")).on_press(
            move |s: &mut State, tx: &mut Tx| {
                s.pages.services.failed = false;
                s.pages.accounts.reset_form();
                s.show(Route::Account(service), tx);
            },
        );
        let value = if s.pages.accounts.get(service).is_some() {
            t.connected
        } else {
            ""
        };
        l.tool_row_with_leading(button, mark(service, 32.), service.name(), value)
            .px(14.)
            .min_h(if l.dense { 54. } else { 62. })
            .child(rune::icon(&library::CHEVRON, 16.).color(l.secondary))
    });
    l.settings_group(rows.into(), 60.)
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

fn secret_field(
    key: &str,
    name: &str,
    value: &rune::SecretInput,
    l: Layout,
    edit: fn(&mut State) -> &mut rune::SecretInput,
) -> El {
    let input = rune::secret_input(value, l.search_font()).on_secret_edit(edit);
    form_field(key, name, input, l)
}

fn token_fields(form: &Form, service: Service, l: Layout, t: &Strings) -> El {
    let (hint, label) = match service {
        Service::YouTube => (0, "YouTube OAuth"),
        Service::Apple => (1, "Music User Token"),
        Service::Tidal => (2, "TIDAL OAuth"),
    };
    let mut fields = col().w_full().gap(10.);
    if service == Service::Apple {
        fields = fields.child(secret_field(
            "account-developer",
            "Developer Token",
            &form.developer,
            l,
            |s| &mut s.pages.accounts.form.developer,
        ));
    }
    fields
        .child(secret_field("account-token", label, &form.token, l, |s| {
            &mut s.pages.accounts.form.token
        }))
        .child(field_hint(t.account_tokens[hint], l))
}

fn account_intro(service: Service, message: &str, l: Layout) -> El {
    col()
        .w_full()
        .gap(14.)
        .pt(12.)
        .pb(4.)
        .child(mark(service, 72.).self_center())
        .child(
            l.preference_label(message, 16., 500., l.primary)
                .align(rune::Align::Center)
                .w_full()
                .px(12.),
        )
}

fn sign_in(form: &Form, service: Service, l: Layout, t: &Strings) -> El {
    let desktop_google = cfg!(not(any(
        target_os = "ios",
        target_os = "android",
        target_env = "ohos"
    ))) && service == Service::YouTube;
    let available = service.native_available();
    let can_toggle = desktop_google || available;
    let native = can_toggle && !form.manual;
    let enabled = if native {
        available
    } else {
        !form.token.is_empty() && (service != Service::Apple || !form.developer.is_empty())
    };
    let (title, symbol) = if native && service == Service::YouTube {
        (t.google_login, &videos::EXTERNAL)
    } else {
        (t.connect, &crate::look::CHECK)
    };
    let mut body = col()
        .w_full()
        .max_w(440. * l.scale.max(1.))
        .self_center()
        .gap(20.)
        .child(account_intro(service, t.account_hint, l));
    if !native {
        body = body.child(token_fields(form, service, l, t).key("account-credentials"));
    }
    let mut actions = col().w_full().gap(6.).child(
        l.submit("account-connect", symbol, title, enabled)
            .on_press(move |s: &mut State, tx: &mut Tx| connect(s, tx, service, native)),
    );
    if can_toggle {
        let toggle = if native && !available {
            actions = actions.child(
                notice(t.google_unavailable, l, false)
                    .key("account-unavailable")
                    .py(10.),
            );
            l.primary_action("account-toggle", &KEY, t.use_token)
        } else {
            text_action(
                "account-toggle",
                if native { t.use_token } else { t.use_login },
                l,
            )
        };
        actions = actions.child(toggle.on_press(move |s: &mut State, tx: &mut Tx| {
            tx.blur();
            s.pages.accounts.reset_form();
            s.pages.accounts.form.manual = native;
            tx.scroll_to_instant("page-body", 0., 0.);
        }));
    }
    body.child(actions).child(
        l.preference_label(t.account_player_hint, 14., 440., l.secondary)
            .align(rune::Align::Center)
            .px(12.)
            .w_full(),
    )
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

pub(in crate::pages) fn page(
    s: &State,
    service: Service,
    l: Layout,
    t: &Strings,
    width: f32,
) -> El {
    let accounts = &s.pages.accounts;
    let mut body = col().w_full().gap(12.);
    if matches!(s.pages.playlist_transfer, Transfer::Busy(_)) && accounts.get(service).is_none() {
        return body
            .child(account_intro(service, t.loading, l))
            .child(text_action("cancel-sign-in", t.cancel, l).on_press(State::leave));
    }
    if let Some(error) = accounts.form.error {
        body = body.child(notice(
            match error {
                AccountError::AlreadyAdded => t.youtube_present,
                AccountError::GoogleConfiguration => t.google_unavailable,
                AccountError::Unauthorized if accounts.form.edit.active() => t.youtube_channel,
                AccountError::Unavailable if accounts.form.edit.active() => t.youtube_update_error,
                // Some versions of Play services return a cancelled activity
                // with no error payload when a client isn't registered.
                AccountError::Unauthorized
                    if cfg!(target_os = "android")
                        && service == Service::YouTube
                        && !accounts.form.manual =>
                {
                    t.google_incomplete
                }
                AccountError::Unauthorized => t.account_failed,
                AccountError::Unavailable => t.account_unavailable,
                AccountError::Limit => t.account_limit,
                AccountError::Quota => t.youtube_quota,
            },
            l,
            true,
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
        body.child(collection::view(s, account, l, t, width))
    } else {
        body.child(sign_in(&accounts.form, service, l, t).key("account-form"))
    }
}

#[cfg(any(test, feature = "capture"))]
impl Pages {
    pub(crate) fn preview_account(&mut self, service: Service) {
        let names = ["Onde notturne", "Acustica", "Voci italiane"];
        let account = Account::fixture(service, &names);
        let items = names
            .into_iter()
            .zip([1, 3, 4])
            .map(|(name, i)| {
                (
                    name.to_owned(),
                    Some(art::Sleeve::new(art::welcome_cover(i).clone())),
                )
            })
            .collect();
        self.accounts.shelves.push(Shelf { service, items });
        self.accounts.connected.push(Arc::new(account));
    }
}

#[cfg(test)]
mod tests;
