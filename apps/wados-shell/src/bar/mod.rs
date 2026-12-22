//! The desktop's bar: one row in the middle of the screen's top, in pods:
//!
//! - **the logo's**: the logo (its menu: `start.rs`), the launcher, and Show
//!   desktop;
//! - **the windows** (`windows.rs`): Settings, WadBrowser and Files, always
//!   there, and what's open in a window;
//! - **the open wadspaces** (`spaces.rs`), each its artwork, always in the
//!   very middle of the screen;
//! - **the tray** (`tray.rs`): More, what's building or streaming, the
//!   battery, the clipboard, Bluetooth, brightness, sound, the network,
//!   notifications and the time.
//!
//! A pod with nothing in it isn't there. A scroll goes along the wadspaces.
//! In a wadspace only its line at the top is there (`hover.rs`).

mod arranging;
mod hover;
mod levels;
mod notices;
pub mod shared;
mod spaces;
mod start;
mod style;
mod system;
mod tasks;
mod tray;
mod ui;
mod windows;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::{glib, prelude::*};
use wad_gtk::Svg;

pub use arranging::open as arrange;
pub use hover::Hover;
pub use notices::{level_class, level_icon};
pub use system::Volume;
pub use tasks::in_front;

use crate::machine::Page;
use crate::shell::Shell;
use crate::wm::Cmd;

/// WadOS's mark.
static MARK: &[u8] = include_bytes!("../../../../assets/brand/wadspaces-icon-dark-transparent.svg");

/// The launcher's: the covers it's a row of.
static LAUNCHER: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#f5f2fa"><rect x="6.5" y="4.5" width="11" height="15" rx="2.6"/><path d="M4.7 7v10a1.6 1.6 0 0 1-3.2-.4V7.4A1.6 1.6 0 0 1 4.7 7zM19.3 7v10a1.6 1.6 0 0 0 3.2-.4V7.4A1.6 1.6 0 0 0 19.3 7z" opacity=".55"/></svg>"##;

/// Show desktop, as Fedora's has it: a screen with its panel, on whole pixels.
static DESKTOP: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="#f5f2fa" shape-rendering="crispEdges"><path fill-rule="evenodd" d="M0 0h16v16H0zM1 1v14h14V1zM2 13h12v1H2z"/></svg>"##;

/// The room at the screen's sides, and between two pods.
const EDGE: i32 = 10;
const GAP: i32 = 8;

pub struct Bar {
    root: gtk::CenterBox,
    main: gtk::Box,
    launcher: gtk::Button,
    desktop: gtk::Button,
    start: Rc<start::Start>,
    logo: gtk::Button,
    spaces: Rc<spaces::Spaces>,
    windows: Rc<windows::Windows>,
    tray_pod: gtk::Box,
    tray: Rc<tray::Tray>,
    width: Cell<i32>,
}

fn icon_button(icon: &'static [u8], size: i32, tip: &str) -> gtk::Button {
    gtk::Button::builder()
        .child(&Svg::new(icon, size, size))
        .css_classes(["wb-tb", "wb-main"])
        .tooltip_text(tip)
        .valign(gtk::Align::Center)
        .build()
}

impl Bar {
    pub fn new(shell: &Rc<Shell>) -> Rc<Self> {
        style::install();
        let shared = shared::get(shell);
        let (left, right) = (gtk::Box::builder().build(), gtk::Box::builder().build());
        let main = gtk::Box::builder().spacing(4).css_classes(["wb-pod"]).build();
        let logo = icon_button(MARK, 32, "WadOS: your wadspaces, this machine's apps, and power");
        let launcher = icon_button(LAUNCHER, 24, "Launcher");
        let desktop = icon_button(DESKTOP, 16, "Show desktop");
        for b in [&logo, &launcher, &desktop] {
            main.append(b);
        }
        left.append(&main);
        let start = start::Start::new(shell, &logo);
        let windows = windows::Windows::new(shell, &shared);
        left.append(&windows.root);
        let spaces = spaces::Spaces::new(shell);
        let tray_pod = gtk::Box::builder().css_classes(["wb-pod", "wb-tray"]).build();
        let tray = tray::Tray::new(shell, &shared);
        tray_pod.append(&tray.root);
        right.append(&tray_pod);
        let root = centred(&left, &spaces.root, &right);
        root.set_valign(gtk::Align::Start);
        root.set_margin_top(EDGE);

        let me = Rc::new(Self {
            root,
            main,
            launcher,
            desktop,
            start,
            logo,
            spaces,
            windows,
            tray_pod,
            tray,
            width: Cell::new(0),
        });
        shared.set_bar(&me);
        let s = shell.clone();
        me.launcher.connect_clicked(move |_| match s.page() {
            Page::Launcher => s.go(Page::Desktop),
            Page::Desktop => s.launcher(),
        });
        let (s, w) = (shell.clone(), Rc::downgrade(&me));
        me.desktop.connect_clicked(move |_| {
            // The launcher's up: it's what's in the way.
            if s.page() == Page::Launcher {
                s.go(Page::Desktop);
            } else if let Some(m) = w.upgrade() {
                m.windows.show_desktop();
            }
        });

        // What each pod needs changes with what's in it.
        for pod in [&me.spaces.root, &me.windows.root, &me.tray_pod] {
            let w = Rc::downgrade(&me);
            pod.connect_visible_notify(move |_| fit_soon(&w));
        }
        let w = Rc::downgrade(&me);
        shared.on(shared::Topic::Windows, move || fit_soon(&w));
        let w = Rc::downgrade(&me);
        shared.on(shared::Topic::System, move || fit_soon(&w));
        let w = Rc::downgrade(&me);
        shell.stops.on_change(move || fit_soon(&w));
        me
    }

    pub fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    /// The screen is `width` wide.
    pub fn set_width(&self, width: i32) {
        self.width.set(width);
        self.fit();
    }

    /// The launcher came up, or went.
    pub fn launcher_up(&self, up: bool) {
        ui::set_class(&self.launcher, "wb-on", up);
    }

    /// Neither side wider than the middle leaves it, so the middle is the screen's.
    fn fit(&self) {
        let nat = |w: &gtk::Box| if w.is_visible() { w.measure(gtk::Orientation::Horizontal, -1).1 } else { 0 };
        if self.width.get() <= 0 {
            return;
        }
        let screen = self.width.get() - EDGE * 2;
        let (main, tray) = (nat(&self.main), nat(&self.tray_pod));
        self.spaces.set_max(screen);
        let (spaces, windows) = shares(screen, main, tray, nat(&self.spaces.root));
        // A pod's own padding and edge.
        self.spaces.set_max(spaces - 10);
        self.windows.set_max(windows - 10);
    }

    pub fn open(&self, name: &str) -> bool {
        if name == "start" {
            self.tray.close_all();
            self.start.open();
            return true;
        }
        self.start.close();
        self.tray.open(name)
    }

    pub fn close_all(&self) {
        self.tray.close_all();
        self.start.close();
    }

    /// The tray's icons, by name.
    fn tray_shown(&self) -> Vec<&'static str> {
        self.tray.names()
    }

    /// What it shows, for `wadsctl bar`.
    fn describe(&self) -> String {
        format!("{} {}", self.spaces.describe(), self.windows.describe())
    }

    fn menu(&self, id: &str) -> bool {
        self.spaces.menu(id) || self.windows.menu(id)
    }

    fn named(&self, what: &str) -> Option<&gtk::Button> {
        match what {
            "start" => Some(&self.logo),
            "launcher" => Some(&self.launcher),
            "desktop" => Some(&self.desktop),
            _ => None,
        }
    }

    fn click(&self, what: &str) -> bool {
        if let Some(b) = self.named(what) {
            b.emit_clicked();
            return true;
        }
        self.spaces.click(what) || self.windows.click(what)
    }

    /// Where a button, a wadspace's tile or a window's is, on the screen.
    fn where_(&self, what: &str) -> Option<(f64, f64)> {
        self.named(what)
            .and_then(ui::middle_of)
            .or_else(|| self.spaces.where_(what))
            .or_else(|| self.windows.where_(what))
    }
}

fn fit_soon(w: &std::rc::Weak<Bar>) {
    let w = w.clone();
    glib::idle_add_local_once(move || {
        if let Some(m) = w.upgrade() {
            m.fit();
        }
    });
}

/// A row as wide as the screen: `middle` in the very middle of it, and what
/// goes either side held against it.
pub fn centred(left: &gtk::Box, middle: &gtk::Box, right: &gtk::Box) -> gtk::CenterBox {
    let row = gtk::CenterBox::builder().hexpand(true).build();
    for (side, to) in [(left, gtk::Align::End), (right, gtk::Align::Start)] {
        side.set_spacing(GAP);
        side.set_halign(to);
        side.set_hexpand(true);
    }
    // Half each, so the sides are a gap apart when there's nothing between them.
    left.set_margin_end(GAP / 2);
    right.set_margin_start(GAP / 2);
    // What's in it may expand: it doesn't.
    middle.set_hexpand(false);
    middle.set_margin_start(GAP / 2);
    middle.set_margin_end(GAP / 2);
    row.set_start_widget(Some(left));
    row.set_center_widget(Some(middle));
    row.set_end_widget(Some(right));
    row
}

/// The windows' pod, at the least: its three apps.
const WINDOWS_LEAST: i32 = 150;

/// How wide the wadspaces' pod and the windows' may be on a screen this wide,
/// the wadspaces' wanting `spaces` and in the middle.
fn shares(screen: i32, main: i32, tray: i32, spaces: i32) -> (i32, i32) {
    let side = tray.max(main + GAP + WINDOWS_LEAST) + GAP;
    let middle = spaces.min(screen - side * 2).max(60);
    (middle, ((screen - middle) / 2 - GAP - main - GAP).max(WINDOWS_LEAST))
}

/// One along at most this often: a wheel's clicks, and a touchpad's glide.
const CLICK: Duration = Duration::from_millis(110);
const GLIDE: Duration = Duration::from_millis(280);
/// A scroll this long after the last starts from nothing.
const REST: Duration = Duration::from_millis(400);

/// What's been scrolled since the last move along.
#[derive(Default)]
struct Turning {
    sum: f64,
    at: Option<Instant>,
    moved: Option<Instant>,
}

impl Turning {
    /// `d` more of it (`wheel`: in clicks, else points): along (false) or back (true).
    fn turn(&mut self, d: f64, wheel: bool, now: Instant) -> Option<bool> {
        let rested = self.at.replace(now).is_none_or(|t| now - t > REST);
        if rested || self.sum * d < 0.0 {
            self.sum = 0.0;
        }
        let (step, gap) = if wheel { (0.5, CLICK) } else { (20.0, GLIDE) };
        self.sum = (self.sum + d).clamp(-step, step);
        // Kept while it's too soon: the next bit of it moves.
        if self.sum.abs() < step || self.moved.is_some_and(|t| now - t < gap) {
            return None;
        }
        let back = self.sum < 0.0;
        (self.sum, self.moved) = (0.0, Some(now));
        Some(back)
    }
}

/// A scroll on `w` goes along the open wadspaces and the desktop: down (or
/// right) on, up back.
pub fn scrolls(w: &impl IsA<gtk::Widget>, shell: &Rc<Shell>) {
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    // Before the strips' own sideways scroll sees it.
    scroll.set_propagation_phase(gtk::PropagationPhase::Capture);
    let (s, turning) = (shell.clone(), RefCell::new(Turning::default()));
    scroll.connect_scroll(move |c, dx, dy| {
        let d = if dx.abs() > dy.abs() { dx } else { dy };
        let wheel = c.unit() == gtk::gdk::ScrollUnit::Wheel;
        let along = turning.borrow_mut().turn(d, wheel, Instant::now());
        if let Some(back) = along {
            s.step(back);
        }
        glib::Propagation::Stop
    });
    w.add_controller(scroll);
}

/// The volume as the keys left it (session.rs): the tray shows it.
pub fn set_volume(shell: &Rc<Shell>, v: Option<Volume>) {
    shared::get(shell).update_system(&|st| st.volume = v);
}

/// The brightness (0 to 1) as the keys left it.
pub fn set_brightness(shell: &Rc<Shell>, b: f64) {
    shared::get(shell).update_system(&|st| st.brightness = Some(b));
}

/// Tells labwc (through foreign-toplevel).
pub fn wm(shell: &Shell, cmd: Cmd) {
    if let Some(wm) = shell.placer.wm() {
        wm.send(cmd);
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{Turning, shares};

    #[test]
    fn each_click_of_the_wheel_moves_one_along() {
        let (t0, ms) = (Instant::now(), Duration::from_millis);
        let mut t = Turning::default();
        assert_eq!(t.turn(1.0, true, t0), Some(false));
        assert_eq!(t.turn(1.0, true, t0 + ms(150)), Some(false));
        // Too soon after: it's kept, and moves with the next bit.
        assert_eq!(t.turn(1.0, true, t0 + ms(200)), None);
        assert_eq!(t.turn(0.1, true, t0 + ms(300)), Some(false));
        // Turned round: back, at once.
        assert_eq!(t.turn(-1.0, true, t0 + ms(450)), Some(true));
        // A fine wheel's small steps add up; a touchpad's points take more.
        assert_eq!(t.turn(0.25, true, t0 + ms(900)), None);
        assert_eq!(t.turn(0.25, true, t0 + ms(920)), Some(false));
        assert_eq!(t.turn(8.0, false, t0 + ms(2000)), None);
        assert_eq!(t.turn(14.0, false, t0 + ms(2020)), Some(false));
        assert_eq!(t.turn(40.0, false, t0 + ms(2100)), None);
    }

    #[test]
    fn the_wadspaces_stay_in_the_middle() {
        // Room for all: the wadspaces have what they want, the windows the rest of their side.
        assert_eq!(shares(1480, 142, 420, 200), (200, 482));
        // Many open: they stop at the tray, and the windows keep their three.
        assert_eq!(shares(1480, 142, 420, 2000), (624, 270));
        // A small screen: something of each.
        assert_eq!(shares(800, 142, 420, 300), (60, 212));
    }
}
