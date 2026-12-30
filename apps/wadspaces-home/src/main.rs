//! wadspaces-home: a wadspace's home screen on a phone. Its apps in a grid
//! over its wallpaper; each opens as a window of its own on the phone's
//! compositor, over this one. Closing it ends the wadspace (svc-de:
//! mobile/wadspace), as closing a wadspace's desktop does on a computer.
//!
//!     wadspaces-home [<program> [<argument>…]]
//!
//! The program (what the wadspace opens as it starts) is run once this window
//! is on the screen, so that what it opens is in front of it.
//!
//! Its environment is a wadspace's (wad-gen's `look_env`): TITLE its name,
//! WALLPAPER a picture, else WALLPAPER_COLOR; DESKTOP_DIR its launchers.

mod apps;

use std::path::PathBuf;

use gtk::{gdk, glib, pango, prelude::*};

use apps::App;

const APP_ID: &str = "io.wados.WadspaceHome";
const COLUMNS: i32 = 4;
const APPS: &str = "/usr/share/applications";
const TERMINAL: &str = "foot.desktop";

const CSS: &str = "
window.home { background-color: var(--bg); color: var(--fg); }
.home-shade { background-image: linear-gradient(to bottom, rgb(10 6 20 / 0.55), rgb(10 6 20 / 0.12) 30%, rgb(10 6 20 / 0.45)); }
.home-title { font-family: 'Space Grotesk', Inter, sans-serif; font-weight: 600; font-size: 30px; }
button.home-app { padding: 8px 2px; border: none; border-radius: 22px; background: none; box-shadow: none; outline: none; }
button.home-app:active { background-color: rgb(255 255 255 / 0.12); }
.home-tile { min-width: 60px; min-height: 60px; border-radius: 19px; background-color: rgb(28 20 46 / 0.82); border: 1px solid rgb(255 255 255 / 0.08); }
.home-name { font-size: 12.5px; font-weight: 500; text-shadow: 0 1px 3px rgb(0 0 0 / 0.7); }
.home-empty { color: var(--muted); font-size: 15px; }
";

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

fn desktop_dir() -> PathBuf {
    env("DESKTOP_DIR").map_or_else(|| glib::home_dir().join("Desktop"), PathBuf::from)
}

fn run<S: AsRef<std::ffi::OsStr>>(args: &[S]) {
    let args: Vec<&std::ffi::OsStr> = args.iter().map(AsRef::as_ref).collect();
    if let Err(e) = gio::Subprocess::newv(&args, gio::SubprocessFlags::NONE) {
        eprintln!("wadspaces-home: {args:?} didn't start: {e}");
    }
}

/// `f`, once `w` has the screen: the compositor made it the active window
/// (one behind another never is; then, after a moment).
fn on_screen(w: &gtk::ApplicationWindow, f: impl FnOnce() + 'static) {
    let f = std::rc::Rc::new(std::cell::Cell::new(Some(f)));
    let now = move || {
        if let Some(f) = f.take() {
            f();
        }
    };
    let active = now.clone();
    w.connect_is_active_notify(move |w| {
        if w.is_active() {
            active();
        }
    });
    w.connect_map(move |_| {
        glib::timeout_add_local_once(std::time::Duration::from_secs(5), now.clone());
    });
}

/// Opens an app as anything else in a wadspace does.
fn open(app: &App) {
    run(&["gio".as_ref(), "launch".as_ref(), app.launcher.as_os_str()]);
}

fn tile(app: &App) -> gtk::Button {
    let icon = gtk::Image::builder().pixel_size(40).halign(gtk::Align::Center).valign(gtk::Align::Center).build();
    if app.icon.starts_with('/') {
        icon.set_from_file(Some(&app.icon));
    } else {
        // Looked up here: a gicon's fallback in the theme wins over the app's own in hicolor.
        let known = gdk::Display::default().is_some_and(|d| gtk::IconTheme::for_display(&d).has_icon(&app.icon));
        icon.set_icon_name(Some(if known { &app.icon } else { "application-x-executable" }));
    }
    let card = gtk::CenterBox::builder()
        .css_classes(["home-tile"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Start)
        .center_widget(&icon)
        .build();
    let name = gtk::Label::builder()
        .label(&app.name)
        .css_classes(["home-name"])
        .ellipsize(pango::EllipsizeMode::End)
        .max_width_chars(9)
        .build();
    let all = gtk::Box::new(gtk::Orientation::Vertical, 7);
    all.append(&card);
    all.append(&name);
    let button = gtk::Button::builder().css_classes(["home-app"]).child(&all).build();
    let app = app.clone();
    button.connect_clicked(move |_| open(&app));
    button
}

/// The grid, from what's in the Desktop folder now.
fn fill(grid: &gtk::Grid, empty: &gtk::Label) {
    while let Some(c) = grid.last_child().filter(|c| c.is::<gtk::Button>()) {
        grid.remove(&c);
    }
    // The terminal is in every wadspace, whatever its design (wadspaces-layout).
    let mut apps = apps::list(&desktop_dir());
    if !apps.iter().any(|a| a.launcher.to_string_lossy().ends_with(TERMINAL)) {
        apps.extend(apps::read(std::path::Path::new(APPS).join(TERMINAL).as_path()));
    }
    for (i, a) in (0..).zip(&apps) {
        grid.attach(&tile(a), i % COLUMNS, 1 + i / COLUMNS, 1, 1);
    }
    empty.set_visible(apps.is_empty());
}

fn window(app: &gtk::Application) -> gtk::ApplicationWindow {
    let title = env("TITLE").unwrap_or_else(|| "Wadspace".into());
    let name = gtk::Label::builder()
        .label(&title)
        .css_classes(["home-title"])
        .xalign(0.0)
        // The phone puts its Settings there.
        .margin_end(52)
        .ellipsize(pango::EllipsizeMode::End)
        .build();
    let grid =
        gtk::Grid::builder().column_homogeneous(true).row_spacing(14).margin_top(28).valign(gtk::Align::Start).build();
    // Four columns however few its apps.
    for i in 0..COLUMNS {
        grid.attach(&gtk::Box::builder().hexpand(true).build(), i, 0, 1, 1);
    }
    let empty =
        gtk::Label::builder().label("No apps in this wadspace yet").css_classes(["home-empty"]).margin_top(48).build();
    let page = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(58)
        .margin_bottom(34)
        .margin_start(16)
        .margin_end(16)
        .build();
    page.append(&name);
    page.append(&grid);
    page.append(&empty);
    let scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&page).build();

    let back = gtk::Overlay::new();
    if let Some(p) = env("WALLPAPER").filter(|p| std::path::Path::new(p).is_file()) {
        let picture = gtk::Picture::builder().content_fit(gtk::ContentFit::Cover).can_shrink(true).build();
        // Drawn as the machine draws it, wide enough for a phone's height, and
        // on a thread of its own: a big one takes seconds, and the apps don't wait.
        let into = picture.downgrade();
        glib::spawn_future_local(async move {
            let drawn = gio::spawn_blocking(move || wad_gtk::picture::texture(std::path::Path::new(&p), 2560)).await;
            if let (Ok(Some(t)), Some(picture)) = (drawn, into.upgrade()) {
                picture.set_paintable(Some(&t));
            }
        });
        back.set_child(Some(&picture));
        back.add_overlay(&gtk::Box::builder().css_classes(["home-shade"]).build());
    }
    back.add_overlay(&scroll);

    fill(&grid, &empty);
    // Its Desktop folder changes: a design's apps, or one put there by hand.
    let watch = gio::File::for_path(desktop_dir())
        .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        .inspect_err(|e| eprintln!("wadspaces-home: its Desktop folder isn't watched: {e}"))
        .ok();
    if let Some(m) = &watch {
        m.connect_changed(move |_, _, _, _| fill(&grid, &empty));
    }

    let w = gtk::ApplicationWindow::builder()
        .application(app)
        .title(&title)
        .decorated(false)
        .css_classes(["home", "phone"])
        .child(&back)
        .build();
    w.maximize();
    // Watched for as long as the window's there.
    w.connect_destroy(move |_| {
        if let Some(m) = &watch {
            m.cancel();
        }
    });
    w
}

fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--version") {
        println!("wadspaces-home {}", env!("CARGO_PKG_VERSION"));
        return glib::ExitCode::SUCCESS;
    }
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_startup(|_| {
        if let Some(d) = gdk::Display::default() {
            wad_gtk::theme::install(&d);
            wad_gtk::theme::add_css(&d, CSS);
            // The design's colour, when it's one CSS knows.
            if let Some(c) = env("WALLPAPER_COLOR").filter(|c| gdk::RGBA::parse(c).is_ok()) {
                wad_gtk::theme::add_css(&d, &format!("window.home {{ background-color: {c}; }}"));
            }
        }
    });
    let then = std::cell::RefCell::new(std::env::args_os().skip(1).collect::<Vec<_>>());
    app.connect_activate(move |app| {
        if let Some(w) = app.active_window() {
            return w.present();
        }
        let w = window(app);
        let then = then.take();
        if !then.is_empty() {
            on_screen(&w, move || run(&then));
        }
        w.present();
    });
    app.run_with_args::<&str>(&[])
}
