//! In a wadspace, which has the whole screen: a short line at the top. The
//! pointer on it brings down WadOS's mark (the desktop) and the open
//! wadspaces, the one you're in wider, its name under them; it goes when the
//! pointer leaves. A scroll there, or Super+Tab (which shows it a moment),
//! goes along them. Focusing, none of it is there.
//!
//! It's above everything (OVERLAY), and takes the pointer only where it's
//! seen: the line, or the pods. Its surface is always there, with nothing on
//! it and no pointer taken on the desktop: one hidden and shown again can
//! lose what it draws with (Vulkan's surface goes with it), and stay blank.
//!
//! Two sharing a display have a divider between them ([`Divider`]), to drag.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::{cairo, gdk, glib, prelude::*};
use gtk4_layer_shell::{KeyboardMode, Layer};
use wad_gtk::Svg;

use super::shared::{Topic, get};
use super::spaces::{Spaces, name_of};
use super::{MARK, in_front, scrolls, ui};
use crate::machine::Page;
use crate::shell::Shell;
use crate::store::Change;
use crate::surface::{self, Anchor, Spec};

/// Its surface: room for the pods and the name under them.
const HEIGHT: i32 = 116;
/// Where the pointer brings it down.
const ZONE: (i32, i32) = (320, 8);
/// How long after the pointer's gone it goes.
const LINGER: Duration = Duration::from_millis(350);
/// How long it's shown after a move, with no pointer on it.
const PEEK: Duration = Duration::from_millis(1500);

pub struct Hover {
    shell: Rc<Shell>,
    win: gtk::ApplicationWindow,
    line: gtk::Box,
    reveal: gtk::Revealer,
    home: gtk::Box,
    spaces: Rc<Spaces>,
    name: gtk::Label,
    /// It's wanted: you're in a wadspace.
    there: Cell<bool>,
    /// The pointer's on it.
    inside: Cell<bool>,
    /// The name of the tile the pointer's on.
    pointed: RefCell<Option<String>>,
    was: RefCell<Option<String>>,
    going: RefCell<Option<glib::SourceId>>,
    dividers: RefCell<Vec<Divider>>,
}

impl Hover {
    pub fn new(shell: &Rc<Shell>) -> Rc<Self> {
        let win = surface::make(
            &shell.app,
            &shell.primary,
            &Spec {
                namespace: "wados-hover",
                layer: Layer::Overlay,
                anchor: Anchor::Top,
                exclusive: -1,
                keyboard: KeyboardMode::None,
                height: HEIGHT,
            },
        );
        let over = gtk::Overlay::new();
        let line = gtk::Box::builder()
            .css_classes(["wb-line"])
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Start)
            .margin_top(3)
            .build();
        // As tall as the surface, so it's one size whether it's down or not.
        // And it always draws, if nothing: GTK leaves a surface with nothing in
        // it as it last was, pods and pointer region both.
        let room = gtk::DrawingArea::builder().content_height(HEIGHT).build();
        room.set_draw_func(|_, _, _, _| {});
        over.set_child(Some(&room));
        over.add_overlay(&line);
        let col =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).css_classes(["wb-hover"]).build();
        // The wadspaces are in the very middle, as they are on the desktop.
        let (left, right) = (gtk::Box::builder().build(), gtk::Box::builder().build());
        let home = gtk::Box::builder().css_classes(["wb-pod", "wb-spaces"]).build();
        let mark = gtk::Button::builder()
            .child(&Svg::new(MARK, 28, 28))
            .css_classes(["wb-space", "wb-home"])
            .valign(gtk::Align::Center)
            .build();
        home.append(&mark);
        left.append(&home);
        let spaces = Spaces::new(shell);
        col.append(&super::centred(&left, &spaces.root, &right));
        let name = gtk::Label::builder().css_classes(["wb-tip"]).halign(gtk::Align::Center).build();
        col.append(&name);
        let reveal = gtk::Revealer::builder()
            .child(&col)
            .transition_type(gtk::RevealerTransitionType::SlideDown)
            .transition_duration(180)
            .valign(gtk::Align::Start)
            .build();
        over.add_overlay(&reveal);
        win.set_child(Some(&over));

        let me = Rc::new(Self {
            shell: shell.clone(),
            win,
            line,
            reveal,
            home,
            spaces,
            name,
            there: Cell::new(false),
            inside: Cell::new(false),
            pointed: RefCell::default(),
            was: RefCell::default(),
            going: RefCell::default(),
            dividers: RefCell::default(),
        });
        let s = shell.clone();
        mark.connect_clicked(move |_| s.desktop());
        let motion = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(&me);
        motion.connect_enter(move |_, _, _| {
            if let Some(m) = w.upgrade() {
                m.point(Some("Desktop".into()));
            }
        });
        let w = Rc::downgrade(&me);
        motion.connect_leave(move |_| {
            if let Some(m) = w.upgrade() {
                m.point(None);
            }
        });
        mark.add_controller(motion);
        let w = Rc::downgrade(&me);
        me.spaces.on_name(move |n| {
            if let Some(m) = w.upgrade() {
                m.point(n);
            }
        });
        scrolls(&over, shell);
        let motion = gtk::EventControllerMotion::new();
        let w = Rc::downgrade(&me);
        motion.connect_enter(move |_, _, _| {
            if let Some(m) = w.upgrade().filter(|m| m.there.get()) {
                m.inside.set(true);
                m.down();
            }
        });
        let w = Rc::downgrade(&me);
        motion.connect_leave(move |_| {
            if let Some(m) = w.upgrade() {
                m.inside.set(false);
                m.go_in(LINGER);
            }
        });
        over.add_controller(motion);
        let w = Rc::downgrade(&me);
        me.win.connect_map(move |_| {
            if let Some(m) = w.upgrade() {
                m.region_soon();
            }
        });
        // Its pods' size settles as it comes down, and as tiles come and go.
        let w = Rc::downgrade(&me);
        me.reveal.connect_child_revealed_notify(move |_| {
            if let Some(m) = w.upgrade() {
                m.region_soon();
            }
        });

        let w = Rc::downgrade(&me);
        shell.stops.on_change(move || {
            if let Some(m) = w.upgrade() {
                m.now();
            }
        });
        let w = Rc::downgrade(&me);
        shell.store.watch(move |c| {
            if matches!(c, Change::Focus | Change::Run(_))
                && let Some(m) = w.upgrade()
            {
                m.now();
            }
        });
        let w = Rc::downgrade(&me);
        get(shell).on(Topic::Windows, move || {
            if let Some(m) = w.upgrade() {
                m.now();
            }
        });
        let w = Rc::downgrade(&me);
        shell.on_monitors(move || {
            if let Some(m) = w.upgrade() {
                m.dividers.borrow_mut().clear();
                m.now();
                m.region_soon();
            }
        });
        let w = Rc::downgrade(&me);
        shell.on_ctl("hover", move |args| {
            let Some(m) = w.upgrade() else { return "error gone".into() };
            match args {
                [] => format!(
                    "ok {} {} here={}",
                    if m.there.get() { "there" } else { "away" },
                    if m.reveal.reveals_child() { "down" } else { "up" },
                    m.was.borrow().as_deref().unwrap_or("none")
                ),
                // As the pointer on it, for tests.
                ["down"] => {
                    m.inside.set(true);
                    m.down();
                    "ok".into()
                }
                ["up"] => {
                    m.inside.set(false);
                    m.go_in(Duration::ZERO);
                    "ok".into()
                }
                ["menu"] => match m.was.borrow().as_deref().is_some_and(|k| m.spaces.menu(k)) {
                    true => "ok".into(),
                    false => "error not in a wadspace".into(),
                },
                _ => "error hover [down|up|menu]".into(),
            }
        });
        me.reveal.set_visible(false);
        me.line.set_opacity(0.0);
        me.win.present();
        me.now();
        me
    }

    /// There or not, and what it says, for where you are now.
    pub fn now(self: &Rc<Self>) {
        let here = self.shell.stops.here();
        // A window over the wadspace brings the desktop's bar with it (labwc).
        let over = self.shell.placer.windows().iter().any(|t| in_front(t) && t.wadspace().is_none());
        let there = here.is_some() && !over && self.shell.store.focus().is_none() && self.shell.page() == Page::Desktop;
        let key = here.as_ref().map(|h| h.key.clone());
        let moved = key.is_some() && *self.was.borrow() != key;
        *self.was.borrow_mut() = key;
        if self.there.replace(there) != there {
            // At once: it isn't seen to go over the desktop.
            self.reveal.set_visible(there);
            if !there {
                self.inside.set(false);
                self.pointed.borrow_mut().take();
                self.reveal.set_reveal_child(false);
            }
            self.line.set_opacity(if there && !self.reveal.reveals_child() { 1.0 } else { 0.0 });
        }
        if there {
            self.say();
            if moved {
                self.down();
                if !self.inside.get() {
                    self.go_in(PEEK);
                }
            }
        }
        self.divide(if there { here.and_then(|h| h.layout) } else { None });
        self.region_soon();
    }

    fn point(self: &Rc<Self>, name: Option<String>) {
        *self.pointed.borrow_mut() = name;
        self.say();
    }

    /// The name under it: the tile's the pointer's on, or the one you're in.
    fn say(&self) {
        let here = || self.shell.stops.here().map(|h| name_of(&self.shell, &h));
        let name = self.pointed.borrow().clone().or_else(here).unwrap_or_default();
        self.name.set_label(&name);
        self.name.set_visible(!name.is_empty());
        let (w, _) = self.shell.size();
        self.spaces.set_max(w - 200);
    }

    fn down(self: &Rc<Self>) {
        if let Some(id) = self.going.borrow_mut().take() {
            id.remove();
        }
        self.reveal.set_reveal_child(true);
        self.line.set_opacity(0.0);
        self.dividers.borrow().iter().for_each(|d| d.under(true));
        self.region_soon();
    }

    /// It goes in `after`, unless the pointer's on it (or on a menu of its).
    fn go_in(self: &Rc<Self>, after: Duration) {
        if let Some(id) = self.going.borrow_mut().take() {
            id.remove();
        }
        let w = Rc::downgrade(self);
        let id = glib::timeout_add_local_once(after, move || {
            let Some(m) = w.upgrade() else { return };
            m.going.borrow_mut().take();
            if m.inside.get() {
                return;
            }
            if ui::any_open() {
                return m.go_in(LINGER);
            }
            m.pointed.borrow_mut().take();
            m.reveal.set_reveal_child(false);
            m.line.set_opacity(if m.there.get() { 1.0 } else { 0.0 });
            m.dividers.borrow().iter().for_each(|d| d.under(false));
            m.region_soon();
        });
        *self.going.borrow_mut() = Some(id);
    }

    /// Where it takes the pointer: the pods with a little round them, or the line's zone.
    fn region_soon(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(30), move || {
            let Some(m) = w.upgrade() else { return };
            let Some(s) = m.win.surface() else { return };
            if !m.there.get() {
                s.set_input_region(Some(&cairo::Region::create()));
                return m.win.queue_draw();
            }
            let wide = m.shell.size().0;
            let (w, h) = if m.reveal.reveals_child() {
                // The mark's to the left of the wadspaces, which are in the middle: as far each side.
                let nat = |w: &gtk::Box| w.measure(gtk::Orientation::Horizontal, -1).1;
                (nat(&m.spaces.root) + 2 * (nat(&m.home) + 22), 76)
            } else {
                ZONE
            };
            let r = cairo::RectangleInt::new((wide - w) / 2, 0, w, h);
            s.set_input_region(Some(&cairo::Region::create_rectangle(&r)));
            m.win.queue_draw();
        });
    }

    /// A divider on each display that two of `l` share.
    fn divide(self: &Rc<Self>, l: Option<crate::stops::Layout>) {
        let want: Vec<_> = l.map(|l| l.sides).unwrap_or_default().into_iter().filter(|s| s.spaces.len() == 2).collect();
        let mut have = self.dividers.borrow_mut();
        have.retain(|d| {
            let keep = want.iter().any(|s| s.display == d.display && s.column == d.column && s.spaces[0] == d.first);
            if !keep {
                d.win.destroy();
            }
            keep
        });
        for s in want {
            match have.iter().find(|d| d.display == s.display) {
                Some(d) => d.at(s.ratio),
                None => {
                    have.extend(Divider::new(&self.shell, &s).inspect(|d| d.under(self.reveal.reveals_child())));
                }
            }
        }
    }
}

/// Between two wadspaces that share a display: a bar to drag. Its surface is
/// the whole display (so the pointer's place is the display's), taking the
/// pointer only on the bar.
struct Divider {
    display: usize,
    column: bool,
    first: String,
    win: gtk::ApplicationWindow,
    fixed: gtk::Fixed,
    bar: gtk::Box,
    size: (i32, i32),
    /// Where it starts from the top (under the bar, while that's down), and its share.
    top: Rc<Cell<i32>>,
    ratio: Rc<Cell<i32>>,
    dragging: Rc<Cell<bool>>,
}

/// The bar's thickness.
const THICK: i32 = 10;

impl Divider {
    fn new(shell: &Rc<Shell>, side: &crate::stops::Side) -> Option<Divider> {
        let monitor: gdk::Monitor = match side.display {
            0 => shell.primary.clone(),
            n => shell.others.get(n - 1)?.clone(),
        };
        let win = surface::make(
            &shell.app,
            &monitor,
            &Spec {
                namespace: "wados-divider",
                layer: Layer::Overlay,
                anchor: Anchor::Fill,
                exclusive: -1,
                keyboard: KeyboardMode::None,
                height: 0,
            },
        );
        surface::stay(&win);
        let g = monitor.geometry();
        let size = (g.width(), g.height());
        let fixed = gtk::Fixed::new();
        let bar = gtk::Box::builder().css_classes(["wb-divider"]).build();
        let grip = gtk::Box::builder()
            .css_classes(["wb-grip"])
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .hexpand(true)
            .vexpand(true)
            .build();
        let column = side.column;
        if column {
            bar.add_css_class("column");
            bar.set_size_request(size.0, THICK);
            grip.set_size_request(44, 4);
        } else {
            bar.set_size_request(THICK, size.1);
            grip.set_size_request(4, 44);
        }
        bar.append(&grip);
        bar.set_cursor_from_name(Some(if column { "row-resize" } else { "col-resize" }));
        fixed.put(&bar, 0.0, 0.0);
        win.set_child(Some(&fixed));
        let d = Divider {
            display: side.display,
            column,
            first: side.spaces[0].clone(),
            win,
            fixed,
            bar,
            size,
            top: Rc::default(),
            ratio: Rc::new(Cell::new(side.ratio)),
            dragging: Rc::default(),
        };
        let drag = gtk::GestureDrag::new();
        let from = Rc::new(Cell::new(0.0));
        let (f, on) = (from.clone(), d.dragging.clone());
        drag.connect_drag_begin(move |_, x, y| {
            f.set(if column { y } else { x });
            on.set(true);
        });
        let whole = if column { size.1 } else { size.0 } as f64;
        let ratio = move |from: f64, x: f64, y: f64| (((from + if column { y } else { x }) / whole) * 1000.0) as i32;
        // The wadspaces are drawn again at each size: a few a second is plenty.
        let last = Cell::new(None::<std::time::Instant>);
        let (s, ws, f) = (shell.clone(), d.first.clone(), from.clone());
        let mover = d.mover();
        drag.connect_drag_update(move |_, x, y| {
            let r = ratio(f.get(), x, y);
            mover(r);
            if last.get().is_none_or(|t| t.elapsed() > Duration::from_millis(80)) {
                last.set(Some(std::time::Instant::now()));
                s.share(&ws, r, false);
            }
        });
        let (s, ws, on) = (shell.clone(), d.first.clone(), d.dragging.clone());
        drag.connect_drag_end(move |_, x, y| {
            on.set(false);
            s.share(&ws, ratio(from.get(), x, y), true);
        });
        d.fixed.add_controller(drag);
        d.at(side.ratio);
        d.win.present();
        Some(d)
    }

    /// Puts the bar at a share (and takes the pointer there).
    fn mover(&self) -> impl Fn(i32) + 'static {
        let (win, fixed, bar) = (self.win.clone(), self.fixed.clone(), self.bar.clone());
        let (column, (w, h)) = (self.column, self.size);
        let (top, now) = (self.top.clone(), self.ratio.clone());
        move |ratio| {
            now.set(ratio);
            let r = ratio.clamp(crate::stops::LEAST, 1000 - crate::stops::LEAST);
            let at = |whole: i32| whole * r / 1000 - THICK / 2;
            let (x, y) = if column { (0, at(h)) } else { (at(w), top.get()) };
            fixed.move_(&bar, x as f64, y as f64);
            let (rw, rh) = if column { (w, THICK) } else { (THICK, h - y) };
            bar.set_size_request(rw, rh);
            let region = cairo::Region::create_rectangle(&cairo::RectangleInt::new(x, y, rw, rh));
            match win.surface() {
                Some(s) => s.set_input_region(Some(&region)),
                None => {
                    win.connect_realize(move |w| {
                        if let Some(s) = w.surface() {
                            s.set_input_region(Some(&region));
                        }
                    });
                }
            }
        }
    }

    /// The bar with the pods is down on its display: it starts below them.
    fn under(&self, bar: bool) {
        self.top.set(if bar && self.display == 0 { HEIGHT - 8 } else { 0 });
        self.mover()(self.ratio.get());
    }

    fn at(&self, ratio: i32) {
        if !self.dragging.get() {
            self.mover()(ratio);
        }
    }
}

impl Drop for Divider {
    fn drop(&mut self) {
        self.win.destroy();
    }
}
