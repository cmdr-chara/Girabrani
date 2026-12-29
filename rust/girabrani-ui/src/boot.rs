//! Reading the saved library and settings, started with the process so the first frame can
//! already show them.
use crate::{Catalog, Output, State, Status, pages, settings};
use std::sync::{Mutex, mpsc};

static PENDING: Mutex<Option<mpsc::Receiver<Boot>>> = Mutex::new(None);

pub(super) struct Boot {
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    restored: Option<Vec<usize>>,
    /// The remembered music became the library after the state was built.
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    remembered: bool,
    local: bool,
    needs_catalog: bool,
    new_window: bool,
    prefs: Option<Result<settings::Loaded, ()>>,
    catalog: Option<Catalog>,
    output: Option<Output>,
    recovery: rune::AppHandle<State>,
}

/// Only a normal launch reads early. Tooling and capture runs set up their own state.
pub(super) fn plain_launch() -> bool {
    let plain = std::env::args_os().nth(1).is_none_or(|arg| arg == "--open");
    #[cfg(feature = "capture")]
    let plain = plain
        && std::env::var_os("GIRABRANI_MEASURE").is_none()
        && std::env::var_os("GIRABRANI_PAGE").is_none();
    plain
}

/// Starts reading on a thread. The first frame takes the result through [`early`] if it is
/// ready in time; otherwise the ready callback waits for it through [`pending`].
pub(super) fn start(worker: rune::AppHandle<State>, needs_catalog: bool, benchmark: bool) {
    let (send, receive) = mpsc::sync_channel(1);
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(receive);
    std::thread::spawn(move || {
        let _ = send.send(read(worker, needs_catalog, benchmark));
    });
}

/// Use a completed read immediately. A pending read must never hold the first frame.
pub(super) fn early() -> Option<Boot> {
    let mut slot = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let boot = slot.as_ref()?.try_recv().ok()?;
    *slot = None;
    Some(boot)
}

/// The read still in flight, once the first frame went without it.
pub(super) fn pending() -> Option<mpsc::Receiver<Boot>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

fn read(worker: rune::AppHandle<State>, needs_catalog: bool, benchmark: bool) -> Boot {
    let store = (needs_catalog && !benchmark)
        .then(|| std::panic::catch_unwind(|| rune::prefs::Prefs::open("dev.cmdrchara.girabrani")));
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    let restored = match &store {
        Some(Ok(prefs)) => std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pages::imports::restore(prefs)
        }))
        .ok()
        .and_then(Result::ok),
        Some(Err(_)) => None,
        None => Some(Vec::new()),
    };
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let remembered = match &store {
        Some(Ok(prefs)) if plain_launch() && girabrani_library::local_count() == 0 => {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::remember::restore(prefs)
            }))
            .unwrap_or(false)
        }
        _ => false,
    };
    let local = girabrani_library::local_track(0).is_some();
    // Only decode the onboarding sleeves once we know the library is empty.
    if !local {
        crate::art::prepare_welcome();
    }
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    let new_window = local && girabrani_platform::music::launched_window();
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    if new_window && let Some(Ok(prefs)) = &store {
        let prefs = prefs.path().map(rune::prefs::Prefs::at);
        std::thread::spawn(move || {
            if let Some(prefs) = prefs {
                crate::remember::save(&prefs, &settings::catalog_key());
            }
        });
    }
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    let new_window = false;
    let prefs = store.map(|store| {
        store.map_err(|_| ()).and_then(|store| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                settings::load(worker.clone(), store)
            }))
            .map_err(|_| ())
        })
    });
    let catalog = needs_catalog.then(|| {
        #[cfg(feature = "capture")]
        if benchmark {
            return Catalog::fixture(50_000);
        }
        let catalog = Catalog::album();
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        if local {
            crate::art::index_covers(&catalog);
            crate::art::start_previews(worker.clone());
        }
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if remembered {
            crate::art::index_covers(&catalog);
        }
        catalog
    });
    let output = (!benchmark).then(|| {
        let sink = worker.clone();
        Output::new(std::sync::Arc::new(move |index, status, position_ms| {
            let source = girabrani_library::local_track(index);
            sink.update(move |s, tx| {
                if index < s.catalog.tracks().len()
                    && source.is_some() == girabrani_library::local_track(index).is_some()
                    && !s.previewed(index)
                {
                    // Decoder updates normally land immediately. Fade the artwork
                    // colors on an automatic advance just as on a manual skip.
                    if s.selected != index
                        && s.settings.open
                        && s.settings.theme.is_none()
                        && s.style == crate::Style::Liquid
                        && !s.settings.reduce_motion
                    {
                        tx.animated();
                    }
                    s.sync_playback(index, status, position_ms);
                }
            });
        }))
    });
    Boot {
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        restored,
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        remembered,
        local,
        needs_catalog,
        new_window,
        prefs,
        catalog,
        output,
        recovery: worker,
    }
}

impl Boot {
    pub(super) fn apply(self, s: &mut State) {
        let Self {
            local,
            needs_catalog,
            prefs,
            catalog,
            output,
            new_window,
            ..
        } = self;
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        if local && needs_catalog {
            *s = s.fresh_library_state();
        } else if self.restored.is_none() {
            s.pages.import = pages::imports::Progress::Failed;
        }
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        let _ = needs_catalog;
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if self.remembered {
            *s = s.fresh_library_state();
        }
        if let Some(catalog) = catalog {
            s.catalog = catalog;
        }
        s.output = output;
        s.library_ready = true;
        match prefs {
            Some(Ok(prefs)) => prefs.apply(s),
            Some(Err(())) => s.settings.failed = true,
            None => {}
        }
        if local && !s.player.has_session {
            let ids = 0..girabrani_library::local_count();
            s.set_queue(ids.collect());
            s.sync_playback(0, Status::Paused, 0);
        }
        s.opened_files = new_window;
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        if self.remembered {
            crate::remember::refresh(self.recovery);
        }
        #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
        if let Some(missing) = self.restored.filter(|ids| !ids.is_empty()) {
            let recovery = self.recovery;
            std::thread::spawn(move || pages::imports::recover(recovery, missing, None));
        }
    }
}

/// Finishes what needs a transaction once the library is in place.
pub(super) fn opened(s: &mut State, tx: &mut rune::Tx) {
    // A slow library restore replaces State. Start the check only once it is final.
    #[cfg(not(any(test, feature = "capture")))]
    pages::updates::check(s, tx);
    #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
    if std::mem::take(&mut s.opened_files) {
        s.show(pages::Route::LocalTracks, tx);
        girabrani_platform::music::ready();
    }
    #[cfg(any(target_os = "ios", target_os = "android", target_env = "ohos"))]
    let _ = (s, tx);
}
