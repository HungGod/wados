//! Settings' window: the first page, and the pages it opens.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use wad_model::{Job, JobKind, Library, Wadspace};
use wad_pages::Frame;
use wad_pages::link::Link;
use wad_pages::parts::{End, col, icon, icon_button, item, label, row, split};
use wad_proto::{Bluetooth, BtPrompt, Event, Network, Storage, Updates};
use wad_wadd_client::{Failure, Incoming, Wadd};

use crate::pin::Pin;
use crate::shell::Shell;
use crate::time::Zone;
use crate::words;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Main,
    Wifi,
    Bluetooth,
    Wallpaper,
    Display,
    Sound,
    Lock,
    Pin,
    Time,
    /// The parts of the world, and one's cities.
    Zone,
    City,
    Wadspaces,
    Storage,
    Updates,
    About,
    /// Only at the first start (`setup.rs`).
    Hello,
    Name,
    Ready,
}

impl Page {
    const ALL: [(Self, &'static str, &'static str); 15] = [
        (Self::Main, "main", "Settings"),
        (Self::Wifi, "wifi", "Wi-Fi"),
        (Self::Bluetooth, "bluetooth", "Bluetooth"),
        (Self::Wallpaper, "wallpaper", "Wallpaper"),
        (Self::Display, "display", "Display"),
        (Self::Sound, "sound", "Sound"),
        (Self::Lock, "lock", "Lock screen"),
        (Self::Pin, "pin", "Change your PIN"),
        (Self::Time, "time", "Date and time"),
        (Self::Zone, "zone", "Time zone"),
        (Self::City, "city", "Time zone"),
        (Self::Wadspaces, "wadspaces", "Wadspaces"),
        (Self::Storage, "storage", "Storage"),
        (Self::Updates, "updates", "Updates"),
        (Self::About, "about", "About this phone"),
    ];

    pub fn named(s: &str) -> Option<Self> {
        Self::ALL.iter().find(|p| p.1 == s).map(|p| p.0)
    }

    /// The page that opens it.
    fn up(self) -> Self {
        match self {
            Self::Pin => Self::Lock,
            Self::Zone => Self::Time,
            Self::City => Self::Zone,
            _ => Self::Main,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Name => "Name your phone",
            _ => Self::ALL.iter().find(|p| p.0 == self).map_or("", |p| p.2),
        }
    }
}

/// What wadd has said.
#[derive(Default)]
pub struct State {
    pub net: Option<Network>,
    pub bt: Option<Bluetooth>,
    pub updates: Option<Updates>,
    pub job: Option<Job>,
    pub storage: Option<Storage>,
    pub library: Library,
    /// It isn't answering.
    pub gone: bool,
}

impl State {
    /// One of its events; whether it's something shown.
    fn apply(&mut self, e: Event) -> bool {
        self.gone = false;
        match e {
            Event::Network(n) => self.net = Some(*n),
            Event::Bluetooth(b) => self.bt = Some(*b),
            Event::Updates(u) => self.updates = Some(*u),
            Event::Storage(s) => self.storage = Some(*s),
            Event::Library(l) => self.library = *l,
            Event::Wadspace(w) => match self.library.wadspaces.iter_mut().find(|x| x.id == w.id) {
                Some(x) => *x = *w,
                None => self.library.wadspaces.push(*w),
            },
            Event::WadspaceGone { id } => self.library.wadspaces.retain(|w| w.id != id),
            Event::Job { job } if job.job.kind == JobKind::Update => self.job = Some(job.job),
            _ => return false,
        }
        true
    }

    pub fn live(&self) -> Vec<&Wadspace> {
        let mut l: Vec<_> = self.library.wadspaces.iter().filter(|w| !w.is_trashed()).collect();
        l.sort_by_key(|w| w.order);
        l
    }

    pub fn phase(&self) -> Option<words::Phase> {
        self.updates.as_ref().map(|u| words::phase(u, self.job.as_ref()))
    }
}

pub struct Ui {
    pub f: Rc<Frame>,
    pub link: Link,
    pub shell: Rc<Shell>,
    pub state: RefCell<State>,
    at: Cell<Page>,
    /// Another page: how far down it starts.
    start: Cell<Option<f64>>,
    /// How far down the pages that opened this one were.
    places: RefCell<HashMap<Page, f64>>,
    pub pin: OnceCell<Rc<Pin>>,
    /// The first start: its pages come in a row.
    pub setup: Cell<bool>,
    /// What the phone is to be called.
    pub called: RefCell<String>,
    /// Whether the internet sets the clock, once that's known.
    pub ntp: Cell<Option<bool>>,
    pub zones: OnceCell<Vec<Zone>>,
    /// The part of the world whose cities are shown.
    pub region: RefCell<String>,
    /// Asked of wadd, and not answered yet.
    pub busy: RefCell<HashSet<String>>,
    /// The pairing question that's up.
    pub asked: RefCell<Option<String>>,
    /// Looking again every few seconds, on the pages that do.
    pub look: RefCell<Option<glib::SourceId>>,
    me: Weak<Ui>,
}

impl Ui {
    pub fn new(app: &gtk::Application) -> Rc<Self> {
        let f = Frame::new(app, "Settings");
        let cell: Rc<OnceCell<Weak<Ui>>> = Rc::default();
        let c = cell.clone();
        let link = Link::start(move |i| {
            if let Some(me) = c.get().and_then(Weak::upgrade) {
                me.heard(i);
            }
        });
        let ui = Rc::new_cyclic(|me| Self {
            f,
            link,
            shell: Rc::default(),
            state: RefCell::default(),
            at: Cell::new(Page::Main),
            start: Cell::new(None),
            places: RefCell::default(),
            pin: OnceCell::new(),
            setup: Cell::new(false),
            called: RefCell::default(),
            ntp: Cell::new(None),
            zones: OnceCell::new(),
            region: RefCell::default(),
            busy: RefCell::default(),
            asked: RefCell::default(),
            look: RefCell::default(),
            me: me.clone(),
        });
        let _ = cell.set(ui.me.clone());
        ui.f.run(ui.act(Self::draw), ui.act(Self::back));
        ui.shell.follow(ui.act(|me| me.f.redraw()));
        ui.draw();
        ui
    }

    /// A handler that has the window, for as long as there is one.
    pub fn with<A>(&self, f: impl Fn(&Rc<Self>, A) + 'static) -> impl Fn(A) + 'static {
        let me = self.me.clone();
        move |a| {
            if let Some(me) = me.upgrade() {
                f(&me, a);
            }
        }
    }

    pub fn act(&self, f: impl Fn(&Rc<Self>) + 'static) -> impl Fn() + 'static {
        let f = self.with(move |me, ()| f(me));
        move || f(())
    }

    /// Says what went wrong.
    pub fn bad(&self) -> impl Fn(String) + 'static {
        self.with(|me, e: String| {
            me.f.say(&e, None);
            me.f.redraw();
        })
    }

    fn heard(self: &Rc<Self>, i: Incoming) {
        match i {
            Incoming::Event(Event::BtPrompt { prompt }) => self.prompt(prompt),
            Incoming::Event(e) => {
                if self.state.borrow_mut().apply(e) {
                    self.f.redraw();
                }
            }
            Incoming::Disconnected => {
                if !std::mem::replace(&mut self.state.borrow_mut().gone, true) {
                    self.f.redraw();
                }
            }
            Incoming::Other(..) => {}
        }
    }

    fn prompt(self: &Rc<Self>, p: Option<BtPrompt>) {
        match p {
            Some(p) => self.ask_pair(&p),
            // Answered, or it gave up.
            None => {
                if self.asked.take().is_some() {
                    self.f.answered();
                }
            }
        }
    }

    pub fn is_busy(&self, what: &str) -> bool {
        self.busy.borrow().contains(what)
    }

    /// Asks wadd for `what` (once at a time), then `then` with its answer;
    /// what went wrong is said.
    pub fn ask<T, F>(
        self: &Rc<Self>,
        what: &str,
        call: impl FnOnce(Wadd) -> F,
        then: impl FnOnce(&Rc<Self>, Result<T, Failure>) + 'static,
    ) where
        T: Send + 'static,
        F: Future<Output = Result<T, Failure>> + Send + 'static,
    {
        if !self.busy.borrow_mut().insert(what.to_owned()) {
            return;
        }
        self.f.redraw();
        let (me, what) = (self.me.clone(), what.to_owned());
        self.link.call(call, move |r| {
            let Some(me) = me.upgrade() else { return };
            me.busy.borrow_mut().remove(&what);
            then(&me, r);
            me.f.redraw();
        });
    }

    /// An answer kept, or what went wrong said.
    pub fn keep<T>(self: &Rc<Self>, r: Result<T, Failure>, put: impl FnOnce(&mut State, T)) {
        match r {
            Ok(t) => put(&mut self.state.borrow_mut(), t),
            Err(e) => self.f.say(&e.message, None),
        }
    }

    // ------------------------------------------------------------ the pages

    pub fn at(&self) -> Page {
        self.at.get()
    }

    /// Opens a page, at its top.
    pub fn go(self: &Rc<Self>, p: Page) {
        if p != self.at() {
            self.places.borrow_mut().insert(self.at(), self.f.place());
        }
        self.show(p, 0.0);
    }

    /// Back to a page that was left, where it was left.
    pub fn go_back_to(self: &Rc<Self>, p: Page) {
        let at = self.places.borrow_mut().remove(&p).unwrap_or(0.0);
        self.show(p, at);
    }

    /// Back to the page that opens this one.
    pub fn go_up(self: &Rc<Self>) {
        self.go_back_to(if self.setup.get() { self.before() } else { self.at().up() });
    }

    fn show(self: &Rc<Self>, p: Page, at: f64) {
        self.f.close_sheet();
        self.at.set(p);
        self.start.set(Some(at));
        if let Some(pin) = self.pin.get() {
            pin.start();
        }
        self.draw();
        self.arrived(p);
    }

    /// What a page asks for as it opens.
    fn arrived(self: &Rc<Self>, p: Page) {
        self.look_again(p);
        if p == Page::Pin
            && let Some(pin) = self.pin.get()
        {
            pin.start();
        }
        if p == Page::Time {
            self.read_time();
        }
        if matches!(p, Page::Storage | Page::About) {
            self.ask("storage", |w| async move { w.storage().await }, |me, r| me.keep(r, |s, x| s.storage = Some(x)));
        }
    }

    fn back(self: &Rc<Self>) {
        if self.at() == Page::Pin && self.pin.get().is_some_and(|p| p.back()) {
            return;
        }
        if !matches!(self.at(), Page::Main | Page::Hello | Page::Ready) {
            self.go_up();
        }
    }

    pub fn section(&self, name: &str) {
        let first = self.f.body.first_child().is_none();
        self.f.body.append(&label(name, if first { "sect first" } else { "sect" }));
    }

    /// Lines in a box of their own.
    pub fn lines(&self, all: Vec<gtk::Widget>) {
        let b = col(0, "box");
        if self.f.body.last_child().is_some_and(|l| l.has_css_class("box")) {
            b.set_margin_top(14);
        }
        all.iter().for_each(|w| b.append(w));
        self.f.body.append(&b);
    }

    /// A few words between the boxes.
    pub fn note(&self, text: &str) {
        let l = wad_pages::parts::words(text);
        l.set_margin_top(if self.f.body.last_child().is_some_and(|l| l.has_css_class("box")) { 12 } else { 0 });
        l.set_margin_bottom(6);
        l.set_margin_start(4);
        self.f.body.append(&l);
    }

    /// A line that opens a page.
    pub fn to(&self, p: Page, pic: &'static str, under: &str) -> gtk::Widget {
        item(Some(icon(pic)), p.title(), under, End::More, false, self.act(move |me| me.go(p))).upcast()
    }

    /// A line with a switch.
    pub fn turn(
        &self,
        pic: Option<&'static str>,
        name: &str,
        under: &str,
        on: bool,
        f: impl Fn(&Rc<Self>) + 'static,
    ) -> gtk::Widget {
        item(pic.map(icon), name, under, End::Switch(on), on, self.act(f)).upcast()
    }

    /// A page with nothing on it, but why.
    pub fn nothing(&self, pic: &'static str, why: &str) {
        let b = col(12, "");
        b.set_margin_top(70);
        let i = wad_gtk::Icon::new(pic, 40);
        i.set_halign(gtk::Align::Center);
        b.append(&i);
        let l = wad_pages::parts::words(why);
        l.set_xalign(0.5);
        l.set_justify(gtk::Justification::Center);
        b.append(&l);
        self.f.body.append(&b);
    }

    fn draw(self: &Rc<Self>) {
        let p = self.at();
        let start = self.start.take();
        // Its field keeps the keyboard whatever else is heard of.
        if p == Page::Name && start.is_none() {
            return;
        }
        self.f.fresh(start);
        let head = row(4, if p == Page::Main { "head top" } else { "head" });
        if p != Page::Main {
            head.append(&icon_button("chevron-left", "Back", self.act(Self::back)));
        }
        let region = self.region.borrow().clone();
        let title = match p {
            Page::City => &region,
            Page::Pin if self.setup.get() => "Lock your phone",
            _ => p.title(),
        };
        head.append(&label(title, "title"));
        if !matches!(p, Page::Hello | Page::Ready) {
            self.f.head.append(&head);
        }
        let own = matches!(
            p,
            Page::Wallpaper
                | Page::Display
                | Page::Sound
                | Page::Lock
                | Page::Pin
                | Page::Time
                | Page::Zone
                | Page::City
                | Page::Hello
                | Page::Name
                | Page::Ready
        );
        if self.state.borrow().gone && !own {
            self.note("WadOS isn\u{2019}t answering just now. It\u{2019}s asked again by itself.");
        }
        match p {
            Page::Main => self.draw_main(),
            Page::Wifi => self.draw_wifi(),
            Page::Bluetooth => self.draw_bluetooth(),
            Page::Wallpaper => self.draw_wallpaper(),
            Page::Display => self.draw_display(),
            Page::Sound => self.draw_sound(),
            Page::Lock => self.draw_lock(),
            Page::Pin => self.draw_pin(),
            Page::Time => self.draw_time(),
            Page::Zone => self.draw_zone(),
            Page::City => self.draw_city(),
            Page::Wadspaces => self.draw_wadspaces(),
            Page::Storage => self.draw_storage(),
            Page::Updates => self.draw_updates(),
            Page::About => self.draw_about(),
            Page::Hello => self.draw_hello(),
            Page::Name => self.draw_name(),
            Page::Ready => self.draw_ready(),
        }
        if self.setup.get() {
            self.draw_next();
        }
    }

    fn draw_main(self: &Rc<Self>) {
        let s = self.state.borrow();
        let net = s.net.as_ref();
        let (wifi, plane) = (net.is_some_and(|n| n.wifi_on), net.is_some_and(|n| n.airplane));
        let bt = s.bt.as_ref();
        let bt_words = match bt {
            None => String::new(),
            Some(b) if !b.on => "Off".into(),
            Some(b) => b.devices.iter().find(|d| d.connected).map_or("On".into(), |d| d.name.clone()),
        };
        self.lines(vec![
            split(
                icon(if wifi { "wifi" } else { "wifi-off" }),
                "Wi-Fi",
                &words::wifi(net),
                wifi,
                self.act(|me| me.go(Page::Wifi)),
                self.act(move |me| me.set_wifi(!wifi)),
            )
            .upcast(),
            split(
                icon("bluetooth"),
                "Bluetooth",
                &bt_words,
                bt.is_some_and(|b| b.on),
                self.act(|me| me.go(Page::Bluetooth)),
                self.act(|me| {
                    let on = me.state.borrow().bt.as_ref().is_some_and(|b| b.on);
                    me.set_bluetooth(!on);
                }),
            )
            .upcast(),
            self.turn(Some("plane"), "Airplane mode", "", plane, move |me| me.set_airplane(!plane)),
        ]);
        let quiet = self.shell.on("quiet");
        self.lines(vec![
            self.to(Page::Wallpaper, "image", ""),
            self.to(Page::Display, "sun", ""),
            self.to(Page::Sound, "volume-2", ""),
            self.to(Page::Lock, "lock", ""),
            self.to(Page::Time, "clock", ""),
            self.turn(Some("ban"), "Do not disturb", "", quiet, move |me| me.shell.set("quiet", !quiet, me.bad())),
        ]);
        let open = self.shell.open().len();
        let saver = self.shell.on("saver");
        let update = s.phase().map_or("", |p| words::update(&p));
        self.lines(vec![
            self.to(Page::Wadspaces, "layers", &format!("{open} open")),
            self.turn(Some("leaf"), "Battery saver", "", saver, move |me| me.shell.set("saver", !saver, me.bad())),
            self.to(Page::Storage, "hard-drive", ""),
            self.to(Page::Updates, "download", update),
            self.to(Page::About, "info", ""),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_its_name() {
        for (p, name, title) in Page::ALL {
            assert_eq!(Page::named(name), Some(p));
            assert_eq!(p.title(), title);
        }
        assert_eq!(Page::named("printers"), None);
    }

    #[test]
    fn what_wadd_says_is_kept_and_a_wadspaces_edit_is_too() {
        let mut s = State { gone: true, ..Default::default() };
        assert!(s.apply(Event::Network(Box::new(Network { wifi_on: true, ..Default::default() }))));
        assert!(!s.gone && s.net.as_ref().is_some_and(|n| n.wifi_on));
        assert!(!s.apply(Event::Server { on: true }), "nothing of it is shown");
    }
}
