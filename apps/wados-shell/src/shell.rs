//! The shell's verbs, for every surface (the spike's `shell/controller.ts`
//! `getShell()`): what wadd knows ([`Store`]), asking it for things
//! ([`Link`]), the windows ([`Placer`]), the page (launcher or desktop), toasts,
//! the machine's session (is it the machine's own, locking, power), and
//! `wadsctl` commands of each module's own.
//!
//! Surfaces hold an `Rc<Shell>` and use only what's here; a module that
//! needs more adds a verb of its own on top of these.

use std::cell::{Cell, OnceCell, RefCell};
use std::ops::Deref;
use std::rc::{Rc, Weak};

use gtk::{gdk, glib, prelude::*};
use wad_model::edit::Op;
use wad_model::{Opens, SessionDisplay};
use wad_proto::{Event, Level, OpResult};

use crate::builder::Builder;
use crate::desk::Desk;
use crate::machine::{Machine, Page};
use crate::placer::Placer;
use crate::session::{Power, Session};
use crate::store::Store;
use crate::wadd::Link;

type CtlHandler = Box<dyn Fn(&[&str]) -> String>;

/// The primary display, as it is now: it derefs to its monitor, so
/// `&shell.primary` is always the current one (monitors.rs changes it when
/// the displays do). Each one it's been is kept (a few bytes a change), so
/// a reference taken before a change stays good.
pub struct Primary(Cell<&'static gdk::Monitor>);

impl Deref for Primary {
    type Target = gdk::Monitor;
    fn deref(&self) -> &gdk::Monitor {
        self.0.get()
    }
}

/// The other displays, as they are now (as [`Primary`]).
pub struct Others(Cell<&'static Vec<gdk::Monitor>>);

impl Deref for Others {
    type Target = Vec<gdk::Monitor>;
    fn deref(&self) -> &Vec<gdk::Monitor> {
        self.0.get()
    }
}

pub struct Shell {
    pub app: gtk::Application,
    pub store: Rc<Store>,
    pub link: Rc<Link>,
    focus_ui: RefCell<Weak<crate::overlays::focus::FocusUi>>,
    pub placer: Rc<Placer>,
    /// Where you can be: the desktop and the wadspaces on the screen (stops.rs).
    pub stops: crate::stops::Stops,
    pub primary: Primary,
    pub others: Others,
    /// The person's settings, the displays' layouts, night light (desk.rs).
    pub desk: Rc<Desk>,
    monitors_subs: RefCell<Vec<Rc<dyn Fn()>>>,
    machine: OnceCell<Weak<Machine>>,
    builder: OnceCell<Weak<Builder>>,
    session: OnceCell<Weak<Session>>,
    ctl: RefCell<Vec<(String, CtlHandler)>>,
}

impl Shell {
    pub fn new(
        app: &gtk::Application,
        store: Rc<Store>,
        link: Rc<Link>,
        placer: Rc<Placer>,
        primary: gdk::Monitor,
        others: Vec<gdk::Monitor>,
        desk: Rc<Desk>,
    ) -> Rc<Self> {
        crate::surface::set_primary(&primary);
        let me = Rc::new(Self {
            app: app.clone(),
            store,
            link,
            focus_ui: RefCell::default(),
            placer,
            stops: crate::stops::Stops::load(),
            primary: Primary(Cell::new(Box::leak(Box::new(primary)))),
            others: Others(Cell::new(Box::leak(Box::new(others)))),
            desk,
            monitors_subs: RefCell::default(),
            machine: OnceCell::new(),
            builder: OnceCell::new(),
            session: OnceCell::new(),
            ctl: RefCell::default(),
        });
        me.follow_stops();
        me
    }

    pub(crate) fn set_machine(&self, m: &Rc<Machine>) {
        let _ = self.machine.set(Rc::downgrade(m));
    }

    pub(crate) fn set_builder(&self, b: &Rc<Builder>) {
        let _ = self.builder.set(Rc::downgrade(b));
    }

    pub(crate) fn set_session(&self, s: &Rc<Session>) {
        let _ = self.session.set(Rc::downgrade(s));
    }

    /// The Builder (its window may be closed).
    pub fn builder(&self) -> Option<Rc<Builder>> {
        self.builder.get().and_then(Weak::upgrade)
    }

    fn machine(&self) -> Option<Rc<Machine>> {
        self.machine.get().and_then(Weak::upgrade)
    }

    // ------------------------------------------------------------ the page

    pub fn page(&self) -> Page {
        self.machine().map(|m| m.page()).unwrap_or(Page::Desktop)
    }

    /// The launcher up over the desktop, or gone.
    pub fn go(&self, page: Page) {
        if let Some(m) = self.machine() {
            m.go(page);
        }
    }

    /// A flyout or menu that had the keys closed: on the desktop page with
    /// no window in front, the desktop has them back (labwc gives them to
    /// the topmost window, or no one). A moment later, so a window the
    /// close's click picked shows as in front first.
    pub fn keys_back(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
            let Some(me) = me.upgrade() else { return };
            let in_front = me.placer.windows().iter().any(|t| t.activated && !t.minimized);
            if me.page() == Page::Desktop
                && !in_front
                && let Some(m) = me.machine()
            {
                m.desktop_keys();
            }
        });
    }

    // ------------------------------------------------------------ the displays

    /// The displays changed (monitors.rs): the primary's surfaces move to
    /// `primary` (surface.rs), then everyone who asked hears it.
    pub fn set_monitors(self: &Rc<Self>, primary: gdk::Monitor, others: Vec<gdk::Monitor>) {
        let was = self.displays();
        let on_primary: Vec<String> = self
            .store
            .running()
            .into_iter()
            .map(|w| w.id)
            .filter(|id| {
                self.store.display(id) == Some(SessionDisplay::Screen)
                    && self.placer.output_of(id) == crate::monitors::connector(&self.primary)
            })
            .collect();
        let old_primary = crate::monitors::connector(&self.primary);
        crate::surface::set_primary(&primary);
        self.placer.set_primary(&primary.connector().map(|c| c.to_string()).unwrap_or_default());
        self.primary.0.set(Box::leak(Box::new(primary)));
        self.others.0.set(Box::leak(Box::new(others)));
        // Its windows go one per display (a wadspace on the screen spans them all).
        self.placer.set_displays(self.displays().into_iter().map(|d| d.connector).collect());
        let subs = self.monitors_subs.borrow().clone();
        for f in subs {
            f();
        }
        // wadd hears how many displays there are: a wadspace opened on the
        // screen draws one window per display.
        self.link.register_screen();
        let (gone, came) = crate::monitors::changes(&was, &self.displays());
        for d in gone {
            let mut spaces = self.placer.take_output(&d.connector);
            if d.connector == old_primary {
                spaces.extend(on_primary.iter().cloned());
            }
            self.unplugged(&d, &spaces);
        }
        for d in came {
            self.say_display(&format!("{} is connected", d.name), "Drag a window onto it, or open a wadspace on it.");
        }
    }

    /// What was on a display that's gone: full-screen wadspaces go to the
    /// background and keep running (a focus stays, on the primary now).
    fn unplugged(self: &Rc<Self>, d: &crate::monitors::Display, spaces: &[String]) {
        let focus = self.store.focus().map(|f| f.ws);
        let mut names = vec![];
        for id in spaces {
            if focus.as_deref() == Some(id) {
                self.placer.run_changed(id);
                continue;
            }
            names.push(self.store.wadspace(id).map_or_else(|| id.clone(), |w| w.name));
            self.open(id, SessionDisplay::Background);
        }
        self.say_display(&format!("{} unplugged", d.name), &crate::monitors::unplugged_body(&names));
    }

    fn say_display(&self, title: &str, body: &str) {
        self.store.apply(Event::Notice {
            level: Level::Info,
            title: title.to_string(),
            undo: None,
            body: Some(body.to_string()),
            icon: Some("monitor".into()),
            action: None,
            toast: true,
        });
    }

    /// `f` each time the displays change (a new primary, one plugged in or
    /// out, a size or scale).
    pub fn on_monitors(&self, f: impl Fn() + 'static) {
        self.monitors_subs.borrow_mut().push(Rc::new(f));
    }

    /// The primary display's size, in logical pixels.
    pub fn size(&self) -> (i32, i32) {
        let g = self.primary.geometry();
        (g.width(), g.height())
    }

    // ------------------------------------------------------------ wadspaces

    /// Opens it (full screen, in a window, or in the background), building
    /// it first if it has to be; one that's running is shown that way.
    /// On the screen, those it shares it with open too (a layout: stops.rs).
    pub fn open(self: &Rc<Self>, id: &str, display: SessionDisplay) {
        let others = if display == SessionDisplay::Screen { self.others_to_open(id) } else { vec![] };
        self.open_drawing(id, display, None);
        for x in others {
            self.open_drawing(&x, display, None);
        }
    }

    /// Opens it in a window drawing `windows` windows (Open in window with 2
    /// displays), building it first if it has to be.
    pub fn open_in_windows(self: &Rc<Self>, id: &str, windows: u32) {
        self.open_drawing(id, SessionDisplay::Window, Some(windows));
    }

    fn open_drawing(self: &Rc<Self>, id: &str, display: SessionDisplay, windows: Option<u32>) {
        let (me, ws) = (Rc::downgrade(self), id.to_string());
        self.once_built(id, move || {
            if let Some(me) = me.upgrade() {
                me.open_built(&ws, display, windows);
            }
        });
    }

    fn open_built(self: &Rc<Self>, id: &str, display: SessionDisplay, windows: Option<u32>) {
        let (me, id) = (self.clone(), id.to_string());
        // One that's running, with the screen to go to: at once.
        let running = matches!(self.store.display(&id), Some(SessionDisplay::Screen | SessionDisplay::Background));
        if display == SessionDisplay::Screen && running && !self.placer.windows_of(&id).is_empty() {
            return self.visit(&id);
        }
        let again = id.clone();
        let placed = move |_| me.placer.run_changed(&again);
        match windows {
            Some(n) => self.link.open_windows(&id, display, n, placed),
            None => self.link.open(&id, display, placed),
        }
    }

    /// `then` now, or once it's built, if it has to be first.
    fn once_built(self: &Rc<Self>, id: &str, then: impl Fn() + 'static) {
        if !self.store.build(id).is_some_and(|b| b.state.needs_build() && b.image.is_none()) {
            return then();
        }
        self.toast(Level::Info, "Building it first: it opens when it's built", None);
        let (me, id) = (Rc::downgrade(self), id.to_string());
        self.link.build(&id.clone(), move |_| {
            let Some(shell) = me.upgrade() else { return };
            let built = |s: &Store, id: &str| s.build(id).is_some_and(|b| b.image.is_some() && b.job.is_none());
            // A quick one is done before wadd's answer is read.
            if built(&shell.store, &id) {
                return then();
            }
            let done = std::cell::Cell::new(false);
            shell.store.watch(move |c| {
                if done.get() {
                    return;
                }
                let (Some(me), crate::store::Change::Build(b)) = (me.upgrade(), c) else { return };
                if *b == id && built(&me.store, &id) {
                    done.set(true);
                    then();
                }
            });
        });
    }

    /// Its group, in the desktop's order: the desktop's loose wadspaces (work
    /// before gaming), or its tag folder's. Another machine's is alone.
    pub fn group_of(&self, id: &str) -> Vec<String> {
        let Some(x) = self.store.wadspace(id) else { return vec![] };
        let mut spaces = self.store.live();
        if !spaces.iter().any(|y| y.id == x.id) {
            return vec![x.id];
        }
        spaces.sort_by_key(|y| y.category_or_default() == wad_model::Category::Gaming);
        let tags = self.store.library().tags.clone();
        let tag = wad_model::tags::tag_of(&tags, &x).to_string();
        spaces.into_iter().filter(|y| wad_model::tags::tag_of(&tags, y) == tag).map(|y| y.id).collect()
    }

    /// Opened in the Builder with the rest of its group, it selected (its
    /// menu's Edit).
    pub fn edit(&self, id: &str) {
        if let Some(b) = self.builder() {
            b.open_group(&self.group_of(id), id);
        }
    }

    /// A new wadspace: empty glass on the desktop, in the Builder, its title ready to type.
    pub fn new_wadspace(&self) {
        if let Some(b) = self.builder() {
            b.new_wadspace();
        }
    }

    /// Brings a running wadspace up: its window to the front, or the screen to it.
    pub fn show(self: &Rc<Self>, id: &str) {
        match self.store.display(id) {
            Some(SessionDisplay::Screen | SessionDisplay::Background) => self.visit(id),
            Some(_) => self.placer.raise(id),
            None => self.launch(id),
        }
    }

    /// Opened, nobody saying how: brought up if it's running, else as it's
    /// set to (the Builder's "How it opens").
    pub fn launch(self: &Rc<Self>, id: &str) {
        if self.store.display(id).is_some() {
            return self.show(id);
        }
        match self.store.wadspace(id).map(|x| x.opens).unwrap_or_default() {
            Opens::Screen => self.open(id, SessionDisplay::Screen),
            Opens::Window => self.open(id, SessionDisplay::Window),
            Opens::Focus { minutes } => {
                let (me, ws) = (Rc::downgrade(self), id.to_string());
                self.once_built(id, move || {
                    if let Some(me) = me.upgrade() {
                        me.focus_ui(|f| f.start(&ws, minutes));
                    }
                });
            }
        }
    }

    /// The launcher, over the desktop (out of the wadspace you're in, which keeps running).
    pub fn launcher(self: &Rc<Self>) {
        self.desktop();
        self.go(Page::Launcher);
    }

    /// Each in a window on the desktop (what they shared is over).
    pub fn into_windows(self: &Rc<Self>, ids: &[String]) {
        self.desktop_with(ids);
        for id in ids {
            self.open(id, SessionDisplay::Window);
        }
    }

    pub fn stop(&self, id: &str) {
        self.link.stop(id);
    }

    /// How many windows its desktop draws now (none: it isn't running).
    pub fn windows_drawn(&self, id: &str) -> Option<u32> {
        self.store.display(id)?;
        self.store.run(id).and_then(|r| r.windows)
    }

    /// Add a display (or take one away): its desktop draws `windows` windows,
    /// in a window (or hidden, if it is). One running starts again with them.
    pub fn set_windows(self: &Rc<Self>, id: &str, windows: u32) {
        let display = match self.store.display(id) {
            Some(SessionDisplay::Background) => SessionDisplay::Background,
            _ => SessionDisplay::Window,
        };
        let (me, again) = (self.clone(), id.to_string());
        self.link.open_windows(id, display, windows, move |_| me.placer.run_changed(&again));
    }

    pub fn build(&self, id: &str) {
        self.link.build(id, |_| {});
    }

    /// One edit; `done` with what it did (a refusal is toasted).
    pub fn op(&self, op: Op, done: impl FnOnce(OpResult) + 'static) {
        self.link.op(op, done);
    }

    pub fn undo(&self, id: &str) {
        self.link.undo(id);
    }

    // ------------------------------------------------------------ the session

    /// This is the machine's own session (`WADOS_SESSION=machine`, as
    /// greetd starts it), not a test or a window on a laptop: only then do
    /// Restart, Power off and the brightness keys reach the machine.
    /// The displays, the primary first: display 1, 2, …
    pub fn displays(&self) -> Vec<crate::monitors::Display> {
        crate::monitors::numbered(&self.primary, &self.others)
    }

    /// `id` full screen on this display.
    pub fn open_on(self: &Rc<Self>, id: &str, connector: &str) {
        let primary = crate::monitors::connector(&self.primary);
        self.placer.set_output(id, (connector != primary).then_some(connector));
        self.open(id, SessionDisplay::Screen);
        self.placer.run_changed(id);
    }

    pub fn set_focus_ui(&self, f: &Rc<crate::overlays::focus::FocusUi>) {
        *self.focus_ui.borrow_mut() = Rc::downgrade(f);
    }

    /// Focus's dialogs (overlays' own: the launcher and the bar reach them here).
    pub fn focus_ui(&self, f: impl FnOnce(&crate::overlays::focus::FocusUi)) {
        if let Some(u) = self.focus_ui.borrow().upgrade() {
            f(&u);
        }
    }

    pub fn is_machine(&self) -> bool {
        crate::session::is_machine()
    }

    /// A power item (the start menu's: Lock, Restart, Power off): done, or
    /// toasted why not.
    pub fn power(&self, p: Power) {
        let r = self.session.get().and_then(Weak::upgrade).map(|s| s.power(p));
        if let Some(Err(e)) = r {
            self.toast(Level::Warn, &e, None);
        }
    }

    /// The volume, mute or output (the tray's sound flyout).
    pub fn sound(&self, v: crate::session::media::Vol) {
        if let Some(s) = self.session.get().and_then(Weak::upgrade) {
            s.sound(v);
        }
    }

    /// The screen's brightness to `frac` of its brightest (the tray's slider).
    pub fn set_brightness(&self, frac: f64) -> Result<(), String> {
        self.session.get().and_then(Weak::upgrade).ok_or("no session yet")?.set_brightness(frac)
    }

    // ------------------------------------------------------------ toasts

    /// Something to tell the person (the toasts show it, as wadd's notices).
    pub fn toast(&self, level: Level, title: &str, undo: Option<String>) {
        self.store.apply(Event::notice(level, title, undo));
    }

    // ------------------------------------------------------------ wadsctl

    /// `wadsctl <word> …` comes to `f` (with what follows the word).
    pub fn on_ctl(&self, word: &str, f: impl Fn(&[&str]) -> String + 'static) {
        self.ctl.borrow_mut().push((word.to_string(), Box::new(f)));
    }

    /// As [`Self::on_ctl`], in place of what had `word` (a display's desktop
    /// made again, when it's plugged in again).
    pub fn set_ctl(&self, word: &str, f: impl Fn(&[&str]) -> String + 'static) {
        self.ctl.borrow_mut().retain(|(w, _)| w != word);
        self.on_ctl(word, f);
    }

    /// A module's own command, if `words` is one.
    pub fn ctl(&self, words: &[&str]) -> Option<String> {
        let (first, rest) = words.split_first()?;
        let handlers = self.ctl.borrow();
        handlers.iter().find(|(w, _)| w == first).map(|(_, f)| f(rest))
    }
}
