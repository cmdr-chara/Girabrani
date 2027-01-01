use super::*;
use crate::settings::STYLES;
use crate::tests::{album_runtime, tap};

fn connected_account(service: Service, width: f32, height: f32) -> rune::Runtime<State> {
    let mut rt = album_runtime(width, height, 1.);
    rt.update(move |s, tx| {
        tx.instant();
        s.queue = vec![3, 1, 0];
        s.pages.preview_account(service);
        s.show(Route::Account(service), tx);
    });
    rt.frame(0.016);
    rt
}

#[test]
fn youtube_tools_return_to_the_same_playlists_on_phone_and_desktop() {
    for (width, height) in [(390., 844.), (1440., 900.)] {
        let mut rt = connected_account(Service::YouTube, width, height);
        let first = rt.find("account-list-0").unwrap();
        let second = rt.find("account-list-1").unwrap();
        if width < 500. {
            assert!(first.1 < second.1);
        } else {
            assert!(first.0 < second.0 && (first.1 - second.1).abs() < 1.);
        }
        tap(&mut rt, "youtube-search");
        assert!(rt.find("yt-query").is_some());
        tap(&mut rt, "page-back");
        tap(&mut rt, "youtube-import");
        assert!(rt.find("youtube-paste").is_some());
        assert!(rt.find("youtube-library").is_some());
        assert!(rt.find("youtube-collection").is_none());
        tap(&mut rt, "youtube-import");
        assert!(rt.find("youtube-paste").is_none());
        assert!(rt.find("youtube-collection").is_some());
        tap(&mut rt, "youtube-create");
        assert!(rt.find("youtube-name").is_some());
        tap(&mut rt, "page-back");
        assert!(rt.find("account-list-0").is_some());
        assert_eq!(rt.state.queue, [3, 1, 0]);
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn returning_from_a_playlist_preserves_the_page_without_artwork() {
    for (width, height) in [(390., 844.), (1440., 900.)] {
        let mut rt = album_runtime(width, height, 1.);
        rt.update(|s, tx| {
            tx.instant();
            let account = Account::fixture(Service::Apple, &["Playlist"; PAGE + 1]);
            s.pages.accounts.connected.push(Arc::new(account));
            s.show(Route::Account(Service::Apple), tx);
        });
        rt.frame(0.016);
        assert!(rt.find("account-list-10").is_none());
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 10_000.));
        rt.frame(0.016);
        tap(&mut rt, "account-more");
        tap(&mut rt, "account-list-10");
        assert_eq!(rt.state.pages.accounts.form.selected, Some(PAGE));
        tap(&mut rt, "account-lists");
        assert!(rt.find("account-list-10").is_some());
        assert!(rt.find("account-more").is_none());
        tap(&mut rt, "account-previous");
        assert!(rt.find("account-list-0").is_some());
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn closing_youtube_create_restores_the_playlist_page_only() {
    let mut rt = album_runtime(390., 844., 1.);
    rt.update(|s, tx| {
        tx.instant();
        let account = Account::fixture(Service::YouTube, &["Playlist"; PAGE + 1]);
        s.pages.accounts.connected.push(Arc::new(account));
        s.show(Route::Account(Service::YouTube), tx);
        select(s, tx, None, PAGE);
    });
    rt.frame(0.016);
    tap(&mut rt, "youtube-create");
    assert!(rt.find("youtube-name").is_some());
    tap(&mut rt, "page-back");
    assert!(rt.find("account-list-10").is_some());
    assert!(rt.find("youtube-name").is_none());
    tap(&mut rt, "page-back");
    assert_eq!(rt.state.pages.accounts.form.start, 0);
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn empty_youtube_library_still_offers_import_and_create() {
    let mut rt = album_runtime(320., 700., 1.);
    rt.update(|s, tx| {
        tx.instant();
        let account = Account::fixture(Service::YouTube, &[]);
        s.pages.accounts.connected.push(Arc::new(account));
        s.show(Route::Account(Service::YouTube), tx);
    });
    rt.frame(0.016);
    assert!(rt.find("account-list-0").is_none());
    tap(&mut rt, "youtube-import");
    assert!(rt.find("youtube-paste").is_some());
    tap(&mut rt, "youtube-create");
    assert!(rt.find("youtube-name").is_some());
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn narrow_youtube_accounts_keep_controls_reachable_at_large_text_sizes() {
    for style in STYLES {
        let mut rt = connected_account(Service::YouTube, 320., 700.);
        rt.set_system_text_scale(2.);
        rt.update(move |s, _| s.style = style);
        rt.frame(0.016);
        assert_form(&rt, &["youtube-search", "youtube-liked"], true);
        for key in ["youtube-import", "youtube-create", "account-list-0"] {
            let [x, _, w, h] = rt.presented(key).unwrap().0;
            assert!(
                x >= 0. && w >= 44. && h >= 44. && x + w <= 321.,
                "{style:?}: {key}"
            );
        }
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 10_000.));
        rt.frame(0.016);
        assert!(rt.take_url_requests().is_empty());
        tap(&mut rt, "youtube-history");
        assert_eq!(
            rt.take_url_requests(),
            ["https://music.youtube.com/history"]
        );
        tap(&mut rt, "account-disconnect");
        assert!(rt.state.pages.accounts.get(Service::YouTube).is_none());
        assert!(rt.find("account-connect").is_some());
        assert_eq!(rt.state.queue, [3, 1, 0]);
        assert!(rt.take_url_requests().is_empty());
    }
}

#[test]
fn apple_and_tidal_keep_playlist_selection_and_search_in_their_own_catalog() {
    for service in [Service::Apple, Service::Tidal] {
        for (width, height) in [(390., 844.), (1440., 900.)] {
            let mut rt = connected_account(service, width, height);
            assert!(rt.find("youtube-import").is_none());
            assert!(rt.find("youtube-liked").is_none());
            tap(&mut rt, "account-list-1");
            assert_eq!(rt.state.pages.accounts.form.selected, Some(1));
            assert!(rt.find("account-external").is_some());
            tap(&mut rt, "account-lists");
            assert!(rt.state.pages.accounts.form.selected.is_none());
            tap(&mut rt, "account-search");
            assert!(rt.state.tab == crate::Tab::Search);
            assert!(rt.state.pages.current().is_none());
            assert!(rt.find(&format!("source-account-{service:?}")).is_some());
            assert_eq!(rt.state.queue, [3, 1, 0]);
            assert!(rt.take_url_requests().is_empty());
        }
    }
}

fn assert_form(rt: &rune::Runtime<State>, keys: &[&str], connect_enabled: bool) {
    let elements = rt.elements();
    let mut bottom = 0.;
    for &key in keys {
        let control = elements
            .iter()
            .find(|e| !e.exiting && e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("missing {key}"));
        let [_, y, w, h] = control.rect;
        let [_, _, visible_w, visible_h] = control.visible;
        assert!(
            w > 0. && h > 0. && visible_w + 1. >= w && visible_h + 1. >= h,
            "{key} clipped in {:?}: {:?} of {:?}",
            rt.state.style,
            control.visible,
            control.rect
        );
        assert!(y + 1. >= bottom, "{key} overlaps the previous control");
        assert_eq!(
            control.disabled,
            key == "account-connect" && !connect_enabled
        );
        bottom = y + h;
    }
}

#[cfg(not(any(target_os = "ios", target_env = "ohos")))]
#[test]
fn google_sign_in_and_manual_access_share_the_same_order_on_phone_and_desktop() {
    let actions = ["account-connect", "account-toggle"];
    let manual = ["account-token", "account-connect", "account-toggle"];
    let available = Service::YouTube.native_available();
    for style in STYLES {
        for (width, height) in [(390., 844.), (1280., 900.)] {
            let mut rt = album_runtime(width, height, 1.);
            rt.update(move |s, tx| {
                tx.instant();
                s.style = style;
                s.show(Route::Account(Service::YouTube), tx);
            });
            rt.frame(0.016);
            assert!(rt.find("account-token").is_none());
            assert_form(&rt, &actions, available);
            tap(&mut rt, "account-toggle");
            assert_form(&rt, &manual, false);
            tap(&mut rt, "account-token");
            rt.key(rune::KeyEvent {
                key: rune::Key::Text("sample".into()),
                mods: Default::default(),
            });
            rt.frame(0.016);
            assert_form(&rt, &manual, true);
            tap(&mut rt, "account-toggle");
            assert!(rt.find("account-token").is_none());
            assert!(rt.state.pages.accounts.form.token.is_empty());
            assert_form(&rt, &actions, available);
            assert!(rt.take_url_requests().is_empty());
        }
    }
}

#[test]
fn apple_credentials_and_action_are_reachable_above_the_phone_keyboard() {
    for style in STYLES {
        let mut rt = album_runtime(320., 700., 1.);
        rt.update(move |s, tx| {
            tx.instant();
            s.style = style;
            s.show(Route::Account(Service::Apple), tx);
            s.pages.accounts.form.manual = true;
        });
        rt.frame(0.016);
        assert_form(
            &rt,
            &["account-developer", "account-token", "account-connect"],
            false,
        );
        tap(&mut rt, "account-token");
        rt.set_keyboard_inset(340.);
        rt.frame(0.016);
        rt.update(|_, tx| tx.scroll_to_instant("page-body", 0., 1000.));
        rt.frame(0.016);
        assert_form(&rt, &["account-token", "account-connect"], false);
        let [_, top, _, height] = rt.presented("page-body").unwrap().0;
        assert!(top + height <= 700. - 340. + 1.);
    }
}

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
    #[cfg(not(any(target_os = "ios", target_env = "ohos")))]
    {
        assert!(rt.find("account-token").is_none());
        tap(&mut rt, "account-toggle");
        rt.frame(0.016);
    }
    assert!(rt.find("account-token").is_some());
    assert!(rt.take_url_requests().is_empty());
}

#[test]
fn leaving_token_form_clears_it_and_rejects_late_results() {
    for style in STYLES {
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
            tx.blur();
        });
        rt.frame(0.016);
        assert!(rt.find("account-token").is_none());
        tap(&mut rt, "cancel-sign-in");
        assert_eq!(rt.state.pages.current(), Some(Route::Services));
        assert!(rt.state.pages.accounts.form.token.is_empty());
        assert!(!active(&rt.state, Service::Tidal, &job));
        assert!(rt.take_url_requests().is_empty());
    }
}
