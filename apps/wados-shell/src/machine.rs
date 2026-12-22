//! The machine's screens: the desktop, which is home, and the launcher over
//! it. One spring, `progress` (0 the launcher, 1 the desktop), fades the
//! launcher in and out; the desktop stays where it is, dimmed under it:
//!
//! - **desktop** (BOTTOM layer, under windows): desktop::Desktop, over the
//!   **wallpaper** (BACKGROUND, every display).
//! - **bar** (TOP layer, along the top): bar::Bar. While the launcher's up
//!   it's in the OVERLAY layer, so it's over that too.
//! - **chrome** (TOP layer, the whole primary, above windows): the launcher,
//!   on a dimmed see-through glass. A click on nothing, or Esc, closes it.
//! - **reserve** (TOP, transparent, always there): the bar's room, kept from
//!   windows.
//! - **Every other display** ([`Other`]) has a desktop of its own, with no bar.
//! - **hover** (OVERLAY): the bar over a wadspace, which has the screen to
//!   itself (labwc hides the TOP layer there): bar::Hover.
//!
//! This module owns the surfaces, the spring and the launcher's keys; what's
//! on each is its module's. Which wadspace the screen is at is stops.rs's.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::{gdk, glib, prelude::*};
use gtk4_layer_shell::{KeyboardMode, Layer, LayerShell};
use wad_gtk::{Params, Spring};

use crate::bar::{Bar, Hover};
use crate::desktop::Desktop;
use crate::home::Launcher;
use crate::shell::Shell;
use crate::surface::{self, Anchor, Spec};

/// The bar's height with the room round it, which windows leave for it.
pub const BAR: i32 = 72;
/// A window coming to the front because of what was under the launcher as it
/// came up isn't one to go down to.
const RISING: Duration = Duration::from_millis(800);
const PAGE: Params = Params::new(260.0, 30.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Launcher,
    Desktop,
}

pub struct Machine {
    shell: Rc<Shell>,
    chrome: gtk::ApplicationWindow,
    glass: gtk::Box,
    launcher: Rc<Launcher>,
    desktop_win: gtk::ApplicationWindow,
    desktop: Rc<Desktop>,
    bar_win: gtk::ApplicationWindow,
    bar: Rc<Bar>,
    hover: Rc<Hover>,
    _reserve: gtk::ApplicationWindow,
    /// Each display's wallpaper, made again as displays come and go.
    wallpapers: RefCell<Vec<(gdk::Monitor, gtk::ApplicationWindow)>>,
    /// The displays that aren't the primary, likewise.
    others: RefCell<Vec<Other>>,
    page: Cell<Page>,
    /// When the launcher last came up.
    rose: Cell<Option<Instant>>,
    spring: RefCell<Option<Spring>>,
}

/// A display that isn't the primary: its desktop.
struct Other {
    monitor: gdk::Monitor,
    desk_win: gtk::ApplicationWindow,
    desktop: Rc<Desktop>,
}

impl Other {
    fn size_now(&self) {
        let g = self.monitor.geometry();
        self.desktop.widget().set_size_request(g.width(), g.height());
    }
}

/// How much of the desktop shows at `p`: the launcher is the rest (a spring's overshoot is neither).
fn shown(p: f64) -> f64 {
    p.clamp(0.0, 1.0)
}

impl Machine {
    pub fn new(shell: &Rc<Shell>) -> Rc<Self> {
        let app = &shell.app;
        let monitor = &shell.primary;
        let picture = shell.desk.settings().background.picture;
        let wallpapers: Vec<_> = std::iter::once(&**monitor)
            .chain(shell.others.iter())
            .map(|m| (m.clone(), crate::wallpaper::surface(app, m, &picture)))
            .collect();

        let reserve = surface::make(
            app,
            monitor,
            &Spec {
                namespace: "wados-reserve",
                layer: Layer::Top,
                anchor: Anchor::Top,
                exclusive: BAR,
                keyboard: KeyboardMode::None,
                height: BAR,
            },
        );
        surface::click_through(&reserve);
        // Something to paint: GTK draws no frame for a window with nothing in
        // it, and a layer surface with no frame isn't mapped, so its room for
        // the bar wouldn't count (the desktop, and a maximized window, would
        // start under the bar). This strip is the bar's
        // height and 1/255 opaque: never seen, but drawn on the first frame.
        let fill = gtk::Box::builder().css_classes(["reserve-fill"]).hexpand(true).build();
        fill.set_size_request(-1, BAR);
        reserve.set_child(Some(&fill));

        let (desktop_win, desktop) = desktop_on(shell, monitor, None);

        let bar_win = surface::make(
            app,
            monitor,
            &Spec {
                namespace: "wados-bar",
                layer: Layer::Top,
                anchor: Anchor::Top,
                exclusive: -1,
                // None: on-demand, it would take the keys each time it maps
                // (labwc focuses top-layer on-demand surfaces then). Its
                // flyouts are popovers that grab, which labwc gives the keys.
                keyboard: KeyboardMode::None,
                height: BAR,
            },
        );
        let bar = Bar::new(shell);
        bar_win.set_child(Some(&bar.widget()));
        // All of the strip, to the screen's edge: where the line leaves the pointer too.
        crate::bar::scrolls(&bar_win, shell);

        let chrome = surface::make(
            app,
            monitor,
            &Spec {
                namespace: "wados-chrome",
                layer: Layer::Top,
                anchor: Anchor::Fill,
                exclusive: -1,
                keyboard: KeyboardMode::Exclusive,
                height: 0,
            },
        );
        let launcher = Launcher::new(shell);
        let glass = gtk::Box::builder().css_classes(["launcher-glass"]).build();
        glass.append(&launcher.widget());
        chrome.set_child(Some(&glass));

        let me = Rc::new(Machine {
            shell: shell.clone(),
            chrome,
            glass,
            launcher,
            desktop_win,
            desktop,
            bar_win,
            bar,
            hover: Hover::new(shell),
            _reserve: reserve,
            wallpapers: RefCell::new(wallpapers),
            others: RefCell::default(),
            page: Cell::new(Page::Desktop),
            rose: Cell::new(None),
            spring: RefCell::new(None),
        });
        shell.set_machine(&me);
        me.keys();
        me.follow_windows(shell);

        let weak = Rc::downgrade(&me);
        let spring = Spring::new(&me.bar_win, PAGE, 1.0, move |p| {
            if let Some(m) = weak.upgrade() {
                m.at(p);
            }
        });
        *me.spring.borrow_mut() = Some(spring);

        for (_, w) in me.wallpapers.borrow().iter() {
            w.present();
        }
        me.others_now();
        let w = Rc::downgrade(&me);
        shell.on_monitors(move || {
            if let Some(m) = w.upgrade() {
                m.monitors_changed();
            }
        });
        let w = Rc::downgrade(&me);
        shell.desk.on_change(move |s| {
            if let Some(m) = w.upgrade() {
                for (_, win) in m.wallpapers.borrow().iter() {
                    crate::wallpaper::set(win, &s.background.picture);
                }
            }
        });
        me._reserve.present();
        me.desktop_win.present();
        me.bar_win.present();
        me.sizes();
        me.desktop.shown();
        me.desktop_keys();
        me
    }

    /// The displays changed (monitors.rs): a wallpaper for each one now
    /// (the gone ones' destroyed), and everything laid out for the primary's size.
    fn monitors_changed(self: &Rc<Self>) {
        let now: Vec<gdk::Monitor> =
            std::iter::once(self.shell.primary.clone()).chain(self.shell.others.iter().cloned()).collect();
        let picture = self.shell.desk.settings().background.picture;
        let mut walls = self.wallpapers.borrow_mut();
        walls.retain(|(m, w)| {
            let keep = now.contains(m);
            if !keep {
                w.destroy();
            }
            keep
        });
        for m in &now {
            if !walls.iter().any(|(x, _)| x == m) {
                let w = crate::wallpaper::surface(&self.shell.app, m, &picture);
                w.present();
                walls.push((m.clone(), w));
            }
        }
        for (m, w) in walls.iter() {
            crate::wallpaper::fit(w, m);
        }
        drop(walls);
        self.others_now();
        self.sizes();
        // A surface remapped on another display is drawn again from nothing.
        for w in [&self.chrome, &self.bar_win, &self.desktop_win] {
            w.queue_resize();
        }
    }

    /// The displays that aren't the primary as they are now: those gone
    /// away (and their icons back on the primary), new ones made.
    fn others_now(self: &Rc<Self>) {
        let now: Vec<gdk::Monitor> = self.shell.others.iter().cloned().collect();
        let mut others = self.others.borrow_mut();
        others.retain(|o| {
            let keep = now.contains(&o.monitor);
            if !keep {
                o.desk_win.destroy();
            }
            keep
        });
        for m in &now {
            if !others.iter().any(|o| o.monitor == *m) {
                others.push(self.other(m));
            }
        }
        drop(others);
        self.desktop.refresh();
    }

    fn other(self: &Rc<Self>, monitor: &gdk::Monitor) -> Other {
        let (desk_win, desktop) = desktop_on(&self.shell, monitor, Some(monitor));
        surface::stay(&desk_win);
        self.desktop_keys_on(&desk_win, &desktop);
        let o = Other { monitor: monitor.clone(), desk_win, desktop };
        o.size_now();
        o.desk_win.present();
        o.desktop.shown();
        o
    }

    /// Everything as big as its display.
    fn sizes(&self) {
        let (w, h) = self.shell.size();
        self.launcher.widget().set_size_request(w, h);
        self.desktop.widget().set_size_request(w, (h - BAR).max(0));
        self.bar.set_width(w);
        for o in self.others.borrow().iter() {
            o.size_now();
        }
    }

    /// The launcher as much there as `p` says.
    fn at(&self, p: f64) {
        self.glass.set_opacity(1.0 - shown(p));
        if self.page.get() == Page::Desktop && p >= 1.0 && self.chrome.is_visible() {
            // Gone: it would keep the pointer from what's under it.
            let (chrome, bar) = (self.chrome.downgrade(), self.bar_win.downgrade());
            let me = self.shell.clone();
            glib::idle_add_local_once(move || {
                if me.page() == Page::Launcher {
                    return;
                }
                if let Some(c) = chrome.upgrade() {
                    c.set_visible(false);
                }
                if let Some(b) = bar.upgrade() {
                    b.set_layer(Layer::Top);
                }
                me.keys_back();
            });
        }
    }

    /// Gives the desktop the keys (it's in the BOTTOM layer, so labwc gives
    /// them on a click only): it turns its keyboard off, then, once that's
    /// committed, on-demand again, which host/labwc/0003 takes as asking.
    pub fn desktop_keys(&self) {
        let win = self.desktop_win.clone();
        win.set_keyboard_mode(KeyboardMode::None);
        let Some(clock) = win.frame_clock() else {
            win.set_keyboard_mode(KeyboardMode::OnDemand);
            return;
        };
        let handler = Rc::new(Cell::new(None::<glib::SignalHandlerId>));
        let h = handler.clone();
        let id = clock.connect_after_paint(move |clock| {
            // Painted: the None went with that frame's commit.
            if let Some(id) = h.take() {
                clock.disconnect(id);
            }
            win.set_keyboard_mode(KeyboardMode::OnDemand);
        });
        handler.set(Some(id));
        self.desktop_win.queue_draw();
    }

    pub fn page(&self) -> Page {
        self.page.get()
    }

    pub fn progress(&self) -> f64 {
        self.spring.borrow().as_ref().map(|s| s.value()).unwrap_or(0.0)
    }

    pub fn go(&self, page: Page) {
        if self.page.replace(page) == page {
            return;
        }
        let Some(spring) = self.spring.borrow().clone() else { return };
        self.bar.launcher_up(page == Page::Launcher);
        match page {
            Page::Desktop => {
                self.chrome.set_keyboard_mode(KeyboardMode::None);
                spring.to(1.0);
            }
            Page::Launcher => {
                self.rose.set(Some(Instant::now()));
                self.chrome.set_keyboard_mode(KeyboardMode::Exclusive);
                self.at(spring.value());
                self.bar_win.set_layer(Layer::Overlay);
                self.chrome.present();
                spring.to(0.0);
                self.launcher.shown();
            }
        }
        self.hover.now();
    }

    pub fn toggle(&self) {
        match self.page.get() {
            Page::Launcher => self.go(Page::Desktop),
            Page::Desktop => self.shell.launcher(),
        }
    }

    /// A window coming forward (opened, or brought up) is on the desktop, so
    /// the launcher goes: it would cover it otherwise (WadBrowser opened from a link, a
    /// second launch handing over to the first).
    fn follow_windows(self: &Rc<Self>, shell: &Rc<Shell>) {
        let seen: RefCell<Option<Forward>> = RefCell::new(None);
        let w = Rc::downgrade(self);
        shell.placer.on_windows(move |list| {
            let Some(m) = w.upgrade() else { return };
            let mut seen = seen.borrow_mut();
            // Only one that opened, while the launcher's just come up: labwc
            // gives the keys to a window as the wadspace over it goes.
            let rising = m.rose.get().is_some_and(|t| t.elapsed() < RISING);
            let came = seen.as_ref().is_some_and(|before| before.came_forward(list, !rising));
            *seen = Some(Forward::of(list));
            if came && m.page() == Page::Launcher {
                m.go(Page::Desktop);
            }
        });
    }

    fn keys(self: &Rc<Self>) {
        // The launcher's own keys (home::Launcher::key); Esc and PageDown close it.
        let keys = gtk::EventControllerKey::new();
        let w = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let Some(m) = w.upgrade() else { return glib::Propagation::Proceed };
            if m.launcher.key(key, mods) {
                return glib::Propagation::Stop;
            }
            if matches!(key, gdk::Key::Escape | gdk::Key::Page_Down) {
                m.go(Page::Desktop);
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        self.chrome.add_controller(keys);

        let (win, desktop) = (self.desktop_win.clone(), self.desktop.clone());
        self.desktop_keys_on(&win, &desktop);
    }

    /// A desktop's own keys first (desktop::Desktop::key), then PageUp for
    /// the launcher.
    fn desktop_keys_on(self: &Rc<Self>, win: &gtk::ApplicationWindow, desktop: &Rc<Desktop>) {
        let keys = gtk::EventControllerKey::new();
        let (w, d) = (Rc::downgrade(self), Rc::downgrade(desktop));
        keys.connect_key_pressed(move |_, key, _, mods| {
            let (Some(m), Some(d)) = (w.upgrade(), d.upgrade()) else { return glib::Propagation::Proceed };
            if d.key(key, mods) {
                return glib::Propagation::Stop;
            }
            if key == gdk::Key::Page_Up {
                m.shell.launcher();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        win.add_controller(keys);
    }
}

/// A desktop and its surface on `monitor` (`of`: whose icons, if it isn't the primary's).
fn desktop_on(
    shell: &Rc<Shell>,
    monitor: &gdk::Monitor,
    of: Option<&gdk::Monitor>,
) -> (gtk::ApplicationWindow, Rc<Desktop>) {
    let win = surface::make(
        &shell.app,
        monitor,
        &Spec {
            namespace: "wados-desktop",
            layer: Layer::Bottom,
            anchor: Anchor::Fill,
            exclusive: 0,
            keyboard: KeyboardMode::OnDemand,
            height: 0,
        },
    );
    let fixed = gtk::Fixed::new();
    let desktop = Desktop::new(shell, of);
    fixed.put(&desktop.widget(), 0.0, 0.0);
    win.set_child(Some(&fixed));
    (win, desktop)
}

/// The windows as they were, to tell when one comes forward.
struct Forward {
    ids: Vec<u32>,
    front: Option<u32>,
}

impl Forward {
    fn of(list: &[crate::wm::Top]) -> Self {
        Forward {
            ids: list.iter().map(|t| t.id).collect(),
            front: list.iter().find(|t| t.activated && !t.minimized).map(|t| t.id),
        }
    }

    /// A window opened (not minimized), or another one is in front now.
    /// (`brought`: that counts too.)
    fn came_forward(&self, list: &[crate::wm::Top], brought: bool) -> bool {
        let opened = list.iter().any(|t| !t.minimized && !self.ids.contains(&t.id));
        let front = list.iter().find(|t| t.activated && !t.minimized).map(|t| t.id);
        opened || (brought && front.is_some() && front != self.front)
    }
}

#[cfg(test)]
mod tests {
    use super::{Forward, shown};
    use crate::wm::Top;

    #[test]
    fn the_pages_fade_into_each_other() {
        assert_eq!(shown(0.0), 0.0);
        assert_eq!(shown(0.5), 0.5);
        assert_eq!(shown(1.0), 1.0);
        // A spring's little overshoot goes no further, either way.
        assert_eq!((shown(1.02), shown(-0.02)), (1.0, 0.0));
    }

    fn top(id: u32, activated: bool, minimized: bool) -> Top {
        Top {
            id,
            app_id: "io.wados.Browser".into(),
            title: String::new(),
            outputs: vec![],
            activated,
            maximized: false,
            minimized,
            fullscreen: false,
        }
    }

    #[test]
    fn a_window_coming_forward_is_seen() {
        let before = Forward::of(&[top(1, true, false)]);
        // Nothing changed, or the one in front went into the background.
        assert!(!before.came_forward(&[top(1, true, false)], true));
        assert!(!before.came_forward(&[top(1, false, true)], true));
        // A window opened (in front or not), or another one brought up.
        assert!(before.came_forward(&[top(1, false, false), top(2, true, false)], true));
        assert!(before.came_forward(&[top(1, true, false), top(2, false, false)], true));
        // As the launcher comes up, only the one that opened.
        let two = Forward::of(&[top(1, true, false), top(2, false, false)]);
        assert!(!two.came_forward(&[top(1, false, false), top(2, true, false)], false));
        assert!(two.came_forward(&[top(1, false, false), top(2, true, false)], true));
        // One opened minimized (a wadspace in the background) isn't.
        assert!(!before.came_forward(&[top(1, true, false), top(3, false, true)], true));
    }
}
