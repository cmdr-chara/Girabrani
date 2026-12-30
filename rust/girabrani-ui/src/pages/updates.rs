use super::*;
use girabrani_platform::updates::{self, Release};

#[derive(Default)]
pub(crate) enum Status {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Failed,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    InstallFailed,
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    Downloading(u8),
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    Installed,
}

pub(crate) fn check(s: &mut State, _: &mut Tx) {
    if matches!(s.update, Status::Checking | Status::Available(_)) {
        return;
    }
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    if matches!(s.update, Status::Downloading(_) | Status::Installed) {
        return;
    }
    let Some(handle) = s.handle.clone() else {
        return;
    };
    s.update = Status::Checking;
    std::thread::spawn(move || {
        let status = match updates::check() {
            Ok(Some(release)) => {
                #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
                let release = if girabrani_platform::setup::installed() {
                    release
                } else {
                    Release {
                        package: None,
                        ..release
                    }
                };
                Status::Available(release)
            }
            Ok(None) => Status::Current,
            Err(_) => Status::Failed,
        };
        handle.update(move |s, tx| {
            tx.instant();
            s.update = status;
        });
    });
}

#[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
fn install(s: &mut State, _: &mut Tx) {
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let Status::Available(release) = &mut s.update else {
        return;
    };
    let Some(package) = release.package.take() else {
        return;
    };
    let version = release.version.to_string();
    s.update = Status::Downloading(0);
    std::thread::spawn(move || {
        let result = girabrani_platform::setup::upgrade(package, &version, |n| {
            handle.update(move |s, tx| {
                tx.instant();
                s.update = Status::Downloading(n);
            });
        });
        handle.update(move |s, _| {
            s.update = if result.is_ok() {
                Status::Installed
            } else {
                Status::InstallFailed
            };
        });
    });
}

const UPDATE: rune::Icon = rune::Icon {
    name: "check-updates",
    view: 24.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" d="M20 10a8 8 0 0 0-14-3L4 10m0-5v5h5m-5 4a8 8 0 0 0 14 3l2-3m0 5v-5h-5"/>"#,
};

pub(crate) fn panel(s: &State, l: Layout, t: &Strings) -> El {
    let messages = t.updates;
    let update = |key: &str, label: &str| {
        if l.style == crate::Style::Liquid {
            l.primary_action(key, &UPDATE, label)
        } else {
            action(key, label, l)
        }
    };
    let status_text = |message: &str| note(message, l).align(rune::Align::Center);
    match &s.update {
        Status::Checking => status_text(messages[1]),
        Status::Available(release) => {
            #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
            if release.package.is_some() {
                return update(
                    "install-update",
                    &format!("{} {}", messages[3], release.version),
                )
                .on_press(install);
            }
            entry(
                "release-page",
                &format!("{} {}", messages[4], release.version),
                l,
            )
            .href(updates::RELEASES)
        }
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        Status::Downloading(n) => status_text(&format!("{} {n}%", messages[5])),
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        Status::Installed => status_text(messages[6]),
        status => {
            let mut body = col().w_full().gap(4.);
            if matches!(status, Status::Current) {
                body = body.child(status_text(messages[2]));
            }
            if !matches!(status, Status::Current | Status::Idle) {
                body = body
                    .child(status_text(messages[7]))
                    .child(action("release-page", "GitHub Releases", l).href(updates::RELEASES));
            }
            body.child(update("check-updates", messages[0]).on_press(check))
        }
    }
}
