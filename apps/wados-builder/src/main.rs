//! wados-builder: the Builder on a phone. (A computer's is a part of its
//! shell: apps/wados-shell's builder.) wadd has the wadspaces and does the
//! edits; this shows them and asks.
//!
//!     wados-builder [--edit <wadspace's id>]
//!
//! One window: a second start goes to the wadspace it names.

mod link;
mod parts;
mod state;
mod ui;

use std::cell::OnceCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

use ui::Ui;

const APP_ID: &str = "io.wados.Builder";

fn parse(args: &[String]) -> Result<Option<String>, String> {
    match args {
        [] => Ok(None),
        [a, id] if a == "--edit" => Ok(Some(id.clone())),
        [a, ..] => Err(format!("{a}? It takes --edit <a wadspace's id>")),
    }
}

fn main() -> glib::ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    if argv.get(1).is_some_and(|a| a == "--version") {
        println!("wados-builder {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if let Err(e) = parse(&argv[1..]) {
        eprintln!("wados-builder: {e}");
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
            Ok(Some(id)) => ui.edit(&id),
            Ok(None) => {}
            Err(e) => {
                cmd.printerr_literal(&format!("wados-builder: {e}\n"));
                return glib::ExitCode::FAILURE;
            }
        }
        ui.window.present();
        glib::ExitCode::SUCCESS
    });
    app.run_with_args(&argv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_one_wadspace() {
        let a = |s: &str| parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>());
        assert_eq!(a(""), Ok(None));
        assert_eq!(a("--edit work"), Ok(Some("work".into())));
        assert!(a("--edit").is_err() && a("work").is_err());
    }
}
