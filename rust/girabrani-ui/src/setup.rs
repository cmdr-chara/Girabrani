//! The release executable doubles as an offline installer.
use super::{App, AppSpec, Color, Cx, El, art, col, el, label};
use girabrani_platform::setup;
use rune::{FileDialogOptions, Tx, row};
use setup::InstallStep::{self, Copy, Prepare, Register};
use std::path::PathBuf;

#[derive(Default)]
enum Stage {
    #[default]
    Ready,
    PickerFailed,
    Installing(InstallStep),
    Installed,
    Launching,
    InstallFailed,
    LaunchFailed,
}

#[derive(Default)]
struct Installer {
    stage: Stage,
    folder: Option<PathBuf>,
    handle: Option<rune::AppHandle<Self>>,
}

pub fn start_setup() {
    let mut spec = AppSpec::new(
        "Girabrani Setup",
        (860., 480.),
        || Installer {
            folder: setup::default_folder().ok(),
            ..Installer::default()
        },
        view,
    );
    spec.min_size = Some((640., 360.));
    let _ = rune::set_app_icon(art::ICON_PNG);
    let app = App::new(spec);
    let handle = app.handle();
    app.on_ready(move |_| {
        let worker = handle.clone();
        handle.update(move |s, _| s.handle = Some(worker));
    })
    .run();
}

fn view(s: &Installer, cx: &mut Cx<Installer>) -> El {
    use Stage::*;
    let italian = cx.locale().is_some_and(|locale| locale.starts_with("it"));
    let choose = |it, en| if italian { it } else { en };
    let paper = Color::srgb(0xfff3e5);
    let ink = Color::srgb(0x421408);
    let width = cx.window_width();
    let height = cx.window_height();
    let side = (width * 0.62).min(height * 1.16);
    let panel = (width * 0.36).clamp(250., 380.);
    let margin = (width * 0.07).min((width - panel - side * 0.68) * 0.5);
    let location = s
        .folder
        .as_deref()
        .map(|folder| setup::destination(folder).display().to_string())
        .unwrap_or_else(|| choose("Scegli una cartella", "Choose a folder").to_owned());
    let (message, percent) = match s.stage {
        Ready => (choose("Pronto per l’installazione", "Ready to install"), 0),
        PickerFailed => (
            choose("Selezione non riuscita", "Couldn’t open folder picker"),
            0,
        ),
        Installing(Prepare) => (choose("Preparazione…", "Preparing…"), 0),
        Installing(Copy) => (choose("Copia dei file…", "Copying files…"), 33),
        Installing(Register) => (choose("Finalizzazione…", "Finishing up…"), 67),
        Installed | Launching => (
            choose("Installazione completata", "Installation complete"),
            100,
        ),
        LaunchFailed => (
            choose("Apertura non riuscita", "Couldn’t open Girabrani"),
            100,
        ),
        InstallFailed => (
            choose("Installazione non riuscita", "Installation failed"),
            0,
        ),
    };
    let title = match s.stage {
        Ready | PickerFailed => choose("Installa", "Install"),
        Installing(_) => choose("Installazione…", "Installing…"),
        Installed => choose("Apri Girabrani", "Open Girabrani"),
        Launching => choose("Apertura…", "Opening…"),
        InstallFailed | LaunchFailed => choose("Riprova", "Try again"),
    };
    let busy = matches!(s.stage, Installing(_) | Launching);
    let reduced = cx.is_reduced_motion();
    let fraction = percent as f32 / 100.;
    let deck = super::player::setup_turntable(side, fraction, busy && !reduced, reduced);
    let mut button = row()
        .key("setup-action")
        .motion(rune::Spring::NONE)
        .size(192., 50.)
        .radius(25.)
        .fill(paper)
        .center()
        .gap(10.);
    if !busy {
        button = button.child(
            rune::icon(&crate::controls::PLAY, 17.)
                .key("setup-play")
                .transition(rune::Transition::none())
                .color(ink),
        );
    }
    button = button.child(label(title, 17., 700., ink).key("setup-title"));
    if s.handle.is_some() && !busy && s.folder.is_some() {
        button = button
            .role("button")
            .label(title)
            .focusable(true)
            .press_on_return()
            .on_press(proceed);
    }
    let change = choose("Cambia", "Change");
    let prompt = choose(
        "Scegli dove installare Girabrani",
        "Choose where to install Girabrani",
    );
    let path = row()
        .size(panel, 30.)
        .motion(rune::Spring::NONE)
        .gap(8.)
        .center_y()
        .child(
            label(&location, 13., 550., paper)
                .w(0.)
                .grow(1.)
                .help_when_truncated(location),
        )
        .children(
            matches!(s.stage, Ready | PickerFailed | InstallFailed).then(|| {
                el().key("setup-folder")
                    .mount_whole()
                    .transition(rune::Transition::none())
                    .role("button")
                    .label(prompt)
                    .focusable(true)
                    .press_on_return()
                    .size(74., 30.)
                    .radius(15.)
                    .center()
                    .fill(paper.alpha(0.16))
                    .press_fill(paper.alpha(0.28))
                    .child(label(change, 13., 700., paper))
                    .on_press(move |s: &mut Installer, tx: &mut Tx| {
                        let options = FileDialogOptions {
                            title: prompt.into(),
                            directory: s.folder.clone(),
                            ..Default::default()
                        };
                        tx.open_folder(options, |s: &mut Installer, result, _| match result {
                            Ok(Some(folder)) => {
                                s.folder = Some(folder);
                                s.stage = Ready;
                            }
                            Ok(None) => {}
                            Err(_) => s.stage = PickerFailed,
                        });
                    })
            }),
        );
    let status = col()
        .gap(10.)
        .child(
            row()
                .w(panel)
                .center_y()
                .gap(8.)
                .child(label(message, 13., 550., paper).grow(1.).min_w(0.))
                .child(label(&format!("{percent}%"), 13., 700., paper)),
        )
        .child(
            el().size(panel, 4.)
                .radius(2.)
                .fill(paper.alpha(0.28))
                .child(
                    el().size(panel, 4.)
                        .radius(2.)
                        .fill(paper)
                        .origin(0., 0.5)
                        .scale_xy(fraction, 1.)
                        .scale_motion(if reduced {
                            rune::Spring::NONE
                        } else {
                            rune::Spring::new(0.36, 0.)
                        }),
                ),
        );
    let controls = col()
        .w(panel)
        .items_start()
        .gap(22.)
        .child(
            col()
                .gap(4.)
                .child(label("Girabrani", (width * 0.064).min(64.), 800., paper))
                .child(label(
                    concat!("v", env!("CARGO_PKG_VERSION")),
                    18.,
                    600.,
                    paper.alpha(0.85),
                )),
        )
        .child(path)
        .child(status)
        .child(button);
    el().w_full()
        .h_full()
        .linear_gradient(
            std::f32::consts::PI,
            [
                (0., Color::srgb(0xf55120)),
                (0.36, Color::srgb(0xb93612)),
                (0.72, Color::srgb(0x50190e)),
                (1., Color::srgb(0x210e0b)),
            ],
        )
        .child(deck.absolute(width - 0.78 * side, height * 0.60 - side * 0.5))
        .child(col().h_full().center().pl(margin).child(controls))
}

fn proceed(s: &mut Installer, _: &mut Tx) {
    let (Some(handle), Some(folder)) = (s.handle.clone(), s.folder.clone()) else {
        return;
    };
    let launch = match s.stage {
        Stage::Ready | Stage::PickerFailed | Stage::InstallFailed => false,
        Stage::Installed | Stage::LaunchFailed => true,
        _ => return,
    };
    s.stage = if launch {
        Stage::Launching
    } else {
        Stage::Installing(Prepare)
    };
    std::thread::spawn(move || {
        let result = if launch {
            setup::launch_in(&folder)
        } else {
            setup::install_in(&folder, |step| {
                handle.update(move |s, _| s.stage = Stage::Installing(step));
            })
        };
        if let Err(error) = &result {
            eprintln!("Girabrani Setup: {error}");
        }
        handle.update(move |s, tx| {
            s.stage = match (launch, result.is_ok()) {
                (false, true) => Stage::Installed,
                (false, false) => Stage::InstallFailed,
                (true, false) => Stage::LaunchFailed,
                (true, true) => {
                    tx.quit();
                    Stage::Launching
                }
            };
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installer_replaces_controls_on_the_first_frame_of_each_step() {
        use Stage::*;
        for size in [(640., 360.), (860., 480.)] {
            let app = App::new(AppSpec::new("Setup", size, Installer::default, view));
            let handle = app.handle();
            let mut rt = app.headless_runtime(size, rune::Env::default());
            rt.state.folder = Some(PathBuf::from(
                r"C:\Users\ExampleUser\AppData\Local\Programs",
            ));
            rt.state.handle = Some(handle);
            rt.set_system_reduced_motion(false);
            rt.frame(0.);
            let action = rt.presented("setup-action").unwrap().0;
            for stage in [
                Installing(Prepare),
                Installing(Copy),
                InstallFailed,
                Installing(Copy),
                Installing(Register),
                Installed,
                Launching,
                LaunchFailed,
            ] {
                let editable = matches!(stage, InstallFailed);
                let busy = matches!(stage, Installing(_) | Launching);
                rt.update(move |s, tx| {
                    s.stage = stage;
                    tx.animated();
                });
                rt.frame(1. / 60.);
                let elements = rt.elements();
                for item in &elements {
                    if matches!(item.key.as_deref(), Some("setup-folder" | "setup-action")) {
                        assert!(!item.exiting, "stale control {:?}", item.key);
                    }
                }
                assert_eq!(rt.find("setup-folder").is_some(), editable);
                assert_eq!(rt.presented("setup-action").unwrap().0, action);
                let button = elements
                    .iter()
                    .find(|el| el.key.as_deref() == Some("setup-action"))
                    .unwrap();
                assert_eq!(button.focusable, !busy);
            }
        }
    }

    #[test]
    fn changing_and_cancelling_the_destination_at_minimum_size() {
        let mut rt = rune::Runtime::new(
            Installer::default(),
            view,
            (640., 360.),
            rune::Env::default(),
        );
        let selected = std::env::temp_dir().join("Una cartella con spazi e un nome lungo");
        for result in [Some(selected.clone()), None] {
            rt.frame(0.016);
            let (x, y) = rt.find("setup-folder").unwrap();
            assert!(x > 0. && x < 340. && y > 0. && y < 360.);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.016);
            rt.resolve_file_dialog(result).unwrap();
            rt.frame(0.016);
            assert_eq!(rt.state.folder.as_ref(), Some(&selected));
        }
        rt.update(|s, _| s.stage = Stage::Installing(Copy));
        rt.frame(0.016);
        assert!(rt.find("setup-folder").is_none());
    }
}
