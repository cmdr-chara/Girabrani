//! The release executable doubles as an offline installer.
use super::{App, AppSpec, Color, Cx, El, art, col, el, label};
use girabrani_platform::setup;
use rune::{Tx, row};
use setup::InstallStep::{self, Copy, Prepare, Register};

#[derive(Default)]
enum Stage {
    #[default]
    Ready,
    Installing(InstallStep),
    Installed,
    Launching,
    InstallFailed,
    LaunchFailed,
}

#[derive(Default)]
struct Installer {
    stage: Stage,
    handle: Option<rune::AppHandle<Self>>,
}

pub fn start_setup() {
    let mut spec = AppSpec::new("Girabrani Setup", (860., 480.), Installer::default, view);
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
    let location = match std::env::consts::OS {
        "windows" => r"%LOCALAPPDATA%\Programs\Girabrani",
        "macos" => "~/Applications/Girabrani.app",
        _ => "~/.local/opt/Girabrani",
    };
    let (message, percent) = match s.stage {
        Ready => (location, 0),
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
        Ready => choose("Installa", "Install"),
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
        .size(192., 50.)
        .radius(25.)
        .fill(paper)
        .center()
        .gap(10.);
    if !busy {
        button = button.child(rune::icon(&crate::controls::PLAY, 17.).color(ink));
    }
    button = button.child(label(title, 17., 700., ink));
    if s.handle.is_some() && !busy {
        button = button
            .key("setup-action")
            .role("button")
            .label(title)
            .focusable(true)
            .on_press(proceed);
    }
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
        .gap(32.)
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
    let Some(handle) = s.handle.clone() else {
        return;
    };
    let launch = match s.stage {
        Stage::Ready | Stage::InstallFailed => false,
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
            setup::launch()
        } else {
            setup::install_with_progress(|step| {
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
