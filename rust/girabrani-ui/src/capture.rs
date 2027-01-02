use super::{Catalog, State, Style, Tab, view};
use rune::App;
use std::{cell::RefCell, rc::Rc, time::Instant};

mod timings;

// Rune applies --prefer to offscreen captures, but a native window reads the OS.
// Honour the same opt-out during interactive recordings without changing macOS.
pub(super) fn apply_motion_preference(cx: &mut rune::Cx<State>) {
    static REDUCE: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        rune::tooling::Args::parse().prefer.reduce_motion == Some(true)
    });
    if *REDUCE {
        cx.reduced_motion(true);
    }
}

/// Exercise a held pointer crossing the entire bar, including the tab boundaries.
/// This measures input and scene updates only. No GPU or presentation is involved.
pub fn measure_dock() {
    use rune::TouchPhase;
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        let state = State {
            style,
            catalog: Catalog::album(),
            ..State::default()
        };
        let mut rt = rune::Runtime::new(state, view, (360., 800.), rune::Env::default());
        let dt = 1.0 / 120.0;
        rt.frame(dt);
        let (x, y) = rt.find("tab-home").unwrap();
        let end = rt.find("tab-search").unwrap().0;
        rt.touch(1, TouchPhase::Started, x, y, 0.);
        let mut samples = Vec::with_capacity(1200);
        for step in 1..=1320 {
            let progress = (60 - (step % 120_i32 - 60).abs()) as f32 / 60.;
            let dx = progress * (end - x);
            let start = Instant::now();
            rt.touch(1, TouchPhase::Moved, x + dx, y, f64::from(step) * dt);
            rt.frame(dt);
            let ns = start.elapsed().as_nanos();
            if step > 120 {
                samples.push(ns);
            }
            // Rune treats the first eight points as a potential tap. Once the
            // drag starts it must stay captured, even on the return to Home.
            if step >= 60 || dx > 8. {
                assert!(rt.state.dock_preview.is_some(), "{style:?} step {step}");
            }
            assert!(rt.state.tab == Tab::Library && !rt.state.settings.open);
        }
        rt.touch(1, TouchPhase::Ended, x, y, 1321. * dt);
        rt.frame(dt);
        assert!(rt.state.tab == Tab::Home && rt.panic_report().is_none());
        for ns in samples {
            println!("dock,{style:?},{ns}");
        }
    }
}

fn report(name: &str, mut samples: Vec<u128>) {
    samples.sort_unstable();
    let at = |q: usize| samples[(samples.len() - 1) * q / 100] as f64 / 1e6;
    println!(
        "{name:<14} median {:8.3} ms   p95 {:8.3} ms   max {:8.3} ms",
        at(50),
        at(95),
        at(100)
    );
}

fn large_catalog() -> Catalog {
    use girabrani_library::LocalTrack;
    let words = [
        "Luce", "Harbor", "Cenere", "Night", "Vela", "River", "Estate", "Signal", "Faro", "Glass",
        "Onda", "Paper", "Sale", "Winter", "Molo", "Static",
    ];
    let word = |n: usize| words[n % words.len()];
    let count = std::env::var("GIRABRANI_TRACKS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(50_000);
    let tracks = (0..count)
        .map(|i| {
            let release = i / 12;
            let credit = release / 4;
            let artist = format!("{} {} {credit}", word(credit), word(credit / 16 + 3));
            let album = format!("{} {} {release}", word(release * 7), word(release / 16));
            let title = format!("{} {} {i}", word(i * 5 + 1), word(i / 16 + release));
            LocalTrack {
                path: format!("/music/{artist}/{album}/{:02} {title}.flac", i % 12 + 1).into(),
                title,
                album_artist: Some(artist.clone()),
                artist,
                album: Some(album),
                genre: Some(format!("Genre {}", release % 40)),
                composer: Some(format!("Composer {} {}", word(credit * 3), credit % 300)),
                year: Some((1970 + release % 55).to_string()),
                number: Some((i % 12 + 1) as u32),
                duration_ms: 180_000 + (i % 90) as u32 * 1000,
                ..LocalTrack::default()
            }
        })
        .collect();
    girabrani_library::start_session(tracks).expect("empty session");
    super::art::preview_covers(count);
    let catalog = Catalog::album();
    super::art::index_covers(&catalog);
    catalog
}

pub(super) fn home_state() -> State {
    let catalog = large_catalog();
    let count = catalog.tracks().len();
    let mut state = State {
        catalog,
        tab: Tab::Home,
        library_ready: true,
        ..State::default()
    };
    state.populate_tags(0);
    super::art::prepare_player();
    state.set_queue((0..count).collect());
    state.sync_playback(0, girabrani_platform::Status::Paused, 0);
    state
}

// Use the actual navigation routes and virtual lists, with the same catalog
// and paused transport for every native-window run.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Scene {
    Home,
    Minimal,
    Detached,
    PlayerOptions,
    Library,
    Songs,
    Albums,
    Playlists,
    Playlist,
    Queue,
    MixedQueue,
    QueueFind,
    DesktopFind,
    QueueEditor,
    Lyrics,
    Settings,
    Appearance,
    Seek,
}

impl Scene {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "home" => Self::Home,
            "mini-minimal" | "mini-minimal-live" => Self::Minimal,
            "mini-detached" => Self::Detached,
            "player-preview" => Self::PlayerOptions,
            "library" => Self::Library,
            "songs" => Self::Songs,
            "albums" => Self::Albums,
            "playlists" => Self::Playlists,
            "playlist" => Self::Playlist,
            "queue" => Self::Queue,
            "queue-mixed" => Self::MixedQueue,
            "queue-find" => Self::QueueFind,
            "desktop-find" => Self::DesktopFind,
            "queue-editor" => Self::QueueEditor,
            "lyrics" => Self::Lyrics,
            "settings" => Self::Settings,
            "appearance" => Self::Appearance,
            "seek" => Self::Seek,
            _ => return None,
        })
    }

    fn viewport(self) -> Option<&'static str> {
        match self {
            Self::Home
            | Self::Minimal
            | Self::Detached
            | Self::Library
            | Self::Songs
            | Self::Albums => Some("viewport"),
            Self::Playlists | Self::Playlist | Self::QueueEditor => Some("page-body"),
            Self::Queue | Self::MixedQueue => Some("queue-list"),
            Self::QueueFind | Self::DesktopFind => Some(crate::queue::picker::RESULTS),
            Self::Lyrics => Some("lyrics-list"),
            Self::Settings | Self::Appearance | Self::PlayerOptions => Some("preferences-list"),
            Self::Seek => None,
        }
    }

    fn prepare(self, state: &mut State) {
        use super::library::Page;
        match self {
            Self::Home => {}
            Self::Minimal => state.settings.minimal_player = true,
            Self::Detached => {
                state.settings.minimal_player = true;
                state.settings.detached_search = true;
            }
            Self::PlayerOptions => {
                state.settings.minimal_player = true;
                state.settings.preview("player-options");
            }
            Self::Library | Self::Songs | Self::Albums => {
                state.tab = Tab::Library;
                state.collection = match self {
                    Self::Songs => Page::Songs,
                    Self::Albums => Page::Albums,
                    _ => Page::Overview,
                };
            }
            Self::Playlists => {
                state.tab = Tab::Library;
                let count = state.catalog.tracks().len();
                for i in 0..16 {
                    state.pages.lists.push(girabrani_library::Playlist {
                        name: format!("Mix {}", i + 1),
                        tracks: (i..count).step_by(16).collect(),
                        rule: None,
                    });
                }
                for word in ["Luce", "Harbor", "Cenere", "Night"] {
                    state.pages.lists.push(girabrani_library::Playlist {
                        name: word.into(),
                        rule: Some(girabrani_library::Rule::Search(word.into())),
                        ..Default::default()
                    });
                }
                state.prepare_page(super::pages::Route::Lists);
            }
            Self::Playlist => {
                state.tab = Tab::Library;
                state.pages.lists.push(girabrani_library::Playlist {
                    name: "Mix".into(),
                    tracks: (0..state.catalog.tracks().len()).collect(),
                    rule: None,
                });
                state.prepare_page(super::pages::Route::List(0));
            }
            Self::Queue => state.player.queue_scene(),
            Self::QueueFind | Self::DesktopFind => {
                if self == Self::QueueFind {
                    state.player.queue_scene();
                }
                state.player.finder.get_or_insert_default().query = rune::TextEdit::new("Luce");
            }
            Self::MixedQueue => {
                state.player.queue_scene();
                state.additions = (1..state.queue.len()).step_by(5).collect();
            }
            Self::QueueEditor => {
                state.player.queue_scene();
                state.prepare_page(super::pages::Route::Queue);
            }
            Self::Lyrics => {
                state.lyrics_scene(state.style);
                let mut cues = String::new();
                for i in 0..90 {
                    use std::fmt::Write;
                    writeln!(
                        &mut cues,
                        "[{:02}:{:02}]Luce sul mare · {}",
                        i / 30,
                        2 * (i % 30),
                        i + 1
                    )
                    .unwrap();
                }
                state.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
            }
            Self::Settings => state.settings.open = true,
            Self::Appearance => super::settings::Settings::appearance_scene(state, state.style),
            Self::Seek => state.player.open = true,
        }
    }
}

pub(super) fn native_scene() -> Option<State> {
    let scene = Scene::parse(&std::env::var("GIRABRANI_MEASURE").ok()?)?;
    let mut state = home_state();
    scene.prepare(&mut state);
    Some(state)
}

fn home_offset(step: usize) -> f64 {
    (60 - (step % 120).abs_diff(60)) as f64 * 6.
}

/// Force the same view updates on each pass. This measures the UI thread only.
/// GIRABRANI_MEASURE=home drives the same scroll in a native desktop window.
pub fn measure_120() {
    const DT: f64 = 1. / 120.;
    let state = home_state();
    let mut rt = rune::Runtime::new(state, view, (1280., 820.), rune::Env::default());
    for (name, tab, scene) in [
        ("desktop home", Tab::Home, Scene::Home),
        ("desktop search", Tab::Search, Scene::Home),
        ("player seek", Tab::Home, Scene::Seek),
        ("desktop queue search", Tab::Home, Scene::DesktopFind),
        ("desktop minimal", Tab::Home, Scene::Minimal),
        ("phone queue search", Tab::Home, Scene::QueueFind),
        ("phone minimal", Tab::Home, Scene::Minimal),
        ("phone player preview", Tab::Home, Scene::PlayerOptions),
    ] {
        if scene == Scene::QueueFind {
            rt.set_viewport((393., 852.), 1.);
        }
        rt.update(|s, _| {
            s.tab = tab;
            s.player.open = false;
            s.player.preview = None;
            s.player.finder = None;
            s.settings.minimal_player = false;
            scene.prepare(s);
        });
        let viewport = scene.viewport();
        let mut times = Vec::with_capacity(360);
        for step in 0..480 {
            let at = Instant::now();
            rt.update(|s, tx| {
                if let Some(key) = viewport {
                    tx.instant();
                    tx.scroll_to_y_f64(key, home_offset(step));
                } else {
                    s.player.preview = Some(10_000 + (step * 1000 / 120) as u32);
                }
            });
            rt.frame(DT);
            if step >= 120 {
                times.push(at.elapsed().as_nanos());
            }
            if step == 60
                && let Some(key) = viewport
            {
                assert!(
                    rt.scroll_offset_f64(key).is_some_and(|p| p.1 > 0.),
                    "{name}"
                );
            }
        }
        assert!(rt.panic_report().is_none());
        let late = times.iter().filter(|&&ns| ns * 120 > 1_000_000_000).count();
        report(&format!("{name} ({late}/360 over budget)"), times);
    }
}

/// Search and motion cost over a large imported library: handlers, view, layout and
/// scene for each frame. GPU work and presentation are not included.
pub fn measure_library() {
    let catalog = large_catalog();
    let count = catalog.tracks().len();
    let mut state = State {
        catalog,
        tab: Tab::Search,
        library_ready: true,
        ..super::initial_state()
    };
    state.set_queue((0..count).collect());
    state.sync_playback(0, girabrani_platform::Status::Paused, 0);
    let mut rt = rune::Runtime::new(state, view, (430., 932.), rune::Env::default());
    let dt = 1.0 / 200.0;
    for _ in 0..4 {
        rt.frame(dt);
    }
    let time = |rt: &mut rune::Runtime<State>, change: &dyn Fn(&mut State)| {
        let start = Instant::now();
        rt.update(|s, _| change(s));
        rt.frame(dt);
        let elapsed = start.elapsed().as_nanos();
        assert!(rt.panic_report().is_none());
        elapsed
    };
    for query in ["luce harbor", "genre 12", "composer vela", "zzz"] {
        let mut keys = Vec::new();
        let mut first = Vec::new();
        for _ in 0..5 {
            for end in 1..=query.len() {
                let text = &query[..end];
                let ns = time(&mut rt, &|s| s.search_query = rune::TextEdit::new(text));
                if end == 1 {
                    first.push(ns)
                } else {
                    keys.push(ns)
                }
            }
            time(&mut rt, &|s| s.search_query = rune::TextEdit::default());
        }
        report(&format!("first {}", &query[..1]), first);
        report(query, keys);
    }
    for (name, tab, query) in [
        ("sheet search", Tab::Search, "luce"),
        ("sheet library", Tab::Library, ""),
        ("sheet home", Tab::Home, ""),
        ("sheet albums", Tab::Library, "albums"),
    ] {
        time(&mut rt, &|s| {
            s.tab = tab;
            if query == "albums" {
                s.collection = super::library::Page::Albums;
            } else {
                s.search_query = rune::TextEdit::new(query);
            }
        });
        let mut frames = Vec::new();
        for round in 0..4 {
            rt.update(|s, _| {
                if round % 2 == 0 {
                    s.player.expand();
                } else {
                    s.player.back();
                }
            });
            for _ in 0..60 {
                std::thread::sleep(std::time::Duration::from_millis(5));
                frames.push(time(&mut rt, &|_| {}));
            }
        }
        report(name, frames);
    }
    for (name, tab) in [
        ("scroll search", Tab::Search),
        ("scroll albums", Tab::Library),
    ] {
        rt.update(|s, _| {
            s.player.open = false;
            s.tab = tab;
            s.search_query = rune::TextEdit::new("luce");
        });
        for _ in 0..400 {
            rt.frame(dt);
        }
        let mut frames = Vec::new();
        for step in 1..=1500 {
            let start = Instant::now();
            rt.update(|_, tx| {
                tx.instant();
                tx.scroll_to_y_f64("viewport", f64::from(step) * 60.);
            });
            rt.frame(dt);
            frames.push(start.elapsed().as_nanos());
        }
        assert!(rt.panic_report().is_none());
        assert!(
            rt.scroll_offset_f64("viewport")
                .is_some_and(|at| at.1 > 80_000.)
        );
        report(name, frames);
    }
    for (name, look) in [
        ("play classic", crate::settings::PlayerView::Classic),
        ("play vinyl", crate::settings::PlayerView::Vinyl),
    ] {
        time(&mut rt, &|s| {
            s.settings.player_view = look;
            s.sync_playback(0, girabrani_platform::Status::Playing, 0);
            s.player.expand();
        });
        let mut frames = Vec::new();
        for _ in 0..400 {
            std::thread::sleep(std::time::Duration::from_millis(4));
            let start = Instant::now();
            rt.frame(dt);
            frames.push(start.elapsed().as_nanos());
        }
        report(name, frames.split_off(200));
    }
}

/// Exercise both Settings columns at a simulated 200 Hz. Timings cover event
/// handling and frame construction on the UI thread, excluding the GPU.
pub fn measure_settings() {
    const DT: f64 = 1. / 200.;
    let mut state = State {
        catalog: Catalog::album(),
        library_ready: true,
        ..State::default()
    };
    state.settings.open = true;
    let mut rt = rune::Runtime::new(state, view, (1280., 820.), rune::Env::default());
    rt.core_mut().enable_motion_needs_cause();
    rt.frame(DT);
    for key in ["preferences-list", "preferences-index"] {
        let (x, y) = rt.find(key).unwrap();
        let mut times = Vec::new();
        for i in 0..400 {
            let at = Instant::now();
            rt.wheel(x, y, if i % 80 < 40 { -4. } else { 4. });
            rt.frame(DT);
            times.push(at.elapsed().as_nanos());
            if i == 39 {
                assert!(rt.scroll_offset_f64(key).unwrap().1 > 0.);
            }
        }
        report(key, times);
    }
    let mut taps = Vec::new();
    let mut frames = Vec::new();
    for key in [
        "pane-sound",
        "pane-library",
        "pane-player",
        "pane-appearance",
    ]
    .into_iter()
    .cycle()
    .take(32)
    {
        let (x, y) = rt.find(key).unwrap();
        let at = Instant::now();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(DT);
        taps.push(at.elapsed().as_nanos());
        for _ in 0..38 {
            let at = Instant::now();
            rt.frame(DT);
            frames.push(at.elapsed().as_nanos());
        }
    }
    report("switch", taps);
    report("transition", frames);
    for (name, field, word) in [
        ("settings filter", "settings-query", "autoeq"),
        ("AutoEQ filter", "model", "sony wh"),
    ] {
        if field == "model" {
            rt.update(|s, tx| s.show(super::pages::Route::AutoEq, tx));
            for _ in 0..100 {
                rt.frame(DT);
            }
        }
        let (x, y) = rt.find(field).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(DT);
        let mut search = Vec::new();
        for _ in 0..6 {
            for c in word.chars() {
                let at = Instant::now();
                rt.paste(c.to_string());
                rt.frame(DT);
                search.push(at.elapsed().as_nanos());
            }
            for _ in word.chars() {
                let at = Instant::now();
                rt.key(rune::KeyEvent {
                    key: rune::Key::Backspace,
                    mods: Default::default(),
                });
                rt.frame(DT);
                search.push(at.elapsed().as_nanos());
            }
        }
        report(name, search);
    }
    assert!(rt.panic_report().is_none());
}

/// Time phone transitions on the UI thread at 120 Hz, excluding the GPU.
/// Each line covers the frame that answers the tap and the animation after it.
pub fn measure_phone() {
    use super::pages::Route;
    const DT: f64 = 1. / 120.;
    const FRAMES: usize = 90;
    type Act = fn(&mut State, &mut rune::Tx);
    for style in [Style::Liquid, Style::Material, Style::Miuix] {
        let state = State {
            style,
            catalog: Catalog::album(),
            library_ready: true,
            ..State::default()
        };
        let mut rt = rune::Runtime::new(state, view, (360., 800.), rune::Env::default());
        for _ in 0..FRAMES {
            rt.frame(DT);
        }
        let acts: [(&str, Act); 9] = [
            ("player open", |s, _| s.player.open = true),
            ("player close", |s, _| s.player.open = false),
            ("settings", |s, _| s.settings.open = true),
            ("equalizer", |s, tx| s.show(Route::Eq, tx)),
            ("statistics", |s, tx| s.show(Route::Stats, tx)),
            ("services", |s, tx| s.show(Route::Services, tx)),
            ("import", |s, tx| s.show(Route::ImportMusic, tx)),
            ("design", |s, tx| s.show(Route::Design, tx)),
            ("welcome", |s, _| {
                s.settings.open = false;
                s.welcome = Some(crate::welcome::Step::Intro);
            }),
        ];
        for (name, act) in acts {
            for run in ["first", "again"] {
                let mut times = Vec::with_capacity(FRAMES);
                for i in 0..FRAMES {
                    let at = Instant::now();
                    if i == 0 {
                        rt.update(act);
                    }
                    rt.frame(DT);
                    times.push(at.elapsed().as_nanos());
                }
                report(&format!("{style:?} {name} {run}"), times);
            }
        }
    }
}

/// Native-window measurements. Keep wall-clock samples separate from virtual time.
pub(super) fn instrument(app: App<State>, start: Instant) -> App<State> {
    // Keep the normal boot path (including early restore) for a saved catalog.
    // GIRABRANI_MEASURE would instead replace it with an in-memory fixture.
    if std::env::var_os("GIRABRANI_MEASURE_RESTORE").is_some() {
        let handle = app.handle();
        let mut first = true;
        return app.on_frame_drawn(move |rt| {
            let elapsed = start.elapsed().as_nanos();
            let count = rt.state.catalog.tracks().len();
            if first {
                first = false;
                println!("first,{elapsed},{count}");
            }
            if rt.state.library_ready {
                println!("ready,{elapsed},{count}");
                handle.quit();
            }
        });
    }

    // Drive the same live offset as the drag handler using the actual window layout.
    let dock = std::env::var("GIRABRANI_DOCK").ok();
    let preview = dock
        .as_deref()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| (0.0..=2.0).contains(v));
    let mode = std::env::var("GIRABRANI_MEASURE");
    let scene = mode.as_deref().ok().and_then(Scene::parse);
    // Keep the original rebuild-every-step workload for comparisons. The
    // companion run changes just the viewport, like a native scroll event.
    let scroll_only = mode.as_deref() == Ok("mini-minimal-live") || scene == Some(Scene::Detached);
    let viewport = scene.and_then(Scene::viewport);
    let seek = scene == Some(Scene::Seek);
    let steps = match mode.as_deref() {
        Ok("startup") => 0,
        _ if scene.is_some() => std::env::var("GIRABRANI_STEPS")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&n| (120..=36_000).contains(&n))
            .unwrap_or(if cfg!(target_os = "android") {
                2400
            } else {
                600
            }),
        Ok("scroll" | "list") => 600,
        Err(_) if dock.as_deref() == Some("sweep") || preview.is_some() => 360,
        _ => return app,
    };
    let handle = app.handle();
    let mut drawn = Vec::with_capacity(steps + 4);
    // For pixel comparisons, leave the last scroll or seek position on
    // screen. The idle window may remain open long after the scripted run.
    let hold = scene.is_some() && std::env::var_os("GIRABRANI_FROZEN").is_some();
    let (app, timing) = timings::attach(app, start, steps, hold);
    let mut travel = None;
    let presented = Rc::new(RefCell::new(Vec::with_capacity(steps + 8)));
    let timestamps = presented.clone();
    app.on_frame_presented(move |frame| {
        if hold {
            return;
        }
        let time = frame
            .presented_at()
            .map(|at| at.duration_since(start).as_nanos());
        timestamps
            .borrow_mut()
            .push((frame.seq(), time, start.elapsed().as_nanos()));
    })
    .on_frame_drawn(move |rt| {
        if drawn.len() > steps || rt.state.catalog.tracks().is_empty() {
            return;
        }
        let offset = if seek {
            f64::from(rt.state.player.preview.unwrap_or(0))
        } else if rt.state.benchmark || viewport.is_some() {
            rt.scroll_offset_f64(viewport.unwrap_or("viewport"))
                .expect("missing benchmark viewport")
                .1
        } else {
            let (Some((home, _)), Some((selection, _))) =
                (rt.find("tab-home"), rt.find("selection"))
            else {
                return;
            };
            if preview.is_some() && !drawn.is_empty() {
                return;
            }
            f64::from(selection - home)
        };
        if drawn.last().is_some_and(|&(_, y)| y == offset) {
            return;
        }
        drawn.push((start.elapsed().as_nanos(), offset));
        if drawn.len() <= steps && seek {
            // Sweep a minute in both directions without starting an audio device.
            let ms = 10_000 + (120 - (drawn.len() % 240).abs_diff(120)) as u32 * 500;
            handle.update(move |s, _| s.player.preview = Some(ms));
        } else if drawn.len() <= steps && !rt.state.benchmark && viewport.is_none() {
            let width = rt.find("tab-library").unwrap().0 - rt.find("tab-home").unwrap().0;
            let step = (drawn.len() - 1) % 120;
            let pos = preview.unwrap_or_else(|| step.abs_diff(60) as f32 / 30.);
            handle.update(move |s, tx| {
                super::navigation::DockDrag::update(
                    s,
                    tx,
                    pos.round() as usize,
                    pos * width,
                    false,
                );
            });
        } else if drawn.len() <= steps {
            let key = viewport.unwrap_or("viewport");
            let y = if viewport.is_some() {
                // Short settings panes must reverse before reaching the end.
                let range = travel.get_or_insert_with(|| {
                    let max = rt.scroll_max_f64(key).expect("scrollable scene").1;
                    assert!(
                        max > 0.,
                        "benchmark needs a smaller window or more content in {key}"
                    );
                    max.min(360.)
                });
                home_offset(drawn.len()) * *range / 360.
            } else {
                drawn.len() as f64 * 40.0
            };
            handle.update_if(move |_, tx| {
                tx.instant();
                tx.scroll_to_y_f64(key, y);
                !scroll_only
            });
        } else if !hold {
            if let Some(trace) = &timing {
                println!(
                    "commits={} rebuilds={} remounts={} relayouts={} nodes={}",
                    rt.stats.commits,
                    rt.stats.rebuilds,
                    rt.stats.remounts,
                    rt.stats.relayouts,
                    rt.stats.layout_total_nodes
                );
                trace.save();
            }
            if viewport.is_some() {
                let elapsed = drawn[steps].0 - drawn[120].0;
                println!(
                    "{},{},{steps},{elapsed}",
                    mode.as_deref().unwrap(),
                    rt.state.catalog.tracks().len()
                );
            }
            // The Android log buffer can drop thousands of lines at once.
            // Long runs use SurfaceFlinger for presentation timestamps.
            if cfg!(target_os = "android") && viewport.is_some() && steps > 600 {
                handle.quit();
                return;
            }
            for (time, offset) in &drawn {
                println!("drawn,{time},{offset}");
            }
            // The last submissions may still be in flight when the window exits.
            for (seq, time, callback) in presented.borrow().iter() {
                if !rt.state.benchmark {
                    println!("callback,{seq},{callback}");
                }
                println!(
                    "presented,{seq},{}",
                    time.map(|ns| ns.to_string()).unwrap_or_default()
                );
            }
            handle.quit();
        }
    })
}

pub(super) fn preview(state: &mut State, route: &str) {
    match std::env::var("GIRABRANI_LANGUAGE").as_deref() {
        Ok("it") => state.settings.language = 1,
        Ok("en") => state.settings.language = 2,
        _ => {}
    }
    if state.catalog.tracks().len() != girabrani_library::track_count() {
        return;
    }
    preview_page(state, route);
    // Apply the zero-based track after the page sets up its own playback fixture.
    if rune::is_headless()
        && let Ok(track) = std::env::var("GIRABRANI_PREVIEW_TRACK")
        && let Ok(index) = track.parse::<usize>()
        && index < state.catalog.tracks().len()
    {
        let halfway = girabrani_library::duration_ms(index) / 2;
        state.sync_playback(index, girabrani_platform::Status::Paused, halfway);
    }
}

fn preview_page(state: &mut State, route: &str) {
    use super::pages::Route;
    use girabrani_library::{Playlist, Rule};
    use girabrani_platform::services::Service;
    let route = match route {
        "mini-minimal"
        | "mini-plain"
        | "mini-songs"
        | "mini-playlist"
        | "player-preview"
        | "player-preview-wave"
        | "mini-window" => {
            state.settings.minimal_player = true;
            state.settings.plain_mini_player = route == "mini-plain";
            state.sync_playback(1, girabrani_platform::Status::Paused, 8500);
            match route {
                "mini-songs" => "songs",
                "mini-playlist" => "list",
                "player-preview" | "player-preview-wave" => {
                    state.settings.wave_seek = route == "player-preview-wave";
                    "player-options"
                }
                _ => "recent-playing",
            }
        }
        "search-detached" => {
            state.settings.detached_search = true;
            "search"
        }
        "sound-fade" => {
            state.settings.auto_fade = 5;
            state.settings.fade_between_albums = true;
            "sound"
        }
        "appearance-detached" => {
            super::settings::Settings::appearance_scene(state, state.style);
            state.settings.detached_search = true;
            return;
        }
        "album-square" | "list-square" | "player-square" => {
            state.settings.artwork = super::settings::ArtworkStyle::Square;
            route.trim_end_matches("-square")
        }
        "artist-centered" | "artist-full-centered" | "artist-cover-centered" => {
            state.settings.artist_page = match route {
                "artist-full-centered" => super::settings::ArtistPage::Full,
                "artist-cover-centered" => super::settings::ArtistPage::AlbumCover,
                _ => super::settings::ArtistPage::Spotlight,
            };
            crate::pages::design::center_page(
                state,
                super::library::Page::Artist(state.catalog.artist(1)),
            );
            "artist"
        }
        "artist-full" => {
            state.settings.artist_page = super::settings::ArtistPage::Full;
            "artist"
        }
        "artist-cover" => {
            state.settings.artist_page = super::settings::ArtistPage::AlbumCover;
            "artist"
        }
        _ => route,
    };
    let page = match route {
        "welcome-ready" => {
            state.tab = Tab::Home;
            state.pages.import =
                crate::pages::imports::Progress::Ready(crate::pages::imports::Summary {
                    first: 0,
                    added: state.catalog.tracks().len(),
                    lists: 2,
                    skipped: 0,
                });
            return;
        }
        "welcome-import" | "welcome-copying" => {
            state.catalog = girabrani_library::Catalog::default();
            state.library_ready = true;
            state.welcome = Some(crate::welcome::Step::Music);
            state.prepare_page(Route::ImportMusic);
            if route == "welcome-copying" {
                crate::pages::imports::preview(&mut state.pages.import);
            }
            return;
        }
        "empty-library" | "empty-settings" => {
            state.catalog = girabrani_library::Catalog::default();
            state.library_ready = true;
            if route == "empty-settings" {
                state.music_deferred = true;
                state.settings.open = true;
            }
            return;
        }
        "welcome" | "welcome-style" | "welcome-music" => {
            state.catalog = girabrani_library::Catalog::default();
            state.library_ready = true;
            state.welcome = Some(match route {
                "welcome-style" => crate::welcome::Step::Style,
                "welcome-music" => crate::welcome::Step::Music,
                _ => crate::welcome::Step::Intro,
            });
            return;
        }
        "motion-cover" => {
            state.collection = super::library::Page::Album;
            Route::Motion
        }
        "queue-find" | "desktop-find" => {
            state.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            state.replace_queue(vec![1, 5, 3, 6, 4, 2]);
            if route == "desktop-find" {
                state.collection = super::library::Page::Album;
            }
            Scene::parse(route).unwrap().prepare(state);
            return;
        }
        "lyrics-bilingual" | "desktop-bilingual" => {
            if route == "desktop-bilingual" {
                state.desktop_lyrics = true;
                state.collection = super::library::Page::Album;
            } else {
                state.lyrics_scene(state.style);
            }
            state.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            let cues = "[00:00]The last train\n[00:00]L’ultimo treno\n\
                [00:02]cuts the river\n[00:02]taglia il fiume\n\
                [00:04]into blue lines.\n[00:04]in strisce blu.\n\
                [00:06]For a moment\n[00:06]Per un istante\n\
                [00:08]the whole city\n[00:08]la città intera\n\
                [00:10]fits in the palm\n[00:10]sta nel palmo\n\
                [00:12]of your hand\n[00:12]della tua mano\n\
                [00:14]against the glass.\n[00:14]contro il vetro.";
            state.lyrics[1].replace(girabrani_lyrics::read_document(cues.as_bytes()));
            return;
        }
        "desktop-lyrics" => {
            state.desktop_lyrics = true;
            state.sync_playback(1, girabrani_platform::Status::Paused, 8500);
            state.collection = super::library::Page::Album;
            return;
        }
        "lyric-break" => {
            state.lyrics_scene(state.style);
            state.settings.lyric_style = 1;
            let cues = "[00:00]Luce\n[00:03]Sulla città<00:05.00>\n[00:12]Nel blu\n[00:14]Ancora";
            state.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
            return;
        }
        "lyrics-panorama" | "lyrics-center" | "lyrics-card" | "lyrics-backdrop"
        | "lyrics-notes" | "lyrics-only" | "lyrics-cinema" | "lyrics-vinyl" | "queue-vinyl" => {
            if route.ends_with("vinyl") {
                state.settings.player_view = crate::settings::PlayerView::Vinyl;
            }
            state.lyrics_scene(state.style);
            state.settings.lyric_view = match route {
                "lyrics-only" => crate::settings::LyricView::Verses,
                "lyrics-cinema" => crate::settings::LyricView::Cinema,
                "lyrics-panorama" => crate::settings::LyricView::Panorama,
                "lyrics-center" => crate::settings::LyricView::Center,
                "lyrics-card" => crate::settings::LyricView::Card,
                "lyrics-backdrop" => crate::settings::LyricView::Backdrop,
                _ => crate::settings::LyricView::Cover,
            };
            let cues = "[00:00]夜が明ける前に\n[00:00]Yoru ga akeru mae ni\n\
                [00:01]窓の灯りが消えて\n[00:01]Mado no akari ga kiete\n\
                [00:02]朝の光が街を包む\n[00:02]Asa no hikari ga machi o tsutsumu\n\
                [00:05]静かな川が歌っている\n[00:05]Shizuka na kawa ga utatte iru\n\
                [00:08]<00:08.00>青い<00:08.40>空の<00:08.70>下で<00:09.20>歩こう<00:11.00>\n\
                [00:08]Aoi sora no shita de arukō\n\
                [00:12]窓を開けて風を待つ\n[00:12]Mado o akete kaze o matsu\n\
                [00:14]星がゆっくり帰ってくる\n[00:14]Hoshi ga yukkuri kaette kuru\n\
                [00:15]また明日ここで会おう\n[00:15]Mata ashita koko de aō";
            state.lyrics[0].replace(girabrani_lyrics::read_document(cues.as_bytes()));
            if route == "queue-vinyl" {
                state.sync_playback(1, girabrani_platform::Status::Paused, 3_200);
                state.player.queue_scene();
            }
            return;
        }
        "upnext" => {
            state.player.queue_scene();
            return;
        }
        "player" | "player-blue" | "player-wave" | "player-vinyl" | "player-turntable"
        | "player-fullscreen" | "player-plain" | "player-menu" | "player-queue" => {
            use super::settings::PlayerView;
            state.settings.hide_controls_panel =
                matches!(route, "player-plain" | "player-menu" | "player-queue");
            state.settings.player_view = match route {
                "player-vinyl" => PlayerView::Vinyl,
                "player-turntable" => PlayerView::Turntable,
                "player-fullscreen" | "player-plain" | "player-menu" | "player-queue" => {
                    PlayerView::Fullscreen
                }
                _ => PlayerView::Classic,
            };
            state.settings.wave_seek = route == "player-wave";
            if route != "player" {
                state.sync_playback(1, girabrani_platform::Status::Paused, 8500);
            }
            state.player.open = true;
            if let Some(path) = std::env::var_os("GIRABRANI_PLAYER_CLIP") {
                crate::player::video::preview(state, &std::path::PathBuf::from(path));
            }
            if route == "player-menu" {
                state.prepare_page(super::pages::Route::Track(state.selected));
            } else if route == "player-queue" {
                state.player.queue_scene();
            }
            return;
        }
        "metal" | "artwork-options" | "artist-options" | "style-options" | "blur-options"
        | "finish-options" | "sound" | "player-options" | "library-options" | "sort-options"
        | "queue-options" | "settings-search" | "player-views" | "lyric-styles" => {
            state.settings.preview(route);
            return;
        }
        "sort-double" => {
            state.order = girabrani_library::Sort::Artist;
            state.settings.secondary_sort = Some(girabrani_library::Sort::Year);
            state.settings.preview("library-options");
            return;
        }
        "release" => Route::Release(state.selected),
        "album" if girabrani_library::local_count() > 0 => Route::Release(state.selected),
        "album-glow" | "album-sheen" | "album-write" | "design-title" => {
            use crate::look::title::Effect;
            if girabrani_library::local_count() > 0 {
                state.prepare_page(Route::Release(state.selected));
            } else {
                state.collection = super::library::Page::Album;
                state.pages.covers[0] = Some(1);
                state.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            }
            let effect = match route {
                "album-glow" => Effect::Glow,
                "album-write" => Effect::Write,
                _ => Effect::Sheen,
            };
            crate::pages::design::preview_effect(state, effect);
            if route == "design-title" {
                state.prepare_page(Route::Design);
            }
            return;
        }
        "album-blue" => {
            state.pages.covers[0] = Some(1);
            state.sync_playback(1, girabrani_platform::Status::Paused, 8_500);
            state.collection = super::library::Page::Album;
            return;
        }
        "artists" | "albums" | "artist" | "album" | "songs" | "favorites" => {
            use super::library::Page;
            state.favorites[1] = true;
            state.collection = match route {
                "artists" => Page::Artists,
                "albums" => Page::Albums,
                "artist" => Page::Artist(state.catalog.artist(1)),
                "album" => Page::Album,
                "songs" => Page::Songs,
                _ => Page::Favorites,
            };
            return;
        }
        "home" => {
            state.tab = Tab::Home;
            return;
        }
        "settings" => {
            state.settings.open = true;
            return;
        }
        "recent" | "recent-playing" => {
            if route == "recent-playing" {
                state.sync_playback(1, girabrani_platform::Status::Paused, 8500);
            }
            state.tab = Tab::Home;
            // Distinguish history from queue order in the side-by-side preview.
            state.recently_played = vec![1, 5, 0, 4, 3, 7];
            state.pages.lists = [
                ("Notte elettrica", vec![5, 1, 7]),
                ("Sera", vec![1, 6, 4, 2]),
                ("In viaggio", vec![3, 4, 7]),
            ]
            .into_iter()
            .map(|(name, tracks)| Playlist {
                name: name.into(),
                tracks,
                rule: None,
            })
            .collect();
            return;
        }
        "empty" => {
            state.tab = Tab::Search;
            return;
        }
        "history" => {
            state.tab = Tab::Search;
            state.pages.searches = [
                "Luce",
                "Echo Park",
                "Blue Hour",
                "Vela",
                "Faro",
                "Cenere",
                "Dune",
                "Halo",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect();
            return;
        }
        "search-lyrics" => {
            state.preview_lyric_search("dorme sotto");
            return;
        }
        "search" => {
            state.tab = Tab::Search;
            state.search_query = rune::TextEdit::new("Luce");
            state.pages.composers[2] = "Luce".into();
            state.pages.lists.push(Playlist {
                name: "Luce · Mix".into(),
                tracks: vec![0, 2],
                rule: None,
            });
            return;
        }
        "sources" | "mixed" | "videos" | "apple" | "tidal" | "online-home" | "guest" => {
            super::pages::sources::preview(state, route);
            return;
        }
        "lists" | "list-folders" | "list-rows" | "list-folder" | "queue-mixed" => Route::Lists,
        "edit-folder" => Route::Editor(Some(2)),
        "services" => Route::Services,
        "youtube" => {
            super::pages::preview_videos(state);
            Route::YouTube
        }
        "account-youtube" | "connected-youtube" => Route::Account(Service::YouTube),
        "account-apple" | "connected-apple" => Route::Account(Service::Apple),
        "account-tidal" | "connected-tidal" => Route::Account(Service::Tidal),
        "list" => Route::List(0),
        "delete" => Route::Delete(0),
        "add" => Route::Add(1),
        "new" => Route::Editor(None),
        "edit-list" => Route::Editor(Some(0)),
        "import-music" => Route::ImportMusic,
        "folders" => Route::Folders,
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        "open-music" => Route::OpenMusic,
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        "local-tracks" => Route::LocalTracks,
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        "open-selection" => {
            super::pages::music::preview(state);
            Route::OpenMusic
        }
        "years" => Route::Facets(1),
        "genres" => Route::Facets(4),
        "credits" => Route::Facets(0),
        "composers" => Route::Facets(2),
        "group" => {
            state.collection = super::library::Page::AlbumArtist(state.catalog.artist(1));
            return;
        }
        "ratings" => Route::Ratings,
        "stats" | "stats-empty" | "replay" | "replay-year" | "held-replay" => Route::Stats,
        "listener" => Route::Listener,
        "card" => Route::Card,
        "duplicates" => Route::Duplicates,
        "artwork" => Route::Artwork(Some(1)),
        "online" => Route::Online(Some(1)),
        "profile" => Route::Profile(0),
        "output" => Route::Output,
        #[cfg(not(any(target_os = "ios", target_os = "android", target_env = "ohos")))]
        "output-device" | "output-rates" => {
            state.system_device = Some("Studio DAC".into());
            state.pages.preview_output();
            state.choose_rate(Some(96_000));
            if route == "output-rates" {
                Route::OutputRate
            } else {
                Route::Output
            }
        }
        "about" => Route::About,
        "library-data" => Route::Library,
        "smart" | "smart-search" | "smart-rules" | "smart-multiple" => Route::Editor(Some(1)),
        "select-tracks" => {
            state.pages.select_tracks(&[1, 6, 4, 2]);
            Route::SelectTracks
        }
        "tags" => Route::Tags(Some(1)),
        "bulk" => Route::Tags(None),
        "review" => Route::ReviewTags,
        "marks" => Route::Marks,
        "track" => Route::Track(1),
        "file" => Route::AudioFile(1),
        "format" => Route::Format(1),
        "info" => Route::Info(1),
        "processing" => Route::Processing,
        "trackmarks" => Route::TrackMarks(1),
        "visual" => Route::Visual,
        "eq" => Route::Eq,
        "queue" | "queue-tools" | "queue-search" => Route::Queue,
        "auto" => Route::AutoEq,
        "backup" => Route::Backup,
        "custom" => Route::Home,
        "home-order" | "home-moving" => {
            state.arrange_home_scene(route == "home-moving");
            if route == "home-moving" {
                Route::Home
            } else {
                return;
            }
        }
        "browse" => Route::Browse,
        "styled-list" | "logo-list" | "design-list" => Route::List(0),
        "held-list" => Route::Lists,
        "held-track" | "held-album" | "held-artist" => Route::List(0),
        "fonts" => Route::Fonts(crate::pages::fonts::Use::App),
        "theme" => {
            state.settings.theme = Some([142, 52]);
            Route::Theme
        }
        "theme-clear" => {
            state.settings.theme = Some([252, 64]);
            state.settings.glass = Some(0);
            Route::Theme
        }
        "themed-home" | "themed-library" | "themed-settings" => {
            state.settings.theme = Some([208, 78]);
            state.tab = if route == "themed-home" {
                crate::Tab::Home
            } else {
                crate::Tab::Library
            };
            state.settings.open = route == "themed-settings";
            return;
        }
        "app-font" => {
            state.pages.fonts.app = Some("Avenir Next".into());
            state.pages.fonts.apply();
            return;
        }
        "library" | "" => return,
        _ => panic!("Unknown GIRABRANI_PAGE: {route}"),
    };
    state.ratings[1] = 5;
    state.play_counts[1] = 4;
    state.play_counts[3] = 2;
    if matches!(page, Route::Facets(_)) {
        state.pages.composers[1] = "Luce".into();
        state.pages.years[1] = "2025".into();
    }
    state.favorites[1] = true;
    state.pages.lists = vec![
        Playlist {
            name: "Sera".into(),
            tracks: vec![1, 6, 4, 2],
            rule: None,
        },
        Playlist {
            name: "Mix".into(),
            tracks: vec![],
            rule: Some(match route {
                "smart-search" => Rule::Search("Luce".into()),
                "smart-multiple" => Rule::Group {
                    mode: girabrani_library::MatchMode::All,
                    rules: vec![Rule::Favorites, Rule::Minimum(4)],
                },
                _ => Rule::Minimum(4),
            }),
        },
    ];
    state.pages.marked = vec![(1, 4250), (2, 11200)];
    state.sync_playback(1, girabrani_platform::Status::Paused, 8500);
    if matches!(
        route,
        "list-folders" | "list-rows" | "list-folder" | "edit-folder" | "queue-mixed"
    ) {
        for (name, tracks) in [
            ("Costiera", vec![4, 3, 5, 6]),
            ("Dopo il tramonto", vec![5, 3]),
            ("Andata e ritorno", vec![3, 1, 5]),
            ("Notte elettrica", vec![7, 5, 1]),
            ("A luci spente", vec![2, 1, 3, 0]),
            ("Primo sole", vec![0, 3, 4]),
        ] {
            if state.pages.lists.len() < 5 {
                state
                    .pages
                    .list_folders
                    .insert(name.into(), "In viaggio".into());
            }
            state.pages.lists.push(Playlist {
                name: name.into(),
                tracks,
                rule: None,
            });
        }
        state.settings.playlist_grid = Some(route != "list-rows");
        state.player.queue_playlist = Some("Sera".into());
        state.replace_queue(vec![1, 5, 3, 6, 4, 2]);
        state.additions = vec![5, 3];
        if route == "queue-mixed" {
            state.player.queue_scene();
            return;
        }
    }
    if page == Route::ReviewTags {
        state.prepare_page(Route::Tags(None));
        state.pages.preview_tags();
    }
    if matches!(
        route,
        "stats" | "listener" | "card" | "replay" | "replay-year" | "held-replay"
    ) {
        super::pages::listener::preview(state, route);
        if page != Route::Stats {
            state.prepare_page(Route::Stats);
        }
    }
    if let Route::Account(service) = page
        && route.starts_with("connected-")
    {
        state.pages.preview_account(service);
    }
    state.prepare_page(page);
    if route == "list-folder" {
        state.pages.open_folder = Some("In viaggio".into());
    }
    if matches!(route, "queue-tools" | "queue-search") {
        state.pages.preview_queue(route == "queue-search");
    }
    if matches!(route, "styled-list" | "logo-list") {
        crate::pages::design::preview(state, route == "logo-list");
    }
    if route == "design-list" {
        state.pages.lists[0].tracks = vec![1, 6, 4, 2];
        state.prepare_page(Route::Design);
    }
    if let Some(target) = route.strip_prefix("held-") {
        super::held::preview(state, target);
    }
    if route == "smart-rules" {
        state.prepare_page(Route::ListRule);
    }
}
