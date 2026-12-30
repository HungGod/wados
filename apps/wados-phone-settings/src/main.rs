//! wados-phone-settings: Settings on a phone. (A computer's is
//! apps/wados-settings.) What it shows is wadd's (networks, Bluetooth, the
//! disk, updates), the shell's (light, sound, wallpaper: `shell.rs`) and this
//! person's own settings file (wad-desk).
//!
//!     wados-phone-settings [--page <name>] | --setup
//!
//! One window: a second start goes to the page it names. `--setup` is a new
//! phone's first start (`setup.rs`).

mod own;
mod pin;
mod radio;
mod setup;
mod shell;
mod system;
mod time;
mod ui;
mod words;

use std::cell::OnceCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use ui::{Page, Ui};

const APP_ID: &str = "io.wados.Settings";

fn parse(args: &[String]) -> Result<Option<Page>, String> {
    match args {
        [] => Ok(None),
        [a] if a == "--setup" => Ok(Some(Page::Hello)),
        [a, name] if a == "--page" => Page::named(name).map(Some).ok_or_else(|| format!("there's no page {name}")),
        [a, ..] => Err(format!("{a}? It takes --page <name>, or --setup")),
    }
}

fn main() -> glib::ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    if argv.get(1).is_some_and(|a| a == "--version") {
        println!("wados-phone-settings {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if let Err(e) = parse(&argv[1..]) {
        eprintln!("wados-phone-settings: {e}");
        return glib::ExitCode::from(2);
    }
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    let app =
        gtk::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE).build();
    let ui: Rc<OnceCell<Rc<Ui>>> = Rc::default();
    app.connect_command_line(move |app, cmd| {
        let args: Vec<String> = cmd.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
        let ui = ui.get_or_init(|| Ui::new(app));
        match parse(&args) {
            Ok(Some(Page::Hello)) => ui.set_up(),
            Ok(Some(p)) => ui.go(p),
            Ok(None) => {}
            Err(e) => {
                cmd.printerr_literal(&format!("wados-phone-settings: {e}\n"));
                return glib::ExitCode::FAILURE;
            }
        }
        ui.f.window.present();
        glib::ExitCode::SUCCESS
    });
    app.run_with_args(&argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_one_page() {
        let a = |s: &str| parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>());
        assert_eq!(a(""), Ok(None));
        assert_eq!(a("--page wifi"), Ok(Some(Page::Wifi)));
        assert_eq!(a("--setup"), Ok(Some(Page::Hello)));
        assert!(a("--page hello").is_err(), "the first start isn't a page of Settings");
        assert!(a("--page").is_err() && a("--page nowhere").is_err() && a("wifi").is_err());
    }
}
