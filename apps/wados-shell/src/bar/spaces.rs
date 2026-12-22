//! The wadspaces that are open, each its artwork: in the desktop's bar and,
//! in a wadspace, in the bar at the top of it (hover.rs), where WadOS's mark
//! comes first (the desktop). The one you're in is wider, with a white edge.
//! Those sharing the screen (a layout) are one tile, in as many parts. One
//! in a window is with the windows instead (windows.rs).
//!
//! Click one to go to it, or the one you're in for its menu (a right-click's
//! too); a scroll goes along them (machine.rs, hover.rs). Each is a drop
//! target for what's held (`builder::drops`): another's piece is copied in.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use wad_model::{Phase, SessionDisplay};

use super::ui::{self, Entry, entry};
use crate::builder::drops;
use crate::dnd;
use crate::shell::Shell;
use crate::stops::Stop;

/// A wadspace's picture, filling what it's in; one with none yet, its first letter.
pub fn art(shell: &Shell, id: &str) -> gtk::Widget {
    let Some(ws) = shell.store.wadspace(id) else { return gtk::Box::builder().build().upcast() };
    let picture = wad_model::look::icon_picture_of(&ws);
    if wad_model::wallpapers::has_picture(picture) {
        let p = wad_gtk::Picture::new(picture, 0.0);
        p.set_can_target(false);
        p.set_hexpand(true);
        p.set_vexpand(true);
        return p.upcast();
    }
    let first = ws.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    gtk::Label::builder().label(first).css_classes(["wb-letter"]).hexpand(true).vexpand(true).build().upcast()
}

/// A stop's name: its wadspaces', together.
pub fn name_of(shell: &Shell, stop: &Stop) -> String {
    let names: Vec<String> = stop.spaces.iter().filter_map(|x| shell.store.wadspace(x)).map(|w| w.name).collect();
    names.join(" + ")
}

/// A stop's tile: a part for each of its wadspaces, as they share the screen.
fn face(shell: &Shell, stop: &Stop) -> gtk::Widget {
    let all = gtk::Box::builder().spacing(2).homogeneous(true).overflow(gtk::Overflow::Hidden).build();
    all.add_css_class("wb-art");
    match &stop.layout {
        None => all.append(&art(shell, &stop.key)),
        Some(l) => {
            for side in &l.sides {
                let way = if side.column { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
                let part = gtk::Box::builder().orientation(way).spacing(1).homogeneous(true).build();
                for x in &side.spaces {
                    part.append(&art(shell, x));
                }
                all.append(&part);
            }
        }
    }
    all.upcast()
}

struct Tile {
    key: String,
    button: gtk::Button,
}

pub struct Spaces {
    /// The pod (hidden with none open).
    pub root: gtk::Box,
    shell: Rc<Shell>,
    scroll: gtk::ScrolledWindow,
    list: gtk::Box,
    tiles: RefCell<Vec<Tile>>,
    sig: RefCell<String>,
    /// Told the name of the one the pointer's on (none: it left).
    on_name: RefCell<Option<OnName>>,
}

type OnName = Box<dyn Fn(Option<String>)>;

impl Spaces {
    pub fn new(shell: &Rc<Shell>) -> Rc<Self> {
        let root = gtk::Box::builder().css_classes(["wb-pod", "wb-spaces"]).build();
        let list = gtk::Box::builder().spacing(6).valign(gtk::Align::Center).build();
        let scroll = ui::strip(&list);
        root.append(&scroll);
        let me = Rc::new(Self {
            root,
            shell: shell.clone(),
            scroll,
            list,
            tiles: RefCell::default(),
            sig: RefCell::default(),
            on_name: RefCell::default(),
        });
        let w = Rc::downgrade(&me);
        shell.stops.on_change(move || {
            if let Some(m) = w.upgrade() {
                m.fill();
            }
        });
        let w = Rc::downgrade(&me);
        shell.store.watch(move |c| {
            use crate::store::Change;
            if matches!(c, Change::Notice { .. }) {
                return;
            }
            if let Some(m) = w.upgrade() {
                m.fill();
            }
        });
        me.fill();
        me
    }

    pub fn on_name(&self, f: impl Fn(Option<String>) + 'static) {
        *self.on_name.borrow_mut() = Some(Box::new(f));
    }

    pub fn set_max(&self, max: i32) {
        self.scroll.set_max_content_width(max.max(48));
    }

    fn opening(&self, stop: &Stop) -> bool {
        let up = |id: &String| {
            self.shell.store.run(id).is_some_and(|r| matches!(r.state.phase, Phase::Starting | Phase::Waiting))
        };
        stop.spaces.iter().any(up)
    }

    fn fill(self: &Rc<Self>) {
        let list = self.shell.stops.list();
        let here = self.shell.stops.here().map(|h| h.key);
        let looks: Vec<_> = list
            .iter()
            .map(|s| {
                let at: Vec<_> =
                    s.spaces.iter().map(|x| self.shell.store.wadspace(x).map(|w| (w.name, w.updated_at))).collect();
                (s, at)
            })
            .collect();
        let sig = format!("{looks:?}");
        if *self.sig.borrow() != sig {
            *self.sig.borrow_mut() = sig;
            self.make(&list);
        }
        for (t, s) in self.tiles.borrow().iter().zip(&list) {
            let on = here.as_ref() == Some(&t.key);
            let came = on && !t.button.has_css_class("wb-here");
            ui::set_class(&t.button, "wb-here", on);
            let opening = self.opening(s);
            ui::set_class(&t.button, "wb-dim", opening);
            let name = name_of(&self.shell, s);
            t.button.set_tooltip_text(Some(&if opening { format!("{name}: opening") } else { name }));
            if came {
                self.keep_seen(&t.button);
            }
        }
        self.root.set_visible(!list.is_empty());
    }

    /// Scrolled so `b` is seen, when there are more than fit.
    fn keep_seen(&self, b: &gtk::Button) {
        let (b, list, a) = (b.clone(), self.list.clone(), self.scroll.hadjustment());
        gtk::glib::idle_add_local_once(move || {
            if let Some(r) = b.compute_bounds(&list) {
                a.clamp_page(r.x() as f64 - 30.0, (r.x() + r.width()) as f64 + 30.0);
            }
        });
    }

    fn make(self: &Rc<Self>, list: &[Stop]) {
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
        let mut tiles = vec![];
        for s in list {
            let button = gtk::Button::builder()
                .child(&face(&self.shell, s))
                .css_classes(["wb-space"])
                .valign(gtk::Align::Center)
                .build();
            let (w, key) = (Rc::downgrade(self), s.key.clone());
            button.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    if m.shell.stops.here().is_some_and(|h| h.key == key) {
                        m.menu(&key);
                    } else {
                        m.shell.visit(&key);
                    }
                }
            });
            let (w, key) = (Rc::downgrade(self), s.key.clone());
            ui::on_right_click(&button, move |_, _| {
                if let Some(m) = w.upgrade() {
                    m.menu(&key);
                }
            });
            let motion = gtk::EventControllerMotion::new();
            let (w, stop) = (Rc::downgrade(self), s.clone());
            motion.connect_enter(move |_, _, _| {
                if let Some(m) = w.upgrade()
                    && let Some(f) = m.on_name.borrow().as_ref()
                {
                    f(Some(name_of(&m.shell, &stop)));
                }
            });
            let w = Rc::downgrade(self);
            motion.connect_leave(move |_| {
                if let Some(m) = w.upgrade()
                    && let Some(f) = m.on_name.borrow().as_ref()
                {
                    f(None);
                }
            });
            button.add_controller(motion);
            self.take_drops(&s.key, &button);
            self.list.append(&button);
            tiles.push(Tile { key: s.key.clone(), button });
        }
        *self.tiles.borrow_mut() = tiles;
    }

    /// `button` (`id`'s) takes what's held: another's piece, copied in.
    fn take_drops(&self, id: &str, button: &gtk::Button) {
        let (s, ws) = (self.shell.clone(), id.to_string());
        let offer = move |held: &dnd::Held, _: f64, _: f64| drops::offer_on(&s, &ws, held);
        let (s, ws) = (self.shell.clone(), id.to_string());
        let land = move |held: &dnd::Held, _: f64, _: f64| drops::land_on(&s, &ws, held);
        let b = button.downgrade();
        let hover = move |on: bool| {
            if let Some(b) = b.upgrade() {
                ui::set_class(&b, "wb-hot", on);
            }
        };
        dnd::target(button, offer, land, hover);
    }

    fn button(&self, id: &str) -> Option<gtk::Button> {
        self.tiles.borrow().iter().find(|t| t.key == id).map(|t| t.button.clone())
    }

    pub fn menu(&self, id: &str) -> bool {
        let Some(b) = self.button(id) else { return false };
        let Some(stop) = self.shell.stops.list().into_iter().find(|s| s.key == id) else { return false };
        let at = b.clone();
        ui::menu(&self.root, &b, stop_menu(&self.shell, &stop, at.upcast()), true);
        true
    }

    pub fn click(&self, id: &str) -> bool {
        self.button(id).inspect(|b| b.emit_clicked()).is_some()
    }

    /// Where its tile is, in its surface.
    pub fn where_(&self, id: &str) -> Option<(f64, f64)> {
        ui::middle_of(&self.button(id)?)
    }

    pub fn describe(&self) -> String {
        let here = self.shell.stops.here().map(|h| h.key);
        let shown: Vec<String> = self
            .shell
            .stops
            .list()
            .iter()
            .map(|s| {
                let on = if here.as_ref() == Some(&s.key) { "*" } else { "" };
                format!("{}{on}{}", s.spaces.join("+"), if self.opening(s) { "~" } else { "" })
            })
            .collect();
        format!("spaces=[{}]", shown.join(","))
    }
}

/// An open wadspace's menu (or a layout's), by its tile `at`.
fn stop_menu(s: &Rc<Shell>, stop: &Stop, at: gtk::Widget) -> Vec<Entry> {
    let here = s.stops.here().is_some_and(|h| h.key == stop.key);
    let one = stop.layout.is_none();
    let id = stop.key.clone();
    let mut rows = vec![];
    if here {
        let (a, b) = (s.clone(), s.clone());
        rows.push(entry("Go to the desktop", "monitor", move || a.desktop()));
        rows.push(entry("Open the launcher", "layers", move || b.launcher()));
    } else {
        let (a, x) = (s.clone(), id.clone());
        rows.push(entry("Go to it", "monitor-play", move || a.visit(&x)));
    }
    rows.push(Entry::Sep);
    let (a, x) = (s.clone(), id.clone());
    rows.push(entry(if one { "Split\u{2026}" } else { "Arrange\u{2026}" }, "columns-2", move || {
        super::arrange(&a, &x, &at)
    }));
    if one {
        for d in s.displays().into_iter().skip(1) {
            let (a, x) = (s.clone(), id.clone());
            let label = format!("Full screen on {}: {}", d.n, d.name);
            rows.push(entry(&label, "monitor-up", move || a.open_on(&x, &d.connector)));
        }
    } else {
        let (a, x) = (s.clone(), id.clone());
        rows.push(entry("Separate them", "square", move || a.separate(&x)));
    }
    let (a, all) = (s.clone(), stop.spaces.clone());
    rows.push(entry(if one { "Turn into a window" } else { "Turn into windows" }, "app-window", move || {
        a.into_windows(&all)
    }));
    rows.push(Entry::Sep);
    if one {
        let (a, x) = (s.clone(), id.clone());
        rows.push(entry("Focus\u{2026}", "timer", move || a.focus_ui(|f| f.setup(&x))));
        rows.push(Entry::Sep);
    }
    let (a, all) = (s.clone(), stop.spaces.clone());
    rows.push(
        entry(if one { "Close: stops it" } else { "Close all of it" }, "x", move || {
            for x in &all {
                a.close_space(x);
            }
        })
        .danger(),
    );
    rows
}

/// A windowed wadspace's menu (windows.rs): a space of its own, another
/// display for its desktop, or closing it.
pub fn windowed_menu(s: &Rc<Shell>, id: &str) -> Vec<Entry> {
    let own = {
        let (a, x) = (s.clone(), id.to_string());
        entry("Give it a space of its own", "monitor-play", move || a.open(&x, SessionDisplay::Screen))
    };
    let mut rows = vec![own];
    for d in s.displays().into_iter().skip(1) {
        let (a, x) = (s.clone(), id.to_string());
        let label = format!("Full screen on {}: {}", d.n, d.name);
        rows.push(entry(&label, "monitor-up", move || a.open_on(&x, &d.connector)));
    }
    let n = s.windows_drawn(id).unwrap_or(1);
    if n < MAX_WINDOWS {
        let (a, x) = (s.clone(), id.to_string());
        rows.push(entry(&display_label("Add a display", n + 1), "plus", move || a.set_windows(&x, n + 1)));
    }
    if n > 1 {
        let (a, x) = (s.clone(), id.to_string());
        rows.push(entry(&display_label("Remove a display", n - 1), "minus", move || a.set_windows(&x, n - 1)));
    }
    let (a, x) = (s.clone(), id.to_string());
    rows.extend([Entry::Sep, entry("Close: stops it", "x", move || a.stop(&x)).danger()]);
    rows
}

/// The most windows a wadspace in a window draws (wadd's `MAX_WINDOWS`).
const MAX_WINDOWS: u32 = 4;

/// "Add a display (2 windows, it restarts)".
fn display_label(what: &str, windows: u32) -> String {
    format!("{what} ({windows} window{}, it restarts)", if windows == 1 { "" } else { "s" })
}

/// The displays' connectors, the primary first (display 1, 2…).
pub fn display_connectors(shell: &Shell) -> Vec<String> {
    shell.displays().into_iter().map(|d| d.connector).collect()
}
