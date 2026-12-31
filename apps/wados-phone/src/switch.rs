//! A space's switcher: its home screen and its open apps as cards, under a
//! bar of the open spaces. The bar pulled down by its handle is a whole menu,
//! with the open apps as icons at the bottom; the arrow at its end puts it out
//! of the way, and it stays so. A finger from the top, over the bar too, is
//! quick settings', as everywhere.
//!
//! `f` is how far it's pulled: 1 all the way down, 0 the bar, -1 out of the way.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use wad_gtk::Icon;

use crate::drag::drag;
use crate::look::{self, col, cover, face, home_tile, label, plain, row, space_tile};
use crate::phone::{App, Phone, Space};
use crate::stage::{Going, MS, Pos, Stage, moves};

const BAR: f64 = 134.0;
/// How long the cards take to come.
const IN: f64 = 380.0;
/// How long Home takes to fade from behind an app then.
const FADE: f64 = 130.0;
/// Its handle, at its lower edge.
const GRIP: f64 = 26.0;

mod imp {
    use super::*;

    /// A panel that hangs from the top as far as it's pulled; what's on it stays where it is.
    #[derive(Default)]
    pub struct Curtain {
        pub(super) body: RefCell<Option<gtk::Widget>>,
        pub(super) handle: RefCell<Option<gtk::Widget>>,
        pub(super) h: Cell<f64>,
        /// How much of its colour is there.
        pub(super) solid: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Curtain {
        const NAME: &'static str = "WadosPhoneCurtain";
        type Type = super::Curtain;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Curtain {
        fn dispose(&self) {
            for w in [self.body.take(), self.handle.take()].into_iter().flatten() {
                w.unparent();
            }
        }
    }

    impl WidgetImpl for Curtain {
        fn measure(&self, o: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let n = self.body.borrow().as_ref().map_or(0, |b| b.measure(o, -1).1);
            (0, n, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            if let Some(b) = &*self.body.borrow() {
                let _ = b.measure(gtk::Orientation::Vertical, w);
                b.allocate(w, h, -1, None);
            }
            if let Some(b) = &*self.handle.borrow() {
                let _ = b.measure(gtk::Orientation::Vertical, w);
                let t = gsk::Transform::new().translate(&graphene::Point::new(0.0, (self.h.get() - GRIP) as f32));
                b.allocate(w, GRIP as i32, -1, Some(t));
            }
        }

        fn contains(&self, _: f64, y: f64) -> bool {
            y < self.h.get()
        }

        fn snapshot(&self, snap: &gtk::Snapshot) {
            let o = self.obj();
            let area = graphene::Rect::new(0.0, -30.0, o.width() as f32, self.h.get() as f32 + 30.0);
            snap.push_rounded_clip(&gsk::RoundedRect::from_rect(area, 28.0));
            snap.append_color(&gdk::RGBA::new(0.078, 0.051, 0.133, self.solid.get() as f32), &area);
            for w in [&self.body, &self.handle] {
                if let Some(w) = &*w.borrow() {
                    o.snapshot_child(w, snap);
                }
            }
            snap.pop();
        }
    }
}

glib::wrapper! {
    pub struct Curtain(ObjectSubclass<imp::Curtain>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Curtain {
    fn new(body: &impl IsA<gtk::Widget>, handle: &impl IsA<gtk::Widget>) -> Self {
        let c: Self = glib::Object::builder().build();
        c.add_css_class("curtain");
        c.set_overflow(gtk::Overflow::Hidden);
        body.set_parent(&c);
        handle.set_parent(&c);
        c.imp().body.replace(Some(body.clone().upcast()));
        c.imp().handle.replace(Some(handle.clone().upcast()));
        c
    }

    fn set(&self, h: f64, solid: f64) {
        self.imp().h.set(h);
        self.imp().solid.set(solid);
        self.queue_allocate();
        self.queue_draw();
    }
}

/// What part of the switcher a finger began on.
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    /// The top of the screen, and the bar but for its handle.
    Top,
    Handle,
    Icons,
    Cards,
}

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Nothing,
    Shade,
    Curtain,
    Along,
    Throw,
}

type Pressed = Box<dyn Fn(&Rc<Phone>, &gtk::Button)>;
/// What one of the menu's buttons does to its space.
type Act = fn(&Rc<Phone>, &Rc<Space>);

pub struct Switcher {
    pub stage: Stage,
    labs: Stage,
    curtain: Curtain,
    /// The bar of open spaces, the whole menu, the open apps' icons, and Clear all.
    bar: gtk::Box,
    menu: gtk::Box,
    icons: gtk::Box,
    foot: gtk::Box,
    /// Puts the bar out of the way, and back.
    arrow: gtk::Button,
    arrows: (Icon, Icon),
    inside: Stage,
    /// What it's drawn from: drawn again only when that's something else.
    drawn: RefCell<String>,
    /// How often the library was another one.
    rev: Cell<u32>,
    on: Cell<bool>,
    f: Cell<f64>,
    pos: Cell<f64>,
    going: Going,
    lab: RefCell<Vec<gtk::Widget>>,
    busy: Cell<bool>,
}

impl Switcher {
    pub fn new(me: &Weak<Phone>) -> Self {
        let sideways = |b: &gtk::Box| {
            gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::External)
                .vscrollbar_policy(gtk::PolicyType::Never)
                .child(b)
                .build()
        };
        let (bar, menu, icons, foot) = (row(2, ""), col(0, ""), row(0, ""), row(0, "foot"));
        let inside = Stage::new();
        let s = sideways(&bar);
        s.set_hexpand(true);
        bar.set_halign(gtk::Align::Start);
        bar.set_margin_start(10);
        let top = row(0, "");
        top.set_valign(gtk::Align::Start);
        top.set_margin_top(34);
        // The arrow's room.
        top.set_margin_end(58);
        top.set_size_request(-1, 78);
        top.append(&s);
        inside.add(&top, Pos::FULL);
        menu.set_margin_top(38);
        menu.set_margin_bottom(128 + 26);
        inside.add(&menu, Pos::GONE);
        let grip = row(0, "handle");
        grip.set_halign(gtk::Align::Center);
        grip.set_valign(gtk::Align::Center);
        grip.set_hexpand(true);
        let m = me.clone();
        let grip = plain(&grip, "The whole menu", move |_| {
            if let Some(me) = m.upgrade() {
                me.settle(if me.ov.f() == 1.0 { me.ov_base() } else { 1.0 });
            }
        });
        let curtain = Curtain::new(&inside, &grip);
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
        stage.add(&curtain, Pos::FULL);
        let s = sideways(&icons);
        s.set_valign(gtk::Align::End);
        s.set_margin_bottom(24);
        s.set_size_request(-1, 98);
        icons.set_halign(gtk::Align::Center);
        icons.set_margin_start(10);
        icons.set_margin_end(10);
        stage.add(&s, Pos::GONE);
        let arrows = (Icon::new("chevron-up", 20), Icon::new("chevron-down", 20));
        let face = gtk::Overlay::builder().child(&arrows.0).css_classes(["round", "small", "glass"]).build();
        face.add_overlay(&arrows.1);
        let m = me.clone();
        let arrow = plain(&face, "Hide or show the open wadspaces", move |_| {
            if let Some(me) = m.upgrade() {
                let up = !me.store.saved(|s| s.bar_up);
                me.store.save(|s| s.bar_up = up);
                me.settle(me.ov_base());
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
            curtain,
            bar,
            menu,
            icons,
            foot,
            arrow,
            arrows,
            inside,
            drawn: RefCell::default(),
            rev: Cell::new(0),
            on: Cell::new(false),
            f: Cell::new(0.0),
            pos: Cell::new(0.0),
            going: Going::default(),
            lab: RefCell::default(),
            busy: Cell::new(false),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    pub fn f(&self) -> f64 {
        self.f.get()
    }

    /// What it's drawn from is another library now.
    pub fn stale(&self) {
        self.rev.set(self.rev.get().wrapping_add(1));
    }

    pub fn set_f(&self, f: f64) {
        self.f.set(f);
    }

    fn gestures(me: &Weak<Phone>, stage: &Stage) {
        let zone = Rc::new(Cell::new(Zone::Cards));
        let pull: Rc<Cell<Option<Pull>>> = Rc::default();
        let f0 = Rc::new(Cell::new(0.0));
        let (m, z, p, f) = (me.clone(), zone.clone(), pull.clone(), f0.clone());
        let start = move |_: f64, y: f64| {
            let Some(me) = m.upgrade() else { return false };
            let (_, h) = me.size();
            p.set(None);
            f.set(me.ov.f());
            let low = me.ov.height(h);
            z.set(if y < 40.0 || (me.ov.f() < 1.0 && y < BAR - GRIP) {
                Zone::Top
            } else if y < low + 8.0 {
                Zone::Handle
            } else if y > h - 122.0 {
                Zone::Icons
            } else {
                Zone::Cards
            });
            !me.ov.busy.get()
        };
        let (m, z, p, f) = (me.clone(), zone.clone(), pull.clone(), f0.clone());
        let mv = move |d: &crate::drag::Drag| {
            let Some(me) = m.upgrade().filter(|me| me.ov.is_on()) else { return false };
            let (_, h) = me.size();
            let (t, full) = (me.at(), f.get() == 1.0);
            if p.get().is_none() {
                if d.dx.hypot(d.dy) < 9.0 {
                    return false;
                }
                let down = d.dy.abs() > d.dx.abs();
                p.set(Some(if z.get() == Zone::Top && down && d.dy > 0.0 {
                    Pull::Shade
                } else if full {
                    if down { Pull::Curtain } else { Pull::Nothing }
                } else if matches!(z.get(), Zone::Top | Zone::Handle) {
                    if down && d.dy > 0.0 { Pull::Curtain } else { Pull::Nothing }
                } else if !down {
                    Pull::Along
                } else if d.dy > 0.0 {
                    Pull::Curtain
                } else {
                    Pull::Throw
                }));
            }
            match p.get() {
                Some(Pull::Shade) => me.shade.pull(&me, d.dy),
                Some(Pull::Curtain) => {
                    me.ov.going.stop();
                    me.ov.f.set(if full {
                        (1.0 + d.dy / (h * 0.35)).clamp(0.0, 1.0)
                    } else {
                        // The same way for the finger, whether the bar was there or not.
                        let from = f.get();
                        (from + (1.0 - from) * d.dy / (h * 0.5)).clamp(from, me.most().max(from))
                    });
                    me.track(&t, 0.0, 0.0, false);
                }
                Some(Pull::Along) => {
                    let (at, n) = (me.ov.pos.get(), t.apps.borrow().len() as f64);
                    let end = (at == 0.0 && d.dx > 0.0) || (at == n && d.dx < 0.0);
                    me.track(&t, if end { d.dx * 0.3 } else { d.dx }, 0.0, false);
                }
                Some(Pull::Throw) => me.track(&t, 0.0, d.dy.min(0.0), false),
                // A row of icons or covers is dragged along: its own.
                _ => return false,
            }
            true
        };
        let m = me.clone();
        let end = move |d: &crate::drag::Drag, whole: bool| {
            let Some(me) = m.upgrade().filter(|me| me.ov.is_on()) else { return };
            let t = me.at();
            match pull.get() {
                None if whole && zone.get() == Zone::Cards && f0.get() != 1.0 => me.tap_cards(&t, d.x, d.y),
                Some(Pull::Curtain) => {
                    let (down, up) = (d.vy > 0.3, d.vy < -0.3);
                    let open =
                        if f0.get() == 1.0 { !up && (down || d.dy > -70.0) } else { !up && (down || d.dy > 90.0) };
                    me.settle(if open { 1.0 } else { me.ov_base() });
                }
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

    /// How far down its panel comes.
    fn height(&self, h: f64) -> f64 {
        let f = self.f.get();
        if f < 0.0 { mix(BAR, 0.0, -f) } else { mix(BAR, h - 128.0, f) }
    }

    /// The cards' top, their size, and how far apart they are.
    fn cards(&self, (w, h): (f64, f64)) -> (f64, f64, f64) {
        let u = (-self.f.get()).clamp(0.0, 1.0);
        let k = mix(((h - 278.0) / h).clamp(0.4, 0.66), ((h - 202.0) / h).clamp(0.4, 0.75), u);
        (mix(178.0, 102.0, u), k, w * k + 18.0)
    }

    fn paint(&self, h: f64) {
        let f = self.f.get();
        let (d, u) = (f.max(0.0), (-f).max(0.0));
        self.curtain.set(self.height(h), 1.0 - u);
        let seen = |o: f64| Pos::FULL.fade(o.clamp(0.0, 1.0)).on(o > 0.01);
        if let Some(b) = self.inside.first_child() {
            self.inside.set(&b, seen(1.0 - d * 2.6 - u * 1.7));
        }
        self.inside.set(&self.menu, seen(d * 2.0 - 0.7));
        self.stage.set(&self.foot, seen(1.0 - d * 3.0));
        self.stage.set(&self.arrow, seen(1.0 - d * 3.0));
        self.arrows.0.set_visible(f >= 0.0);
        self.arrows.1.set_visible(f < 0.0);
        if let Some(s) = self.icons.ancestor(gtk::ScrolledWindow::static_type()) {
            self.stage.set(&s, Pos { y: (1.0 - d) * -60.0, ..seen(d * 2.0 - 1.0) });
        }
    }
}

fn mix(a: f64, b: f64, f: f64) -> f64 {
    a + (b - a) * f
}

impl Phone {
    /// Out of the way, or not: as it was left.
    pub fn ov_base(&self) -> f64 {
        if self.store.saved(|s| s.bar_up) { -1.0 } else { 0.0 }
    }

    /// The cards of the switcher where they are, a finger having pulled them.
    pub fn track_cards(&self, t: &Rc<Space>, x: f64, y: f64, anim: bool) {
        let ov = &self.ov;
        let (w, h) = self.size();
        let (top, k, step) = ov.cards((w, h));
        let (f, at) = (ov.f().max(0.0), ov.pos.get());
        let top = mix(top, h + 60.0, f);
        let fade = (1.0 - f * 1.7).clamp(0.0, 1.0);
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
            let on = o.abs() < 2.6 && f < 1.0;
            let pos = Pos { o: fade, ..Pos::at(o * step + x, top - (h - h * k) / 2.0 + v, k, 24.0) }.on(on);
            t.stage.go(c, pos, anim);
            if let Some(l) = labs.get(i) {
                let o2 = if i > 0 && v < 0.0 { (1.0 + v / 200.0).clamp(0.0, 1.0) } else { fade };
                ov.labs.go(l, Pos { o: o2, ..Pos::at(o * step + x, top - 38.0 + v, 1.0, 0.0) }.on(on), anim);
            }
        }
        ov.paint(h);
    }

    /// A space's switcher comes, over what it was showing.
    pub fn show_ov(&self, t: &Rc<Space>) {
        self.put_away();
        self.keys_down();
        let ov = &self.ov;
        ov.on.set(true);
        ov.pos.set(t.cur.get() as f64);
        ov.f.set(self.ov_base());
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
        self.ov.f.set(0.0);
        self.root.glide(&self.ov.stage, Pos { y: -30.0, o: 0.0, ..Pos::GONE }, 220.0);
        Some(self.at())
    }

    pub fn close_ov(&self) {
        if let Some(t) = self.ov_off() {
            self.track(&t, 0.0, 0.0, true);
        }
        self.changed();
    }

    /// The bar goes there: all the way down, the bar, or out of the way.
    pub fn settle(&self, to: f64) {
        let to = to.min(self.most());
        let (a, from) = (self.weak(), self.ov.f());
        let step = move |f: f64| {
            if let Some(me) = a.upgrade().filter(|me| me.ov.is_on()) {
                me.ov.f.set(f);
                me.track(&me.at(), 0.0, 0.0, false);
            }
        };
        self.ov.going.run(&self.root, (from, to), MS, step, || {});
        self.changed();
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
        ov.inside.warm(&ov.menu);
        if let Some(s) = ov.icons.ancestor(gtk::ScrolledWindow::static_type()) {
            ov.stage.warm(&s);
        }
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
        let now = format!("{} {} {left:?} {spaces:?} {names:?}", ov.rev.get(), own(t));
        let same = *ov.drawn.borrow() == now;
        if !same {
            ov.drawn.replace(now);
            self.ov_make(t, &apps, left);
        }
        let here = ov.pos.get().round() as usize;
        let mut i = ov.icons.first_child();
        let mut n = 0;
        while let Some(w) = i {
            if n == here {
                w.add_css_class("on")
            } else {
                w.remove_css_class("on")
            }
            (i, n) = (w.next_sibling(), n + 1);
        }
        !same
    }

    fn ov_make(&self, t: &Rc<Space>, apps: &[Rc<App>], left: Option<String>) {
        let ov = &self.ov;
        let weak = self.weak();
        let on = |f: fn(&Rc<Phone>, &Rc<Space>)| {
            let (me, t) = (weak.clone(), t.clone());
            move |_: &gtk::Button| {
                if let Some(me) = me.upgrade() {
                    f(&me, &t);
                }
            }
        };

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
        // A wadspace's own buttons are under its cards; in a focus there's no leaving it.
        let own = t.id().filter(|_| left.is_none());
        if let (Some(id), Some(me)) = (own, weak.upgrade()) {
            if !apps.is_empty() {
                let b = look::act("x", "Clear all", 22);
                ov.foot.append(&plain(&b, "Clear all", on(|me, t| me.clear_all(t))));
            }
            me.space_acts(id).iter().for_each(|b| ov.foot.append(b));
            ov.foot.set_margin_bottom(23);
            ov.foot.set_spacing(0);
            ov.foot.set_homogeneous(true);
        } else if apps.is_empty() {
            ov.foot.set_margin_bottom(42);
            ov.foot.append(&label("No apps open", "mut strong"));
        } else {
            ov.foot.set_margin_bottom(42);
            let b = gtk::Button::builder().label("Clear all").css_classes(["pill"]).build();
            b.connect_clicked(on(|me, t| me.clear_all(t)));
            ov.foot.append(&b);
        }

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
            let here = Rc::ptr_eq(&s, t);
            let pic = match s.id().and_then(|id| self.store.wadspace(id)) {
                Some(w) => space_tile(&w, 48),
                None => home_tile(&self.store.home_wallpaper(), 48),
            };
            let name = self.name_of(&s);
            let (me, to) = (weak.clone(), s.clone());
            ov.bar.append(&item(&pic, &name, 68, here, move |_| {
                let Some(me) = me.upgrade() else { return };
                if Rc::ptr_eq(&to, &me.at()) { me.go_inner(&to, 0) } else { me.turn_to(&to) }
            }));
        }

        // The whole menu.
        look::clear(&ov.menu);
        self.draw_menu(t, apps, &weak);

        look::clear(&ov.icons);
        let house = home_tile(&self.wallpaper_of(t), 52);
        ov.icons.append(&item(&house, &self.name_of(t), 78, false, on(|me, t| me.go_inner(t, 0))));
        for (i, a) in apps.iter().enumerate() {
            let (me, t) = (weak.clone(), t.clone());
            let pic = self.picture_of(&a.app_id.borrow(), 52);
            ov.icons.append(&item(&pic, &a.name.borrow(), 78, false, move |_| {
                if let Some(me) = me.upgrade() {
                    me.go_inner(&t, i + 1);
                }
            }));
        }
    }

    /// How far the bar can be pulled down: in a focus there's nowhere to go from it.
    fn most(&self) -> f64 {
        if self.store.focus().is_some() { 0.0 } else { 1.0 }
    }

    fn draw_menu(&self, t: &Rc<Space>, apps: &[Rc<App>], weak: &Weak<Phone>) {
        let menu = &self.ov.menu;
        let ws = t.id().and_then(|id| self.store.wadspace(id));
        let now = row(14, "");
        now.set_margin_start(16);
        now.set_margin_end(16);
        now.set_margin_top(6);
        now.set_margin_bottom(14);
        now.append(&match &ws {
            Some(w) => space_tile(w, 58),
            None => home_tile(&self.store.home_wallpaper(), 58),
        });
        let names = col(0, "");
        names.set_valign(gtk::Align::Center);
        let n = label(&self.name_of(t), "h2");
        n.set_xalign(0.0);
        names.append(&n);
        let open = match apps.len() {
            0 => "No apps open".to_owned(),
            1 => "1 app open".to_owned(),
            n => format!("{n} apps open"),
        };
        let l = label(&open, "mut small");
        l.set_xalign(0.0);
        names.append(&l);
        now.append(&names);
        menu.append(&now);

        // Everywhere there is to go.
        let to = row(12, "");
        to.set_margin_start(16);
        to.set_margin_end(16);
        let wide = (self.size().0 * 0.64) as i32;
        let add = |w: gtk::Widget, name: &str, f: Pressed| {
            w.set_size_request(wide, -1);
            let me = weak.clone();
            let b = plain(&w, name, move |b| {
                if let Some(me) = me.upgrade() {
                    f(&me, b);
                }
            });
            to.append(&b);
        };
        if ws.is_some() {
            let c = face(&self.store.home_wallpaper(), &Icon::new("house", 30), "Home", false, true);
            add(c, "Home", Box::new(|me, _| me.go_home()));
        }
        let mut others = self.store.live();
        others.retain(|w| Some(w.id.as_str()) != t.id());
        others.sort_by_key(|w| self.space(&w.id).is_none());
        for w in others {
            let id = w.id.clone();
            let f = move |me: &Rc<Phone>, b: &gtk::Button| me.open_space(&id, me.spot(b));
            add(cover(&w, self.space(&w.id).is_some(), true), &w.name, Box::new(f));
        }
        let new = col(12, "cover big dash");
        new.set_hexpand(true);
        let inner = col(10, "");
        inner.set_valign(gtk::Align::Center);
        inner.set_vexpand(true);
        inner.append(&Icon::new("plus", 34));
        inner.append(&label("New wadspace", "h2"));
        new.append(&inner);
        add(new.upcast(), "New wadspace", Box::new(|me, _| me.new_space()));
        let s = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&to)
            .build();
        menu.append(&s);

        let acts = row(0, "");
        acts.set_homogeneous(true);
        acts.set_margin_start(16);
        acts.set_margin_end(16);
        acts.set_margin_top(16);
        for (icon, name, f) in self.acts(t) {
            let b = look::act(icon, name, 20);
            let (me, t) = (weak.clone(), t.clone());
            acts.append(&plain(&b, name, move |_| {
                if let Some(me) = me.upgrade() {
                    f(&me, &t);
                }
            }));
        }
        menu.append(&acts);
    }

    /// What can be done with a space, from its menu.
    fn acts(&self, t: &Rc<Space>) -> Vec<(&'static str, &'static str, Act)> {
        let stream = |me: &Rc<Phone>, _: &Rc<Space>| me.stream_space();
        if t.id().is_none() {
            return vec![
                ("monitor-up", "Stream", stream),
                ("plus", "New", |me, _| me.new_space()),
                ("lock", "Lock", |me, _| me.lock.lock(me)),
            ];
        }
        vec![
            ("timer", "Focus", |me, t| t.id().into_iter().for_each(|id| me.focus_sheet(id))),
            ("pencil", "Edit", |me, t| t.id().into_iter().for_each(|id| me.edit_space(id))),
            ("shield-check", "Access", |me, t| t.id().into_iter().for_each(|id| me.access_sheet(id))),
            ("monitor-up", "Stream", stream),
            ("square", "Stop", |me, t| {
                if let Some(id) = t.id() {
                    me.stop_space(id);
                }
            }),
        ]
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
    fn the_bar_is_as_far_down_as_its_pulled() {
        assert_eq!(mix(BAR, 0.0, 1.0), 0.0);
        assert_eq!(mix(BAR, 800.0 - 128.0, 1.0), 672.0);
        assert_eq!(mix(1.0, 3.0, 0.5), 2.0);
    }
}
