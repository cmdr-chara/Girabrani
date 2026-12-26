//! The release executable doubles as an offline installer.
use super::{App, AppSpec, Color, Cx, El, art, col, el, label};
use girabrani_platform::setup;
use rune::Tx;

#[derive(Default)]
enum Stage {
    #[default]
    Ready,
    Installing,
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
    let mut spec = AppSpec::new("Girabrani Setup", (480., 480.), Installer::default, view);
    spec.min_size = Some((360., 420.));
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
    let black = Color::srgb(0x100e0f);
    let paper = Color::srgb(0xfff3e5);
    let orange = Color::srgb(0xff491e);
    let location = match std::env::consts::OS {
        "windows" => r"%LOCALAPPDATA%\Programs\Girabrani",
        "macos" => "~/Applications/Girabrani.app",
        _ => "~/.local/opt/Girabrani",
    };
    let message = match s.stage {
        Ready | Installing => location,
        Installed | Launching => choose("Installazione completata", "Installation complete"),
        LaunchFailed => choose("Apertura non riuscita", "Couldn’t open Girabrani"),
        InstallFailed => choose("Installazione non riuscita", "Installation failed"),
    };
    let title = match s.stage {
        Ready => choose("Installa", "Install"),
        Installing => choose("Installazione…", "Installing…"),
        Installed => choose("Apri Girabrani", "Open Girabrani"),
        Launching => choose("Apertura…", "Opening…"),
        InstallFailed | LaunchFailed => choose("Riprova", "Try again"),
    };
    let mut button = el()
        .size(248., 50.)
        .radius(25.)
        .fill(orange)
        .center()
        .child(label(title, 17., 700., black));
    if s.handle.is_some() && !matches!(s.stage, Installing | Launching) {
        button = button
            .key("setup-action")
            .role("button")
            .label(title)
            .focusable(true)
            .on_press(proceed);
    }
    col()
        .w_full()
        .h_full()
        .center()
        .fill(black)
        .gap(20.)
        .child(super::branded_record(
            176.,
            matches!(s.stage, Installing | Launching) && !cx.is_reduced_motion(),
        ))
        .child(
            col()
                .center()
                .gap(6.)
                .child(label("Girabrani", 38., 800., paper))
                .child(label(
                    concat!("v", env!("CARGO_PKG_VERSION")),
                    15.,
                    600.,
                    orange,
                )),
        )
        .child(
            col()
                .center()
                .gap(16.)
                .child(label(message, 14., 500., paper.alpha(0.8)))
                .child(button),
        )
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
        Stage::Installing
    };
    std::thread::spawn(move || {
        let result = if launch {
            setup::launch()
        } else {
            setup::install()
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
