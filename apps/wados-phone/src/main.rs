//! wados-phone: WadOS on a phone. Home and every open wadspace are spaces
//! alike, each with a home screen and open apps, and the gestures stay inside
//! the one you're in. The apps' own windows are drawn inside this one
//! (server/), so they follow the finger with everything around them.
//!
//!     wados-phone [--window] [--finger]
//!
//! `--window`: in a window of a phone's size, on a computer (else it fills the
//! screen). `--finger`: the mouse is a finger; always so with `--window`.

mod bus;
mod desk;
mod drag;
mod drawer;
mod frames;
mod keys;
mod link;
mod lock;
mod look;
mod names;
mod notes;
mod phone;
mod playing;
mod server;
mod setup;
mod shade;
mod sheets;
mod stage;
mod store;
mod switch;
mod system;
mod view;
mod words;

use std::cell::OnceCell;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, glib};
use tracing_subscriber::EnvFilter;
use wad_proto::PlayerAct;

use phone::Phone;
use server::Handle;

const APP_ID: &str = "io.wados.Phone";

fn start(app: &gtk::Application, windowed: bool, finger: bool) -> Result<Rc<Phone>, String> {
    let display = gdk::Display::default().ok_or("there's no screen")?;
    look::install(&display);
    let f = display.dmabuf_formats();
    let formats = (0..f.n_formats()).map(|i| f.format(i)).collect();
    let phone: Rc<OnceCell<Weak<Phone>>> = Rc::default();
    let tell = phone.clone();
    let handle = Handle::start(formats, move |e| {
        if let Some(p) = tell.get().and_then(Weak::upgrade) {
            p.event(e);
        }
    })?;
    tracing::info!("the apps' display is {}", handle.socket);
    let store = store::Store::new();
    let link = link::Link::start(store.clone(), handle.socket.clone()).map_err(|e| e.to_string())?;
    let p = Phone::new(handle, store, link, finger);
    let _ = phone.set(Rc::downgrade(&p));
    let w = gtk::ApplicationWindow::builder()
        .application(app)
        .title("WadOS")
        .css_classes(["phone"])
        .decorated(windowed)
        .default_width(360)
        .default_height(800)
        .child(&p.root)
        .build();
    if !windowed {
        w.fullscreen();
    }
    let me = Rc::downgrade(&p);
    p.root.on_size(move || {
        let Some(me) = me.upgrade() else { return };
        tracing::debug!("the screen is {}x{}", me.root.width(), me.root.height());
        let scale = me.root.native().and_then(|n| n.surface()).map_or(1.0, |s| s.scale());
        me.handle.with(|s| s.set_size(me.root.width(), me.root.height(), scale));
        me.desk.draw();
        me.set_up();
        for s in me.spaces() {
            me.track(&s, 0.0, 0.0, false);
        }
        me.ready_soon();
    });
    // A keyboard that's plugged in types into the app.
    let k = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
    let (a, b) = (Rc::downgrade(&p), Rc::downgrade(&p));
    k.connect_key_pressed(move |_, sym, code, _| {
        let Some(p) = a.upgrade() else { return glib::Propagation::Proceed };
        match sym {
            gdk::Key::PowerOff => p.power_key(true),
            gdk::Key::AudioRaiseVolume => p.volume_key(true),
            gdk::Key::AudioLowerVolume => p.volume_key(false),
            gdk::Key::AudioPlay => p.player_key(None),
            gdk::Key::AudioPause => p.player_key(Some(PlayerAct::Pause)),
            gdk::Key::AudioStop => p.player_key(Some(PlayerAct::Stop)),
            gdk::Key::AudioNext => p.player_key(Some(PlayerAct::Next)),
            gdk::Key::AudioPrev => p.player_key(Some(PlayerAct::Previous)),
            _ if p.types() => p.handle.with(|s| s.key(code, true)),
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    k.connect_key_released(move |_, sym, code, _| {
        let Some(p) = b.upgrade() else { return };
        if sym == gdk::Key::PowerOff {
            p.power_key(false);
        } else if p.types() {
            p.handle.with(|s| s.key(code, false));
        }
    });
    w.add_controller(k);
    w.present();
    if let Some(c) = w.frame_clock() {
        frames::watch(&c);
    }
    bus::listen(p.weak());
    Ok(p)
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version") {
        println!("wados-phone {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    if let Some(a) = args.iter().find(|a| !["--window", "--finger"].contains(&a.as_str())) {
        eprintln!("wados-phone: {a}? It takes --window and --finger");
        return glib::ExitCode::from(2);
    }
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with_writer(std::io::stderr)
        .init();
    // Its own parts are drawn as a phone's, wherever it runs.
    // Safety: before anything else runs.
    unsafe { std::env::set_var("WADOS_PHONE", "1") };
    let windowed = args.iter().any(|a| a == "--window");
    let finger = windowed || args.iter().any(|a| a == "--finger");
    let app = gtk::Application::builder().application_id(APP_ID).flags(gio::ApplicationFlags::NON_UNIQUE).build();
    let phone: Rc<OnceCell<Rc<Phone>>> = Rc::default();
    let failed = Rc::new(std::cell::Cell::new(false));
    let bad = failed.clone();
    app.connect_activate(move |app| {
        if phone.get().is_some() {
            return;
        }
        match start(app, windowed, finger) {
            Ok(p) => drop(phone.set(p)),
            Err(e) => {
                eprintln!("wados-phone: {e}");
                bad.set(true);
                app.quit();
            }
        }
    });
    let code = app.run_with_args::<&str>(&[]);
    if failed.get() { glib::ExitCode::FAILURE } else { code }
}
