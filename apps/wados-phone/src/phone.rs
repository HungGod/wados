//! The phone: its spaces (Home and the open wadspaces), each with a home
//! screen and open apps, and the gestures that move between them. A gesture
//! stays inside the space it's made in (mobile/docs/SHELL.md).

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::picture::Picture;
use wad_gtk::{Icon, clock};
use wad_model::{Op, Wallpaper};

use crate::desk::Desk;
use crate::drag::{Rest, drag};
use crate::drawer::Drawer;
use crate::keys::Keys;
use crate::link::Link;
use crate::lock::Lock;
use crate::look::{self, Program, label, plain, row};
use crate::notes::{Note, Notes};
use crate::server::{Event, Field, Handle, Id};
use crate::shade::{Loud, Shade};
use crate::stage::{MS, Pos, Stage, moves};
use crate::store::{Change, Store};
use crate::switch::Switcher;
use crate::system::System;
use crate::view::View;
use crate::words::Words;

/// A wadspace's home screen, as its window calls itself.
const SPACE_HOME: &str = "io.wados.WadspaceHome";
/// How long the screen stays on by itself while the battery's saved (seconds).
const SAVER_REST: i64 = 30;
/// How long it stays on for a wadspace that's being built or opened.
const WAITS: i64 = 15 * 60;
/// The room between two apps as one slides past the other.
const GAP: f64 = 16.0;
/// How far up from the bottom line a finger goes before it means something.
const UP: f64 = 56.0;

/// A place on the screen that something comes out of, or goes into.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Home,
    Wad(String),
}

/// An open app: its card on its space's stage.
pub struct App {
    /// A program's key, or none: known by its window.
    pub key: Option<&'static str>,
    pub view: View,
    pub card: gtk::Overlay,
    splash: gtk::Widget,
    pub name: RefCell<String>,
    pub app_id: RefCell<String>,
}

pub struct Space {
    pub key: Key,
    pub stage: Stage,
    /// Its home screen: Home's own, or the window a wadspace shows.
    pub home: gtk::Widget,
    /// A wadspace's home screen's window.
    home_view: Option<View>,
    pub back: Picture,
    /// What it says until its home screen is there.
    waiting: gtk::Label,
    /// What its start is at, under that.
    step: gtk::Label,
    wait: gtk::Box,
    /// It opens once it's built.
    building: Cell<bool>,
    /// It opens to be focused in, for so long.
    minutes: Cell<u32>,
    pub apps: RefCell<Vec<Rc<App>>>,
    /// The one that's shown: 0 its home screen, then its apps.
    pub cur: Cell<usize>,
}

impl Space {
    pub fn id(&self) -> Option<&str> {
        match &self.key {
            Key::Home => None,
            Key::Wad(id) => Some(id),
        }
    }

    pub fn app(&self) -> Option<Rc<App>> {
        self.cur.get().checked_sub(1).and_then(|i| self.apps.borrow().get(i).cloned())
    }

    /// The window that's used while this space is.
    fn window(&self) -> Option<Id> {
        match self.app() {
            Some(a) => a.view.window(),
            None => self.home_view.as_ref().and_then(View::window),
        }
    }
}

pub struct Phone {
    pub root: Stage,
    pub surfs: Stage,
    pub handle: Handle,
    pub store: Rc<Store>,
    pub link: Rc<Link>,
    pub home: Rc<Space>,
    spaces: RefCell<Vec<Rc<Space>>>,
    at: RefCell<Rc<Space>>,
    pub ov: Switcher,
    pub desk: Desk,
    pub drawer: Drawer,
    pub shade: Shade,
    pub keys: Keys,
    pub words: Words,
    pub lock: Lock,
    /// The first start isn't over (setup.rs).
    pub setup: Cell<bool>,
    pub loud: Loud,
    pub notes: Rc<Notes>,
    pub sys: Rc<System>,
    /// What's there when the screen is off: nothing, and it takes every finger.
    dark: gtk::Box,
    /// When it was last used (µs).
    used: Cell<i64>,
    /// The Power button is down: what it does if it stays so. None inside: that's done.
    power: RefCell<Option<Option<glib::SourceId>>>,
    status: Status,
    nav: gtk::Box,
    pips: gtk::Box,
    pips_off: RefCell<Option<glib::SourceId>>,
    back: gtk::Widget,
    /// The mouse is a finger.
    finger: bool,
    /// The clocks count to 24.
    pub h24: Cell<bool>,
    moving: Cell<bool>,
    hold: RefCell<Option<glib::SourceId>>,
    field: RefCell<Option<Field>>,
    /// What isn't on the screen is made ready in a moment.
    readying: Cell<bool>,
    ov_readying: Cell<bool>,
    /// Where the last finger went down: what a new window comes out of.
    touched: Cell<(f64, f64)>,
    me: Weak<Phone>,
}

struct Status {
    all: gtk::Box,
    time: gtk::Label,
    who: gtk::Box,
    right: gtk::Box,
    /// What it says now: drawn again only when that's something else.
    said: RefCell<(String, String, String)>,
}

impl Phone {
    pub fn new(handle: Handle, store: Rc<Store>, link: Rc<Link>, finger: bool) -> Rc<Self> {
        let me = Rc::new_cyclic(|me: &Weak<Self>| {
            let weak = me.clone();
            let sys = System::new(move || {
                if let Some(me) = weak.upgrade() {
                    me.shade.say_loud(&me);
                    me.loud.say(&me);
                }
            });
            let desk = Desk::new(me);
            let home = Rc::new(space(Key::Home, desk.widget(), None, &store.home_wallpaper()));
            let status = {
                let time = label("", "");
                let who = row(6, "");
                let all = row(8, "status");
                all.set_valign(gtk::Align::Start);
                all.append(&time);
                all.append(&who);
                all.append(&gtk::Box::builder().hexpand(true).build());
                let right = row(6, "");
                all.append(&right);
                Status { all, time, who, right, said: RefCell::default() }
            };
            let line = row(0, "line");
            line.set_halign(gtk::Align::Center);
            line.set_valign(gtk::Align::End);
            line.set_vexpand(true);
            line.set_hexpand(true);
            let nav = row(0, "");
            nav.set_valign(gtk::Align::End);
            nav.set_size_request(-1, 30);
            nav.append(&line);
            let pips = row(7, "pips");
            pips.set_halign(gtk::Align::Center);
            pips.set_valign(gtk::Align::End);
            pips.set_margin_bottom(40);
            pips.set_can_target(false);
            let back = gtk::CenterBox::builder()
                .center_widget(&Icon::new("chevron-left", 22))
                .css_classes(["back"])
                .halign(gtk::Align::Start)
                .valign(gtk::Align::Start)
                .can_target(false)
                .build();
            Self {
                root: Stage::new(),
                surfs: Stage::new(),
                handle,
                store,
                link,
                at: RefCell::new(home.clone()),
                home,
                spaces: RefCell::default(),
                ov: Switcher::new(me),
                desk,
                drawer: Drawer::new(me),
                shade: Shade::new(me),
                keys: Keys::new(me),
                words: Words::new(),
                lock: Lock::new(me),
                setup: Cell::new(crate::setup::wanted()),
                loud: Loud::new(me),
                notes: Rc::default(),
                sys,
                dark: row(0, "dark"),
                used: Cell::new(glib::monotonic_time()),
                power: RefCell::default(),
                status,
                nav,
                pips,
                pips_off: RefCell::default(),
                back: back.upcast(),
                finger,
                h24: Cell::new(wad_desk::settings::Settings::load().clock.h24),
                moving: Cell::new(false),
                hold: RefCell::default(),
                field: RefCell::default(),
                readying: Cell::new(false),
                ov_readying: Cell::new(false),
                touched: Cell::default(),
                me: me.clone(),
            }
        });
        me.build();
        me
    }

    fn build(self: &Rc<Self>) {
        self.surfs.add(&self.home.stage, Pos::FULL);
        self.home.stage.as_picture(&self.home.home);
        self.root.add(&self.surfs, Pos::FULL);
        self.root.add(&self.ov.stage, Pos::GONE);
        self.root.add(&self.drawer.widget, Pos::GONE);
        self.root.add(&self.lock.widget, Pos::GONE);
        // Over the lock screen too, with less in it.
        self.root.add(&self.shade.widget, Pos::GONE);
        for side in [1.0, -1.0] {
            self.root.add(&self.edge(side), Pos::FULL);
        }
        self.root.add(&self.status.all, Pos::FULL);
        let me = self.me.clone();
        self.words.add(&self.root, move || {
            if let Some(me) = me.upgrade() {
                me.changed();
            }
        });
        self.root.add(self.keys.widget(), Pos::GONE);
        self.root.add(&self.back, Pos::GONE);
        self.root.add(&self.pips, Pos::GONE);
        self.root.add(&self.nav, Pos::FULL);
        self.words.add_toast(&self.root);
        self.root.add(&self.loud.widget, Pos::GONE);
        self.root.add(&self.dark, Pos::GONE);
        self.take_notes();
        self.nav_gestures();
        // Where a finger goes down, whoever it's for.
        let g = gtk::EventControllerLegacy::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let me = self.me.clone();
        g.connect_event(move |c, e| {
            use gtk::gdk::EventType as T;
            if let Some(me) = me.upgrade() {
                me.used.set(glib::monotonic_time());
                me.quick();
            }
            if matches!(e.event_type(), T::TouchBegin | T::ButtonPress)
                && let (Some(me), Some((x, y)), Some(native)) =
                    (me.upgrade(), e.position(), c.widget().and_then(|w| w.native()))
            {
                let (nx, ny) = native.surface_transform();
                me.touched.set((x - nx, y - ny));
            }
            glib::Propagation::Proceed
        });
        self.root.add_controller(g);
        self.status_gestures();
        let me = self.me.clone();
        self.store.watch(move |c| {
            if let Some(me) = me.upgrade() {
                me.heard(c);
            }
        });
        let me = self.me.clone();
        glib::timeout_add_seconds_local(5, move || match me.upgrade() {
            Some(me) => {
                me.tick();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        if self.store.saved(|s| s.pin.is_none()) {
            self.store.save(|s| s.pin = Some(crate::lock::first_length()));
        }
        self.lock.lock(self);
        self.set_moves();
        self.changed();
    }

    /// Makes what's pulled in from the edges ready, once what's moving has come to rest.
    pub fn ready_soon(&self) {
        if self.readying.replace(true) {
            return;
        }
        let me = self.me.clone();
        glib::timeout_add_local_full(Duration::from_millis(MS as u64 + 80), glib::Priority::LOW, move || {
            if let Some(me) = me.upgrade() {
                me.readying.set(false);
                me.drawer.draw();
                me.shade.draw();
            }
            glib::ControlFlow::Break
        });
    }

    /// The switcher is made ready too, while nothing's being done: it's there
    /// at once when it's pulled up.
    fn ov_soon(&self) {
        if self.ov_readying.replace(true) {
            return;
        }
        fn later(me: Weak<Phone>) {
            glib::timeout_add_local_full(Duration::from_millis(MS as u64 + 180), glib::Priority::LOW, move || {
                if let Some(p) = me.upgrade() {
                    if glib::monotonic_time() - p.used.get() < 450_000 {
                        later(me.clone());
                    } else {
                        p.ov_readying.set(false);
                        p.ov_ready();
                    }
                }
                glib::ControlFlow::Break
            });
        }
        later(self.me.clone());
    }

    /// The processor stays awake while a finger's on the screen, and for what comes after it.
    fn quick(&self) {
        if !self.store.saved(|s| s.saver) {
            self.sys.quick();
        }
    }

    // ------------------------------------------------------------ the switches

    pub fn set_quiet(&self, on: bool) {
        self.store.save(|s| s.quiet = on);
        self.switched();
    }

    pub fn set_saver(&self, on: bool) {
        self.store.save(|s| s.saver = on);
        self.set_moves();
        self.switched();
    }

    /// Nothing glides while the battery's saved.
    fn set_moves(&self) {
        self.root.settings().set_gtk_enable_animations(!self.store.saved(|s| s.saver));
    }

    pub fn turn_torch(&self) {
        let Some(l) = self.sys.torch() else { return };
        self.sys.set_torch(l.now == 0);
        // The lamp says so itself, a moment after.
        let me = self.me.clone();
        glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if let Some(me) = me.upgrade() {
                me.switched();
                me.lock.draw();
            }
        });
    }

    fn switched(&self) {
        self.shade.draw();
        self.say_status();
        crate::bus::changed(self);
    }

    pub fn weak(&self) -> Weak<Self> {
        self.me.clone()
    }

    /// Another space is on the screen, at once.
    pub fn swap(&self, t: &Rc<Space>) {
        self.at.replace(t.clone());
        for o in self.spaces() {
            self.surfs.set(&o.stage, Pos::FULL.on(Rc::ptr_eq(&o, t)));
        }
    }

    /// The screen's size, in points.
    pub fn size(&self) -> (f64, f64) {
        (f64::from(self.root.width().max(1)), f64::from(self.root.height().max(1)))
    }

    pub fn at(&self) -> Rc<Space> {
        self.at.borrow().clone()
    }

    /// The switcher is up, for this space.
    fn ov_shows(&self, t: &Rc<Space>) -> bool {
        self.ov.is_on() && Rc::ptr_eq(&self.at(), t)
    }

    /// Home, then the open wadspaces.
    pub fn spaces(&self) -> Vec<Rc<Space>> {
        std::iter::once(self.home.clone()).chain(self.spaces.borrow().iter().cloned()).collect()
    }

    pub fn space(&self, id: &str) -> Option<Rc<Space>> {
        self.spaces.borrow().iter().find(|s| s.id() == Some(id)).cloned()
    }

    pub fn name_of(&self, t: &Space) -> String {
        match t.id() {
            None => "Home".into(),
            Some(id) => self.store.wadspace(id).map_or_else(|| "Wadspace".into(), |w| w.name),
        }
    }

    pub fn wallpaper_of(&self, t: &Space) -> Wallpaper {
        t.id().and_then(|id| self.store.wadspace(id)).map_or_else(|| self.store.home_wallpaper(), |w| w.look.wallpaper)
    }

    /// Something of the shell's is over the space.
    fn covered(&self) -> bool {
        self.lock.is_on()
            || self.dark_on()
            || self.ov.is_on()
            || self.drawer.is_on()
            || self.shade.is_on()
            || self.words.is_on()
    }

    /// What's typed goes to an app, not to something of the shell's.
    pub fn types(&self) -> bool {
        !self.covered() && self.at().window().is_some()
    }

    /// Where a widget is on the screen.
    pub fn spot(&self, w: &impl IsA<gtk::Widget>) -> Option<Spot> {
        let b = w.compute_bounds(&self.root)?;
        Some(Spot { x: b.x().into(), y: b.y().into(), w: b.width().into(), h: b.height().into() })
    }

    /// An app that's shrunk into a place.
    fn in_spot(&self, r: Spot) -> Pos {
        let (w, h) = self.size();
        Pos::at(r.x + r.w / 2.0 - w / 2.0, r.y + r.h / 2.0 - h / 2.0, (r.w / w).max(0.02), 20.0)
    }

    fn here(&self) -> Spot {
        let (x, y) = self.touched.get();
        Spot { x: x - 29.0, y: y - 29.0, w: 58.0, h: 58.0 }
    }

    // ------------------------------------------------------------ inside a space

    /// Puts a space's home screen and apps where they are, with a finger that has pulled them `x`, `y`.
    pub fn track(&self, t: &Rc<Space>, x: f64, y: f64, anim: bool) {
        if self.ov_shows(t) {
            return self.track_cards(t, x, y, anim);
        }
        let ((w, h), c, still) = (self.size(), t.cur.get(), x == 0.0 && y == 0.0);
        let p = (-y / h).clamp(0.0, 1.0);
        let apps = t.apps.borrow();
        let apart = |i: usize| (i + 1) as f64 - c as f64;
        t.stage.go(&t.back, Pos::FULL.on(!still || anim), anim);
        if y < 0.0 && c > 0 {
            let k = 1.0 - p * 0.62;
            let dim = (1.0 - p * 1.6).clamp(0.0, 1.0) * 0.9;
            t.stage.go(&t.home, Pos { s: 0.94 + p * 0.06, dim, ..Pos::FULL }, anim);
            for (i, a) in apps.iter().enumerate() {
                let o = apart(i);
                t.stage.go(&a.card, Pos::at(o * (w * k + 18.0) + x * 0.7, y * 0.42, k, 42.0).on(o.abs() < 2.0), anim);
            }
            return;
        }
        let step = w + GAP;
        let r = if still && !self.moving.get() { 0.0 } else { 18.0 };
        let home = if y < 0.0 {
            Pos::at(0.0, y * 0.25, 1.0 - p * 0.5, 30.0)
        } else {
            Pos::at(x - c as f64 * step, 0.0, 1.0, r).on(if still { c == 0 } else { true })
        };
        t.stage.go(&t.home, home, anim);
        for (i, a) in apps.iter().enumerate() {
            let o = apart(i);
            let on = if still { o == 0.0 } else { o.abs() < 2.0 };
            t.stage.go(&a.card, Pos::at(o * step + x, 0.0, 1.0, r).on(on), anim);
        }
    }

    /// To one of a space's: 0 its home screen, then its apps.
    pub fn go_inner(&self, t: &Rc<Space>, i: usize) {
        self.ov_off();
        t.cur.set(i.min(t.apps.borrow().len()));
        self.track(t, 0.0, 0.0, true);
        self.changed();
    }

    /// The open app shrinks into its icon on its space's home screen.
    pub fn inner_home(&self, t: &Rc<Space>) {
        let app = t.app();
        let was_ov = self.ov_off().is_some();
        t.cur.set(0);
        let Some(a) = app.filter(|_| !was_ov) else {
            self.track(t, 0.0, 0.0, true);
            return self.changed();
        };
        let (w, h) = self.size();
        let to = match (t.id(), a.key) {
            (None, Some(k)) => self.desk.spot_of(&format!("app:{k}")),
            _ => None,
        };
        let to = to.unwrap_or(Spot { x: w / 2.0 - 29.0, y: h / 2.0, w: 58.0, h: 58.0 });
        if t.stage.pos(&t.home).is_none_or(|p| !p.on || p.x != 0.0) {
            t.stage.set(&t.home, Pos { s: 0.94, ..Pos::FULL });
        }
        t.stage.glide(&t.home, Pos::FULL, MS);
        for b in t.apps.borrow().iter() {
            if Rc::ptr_eq(b, &a) {
                t.stage.glide(&b.card, Pos { o: 0.0, on: false, ..self.in_spot(to) }, MS);
            } else {
                t.stage.set(&b.card, Pos::GONE);
            }
        }
        self.changed();
    }

    /// Shows one of a space's open apps, out of `from`.
    pub fn show_app(&self, t: &Rc<Space>, a: &Rc<App>, from: Option<Spot>) {
        let was = t.cur.get();
        let was_ov = self.ov_off().is_some();
        let Some(i) = t.apps.borrow().iter().position(|b| Rc::ptr_eq(a, b)) else { return };
        t.cur.set(i + 1);
        match from {
            Some(r) if was == 0 && !was_ov => {
                t.stage.set(&a.card, Pos { o: 0.2, ..self.in_spot(r) });
                t.stage.glide(&a.card, Pos::FULL, MS);
                t.stage.set(&t.home, Pos::FULL);
                t.stage.glide(&t.home, Pos { s: 1.06, on: false, ..Pos::FULL }, MS);
            }
            _ => self.track(t, 0.0, 0.0, true),
        }
        self.changed();
    }

    /// Takes an app off its space, and asks its window to close.
    pub fn close_app(self: &Rc<Self>, t: &Rc<Space>, a: &Rc<App>) {
        self.forget(t, a);
        let Some(id) = a.view.window() else { return };
        self.handle.with(|s| s.close(id));
        // One that asks first (something isn't saved) is there still: so it comes back.
        let (me, t, a) = (self.me.clone(), t.clone(), a.clone());
        glib::timeout_add_local_once(Duration::from_secs(3), move || {
            let Some(me) = me.upgrade() else { return };
            if me.handle.with(|s| s.window(id).is_none()) || me.find(id).is_some() {
                return;
            }
            t.stage.add(&a.card, Pos::GONE);
            t.apps.borrow_mut().push(a.clone());
            me.words.toast(&format!("{} is still open", a.name.borrow()), None);
            me.ov_draw();
        });
    }

    fn forget(&self, t: &Rc<Space>, a: &Rc<App>) {
        let i = t.apps.borrow().iter().position(|b| Rc::ptr_eq(a, b));
        let Some(i) = i else { return };
        t.apps.borrow_mut().remove(i);
        t.stage.remove(&a.card);
        match t.cur.get() {
            c if c == i + 1 => t.cur.set(0),
            c if c > i + 1 => t.cur.set(c - 1),
            _ => {}
        }
    }

    // ------------------------------------------------------------ between spaces

    /// Another space comes onto the screen, out of `from`.
    pub fn go_into(&self, t: &Rc<Space>, from: Option<Spot>) {
        let old = self.at();
        if Rc::ptr_eq(&old, t) {
            return;
        }
        self.at.replace(t.clone());
        self.surfs.raise(&t.stage);
        let start = from.map_or(Pos { o: 0.0, ..Pos::at(0.0, 0.0, 0.9, 30.0) }, |r| Pos { o: 0.2, ..self.in_spot(r) });
        self.surfs.set(&t.stage, start);
        self.surfs.glide(&t.stage, Pos::FULL, MS);
        for o in self.spaces() {
            if Rc::ptr_eq(&o, &old) {
                self.surfs.glide(&o.stage, Pos { s: 1.0001, ..Pos::GONE }, MS);
            } else if !Rc::ptr_eq(&o, t) {
                self.surfs.set(&o.stage, Pos::GONE);
            }
        }
        self.changed();
    }

    /// The phone's own home screen, for a person who asks for it.
    pub fn go_home(self: &Rc<Self>) {
        if !self.held(None) {
            self.leave();
        }
    }

    fn leave(&self) {
        let t = self.at();
        if Rc::ptr_eq(&t, &self.home) {
            if t.cur.get() > 0 || self.ov.is_on() {
                self.inner_home(&t);
            } else {
                self.desk.set_page(0);
            }
            return;
        }
        self.ov_off();
        self.home.cur.set(0);
        self.track(&self.home, 0.0, 0.0, false);
        self.at.replace(self.home.clone());
        let (w, h) = self.size();
        let to = t.id().and_then(|id| self.desk.spot_of(&format!("ws:{id}")));
        let to = to.unwrap_or(Spot { x: w / 2.0 - 20.0, y: h * 0.6, w: 40.0, h: 40.0 });
        for o in self.spaces().iter().filter(|o| !Rc::ptr_eq(o, &t)) {
            self.surfs.set(&o.stage, Pos::FULL.on(Rc::ptr_eq(o, &self.home)));
        }
        self.surfs.glide(&t.stage, Pos { o: 0.0, on: false, ..self.in_spot(to) }, MS);
        self.changed();
    }

    /// Opens one of the phone's own programs, or shows it.
    pub fn open_program(self: &Rc<Self>, p: &'static Program, args: &[&str], from: Option<Spot>) {
        // Settings comes to the space you're in; the others are Home's.
        let t = if p.key == "settings" { self.at() } else { self.home.clone() };
        if t.id().is_none() && self.held(None) {
            return;
        }
        self.put_away();
        let old = self
            .spaces()
            .into_iter()
            .find_map(|s| s.apps.borrow().iter().find(|a| a.key == Some(p.key)).cloned().map(|a| (s.clone(), a)));
        let a = match &old {
            Some((s, a)) => {
                self.bring(s, &t, a);
                a.clone()
            }
            None => {
                let a = self.app(Some(p.key), p.name, p.app_id, &look::program_tile(p, 84));
                t.stage.add(&a.card, Pos::GONE);
                t.apps.borrow_mut().push(a.clone());
                a
            }
        };
        if old.is_none() || !args.is_empty() {
            self.run(p, args, &a);
        }
        if Rc::ptr_eq(&self.at(), &t) {
            self.show_app(&t, &a, from);
        } else {
            self.ov_off();
            let i = self.home.apps.borrow().iter().position(|b| Rc::ptr_eq(b, &a)).unwrap_or(0);
            self.home.cur.set(i + 1);
            self.track(&self.home, 0.0, 0.0, false);
            self.go_into(&self.home, from);
        }
    }

    /// One of the phone's own programs goes from one space to another, as it is.
    fn bring(&self, from: &Rc<Space>, to: &Rc<Space>, a: &Rc<App>) {
        if Rc::ptr_eq(from, to) {
            return;
        }
        self.forget(from, a);
        self.track(from, 0.0, 0.0, false);
        to.stage.add(&a.card, Pos::GONE);
        to.apps.borrow_mut().push(a.clone());
    }

    /// Settings, over whatever space you're in.
    pub fn settings(self: &Rc<Self>, from: Option<Spot>) {
        if let Some(p) = look::program("settings") {
            self.open_program(p, &[], from);
        }
    }

    fn run(self: &Rc<Self>, p: &'static Program, args: &[&str], a: &Rc<App>) {
        let l = gio::SubprocessLauncher::new(gio::SubprocessFlags::NONE);
        for (k, v) in
            [("WAYLAND_DISPLAY", self.handle.socket.as_str()), ("WADOS_PHONE", "1"), ("GDK_BACKEND", "wayland")]
        {
            l.setenv(k, v, true);
        }
        l.unsetenv("DISPLAY");
        let argv: Vec<&std::ffi::OsStr> = p.run.iter().chain(args).map(|s| (*s).as_ref()).collect();
        let (me, a) = (self.me.clone(), a.clone());
        // It ended before it showed anything: it won't.
        let gone = move |why: String| {
            tracing::warn!("{}: {why}", p.key);
            if let Some(me) = me.upgrade()
                && a.view.window().is_none()
            {
                let t = me.spaces().into_iter().find(|t| t.apps.borrow().iter().any(|b| Rc::ptr_eq(&a, b)));
                if let Some(t) = t {
                    me.forget(&t, &a);
                    me.track(&t, 0.0, 0.0, true);
                }
                me.ov_draw();
                me.changed();
                me.words.toast(&format!("{} didn't start", p.name), None);
            }
        };
        match l.spawn(&argv) {
            Ok(child) => {
                let c = child.clone();
                child.wait_async(gio::Cancellable::NONE, move |_| gone(format!("ended ({})", c.status())));
            }
            Err(e) => gone(e.to_string()),
        }
    }

    /// Opens a wadspace, or shows it.
    pub fn open_space(self: &Rc<Self>, id: &str, from: Option<Spot>) {
        if self.held(Some(id)) {
            return;
        }
        self.put_away();
        let Some(w) = self.store.wadspace(id) else { return };
        if let Some(t) = self.space(id) {
            if Rc::ptr_eq(&self.at(), &t) {
                self.close_ov();
            } else {
                self.ov_off();
                self.go_into(&t, from);
            }
            return;
        }
        self.ov_off();
        let t = self.add_space(id);
        self.go_into(&t, from);
        self.ready(&t, &w.name);
    }

    /// Opens one that isn't, once it's built.
    fn ready(self: &Rc<Self>, t: &Rc<Space>, name: &str) {
        let Some(id) = t.id() else { return };
        if self.store.is_ready(id) {
            return self.start(t);
        }
        // Its first time: it's built, and then opened.
        t.waiting.set_label(&format!("Getting {name} ready"));
        t.building.set(true);
        let (me, who) = (self.me.clone(), id.to_owned());
        self.link.build(id, move |r| {
            let Some(me) = me.upgrade() else { return };
            match r {
                Ok(true) => {}
                Ok(false) => me.built(&who, &Ok(())),
                Err(e) => me.built(&who, &Err(e)),
            }
        });
    }

    fn start(self: &Rc<Self>, t: &Rc<Space>) {
        let Some(id) = t.id() else { return };
        t.waiting.set_label(&format!("Opening {}", self.name_of(t)));
        let (me, who) = (self.me.clone(), id.to_owned());
        let done = move |r: Result<(), String>| {
            if let (Some(me), Err(e)) = (me.upgrade(), r) {
                me.drop_space(&who);
                me.words.toast(&e, None);
            }
        };
        match t.minutes.take() {
            0 => self.link.open(id, done),
            m => self.link.focus(id, m, done),
        }
    }

    // ------------------------------------------------------------ focus

    /// Stays in a wadspace for so long, once it's there.
    pub fn focus_on(self: &Rc<Self>, id: &str, minutes: u32) {
        self.put_away();
        self.ov_off();
        let Some(w) = self.store.wadspace(id) else { return };
        if let Some(t) = self.space(id) {
            if t.building.get() {
                return t.minutes.set(minutes);
            }
            let me = self.me.clone();
            return self.link.focus(id, minutes, move |r| {
                if let (Some(me), Err(e)) = (me.upgrade(), r) {
                    me.words.toast(&e, None);
                }
            });
        }
        let t = self.add_space(id);
        t.minutes.set(minutes);
        self.go_into(&t, None);
        self.ready(&t, &w.name);
    }

    /// How long a focus has left, in words; none: there's no focus.
    pub fn focus_left(&self) -> Option<String> {
        let ms = self.store.focus()?.until - glib::real_time() / 1000;
        let m = (ms + 59_999) / 60_000;
        Some(if m > 90 { format!("{} h {} min", m / 60, m % 60) } else { format!("{m} min") })
    }

    /// Whether a focus keeps the person from going to `to` (none: anywhere that isn't a wadspace); it's said.
    pub fn held(&self, to: Option<&str>) -> bool {
        let (Some(f), Some(left)) = (self.store.focus(), self.focus_left()) else { return false };
        if to == Some(f.ws.as_str()) {
            return false;
        }
        self.words.toast(&format!("You\u{2019}re in focus for another {left}"), None);
        true
    }

    /// A focus began: into it. One that's over leaves everything as it is.
    fn focused(self: &Rc<Self>) {
        if let Some(f) = self.store.focus() {
            self.words.close();
            self.shade.close();
            self.drawer.close();
            self.ov_off();
            let t = self.space(&f.ws).unwrap_or_else(|| self.add_space(&f.ws));
            self.go_into(&t, None);
        }
        self.ov_draw();
        self.shade.draw();
        self.changed();
    }

    // ------------------------------------------------------------ the screen, and the Power button

    fn dark_on(&self) -> bool {
        self.root.pos(&self.dark).is_some_and(|p| p.on)
    }

    /// Every few seconds: the clocks, and whether it has been left alone long enough.
    fn tick(self: &Rc<Self>) {
        if self.dark_on() {
            return;
        }
        self.say_status();
        self.desk.tick();
        self.lock.draw();
        self.set_up();
        if self.ov.is_on() && self.store.focus().is_some() {
            self.ov_draw();
        }
        let idle = (glib::monotonic_time() - self.used.get()) / 1_000_000;
        if idle < 15 {
            return;
        }
        let s = wad_desk::settings::Settings::load();
        let shown = self.at().window();
        // Something's being waited for: it stays on, though not for ever.
        let t = self.at();
        if !self.lock.is_on() && t.id().is_some() && t.wait.get_visible() && idle < WAITS {
            return;
        }
        let rest = i64::from(s.power.blank_min) * 60;
        let rest = if self.store.saved(|s| s.saver) && rest > 0 { rest.min(SAVER_REST) } else { rest };
        if self.lock.is_on() {
            self.sleep(true);
        } else if rest > 0 && idle >= rest && !shown.is_some_and(|w| self.handle.with(|s| s.keeps_on(w))) {
            self.sleep(s.lock.auto_lock_min > 0);
        }
    }

    /// The screen goes off.
    fn sleep(self: &Rc<Self>, locks: bool) {
        if self.dark_on() {
            return;
        }
        if locks {
            self.words.close();
            self.lock.lock(self);
        }
        self.root.set(&self.dark, Pos::FULL);
        self.changed();
        self.sys.show(false);
    }

    fn wake(self: &Rc<Self>) {
        self.quick();
        self.used.set(glib::monotonic_time());
        self.root.set(&self.dark, Pos::GONE);
        self.tick();
        self.changed();
        self.sys.show(true);
    }

    /// The Power button: pressed, the screen goes off or on; held, there's a menu.
    pub fn power_key(self: &Rc<Self>, down: bool) {
        if !down {
            // Let go before the menu came.
            if let Some(Some(id)) = self.power.take() {
                id.remove();
                self.sleep(true);
            }
            return;
        }
        // It says so again for as long as it's held.
        if self.power.borrow().is_some() {
            return;
        }
        if self.dark_on() {
            self.wake();
            self.power.replace(Some(None));
            return;
        }
        let me = self.me.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(600), move || {
            if let Some(me) = me.upgrade() {
                me.power.replace(Some(None));
                me.power_menu();
            }
        });
        self.power.replace(Some(Some(id)));
    }

    pub fn volume_key(self: &Rc<Self>, up: bool) {
        self.sys.louder(if up { 0.06 } else { -0.06 });
        if !self.dark_on() {
            self.used.set(glib::monotonic_time());
            self.loud.show(self);
        }
    }

    // ------------------------------------------------------------ notifications

    fn take_notes(self: &Rc<Self>) {
        let (a, b) = (self.me.clone(), self.me.clone());
        self.notes.on(
            move |n, said| {
                let Some(me) = a.upgrade() else { return };
                if !said && !me.lock.is_on() && !me.shade.is_on() && !me.store.saved(|s| s.quiet) {
                    me.words.toast(&n.title, None);
                }
            },
            move || {
                if let Some(me) = b.upgrade() {
                    me.shade.draw_notes();
                    me.lock.draw();
                    me.say_status();
                }
            },
        );
        self.notes.listen();
    }

    /// One was tapped in the shade: it does its thing, and goes.
    pub fn note_tapped(self: &Rc<Self>, n: &Note) {
        self.notes.tapped(n);
        let Some(a) = &n.act else { return };
        match (a.verb.as_str(), a.args.first()) {
            ("wadspace.open", Some(id)) => self.open_space(id, None),
            ("power.restart", _) => self.power_menu(),
            ("app.open", Some(app)) if look::program(app).is_some() => {
                look::program(app).into_iter().for_each(|p| self.open_program(p, &[], None));
            }
            // Updates are a page of Settings.
            ("settings.open" | "app.open", Some(page)) => {
                look::program("settings")
                    .into_iter()
                    .for_each(|p| self.open_program(p, &["--page", page.as_str()], None));
            }
            (verb, _) => tracing::debug!("a notice's {verb} isn't one the phone knows"),
        }
    }

    /// The build of one that's waiting to open has ended.
    fn built(self: &Rc<Self>, id: &str, how: &Result<(), String>) {
        let Some(t) = self.space(id).filter(|t| t.building.take()) else { return };
        match how {
            Ok(()) => self.start(&t),
            Err(e) => {
                let name = self.name_of(&t);
                self.drop_space(id);
                self.words.toast(&format!("{name} couldn't be made ready. {e}"), None);
            }
        }
    }

    fn add_space(self: &Rc<Self>, id: &str) -> Rc<Space> {
        let wall = self.store.wadspace(id).map(|w| w.look.wallpaper).unwrap_or_default();
        let view = View::new(&self.handle, true, self.finger);
        let o = gtk::Overlay::builder().child(&Picture::new(&wall, 0.0)).build();
        let t = Rc::new(space(Key::Wad(id.to_owned()), o.clone().upcast(), Some(view.clone()), &wall));
        o.add_overlay(&t.wait);
        o.add_overlay(&view);
        // Settings is the phone's, on every space's home screen: the shell draws
        // it, over the wadspace's window, which has no part in it.
        let me = self.me.clone();
        let gear = plain(
            &gtk::CenterBox::builder()
                .center_widget(&Icon::new("settings", 21))
                .css_classes(["round", "glass"])
                .build(),
            "Settings",
            move |b| {
                if let Some(me) = me.upgrade() {
                    me.settings(me.spot(b));
                }
            },
        );
        gear.set_halign(gtk::Align::End);
        gear.set_valign(gtk::Align::Start);
        gear.set_margin_top(50);
        gear.set_margin_end(14);
        o.add_overlay(&gear);
        self.surfs.add(&t.stage, Pos::GONE);
        self.spaces.borrow_mut().push(t.clone());
        self.track(&t, 0.0, 0.0, false);
        self.desk.draw();
        self.ready_soon();
        crate::bus::changed(self);
        t
    }

    /// A wadspace has ended: its space goes.
    pub fn drop_space(self: &Rc<Self>, id: &str) {
        let Some(t) = self.space(id) else { return };
        if self.ov_shows(&t) {
            self.ov_off();
        }
        if Rc::ptr_eq(&self.at(), &t) {
            self.leave();
        }
        // The phone's own don't end with it.
        let own: Vec<_> = t.apps.borrow().iter().filter(|a| a.key.is_some()).cloned().collect();
        own.iter().for_each(|a| self.bring(&t, &self.home, a));
        self.spaces.borrow_mut().retain(|s| !Rc::ptr_eq(s, &t));
        let (me, stage) = (self.me.clone(), t.stage.clone());
        // Once it has left the screen.
        glib::timeout_add_local_once(Duration::from_millis(MS as u64 + 60), move || {
            if let Some(me) = me.upgrade() {
                me.surfs.remove(&stage);
            }
        });
        self.desk.draw();
        self.ov_draw();
        self.ready_soon();
        crate::bus::changed(self);
    }

    /// Into the Trash, with an Undo.
    pub fn trash(self: &Rc<Self>, id: &str) {
        let Some(w) = self.store.wadspace(id) else { return };
        let was = self.store.saved(Clone::clone);
        self.link.op(Op::Trash { ws: id.to_owned() });
        self.drop_space(id);
        let (me, id) = (self.me.clone(), id.to_owned());
        self.words.toast(
            &format!("{} is in the Trash", w.name),
            Some(Rc::new(move || {
                if let Some(me) = me.upgrade() {
                    me.link.op(Op::Restore { ws: id.clone() });
                    me.store.save(|s| (s.pages, s.dock) = (was.pages.clone(), was.dock.clone()));
                }
            })),
        );
    }

    fn app(&self, key: Option<&'static str>, name: &str, app_id: &str, pic: &gtk::Widget) -> Rc<App> {
        let view = View::new(&self.handle, false, self.finger);
        let splash = gtk::CenterBox::builder().center_widget(pic).css_classes(["splash"]).build();
        let card = gtk::Overlay::builder().child(&row(0, "card")).build();
        card.add_overlay(&view);
        card.add_overlay(&splash);
        Rc::new(App {
            key,
            view,
            card,
            splash: splash.upcast(),
            name: RefCell::new(name.into()),
            app_id: RefCell::new(app_id.into()),
        })
    }

    // ------------------------------------------------------------ what the windows do

    /// The space and app a window is in; no app: it's the space's home screen.
    fn find(&self, id: Id) -> Option<(Rc<Space>, Option<Rc<App>>)> {
        self.spaces().into_iter().find_map(|s| {
            if s.home_view.as_ref().and_then(View::window) == Some(id) {
                return Some((s, None));
            }
            let a = s.apps.borrow().iter().find(|a| a.view.window() == Some(id)).cloned()?;
            Some((s, Some(a)))
        })
    }

    pub fn event(self: &Rc<Self>, e: Event) {
        match e {
            Event::Opened(id) => self.opened(id),
            Event::Drawn(id) => match self.find(id) {
                Some((_, Some(a))) => a.view.queue_draw(),
                Some((s, None)) => {
                    if let Some(v) = &s.home_view {
                        v.queue_draw();
                    }
                }
                None => {}
            },
            Event::Named(id) => {
                let Some((_, Some(a))) = self.find(id) else { return };
                let (app_id, title) =
                    self.handle.with(|s| s.window(id).map(|w| (w.app_id.clone(), w.title.clone())).unwrap_or_default());
                if a.key.is_none() {
                    a.name.replace(crate::names::name_of(&app_id, &title));
                    a.app_id.replace(app_id);
                    self.ov_draw();
                }
            }
            Event::Closed(id) => match self.find(id) {
                Some((s, Some(a))) => {
                    let shown = s.app().is_some_and(|b| Rc::ptr_eq(&a, &b));
                    // One that ended by itself doesn't say its field is gone.
                    if shown && Rc::ptr_eq(&s, &self.at()) && self.field.take().is_some() {
                        self.keys_leave();
                    }
                    if shown && !self.ov_shows(&s) {
                        self.inner_home(&s);
                    }
                    let (me, s2, a2) = (self.me.clone(), s.clone(), a.clone());
                    let wait = if shown && moves(&self.root) { MS as u64 } else { 0 };
                    glib::timeout_add_local_once(Duration::from_millis(wait), move || {
                        if let Some(me) = me.upgrade() {
                            me.forget(&s2, &a2);
                            me.ov_draw();
                            me.changed();
                        }
                    });
                }
                Some((s, None)) => {
                    if let Some(id) = s.id() {
                        self.drop_space(id);
                    }
                }
                None => {}
            },
            Event::Wants(id) => {
                if let Some((s, Some(a))) = self.find(id)
                    && Rc::ptr_eq(&s, &self.at())
                    && !self.ov.is_on()
                {
                    self.show_app(&s, &a, None);
                }
            }
            Event::Field(f) => {
                let asked = f.as_ref().is_some_and(|f| f.asked);
                let had = self.field.replace(f.clone()).is_some();
                match f {
                    Some(f) if asked || self.keys.is_on() => self.keys_up(&f),
                    Some(_) => {}
                    None if had => self.keys_leave(),
                    None => {}
                }
            }
        }
    }

    fn opened(self: &Rc<Self>, id: Id) {
        let Some((space, app_id, title, child)) = self
            .handle
            .with(|s| s.window(id).map(|w| (w.space.clone(), w.app_id.clone(), w.title.clone(), w.is_child())))
        else {
            return;
        };
        if child {
            // It's drawn on its app, and gets what's typed.
            return self.changed();
        }
        let t = match &space {
            // One of the phone's own is in the space it was opened in.
            None => {
                let waits = |a: &Rc<App>| a.key.is_some() && a.view.window().is_none() && *a.app_id.borrow() == app_id;
                self.spaces()
                    .into_iter()
                    .find(|s| s.apps.borrow().iter().any(waits))
                    .unwrap_or_else(|| self.home.clone())
            }
            Some(id) => self.space(id).unwrap_or_else(|| self.add_space(id)),
        };
        if let Some(v) = t.home_view.as_ref().filter(|_| app_id == SPACE_HOME) {
            if t.wait.get_visible() && Rc::ptr_eq(&t, &self.at()) {
                // It's here: it's looked at from now.
                self.used.set(glib::monotonic_time());
            }
            t.wait.set_visible(false);
            v.show(id);
            return self.changed();
        }
        // One of the phone's programs, that was waited for.
        // (Whatever a wadspace's window calls itself, it isn't one of them.)
        let waits = |a: &&Rc<App>| space.is_none() && a.view.window().is_none() && *a.app_id.borrow() == app_id;
        let waited = t.apps.borrow().iter().find(waits).cloned();
        if let Some(a) = waited {
            a.view.show(id);
            let (s, card) = (a.splash.clone(), a.card.clone());
            // The window's first picture is under it by the next frame.
            glib::timeout_add_local_once(Duration::from_millis(30), move || {
                if s.parent().as_ref() == Some(card.upcast_ref()) {
                    card.remove_overlay(&s);
                }
            });
            return self.changed();
        }
        let name = crate::names::name_of(&app_id, &title);
        let a = self.app(None, &name, &app_id, &self.picture_of(&app_id, 84));
        a.card.remove_overlay(&a.splash);
        a.view.show(id);
        t.stage.add(&a.card, Pos::GONE);
        t.apps.borrow_mut().push(a.clone());
        if Rc::ptr_eq(&t, &self.at()) && !self.ov.is_on() {
            self.show_app(&t, &a, Some(self.here()));
        } else {
            t.cur.set(t.apps.borrow().len());
            self.track(&t, 0.0, 0.0, false);
            self.ov_draw();
        }
    }

    /// An app's picture, from what its window calls itself.
    pub fn picture_of(&self, app_id: &str, side: i32) -> gtk::Widget {
        if let Some(p) = look::PROGRAMS.iter().find(|p| p.app_id == app_id) {
            return look::program_tile(p, side);
        }
        let app = crate::names::app_of(app_id);
        let inner = app
            .map_or_else(|| Icon::new("app-window", side / 2).upcast(), |a| wad_gtk::app_icon::app(a, side * 32 / 52));
        look::tile(&inner, "c-plain", side)
    }

    /// Something changed about what's on the screen: who gets the keys, and what the status bar says.
    pub fn changed(&self) {
        let t = self.at();
        let covered = self.covered();
        // The lock screen has the whole of it.
        let free = !self.lock.is_on() && !self.setup.get();
        // But quick settings come down over it, and go again.
        self.nav.set_can_target(free || self.shade.is_on());
        self.status.all.set_can_target(!self.setup.get());
        let w = if covered { None } else { t.window() };
        self.handle.with(|s| s.focus(w));
        let place = self.drawer.is_on() || self.words.is_on() || self.lock.is_on();
        let own = self.keys.is_own() && place;
        if !own && (covered || self.keys.is_own() || self.field.borrow().is_none()) {
            self.keys_down();
        }
        self.say_status();
        self.ov_soon();
    }

    fn heard(self: &Rc<Self>, c: &Change) {
        match c {
            Change::Ended(id) => self.drop_space(id),
            // Something else of the phone's opened it (Files, with a file).
            Change::Started(id) => {
                if self.space(id).is_none() && self.store.focus().is_none_or(|f| f.ws == *id) {
                    let t = self.add_space(id);
                    if !self.lock.is_on() {
                        self.put_away();
                        self.ov_off();
                        self.go_into(&t, None);
                    }
                }
            }
            Change::Step(id, what) => {
                if let Some(t) = self.space(id) {
                    t.step.set_label(what);
                }
            }
            Change::Building(id, p) => {
                if let Some(t) = self.space(id).filter(|t| t.building.get()) {
                    t.waiting.set_label(&format!("Getting {} ready, {:.0}%", self.name_of(&t), p * 100.0));
                }
            }
            Change::Built(id, how) => self.built(id, how),
            Change::Radios => {
                self.shade.draw();
                self.say_status();
            }
            Change::Toast(text) => self.words.toast(text, None),
            Change::Focus => self.focused(),
            Change::Notice(n) => {
                let said = n.toast && !self.lock.is_on() && !self.store.saved(|s| s.quiet);
                self.notes.add(&n.icon, &n.title, &n.body, n.act.clone(), true);
                if said {
                    let undo = n.undo.clone().map(|id| {
                        let link = self.link.clone();
                        Rc::new(move || link.undo(&id)) as Rc<dyn Fn()>
                    });
                    self.words.toast(&n.title, undo);
                }
            }
            Change::Library => {
                self.ov.stale();
                for t in self.spaces.borrow().iter() {
                    t.back.set_wallpaper(&self.wallpaper_of(t));
                }
                self.home.back.set_wallpaper(&self.store.home_wallpaper());
                self.desk.draw();
                self.ov_draw();
                self.lock.draw();
                if self.drawer.is_on() {
                    self.drawer.draw();
                }
                self.ready_soon();
                crate::bus::changed(self);
                self.say_status();
            }
        }
    }

    // ------------------------------------------------------------ the bottom line, and back

    /// What lies over the spaces goes: a menu, the shade, the drawer. Whether there was anything.
    pub fn put_away(&self) -> bool {
        self.words.close() || self.shade.close() || self.drawer.close() || self.desk.arrange(false)
    }

    fn cancel_hold(&self) {
        if let Some(id) = self.hold.borrow_mut().take() {
            id.remove();
        }
    }

    fn nav_gestures(self: &Rc<Self>) {
        #[derive(Clone, Copy, PartialEq)]
        enum Axis {
            X,
            Y,
        }
        let axis: Rc<Cell<Option<Axis>>> = Rc::default();
        // How far the switcher was pulled down as the finger came, if it was there.
        let f0: Rc<Cell<Option<f64>>> = Rc::default();
        let rest: Rc<Rest> = Rc::default();
        let (me, ax, f, r) = (self.me.clone(), axis.clone(), f0.clone(), rest.clone());
        let start = move |_: f64, _: f64| {
            let Some(me) = me.upgrade() else { return false };
            ax.set(None);
            r.clear();
            me.cancel_hold();
            f.set(me.ov.is_on().then(|| me.ov.f()));
            !me.put_away()
        };
        let (me, ax, f) = (self.me.clone(), axis.clone(), f0.clone());
        let mv = move |d: &crate::drag::Drag| {
            let Some(me) = me.upgrade() else { return false };
            let (_, h) = me.size();
            if let Some(from) = f.get() {
                if from == 1.0 && me.ov.is_on() && d.dy < -7.0 {
                    ax.set(Some(Axis::Y));
                    me.ov.set_f((1.0 + d.dy / (h * 0.5)).clamp(0.0, 1.0));
                    me.track(&me.at(), 0.0, 0.0, false);
                }
                return true;
            }
            if me.ov.is_on() {
                return true;
            }
            let t = me.at();
            if ax.get().is_none() {
                if d.dx.hypot(d.dy) < 7.0 {
                    return false;
                }
                let a = if d.dx.abs() > d.dy.abs() { Axis::X } else { Axis::Y };
                ax.set(Some(a));
                me.keys_down();
                if a == Axis::X {
                    me.moving.set(true);
                    me.show_pips(&t);
                }
            }
            let (c, n) = (t.cur.get(), t.apps.borrow().len());
            if ax.get() == Some(Axis::X) {
                let end = (c == 0 && d.dx > 0.0) || (c == n && d.dx < 0.0);
                me.track(&t, if end { d.dx * 0.25 } else { d.dx }, 0.0, false);
            } else {
                if c > 0 {
                    me.track(&t, d.dx, d.dy.min(-1.0), false)
                } else {
                    me.track(&t, 0.0, d.dy.min(0.0), false)
                }
                // A finger that rests wants the switcher.
                if d.dy > -UP {
                    rest.clear();
                    me.cancel_hold();
                } else if rest.moved(d.dx, d.dy) {
                    me.cancel_hold();
                    let again = me.me.clone();
                    let id = glib::timeout_add_local_once(Duration::from_millis(Rest::MS), move || {
                        if let Some(me) = again.upgrade() {
                            me.hold.borrow_mut().take();
                            me.moving.set(false);
                            me.show_ov(&me.at());
                        }
                    });
                    me.hold.replace(Some(id));
                }
            }
            true
        };
        let me = self.me.clone();
        let end = move |d: &crate::drag::Drag, _: bool| {
            let Some(me) = me.upgrade() else { return };
            me.cancel_hold();
            me.moving.set(false);
            let (w, _) = me.size();
            let t = me.at();
            if let Some(from) = f0.get() {
                if !me.ov.is_on() {
                    return;
                }
                if from == 1.0 {
                    let up = axis.get().is_none() || d.dy < -60.0 || d.vy < -0.3;
                    me.settle(if up { me.ov_base() } else { 1.0 });
                } else if d.dy < -30.0 || d.dx.hypot(d.dy) < 8.0 {
                    me.go_inner(&t, 0);
                }
                return;
            }
            if me.ov.is_on() {
                return;
            }
            let c = t.cur.get();
            match axis.get() {
                None if c > 0 => me.inner_home(&t),
                None => {
                    me.show_pips(&t);
                    me.hide_pips(900);
                }
                Some(Axis::X) => {
                    let by = if d.dx < -w * 0.3 || d.vx < -0.35 {
                        1
                    } else if d.dx > w * 0.3 || d.vx > 0.35 {
                        -1
                    } else {
                        0
                    };
                    me.go_inner(&t, c.saturating_add_signed(by));
                    me.show_pips(&t);
                    me.hide_pips(900);
                }
                Some(Axis::Y) if c == 0 => {
                    if d.dy > -40.0 {
                        me.track(&t, 0.0, 0.0, true)
                    } else {
                        me.show_ov(&t)
                    }
                }
                // Let go slowly well up the screen, it was on its way to the switcher too.
                Some(Axis::Y) if d.dy < -110.0 && d.vy > -0.25 => me.show_ov(&t),
                Some(Axis::Y) if d.dy < -UP || d.vy < -0.35 => me.inner_home(&t),
                Some(Axis::Y) => me.track(&t, 0.0, 0.0, true),
            }
        };
        drag(&self.nav, gtk::PropagationPhase::Capture, start, mv, end);
    }

    /// The pips over the line: where you are, while you slide along it.
    fn show_pips(&self, t: &Space) {
        if let Some(id) = self.pips_off.borrow_mut().take() {
            id.remove();
        }
        look::clear(&self.pips);
        let pip = |w: &gtk::Widget, on: bool| {
            let b = gtk::CenterBox::builder().center_widget(w).css_classes(["pip"]).build();
            if on {
                b.add_css_class("on");
            }
            self.pips.append(&b);
        };
        pip(Icon::new("house", 18).upcast_ref(), t.cur.get() == 0);
        for (i, a) in t.apps.borrow().iter().enumerate() {
            pip(&self.picture_of(&a.app_id.borrow(), 30), i + 1 == t.cur.get());
        }
        if self.root.pos(&self.pips).is_some_and(|p| !p.on) {
            self.root.set(&self.pips, Pos { y: 16.0, o: 0.0, ..Pos::FULL });
        }
        self.root.glide(&self.pips, Pos::FULL, 250.0);
    }

    fn hide_pips(&self, ms: u64) {
        let me = self.me.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            if let Some(me) = me.upgrade() {
                me.pips_off.borrow_mut().take();
                me.root.glide(&me.pips, Pos { y: 16.0, o: 0.0, ..Pos::GONE }, 250.0);
            }
        });
        self.pips_off.replace(Some(id));
    }

    /// The edge of the screen: pulled in, it goes back. `side` is where in is.
    fn edge(&self, side: f64) -> gtk::Widget {
        let e = gtk::Box::builder()
            .halign(if side > 0.0 { gtk::Align::Start } else { gtk::Align::End })
            .margin_top(90)
            .margin_bottom(60)
            .build();
        e.set_size_request(14, -1);
        let (a, b, c) = (self.me.clone(), self.me.clone(), self.me.clone());
        drag(
            &e,
            gtk::PropagationPhase::Bubble,
            move |_, _| a.upgrade().is_some_and(|me| me.can_go_back()),
            move |d| {
                let Some(me) = b.upgrade() else { return false };
                let (w, h) = me.size();
                let p = (d.dx * side).clamp(0.0, 80.0);
                // It sits in the corner, drawn from the middle of the screen.
                let x = if side > 0.0 { p * 0.5 - 24.0 } else { w - 40.0 - (p * 0.5 - 24.0) };
                let y = 90.0 + d.y - 20.0;
                let _ = h;
                me.root.set(&me.back, Pos { x, y, o: (p / 50.0).min(1.0), ..Pos::FULL });
                p > 9.0
            },
            move |d, whole| {
                let Some(me) = c.upgrade() else { return };
                me.root.set(&me.back, Pos::GONE);
                if whole && d.dx * side > 50.0 {
                    me.go_back();
                }
            },
        );
        e.upcast()
    }

    fn can_go_back(&self) -> bool {
        if self.lock.is_on() {
            return self.shade.is_on();
        }
        let t = self.at();
        let over = self.ov.is_on() || self.drawer.is_on() || self.shade.is_on() || self.desk.arranging();
        over || t.id().is_some() || t.cur.get() > 0
    }

    /// Back: what's on top goes; then the app itself is asked; it never leaves the wadspace.
    pub fn go_back(self: &Rc<Self>) {
        if self.words.close() {
            return self.changed();
        }
        if self.keys.is_on() {
            return self.keys_down();
        }
        if self.shade.close() || self.drawer.close() || self.desk.arrange(false) {
            return self.changed();
        }
        if self.ov.is_on() {
            return if self.ov.f() == 1.0 { self.settle(self.ov_base()) } else { self.close_ov() };
        }
        let t = self.at();
        if t.cur.get() > 0 {
            // The app's own way back, as GTK's, Qt's and the web's programs know it: Alt and Left.
            let (alt, left) = (64, 113);
            self.handle.with(|s| {
                s.key(alt, true);
                s.tap_key(left);
                s.key(alt, false);
            });
        }
    }

    // ------------------------------------------------------------ the keyboard

    fn keys_up(&self, f: &Field) {
        let Some(a) = self.at().app() else { return };
        self.keys.show(&self.root, f);
        a.view.set_keys(crate::keys::HEIGHT);
    }

    /// The keyboard for a field of the shell's own.
    pub fn keys_for(&self, e: &gtk::Entry, words: bool) {
        self.keys.show_own(&self.root, e, words);
        self.drawer.set_keys(crate::keys::HEIGHT);
        self.words.set_keys(crate::keys::HEIGHT - 24);
    }

    /// The keyboard goes, unless the next field wants it: one that's left for
    /// another says so before the other asks.
    pub fn keys_leave(&self) {
        self.keys.leaves.set(true);
        let me = self.me.clone();
        glib::timeout_add_local_once(Duration::from_millis(120), move || {
            if let Some(me) = me.upgrade().filter(|me| me.keys.leaves.take()) {
                me.keys_down();
            }
        });
    }

    pub fn keys_down(&self) {
        self.keys.leaves.set(false);
        if self.keys.hide(&self.root) {
            self.drawer.set_keys(0);
            self.words.set_keys(0);
            for s in self.spaces() {
                s.apps.borrow().iter().for_each(|a| a.view.set_keys(0));
            }
        }
    }

    // ------------------------------------------------------------ the status bar

    /// Every clock there is, with the time as it's said now.
    pub fn say_time(&self) {
        self.say_status();
        self.desk.draw();
        self.lock.draw();
        self.shade.draw();
    }

    fn say_status(&self) {
        let time = clock::say(clock::short(self.h24.get()));
        // The lock screen has a clock of its own.
        let time = if self.lock.is_on() { String::new() } else { time };
        let t = self.at();
        let quiet = self.ov.is_on() || self.drawer.is_on() || self.shade.is_on() || self.lock.is_on();
        let mut who = t.id().filter(|_| !quiet).map(|_| self.name_of(&t)).unwrap_or_default();
        let left = self.focus_left().filter(|_| !who.is_empty());
        if let Some(l) = &left {
            who = l.clone();
        }
        let (r, b) = (self.store.radios(), self.sys.battery());
        let notes = self.notes.list().len();
        let quiet_on = self.store.saved(|s| s.quiet);
        let lamp = self.sys.torch().is_some_and(|l| l.now > 0);
        let right = format!("{r:?} {b:?} {} {quiet_on} {lamp}", notes > 0);
        let now = (time.clone(), who.clone(), right);
        if *self.status.said.borrow() == now {
            return;
        }
        look::clear(&self.status.right);
        let icon = |n: &'static str| {
            let i = Icon::new(n, 15);
            i.set_valign(gtk::Align::Center);
            self.status.right.append(&i);
        };
        if notes > 0 {
            icon("bell");
        }
        if quiet_on {
            icon("ban");
        }
        if lamp {
            icon("flashlight");
        }
        if r.bt == Some(true) {
            icon("bluetooth");
        }
        if r.airplane {
            icon("plane");
        } else if r.wifi == Some(true) {
            icon(if r.network.is_some() { "wifi" } else { "wifi-low" });
        }
        if let Some(b) = b {
            icon(b.icon());
            self.status.right.append(&label(&format!("{}%", b.percent), ""));
        }
        self.status.time.set_label(&time);
        look::clear(&self.status.who);
        self.status.who.set_css_classes(if who.is_empty() { &[] } else { &["who"] });
        if !who.is_empty() {
            let p = Picture::new(&self.wallpaper_of(&t), 5.0);
            p.set_size_request(17, 17);
            p.set_valign(gtk::Align::Center);
            if left.is_some() {
                self.status.who.append(&Icon::new("timer", 15));
            } else {
                self.status.who.append(&p);
            }
            let l = label(&who, "");
            l.set_max_width_chars(14);
            self.status.who.append(&l);
        }
        self.status.said.replace(now);
    }

    /// Pulled down from the top, over anything: quick settings.
    fn status_gestures(self: &Rc<Self>) {
        let (a, b) = (self.me.clone(), self.me.clone());
        drag(
            &self.status.all,
            gtk::PropagationPhase::Capture,
            |_, _| true,
            move |d| {
                if d.dy > 8.0
                    && let Some(me) = a.upgrade()
                {
                    me.shade.pull(&me, d.dy);
                }
                d.dy > 8.0
            },
            move |d, _| {
                let Some(me) = b.upgrade() else { return };
                if d.dy > 8.0 {
                    me.shade.let_go(&me, d.dy > 70.0 || d.vy > 0.3);
                } else if d.dx.hypot(d.dy) < 9.0
                    && let Some(who) = me.spot(&me.status.who).filter(|s| s.w > 0.0)
                    && d.x > who.x - 8.0
                    && d.x < who.x + who.w + 8.0
                    && let Some(id) = me.at().id()
                    && !me.covered()
                {
                    me.access_sheet(id);
                }
            },
        );
    }
}

/// A space's stage, with what's always on it.
fn space(key: Key, home: gtk::Widget, home_view: Option<View>, wall: &Wallpaper) -> Space {
    let stage = Stage::new();
    let back = Picture::new(wall, 0.0);
    stage.add(&back, Pos { dim: 1.0, ..Pos::GONE });
    stage.add(&home, Pos::FULL);
    let waiting = label("", "h2 over");
    let step = label("", "body over");
    for l in [&waiting, &step] {
        l.set_wrap(true);
        l.set_ellipsize(gtk::pango::EllipsizeMode::None);
        l.set_justify(gtk::Justification::Center);
        l.set_halign(gtk::Align::Center);
    }
    let wait = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .valign(gtk::Align::Center)
        .margin_start(28)
        .margin_end(28)
        .build();
    wait.append(&waiting);
    wait.append(&step);
    Space {
        key,
        stage,
        home,
        home_view,
        back,
        waiting,
        step,
        wait,
        building: Cell::new(false),
        minutes: Cell::new(0),
        apps: RefCell::default(),
        cur: Cell::new(0),
    }
}
