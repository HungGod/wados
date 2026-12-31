//! A space's switcher: its home screen and its open apps as cards, under a
//! bar of the open spaces. The arrow at the bar's end puts it out of the way,
//! and it stays so. A finger pulled down is quick settings', as everywhere.
//! One that stays on a wadspace in the bar chooses it, to be closed: a tap
//! chooses more of them. What's under the bar goes dark then, and where Home
//! was, which can't be closed, is the bin.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::Icon;

use crate::drag::drag;
use crate::look::{self, col, home_tile, label, plain, row, space_tile};
use crate::phone::{App, Phone, Space};
use crate::stage::{Going, MS, Pos, Stage, moves};

const BAR: f64 = 122.0;
/// Before the bar's first, how wide each is, and the room between them.
const EDGE: i32 = 10;
const ITEM: i32 = 68;
const GAP: i32 = 2;
/// How long the cards take to come.
const IN: f64 = 380.0;
/// How long Home takes to fade from behind an app then.
const FADE: f64 = 130.0;
/// What part of the switcher a finger began on.
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    /// The bar, or where the arrow is without it: buttons, and the bar goes along by itself.
    Bar,
    Cards,
    /// Clear all's.
    Foot,
}

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Nothing,
    Shade,
    Along,
    Throw,
}

pub struct Switcher {
    pub stage: Stage,
    labs: Stage,
    /// The bar of open spaces, what it's on, and Clear all.
    bar: gtk::Box,
    top: gtk::Box,
    foot: gtk::Box,
    /// Puts the bar out of the way, and back.
    arrow: gtk::Button,
    arrows: (Icon, Icon),
    /// The wadspaces chosen to be closed, while they're being chosen; what's
    /// dark then, and the bin's place at the bar's beginning.
    chosen: RefCell<Option<Vec<String>>>,
    dark: gtk::Box,
    close: gtk::Box,
    /// What it's drawn from: drawn again only when that's something else.
    drawn: RefCell<String>,
    /// How often the library was another one.
    rev: Cell<u32>,
    on: Cell<bool>,
    /// How far the bar is out of the way: 0 it's there, 1 it's gone.
    up: Cell<f64>,
    pos: Cell<f64>,
    going: Going,
    lab: RefCell<Vec<gtk::Widget>>,
    busy: Cell<bool>,
}

impl Switcher {
    pub fn new(me: &Weak<Phone>) -> Self {
        let (bar, foot, close, dark) = (row(GAP, ""), row(0, ""), row(0, ""), row(0, "scrim"));
        let s = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&bar)
            .build();
        s.set_hexpand(true);
        bar.set_halign(gtk::Align::Start);
        bar.set_margin_start(EDGE);
        let top = row(0, "bar");
        top.set_valign(gtk::Align::Start);
        top.set_size_request(-1, BAR as i32);
        s.set_margin_top(34);
        s.set_margin_bottom(6);
        // The arrow's room.
        s.set_margin_end(58);
        close.set_margin_top(34);
        close.set_margin_bottom(6);
        close.set_margin_start(EDGE);
        // Its name would have it as wide as it can be.
        close.set_hexpand(false);
        close.set_visible(false);
        top.append(&close);
        top.append(&s);
        let stage = Stage::new();
        let labs = Stage::new();
        labs.set_can_target(false);
        // What takes the fingers that are on none of the rest.
        let floor = gtk::Box::builder().build();
        stage.add(&floor, Pos::FULL);
        stage.add(&labs, Pos::FULL);
        foot.set_halign(gtk::Align::Center);
        foot.set_valign(gtk::Align::End);
        foot.set_margin_bottom(42);
        stage.add(&foot, Pos::FULL);
        // A tap on the dark is a way out of choosing.
        let m = me.clone();
        let tap = gtk::GestureClick::new();
        tap.connect_released(move |_, _, _, _| {
            if let Some(me) = m.upgrade() {
                me.unchoose();
            }
        });
        dark.add_controller(tap);
        stage.add(&dark, Pos::GONE);
        stage.add(&top, Pos::FULL);
        let arrows = (Icon::new("chevron-up", 20), Icon::new("chevron-down", 20));
        let face = gtk::Overlay::builder().child(&arrows.0).css_classes(["round", "small", "glass"]).build();
        face.add_overlay(&arrows.1);
        let m = me.clone();
        let arrow = plain(&face, "Hide or show the open wadspaces", move |_| {
            if let Some(me) = m.upgrade() {
                let up = !me.store.saved(|s| s.bar_up);
                me.store.save(|s| s.bar_up = up);
                me.settle(me.bar_up());
            }
        });
        arrow.set_halign(gtk::Align::End);
        arrow.set_valign(gtk::Align::Start);
        arrow.set_margin_top(44);
        arrow.set_margin_end(12);
        stage.add(&arrow, Pos::FULL);
        Self::gestures(me, &stage);
        Self {
            stage,
            labs,
            bar,
            top,
            foot,
            arrow,
            arrows,
            chosen: RefCell::default(),
            dark,
            close,
            drawn: RefCell::default(),
            rev: Cell::new(0),
            on: Cell::new(false),
            up: Cell::new(0.0),
            pos: Cell::new(0.0),
            going: Going::default(),
            lab: RefCell::default(),
            busy: Cell::new(false),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    /// What it's drawn from is another library now.
    pub fn stale(&self) {
        self.rev.set(self.rev.get().wrapping_add(1));
    }

    fn gestures(me: &Weak<Phone>, stage: &Stage) {
        let pull: Rc<Cell<Option<Pull>>> = Rc::default();
        let zone = Rc::new(Cell::new(Zone::Cards));
        let (m, p, z) = (me.clone(), pull.clone(), zone.clone());
        let start = move |_: f64, y: f64| {
            let Some(me) = m.upgrade() else { return false };
            p.set(None);
            let bar = if me.ov.up.get() < 0.5 { BAR } else { 92.0 };
            z.set(if y < bar {
                Zone::Bar
            } else if y > me.size().1 - 92.0 {
                Zone::Foot
            } else {
                Zone::Cards
            });
            !me.ov.busy.get() && !me.ov.choosing()
        };
        let (m, p, z) = (me.clone(), pull.clone(), zone.clone());
        let mv = move |d: &crate::drag::Drag| {
            // One that was held on the bar chooses there, and pulls nothing.
            let Some(me) = m.upgrade().filter(|me| me.ov.is_on() && !me.ov.choosing()) else { return false };
            let t = me.at();
            if p.get().is_none() {
                if d.dx.hypot(d.dy) < 9.0 {
                    return false;
                }
                let down = d.dy.abs() > d.dx.abs();
                p.set(Some(match (down, z.get()) {
                    (true, _) if d.dy > 0.0 => Pull::Shade,
                    (_, Zone::Bar) => Pull::Nothing,
                    (true, _) => Pull::Throw,
                    (false, _) => Pull::Along,
                }));
            }
            match p.get() {
                Some(Pull::Shade) => me.shade.pull(&me, d.dy),
                Some(Pull::Along) => {
                    let (at, n) = (me.ov.pos.get(), t.apps.borrow().len() as f64);
                    let end = (at == 0.0 && d.dx > 0.0) || (at == n && d.dx < 0.0);
                    me.track(&t, if end { d.dx * 0.3 } else { d.dx }, 0.0, false);
                }
                Some(Pull::Throw) => me.track(&t, 0.0, d.dy.min(0.0), false),
                // The bar is dragged along: its own.
                _ => return false,
            }
            true
        };
        let m = me.clone();
        let end = move |d: &crate::drag::Drag, whole: bool| {
            let Some(me) = m.upgrade().filter(|me| me.ov.is_on()) else { return };
            let t = me.at();
            match pull.get() {
                None if whole && zone.get() == Zone::Cards && !me.ov.choosing() => me.tap_cards(&t, d.x, d.y),
                Some(Pull::Shade) => me.shade.let_go(&me, d.dy > 70.0 || d.vy > 0.3),
                // The home screen can be nudged, but not thrown away.
                Some(Pull::Throw) if me.ov.pos.get() > 0.0 && (d.dy < -120.0 || d.vy < -0.6) => me.throw(&t),
                Some(Pull::Throw) => me.track(&t, 0.0, 0.0, true),
                Some(Pull::Along) => {
                    let step = me.ov.cards(me.size()).2;
                    let by = if d.dx.abs() > step * 0.5 {
                        (-d.dx / step).round()
                    } else if d.dx < -50.0 || d.vx < -0.35 {
                        1.0
                    } else if d.dx > 50.0 || d.vx > 0.35 {
                        -1.0
                    } else {
                        0.0
                    };
                    let n = t.apps.borrow().len() as f64;
                    me.ov.pos.set((me.ov.pos.get() + by).clamp(0.0, n));
                    me.track(&t, 0.0, 0.0, true);
                }
                _ => {}
            }
        };
        drag(stage, gtk::PropagationPhase::Capture, start, mv, end);
    }

    /// The cards' top, their size, and how far apart they are.
    fn cards(&self, (w, h): (f64, f64)) -> (f64, f64, f64) {
        let u = self.up.get();
        let k = mix(((h - 278.0) / h).clamp(0.4, 0.66), ((h - 202.0) / h).clamp(0.4, 0.75), u);
        (mix(178.0, 102.0, u), k, w * k + 18.0)
    }

    /// Wadspaces are being chosen, to be closed.
    pub fn choosing(&self) -> bool {
        self.chosen.borrow().is_some()
    }

    fn paint(&self) {
        let up = self.up.get();
        let seen = |o: f64| Pos::FULL.fade(o.clamp(0.0, 1.0)).on(o > 0.01);
        self.stage.set(&self.top, Pos { y: -BAR * up, ..seen(1.0 - up * 0.6) }.on(up < 1.0));
        self.arrows.0.set_visible(up < 0.5);
        self.arrows.1.set_visible(up >= 0.5);
        self.arrow.set_visible(!self.choosing());
        self.stage.set(&self.foot, seen(if self.choosing() { 0.0 } else { 1.0 }));
        self.stage.set(&self.dark, if self.choosing() { Pos::FULL } else { Pos::GONE });
    }
}

fn mix(a: f64, b: f64, f: f64) -> f64 {
    a + (b - a) * f
}

impl Phone {
    /// Whether the bar is out of the way, as it was left.
    fn bar_up(&self) -> f64 {
        if self.store.saved(|s| s.bar_up) { 1.0 } else { 0.0 }
    }

    /// The cards of the switcher where they are, a finger having pulled them.
    pub fn track_cards(&self, t: &Rc<Space>, x: f64, y: f64, anim: bool) {
        let ov = &self.ov;
        let (w, h) = self.size();
        let (top, k, step) = ov.cards((w, h));
        let at = ov.pos.get();
        let labs = ov.lab.borrow();
        let apps = t.apps.borrow();
        let all = std::iter::once(&t.home).chain(apps.iter().map(|a| a.card.upcast_ref()));
        for (i, c) in all.enumerate() {
            let o = i as f64 - at;
            let v = if i as f64 != at.round() {
                0.0
            } else if i == 0 {
                y * 0.16
            } else {
                y
            };
            let on = o.abs() < 2.6;
            let pos = Pos::at(o * step + x, top - (h - h * k) / 2.0 + v, k, 24.0).on(on);
            t.stage.go(c, pos, anim);
            if let Some(l) = labs.get(i) {
                let o2 = if i > 0 && v < 0.0 { (1.0 + v / 200.0).clamp(0.0, 1.0) } else { 1.0 };
                ov.labs.go(l, Pos { o: o2, ..Pos::at(o * step + x, top - 38.0 + v, 1.0, 0.0) }.on(on), anim);
            }
        }
        ov.paint();
    }

    /// A space's switcher comes, over what it was showing.
    pub fn show_ov(&self, t: &Rc<Space>) {
        self.put_away();
        self.keys_down();
        let ov = &self.ov;
        ov.on.set(true);
        ov.pos.set(t.cur.get() as f64);
        ov.up.set(self.bar_up());
        let cards: Vec<gtk::Widget> = std::iter::once(t.home.clone().upcast())
            .chain(t.apps.borrow().iter().map(|a| a.card.clone().upcast()))
            .collect();
        let was: Vec<_> = cards.iter().map(|c| t.stage.pos(c)).collect();
        // Everything at its place, and then the cards go there from where the finger has them.
        self.ov_draw();
        let mid = t.cur.get();
        for (i, (c, was)) in cards.iter().zip(was).enumerate() {
            let Some(to) = t.stage.pos(c).filter(|p| p.on) else { continue };
            let side = if i < mid { -60.0 } else { 60.0 };
            let away = Pos { x: to.x + side, o: 0.0, ..to };
            match was.filter(|p| p.on) {
                // Home is behind the app: it fades there, and comes back beside it.
                Some(p) if i == 0 && mid > 0 && moves(&t.stage) => {
                    t.stage.set(c, p);
                    t.stage.drift(c, p.fade(0.0), FADE);
                    let (me, t) = (self.weak(), t.clone());
                    glib::timeout_add_local_once(Duration::from_millis(FADE as u64 + 20), move || {
                        let on = me.upgrade().is_some_and(|me| me.ov.is_on() && Rc::ptr_eq(&t, &me.at()));
                        // Unless a finger has put it somewhere since.
                        if on && t.stage.pos(&t.home).is_some_and(|p| p.o < 0.01 && p.x == 0.0) {
                            t.stage.set(&t.home, away);
                            t.stage.drift(&t.home, to, IN - FADE);
                        }
                    });
                }
                Some(p) => {
                    t.stage.set(c, p);
                    t.stage.drift(c, to, IN);
                }
                // One that wasn't seen comes in from its side.
                None => {
                    t.stage.set(c, away);
                    t.stage.drift(c, to, IN);
                }
            }
        }
        self.root.set(&ov.stage, Pos { y: -16.0, o: 0.0, ..Pos::FULL });
        self.root.follow(&ov.stage, Pos::FULL, IN);
        t.stage.drift(&t.back, Pos { dim: 1.0, ..Pos::FULL }, IN);
        self.changed();
    }

    /// The switcher goes; what's on the screen stays where it is, for what comes next. The space it was for.
    pub fn ov_off(&self) -> Option<Rc<Space>> {
        if !self.ov.on.replace(false) {
            return None;
        }
        self.ov.going.stop();
        self.ov.chosen.take();
        self.root.glide(&self.ov.stage, Pos { y: -30.0, o: 0.0, ..Pos::GONE }, 220.0);
        Some(self.at())
    }

    pub fn close_ov(&self) {
        if let Some(t) = self.ov_off() {
            self.track(&t, 0.0, 0.0, true);
        }
        self.changed();
    }

    /// The bar goes there: 0 it's there, 1 out of the way.
    fn settle(&self, to: f64) {
        let (a, from) = (self.weak(), self.ov.up.get());
        let step = move |up: f64| {
            if let Some(me) = a.upgrade().filter(|me| me.ov.is_on()) {
                me.ov.up.set(up);
                me.track(&me.at(), 0.0, 0.0, false);
            }
        };
        self.ov.going.run(&self.root, (from, to), MS, step, || {});
        self.changed();
    }

    /// A wadspace is chosen, or isn't any more: to be closed, with the others that are.
    fn choose(&self, id: &str) {
        {
            let mut chosen = self.ov.chosen.borrow_mut();
            let l = chosen.get_or_insert_default();
            match l.iter().position(|c| c == id) {
                Some(i) => drop(l.remove(i)),
                None => l.push(id.to_owned()),
            }
            // The last one put back is the way out, too.
            if l.is_empty() {
                chosen.take();
            }
        }
        self.ov_draw();
        self.changed();
    }

    /// Out of choosing, with nothing closed. Whether they were being chosen.
    pub fn unchoose(&self) -> bool {
        let was = self.ov.chosen.take().is_some();
        if was {
            self.ov_draw();
            self.changed();
        }
        was
    }

    /// The chosen wadspaces close. The switcher stays while there's one left.
    fn close_chosen(self: &Rc<Self>) {
        let open: Vec<String> = self.spaces().iter().filter_map(|s| s.id().map(str::to_owned)).collect();
        let gone = self.ov.chosen.take().unwrap_or_default();
        let here = self.at().id().is_some_and(|id| gone.iter().any(|g| g == id));
        let left = open.iter().any(|id| !gone.contains(id));
        if here && left {
            self.turn_to(&self.home);
        }
        self.stop_spaces(&gone);
        if left {
            self.ov_draw();
            self.changed();
        } else {
            self.go_home();
        }
    }

    /// A tap on a card opens it; one beside them goes back to the space's home screen.
    fn tap_cards(&self, t: &Rc<Space>, x: f64, y: f64) {
        let (w, _) = self.size();
        let (top, k, step) = self.ov.cards(self.size());
        let o = ((x - w / 2.0) / step).round();
        let i = self.ov.pos.get() + o;
        let on = (x - w / 2.0 - o * step).abs() < w * k / 2.0 && y > top - 40.0;
        let there = i >= 0.0 && i <= t.apps.borrow().len() as f64;
        self.go_inner(t, if on && there { i as usize } else { 0 });
    }

    /// The card in the middle flies off the top, and its app closes.
    fn throw(&self, t: &Rc<Space>) {
        let (_, h) = self.size();
        let i = self.ov.pos.get().round() as usize;
        let Some(a) = i.checked_sub(1).and_then(|i| t.apps.borrow().get(i).cloned()) else { return };
        self.track(t, 0.0, -h, true);
        self.after_throw(t, vec![a]);
    }

    /// Every app of a space's closes.
    fn clear_all(&self, t: &Rc<Space>) {
        let (_, h) = self.size();
        let all: Vec<Rc<App>> = t.apps.borrow().clone();
        for a in &all {
            if let Some(p) = t.stage.pos(&a.card) {
                t.stage.glide(&a.card, Pos { y: -h, o: 0.0, ..p }, MS);
            }
        }
        for l in self.ov.lab.borrow().iter().skip(1) {
            if let Some(p) = self.ov.labs.pos(l) {
                self.ov.labs.glide(l, p.fade(0.0), 200.0);
            }
        }
        self.after_throw(t, all);
    }

    fn after_throw(&self, t: &Rc<Space>, gone: Vec<Rc<App>>) {
        self.ov.busy.set(true);
        let (me, t) = (self.weak(), t.clone());
        glib::timeout_add_local_once(Duration::from_millis(230), move || {
            let Some(me) = me.upgrade() else { return };
            me.ov.busy.set(false);
            let all = gone.len() > 1 || t.apps.borrow().len() == gone.len();
            for a in &gone {
                me.close_app(&t, a);
            }
            if me.ov.is_on() && Rc::ptr_eq(&t, &me.at()) {
                if all {
                    return me.go_inner(&t, 0);
                }
                let n = t.apps.borrow().len() as f64;
                me.ov.pos.set(me.ov.pos.get().min(n));
                me.ov_draw();
                me.track(&t, 0.0, 0.0, true);
            }
        });
    }

    /// The switcher stays, and shows another space's apps.
    fn turn_to(&self, t: &Rc<Space>) {
        let old = self.at();
        if Rc::ptr_eq(&old, t) {
            return;
        }
        let all = self.spaces();
        let place = |s: &Rc<Space>| all.iter().position(|o| Rc::ptr_eq(o, s));
        let side = if place(t) > place(&old) { 70.0 } else { -70.0 };
        self.ov.on.set(false);
        self.track(&old, 0.0, 0.0, false);
        self.swap(t);
        self.ov.on.set(true);
        self.ov.pos.set(t.cur.get() as f64);
        t.stage.set(&t.back, Pos { dim: 1.0, ..Pos::FULL });
        self.ov_draw();
        self.track(t, 0.0, 0.0, false);
        for (s, w) in [(&self.surfs, t.stage.upcast_ref::<gtk::Widget>()), (&self.ov.stage, self.ov.labs.upcast_ref())]
        {
            s.set(w, Pos { x: side, o: 0.0, ..Pos::FULL });
            s.glide(w, Pos::FULL, 260.0);
        }
        self.changed();
    }

    /// Draws what the switcher says again.
    pub fn ov_draw(&self) {
        if self.ov.is_on() {
            let t = self.at();
            self.ov_fill(&t);
            self.track(&t, 0.0, 0.0, false);
        }
    }

    /// Makes it ready before it's asked for.
    pub fn ov_ready(&self) {
        let ov = &self.ov;
        if ov.is_on() || self.root.width() == 0 || !self.ov_fill(&self.at()) {
            return;
        }
        self.root.warm(&ov.stage);
    }

    /// Whether there was anything to draw.
    fn ov_fill(&self, t: &Rc<Space>) -> bool {
        let ov = &self.ov;
        let apps = t.apps.borrow().clone();
        let left = self.focus_left();
        let own = |s: &Rc<Space>| s.id().unwrap_or_default().to_owned();
        let spaces: Vec<String> = self.spaces().iter().map(own).collect();
        let names: Vec<_> =
            apps.iter().map(|a| (Rc::as_ptr(a), a.app_id.borrow().clone(), a.name.borrow().clone())).collect();
        // One that has ended by itself isn't chosen any more; with none open there's nothing to choose.
        let mut chosen = ov.chosen.take().filter(|_| left.is_none() && spaces.iter().any(|s| !s.is_empty()));
        if let Some(l) = &mut chosen {
            l.retain(|id| spaces.contains(id));
        }
        let now = format!("{} {} {left:?} {spaces:?} {names:?} {chosen:?}", ov.rev.get(), own(t));
        ov.chosen.replace(chosen);
        let same = *ov.drawn.borrow() == now;
        if !same {
            ov.drawn.replace(now);
            self.ov_make(t, &apps, left);
        }
        !same
    }

    fn ov_make(&self, t: &Rc<Space>, apps: &[Rc<App>], left: Option<String>) {
        let ov = &self.ov;
        let weak = self.weak();
        // The names over the cards.
        ov.lab.take().iter().for_each(|l| ov.labs.remove(l));
        let lab = |pic: &gtk::Widget, name: &str| {
            let b = row(8, "lab");
            b.set_halign(gtk::Align::Center);
            b.set_valign(gtk::Align::Start);
            b.append(pic);
            let l = label(name, "");
            l.set_max_width_chars(18);
            b.append(&l);
            ov.labs.add(&b, Pos::FULL);
            ov.lab.borrow_mut().push(b.upcast());
        };
        lab(Icon::new("house", 19).upcast_ref(), &self.name_of(t));
        for a in apps {
            lab(&self.picture_of(&a.app_id.borrow(), 24), &a.name.borrow());
        }

        look::clear(&ov.foot);
        if apps.is_empty() {
            ov.foot.append(&label("No apps open", "mut strong"));
        } else {
            let b = gtk::Button::builder().label("Clear all").css_classes(["pill"]).build();
            let (me, t) = (weak.clone(), t.clone());
            b.connect_clicked(move |_| {
                if let Some(me) = me.upgrade() {
                    me.clear_all(&t);
                }
            });
            ov.foot.append(&b);
        }

        let chosen = ov.chosen.borrow().clone();
        look::clear(&ov.close);
        if let Some(l) = &chosen {
            // It stays there, however far the bar is along.
            let bin = gtk::CenterBox::builder().center_widget(&Icon::new("trash", 24)).css_classes(["bin"]).build();
            let many = label(&l.len().to_string(), "badge");
            many.set_halign(gtk::Align::End);
            many.set_valign(gtk::Align::Start);
            let o = gtk::Overlay::builder().child(&bin).halign(gtk::Align::Center).build();
            o.add_overlay(&many);
            let me = weak.clone();
            let b = item(o.upcast_ref(), "Close", ITEM, false, move |_| {
                if let Some(me) = me.upgrade() {
                    me.close_chosen();
                }
            });
            b.update_property(&[gtk::accessible::Property::Label(&format!("Close {} chosen", l.len()))]);
            b.set_margin_end(GAP);
            ov.close.append(&b);
        }
        ov.close.set_visible(chosen.is_some());
        // The others stay where they were.
        ov.bar.set_margin_start(if chosen.is_some() { 0 } else { EDGE });

        // The bar: only what's open.
        look::clear(&ov.bar);
        if let Some(l) = &left {
            let b = row(10, "left");
            b.set_margin_start(8);
            b.append(&Icon::new("timer", 22));
            b.append(&label(&format!("In focus for another {l}"), "strong"));
            ov.bar.append(&b);
        }
        for s in if left.is_some() { vec![] } else { self.spaces() } {
            let pic = match s.id().and_then(|id| self.store.wadspace(id)) {
                Some(w) => space_tile(&w, 48),
                None => home_tile(&self.store.home_wallpaper(), 48),
            };
            let name = self.name_of(&s);
            let (me, to) = (weak.clone(), s.clone());
            let Some(l) = &chosen else {
                let b = item(&pic, &name, ITEM, Rc::ptr_eq(&s, t), move |_| {
                    let Some(me) = me.upgrade() else { return };
                    if Rc::ptr_eq(&to, &me.at()) { me.go_inner(&to, 0) } else { me.turn_to(&to) }
                });
                if let Some(id) = s.id().map(str::to_owned) {
                    let me = weak.clone();
                    look::held(&b, move |_| {
                        if let Some(me) = me.upgrade() {
                            me.choose(&id);
                        }
                    });
                }
                ov.bar.append(&b);
                continue;
            };
            // Home can't be closed: the bin is in its place.
            let Some(id) = s.id().map(str::to_owned) else { continue };
            let on = l.contains(&id);
            let mark = gtk::CenterBox::builder().css_classes(["mark"]).build();
            if on {
                mark.add_css_class("on");
                mark.set_center_widget(Some(&Icon::new("check", 14)));
            }
            mark.set_halign(gtk::Align::End);
            mark.set_valign(gtk::Align::Start);
            let o = gtk::Overlay::builder().child(&pic).halign(gtk::Align::Center).build();
            o.add_overlay(&mark);
            let said = format!("{name}, {}", if on { "chosen" } else { "not chosen" });
            let b = item(o.upcast_ref(), &name, ITEM, false, move |_| {
                if let Some(me) = me.upgrade() {
                    me.choose(&id);
                }
            });
            b.update_property(&[gtk::accessible::Property::Label(&said)]);
            ov.bar.append(&b);
        }
    }
}

/// A picture with its name under it.
pub fn item(pic: &gtk::Widget, name: &str, wide: i32, on: bool, f: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = col(5, "");
    b.set_valign(gtk::Align::Center);
    b.append(pic);
    let l = label(name, "name");
    l.set_max_width_chars(1);
    l.set_hexpand(true);
    b.append(&l);
    let b = plain(&b, name, f);
    b.add_css_class("it");
    if on {
        b.add_css_class("on");
    }
    b.set_size_request(wide, -1);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_way_is_half_of_each() {
        assert_eq!((mix(178.0, 102.0, 0.0), mix(178.0, 102.0, 1.0)), (178.0, 102.0));
        assert_eq!(mix(1.0, 3.0, 0.5), 2.0);
    }
}
