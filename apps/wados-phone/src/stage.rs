//! Where things are on the screen, and how they get elsewhere. Everything on
//! a [`Stage`] fills it (or sits in it by its own alignment); its [`Pos`]
//! moves it, makes it smaller, rounds it, fades it. Only what draws it
//! changes, so what's in it is neither laid out nor drawn again while a
//! finger moves it.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};

/// How long a move takes.
pub const MS: f64 = 340.0;

/// Where a thing is, from filling the stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pos {
    pub x: f64,
    pub y: f64,
    /// Its size, around its middle.
    pub s: f64,
    /// Its corners, in points of the screen.
    pub r: f64,
    /// How much of it is seen.
    pub o: f64,
    /// How dark what's behind something is.
    pub dim: f64,
    /// It's on the stage at all.
    pub on: bool,
}

impl Pos {
    pub const FULL: Self = Self { x: 0.0, y: 0.0, s: 1.0, r: 0.0, o: 1.0, dim: 0.0, on: true };
    pub const GONE: Self = Self { on: false, ..Self::FULL };

    pub fn at(x: f64, y: f64, s: f64, r: f64) -> Self {
        Self { x, y, s, r, ..Self::FULL }
    }

    pub fn fade(self, o: f64) -> Self {
        Self { o, ..self }
    }

    pub fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    /// A part of the way to another. It's seen until it's there.
    fn mix(self, to: Self, f: f64) -> Self {
        let m = |a: f64, b: f64| a + (b - a) * f;
        Self {
            x: m(self.x, to.x),
            y: m(self.y, to.y),
            s: m(self.s, to.s),
            r: m(self.r, to.r),
            o: m(self.o, to.o),
            dim: m(self.dim, to.dim),
            on: if f >= 1.0 { to.on } else { self.on || to.on },
        }
    }
}

/// How a move goes: off quickly, and softly there (cubic-bezier(.2,.85,.25,1)).
pub fn ease(t: f64) -> f64 {
    bezier((0.2, 0.85), (0.25, 1.0), t)
}

/// For what a finger holds still: it sets off gently too.
pub fn soft(t: f64) -> f64 {
    bezier((0.3, 0.15), (0.15, 1.0), t)
}

/// For what comes once the rest has nearly settled.
pub fn late(t: f64) -> f64 {
    soft((t - 0.4) / 0.6)
}

fn bezier((x1, y1): (f64, f64), (x2, y2): (f64, f64), t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    let b = |p1: f64, p2: f64, u: f64| 3.0 * p1 * u * (1.0 - u).powi(2) + 3.0 * p2 * u * u * (1.0 - u) + u.powi(3);
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if b(x1, x2, mid) < t { lo = mid } else { hi = mid }
    }
    b(y1, y2, (lo + hi) / 2.0)
}

/// Whether things move at all, or are just there.
pub fn moves(w: &impl IsA<gtk::Widget>) -> bool {
    w.settings().is_gtk_enable_animations() && w.is_mapped()
}

type Done = Box<dyn FnOnce()>;

struct Move {
    from: Pos,
    to: Pos,
    ms: f64,
    how: fn(f64) -> f64,
    /// When it began, once a frame has said.
    t0: Option<i64>,
}

struct Child {
    w: gtk::Widget,
    pos: Pos,
    going: Option<Move>,
    /// While it's smaller it's drawn as one picture (see [`Stage::as_picture`]).
    shot: Option<Shot>,
}

/// A picture of a child.
#[derive(Default)]
struct Shot {
    /// What it's made from, and the picture.
    made: RefCell<Option<(gsk::RenderNode, gdk::Texture)>>,
    /// What the child drew last, and when that was something new (µs).
    now: RefCell<Option<gsk::RenderNode>>,
    since: std::cell::Cell<i64>,
    /// Since when the picture isn't what the child draws (µs).
    old: std::cell::Cell<i64>,
    /// It's being shown as a picture.
    shown: std::cell::Cell<bool>,
}

impl Shot {
    /// The child drew this.
    fn drew(&self, node: &gsk::RenderNode) {
        if self.now.borrow().as_ref().is_none_or(|n| n.as_ptr() != node.as_ptr()) {
            let (fresh, now) = (!self.stale(), glib::monotonic_time());
            self.now.replace(Some(node.clone()));
            self.since.set(now);
            if fresh {
                self.old.set(now);
            }
        }
    }

    fn stale(&self) -> bool {
        let (now, made) = (self.now.borrow(), self.made.borrow());
        now.as_ref().is_some_and(|n| made.as_ref().is_none_or(|(m, _)| m.as_ptr() != n.as_ptr()))
    }

    /// The picture to show. A tap or a swipe changes a little in the child
    /// just as the move begins; making the picture again then would hold the
    /// move up, so the one there is stays until it's calm.
    fn show(&self, o: &Stage) -> Option<gdk::Texture> {
        let first = !self.shown.replace(true);
        if self.stale() {
            o.picture_soon();
            if (!first || glib::monotonic_time() - self.old.get() < JUST)
                && let Some((_, t)) = &*self.made.borrow()
            {
                return Some(t.clone());
            }
        }
        self.picture(o)
    }

    /// The picture of what it drew last: made once, for as long as nothing in it changes.
    fn picture(&self, o: &Stage) -> Option<gdk::Texture> {
        if self.stale() {
            let (inner, native) = (self.now.borrow().clone()?, o.native()?);
            let (renderer, k) = (native.renderer()?, native.surface()?.scale() as f32);
            let big = gsk::TransformNode::new(&inner, Some(&gsk::Transform::new().scale(k, k)));
            let whole = graphene::Rect::new(0.0, 0.0, (o.width() as f32 * k).ceil(), (o.height() as f32 * k).ceil());
            let t = renderer.render_texture(&big, Some(&whole));
            self.made.replace(Some((inner, t)));
        }
        self.made.borrow().as_ref().map(|(_, t)| t.clone())
    }
}

/// How long nothing in a child changes before its picture is made ahead (µs).
const CALM: i64 = 350_000;

/// What changed in a child this shortly before a move is the touch that began it (µs).
const JUST: i64 = 250_000;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Stage {
        pub(super) children: RefCell<Vec<Child>>,
        pub(super) tick: RefCell<Option<gtk::TickCallbackId>>,
        pub(super) sized: RefCell<Option<Box<dyn Fn()>>>,
        pub(super) size: std::cell::Cell<(i32, i32)>,
        /// It's as high as what's on it.
        pub(super) fits: std::cell::Cell<bool>,
        /// Pictures are made in a moment.
        pub(super) soon: std::cell::Cell<bool>,
        /// When something on it was last moved (µs).
        pub(super) moved: std::cell::Cell<i64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Stage {
        const NAME: &'static str = "WadosPhoneStage";
        type Type = super::Stage;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Stage {
        fn dispose(&self) {
            for c in self.children.take() {
                c.w.unparent();
            }
        }
    }

    impl WidgetImpl for Stage {
        fn request_mode(&self) -> gtk::SizeRequestMode {
            if self.fits.get() { gtk::SizeRequestMode::HeightForWidth } else { gtk::SizeRequestMode::ConstantSize }
        }

        fn measure(&self, o: gtk::Orientation, wide: i32) -> (i32, i32, i32, i32) {
            if self.fits.get() {
                let all = self.children.borrow();
                let n = all.iter().map(|c| c.w.measure(o, wide)).fold((0, 0), |a, m| (a.0.max(m.0), a.1.max(m.1)));
                return (n.0, n.1, -1, -1);
            }
            // What's on it takes the room there is; it never asks for more.
            let nat = self.children.borrow().iter().map(|c| c.w.measure(o, -1).1).max().unwrap_or(0);
            (0, nat, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            if self.size.replace((w, h)) != (w, h) && self.sized.borrow().is_some() {
                // After this frame's layout, which can't be changed any more.
                let me = self.obj().clone();
                glib::idle_add_local_once(move || {
                    if let Some(f) = &*me.imp().sized.borrow() {
                        f();
                    }
                });
            }
            for c in self.children.borrow().iter().filter(|c| c.pos.on) {
                // It has to be asked before it's given a size.
                let _ = c.w.measure(gtk::Orientation::Horizontal, -1);
                let _ = c.w.measure(gtk::Orientation::Vertical, w);
                c.w.allocate(w, h, -1, super::transform(c.pos, w, h));
            }
        }

        // The stage itself is nowhere: a tap beside what's on it goes to what's under it.
        fn contains(&self, _: f64, _: f64) -> bool {
            false
        }

        fn snapshot(&self, snap: &gtk::Snapshot) {
            let o = self.obj();
            let (w, h) = (f64::from(o.width()), f64::from(o.height()));
            for c in self.children.borrow().iter().filter(|c| c.pos.on && c.pos.o > 0.004) {
                let p = c.pos;
                let faded = p.o < 0.996;
                if faded {
                    snap.push_opacity(p.o);
                }
                let (cw, ch) = (w * p.s, h * p.s);
                let area = graphene::Rect::new(
                    (w / 2.0 + p.x - cw / 2.0) as f32,
                    (h / 2.0 + p.y - ch / 2.0) as f32,
                    cw as f32,
                    ch as f32,
                );
                if p.r > 0.5 {
                    snap.push_rounded_clip(&gsk::RoundedRect::from_rect(area, p.r as f32));
                }
                if let Some(shot) = &c.shot {
                    super::draw_shot(&o, c, shot, &area, snap);
                } else {
                    o.snapshot_child(&c.w, snap);
                }
                if p.dim > 0.004 {
                    snap.append_color(&gdk::RGBA::new(0.04, 0.024, 0.08, (p.dim * 0.72) as f32), &area);
                }
                if p.r > 0.5 {
                    snap.pop();
                }
                if faded {
                    snap.pop();
                }
            }
        }
    }
}

glib::wrapper! {
    pub struct Stage(ObjectSubclass<imp::Stage>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// Draws a child, or its picture while it's smaller.
fn draw_shot(o: &Stage, c: &Child, shot: &Shot, area: &graphene::Rect, snap: &gtk::Snapshot) {
    let own = gtk::Snapshot::new();
    o.snapshot_child(&c.w, &own);
    let Some(node) = own.to_node() else { return };
    // What the child drew itself, without where it is: the same one until it draws again.
    if transform(c.pos, o.width(), o.height()).is_none() {
        shot.drew(&node);
        if shot.stale() {
            o.picture_soon();
        }
    } else if let Some(n) = node.downcast_ref::<gsk::TransformNode>() {
        shot.drew(&n.child());
    }
    if c.pos.s == 1.0 {
        shot.shown.set(false);
        snap.append_node(&node);
    } else if let Some(t) = shot.show(o) {
        snap.append_scaled_texture(&t, gsk::ScalingFilter::Linear, area);
    } else {
        snap.append_node(&node);
    }
}

fn transform(p: Pos, w: i32, h: i32) -> Option<gsk::Transform> {
    if (p.x, p.y, p.s) == (0.0, 0.0, 1.0) {
        return None;
    }
    let (w, h) = (f64::from(w), f64::from(h));
    let corner = graphene::Point::new((w / 2.0 + p.x - w * p.s / 2.0) as f32, (h / 2.0 + p.y - h * p.s / 2.0) as f32);
    gsk::Transform::new().translate(&corner).scale(p.s as f32, p.s as f32).into()
}

impl Default for Stage {
    fn default() -> Self {
        Self::new()
    }
}

impl Stage {
    pub fn new() -> Self {
        let s: Self = glib::Object::builder().build();
        s.set_overflow(gtk::Overflow::Hidden);
        s
    }

    /// One that's as high as what's on it, for a list.
    pub fn fitting() -> Self {
        let s = Self::new();
        s.imp().fits.set(true);
        s
    }

    /// `f`, each time it has another size.
    pub fn on_size(&self, f: impl Fn() + 'static) {
        self.imp().sized.replace(Some(Box::new(f)));
    }

    /// Puts a thing on it, over what's there.
    pub fn add(&self, w: &impl IsA<gtk::Widget>, pos: Pos) {
        let w = w.clone().upcast::<gtk::Widget>();
        w.set_parent(self);
        w.set_child_visible(pos.on);
        self.imp().children.borrow_mut().push(Child { w, pos, going: None, shot: None });
        self.queue_resize();
    }

    pub fn remove(&self, w: &impl IsA<gtk::Widget>) {
        let w = w.upcast_ref::<gtk::Widget>();
        let had = {
            let mut c = self.imp().children.borrow_mut();
            c.iter().position(|c| c.w == *w).map(|i| c.remove(i))
        };
        if had.is_some() {
            w.unparent();
            self.queue_draw();
        }
    }

    /// Styles and lays out a thing that isn't seen yet, so it doesn't take that long when it comes.
    pub fn warm(&self, w: &impl IsA<gtk::Widget>) {
        let (wide, high) = (self.width(), self.height());
        if wide == 0 || self.pos(w).is_none_or(|p| p.on) {
            return;
        }
        let _ = w.measure(gtk::Orientation::Horizontal, -1);
        let _ = w.measure(gtk::Orientation::Vertical, wide);
        w.allocate(wide, high, -1, None);
    }

    /// Makes the pictures while nothing's going on, so a move doesn't begin with that.
    fn picture_soon(&self) {
        if self.imp().soon.replace(true) {
            return;
        }
        let me = self.downgrade();
        glib::timeout_add_local_full(std::time::Duration::from_millis(400), glib::Priority::LOW, move || {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            let i = me.imp();
            let all = i.children.borrow();
            let shots = || all.iter().filter_map(|c| c.shot.as_ref()).filter(|s| s.stale());
            let recent = |t: i64| glib::monotonic_time() - t < CALM;
            if recent(i.moved.get()) || shots().any(|s| recent(s.since.get())) {
                return glib::ControlFlow::Continue;
            }
            shots().for_each(|s| drop(s.picture(&me)));
            if all.iter().any(|c| c.shot.as_ref().is_some_and(|s| s.shown.get())) {
                me.queue_draw();
            }
            i.soon.set(false);
            glib::ControlFlow::Break
        });
    }

    /// Has a thing drawn as one picture while it's smaller. Otherwise GTK
    /// draws every letter in it again for each size there is on the way.
    pub fn as_picture(&self, w: &impl IsA<gtk::Widget>) {
        if let Some(c) = self.imp().children.borrow_mut().iter_mut().find(|c| c.w == *w.upcast_ref::<gtk::Widget>()) {
            c.shot = Some(Shot::default());
        }
    }

    /// Over everything else on it.
    pub fn raise(&self, w: &impl IsA<gtk::Widget>) {
        let mut c = self.imp().children.borrow_mut();
        let Some(i) = c.iter().position(|c| c.w == *w.upcast_ref::<gtk::Widget>()) else { return };
        let x = c.remove(i);
        // Its place among its siblings too: that's what a tap goes by.
        x.w.insert_before(self, None::<&gtk::Widget>);
        c.push(x);
        self.queue_draw();
    }

    pub fn pos(&self, w: &impl IsA<gtk::Widget>) -> Option<Pos> {
        let w = w.upcast_ref::<gtk::Widget>();
        self.imp().children.borrow().iter().find(|c| c.w == *w).map(|c| c.pos)
    }

    /// There, now.
    pub fn set(&self, w: &impl IsA<gtk::Widget>, pos: Pos) {
        self.put(w, pos, None, ease);
    }

    /// There, over `ms` milliseconds, from where it is.
    pub fn glide(&self, w: &impl IsA<gtk::Widget>, pos: Pos, ms: f64) {
        self.put(w, pos, moves(self).then_some(ms), ease);
    }

    /// The same, setting off gently ([`soft`]).
    pub fn drift(&self, w: &impl IsA<gtk::Widget>, pos: Pos, ms: f64) {
        self.put(w, pos, moves(self).then_some(ms), soft);
    }

    /// The same, after most of the others ([`late`]).
    pub fn follow(&self, w: &impl IsA<gtk::Widget>, pos: Pos, ms: f64) {
        self.put(w, pos, moves(self).then_some(ms), late);
    }

    /// There, with a move or without.
    pub fn go(&self, w: &impl IsA<gtk::Widget>, pos: Pos, anim: bool) {
        if anim { self.glide(w, pos, MS) } else { self.set(w, pos) }
    }

    fn put(&self, w: &impl IsA<gtk::Widget>, pos: Pos, ms: Option<f64>, how: fn(f64) -> f64) {
        let i = self.imp();
        {
            let mut cs = i.children.borrow_mut();
            let Some(c) = cs.iter_mut().find(|c| c.w == *w.upcast_ref::<gtk::Widget>()) else { return };
            match ms {
                // What isn't seen before or after has nothing to move for.
                Some(ms) if c.pos != pos && (c.pos.on || pos.on) => {
                    if c.going.as_ref().is_none_or(|m| m.to != pos) {
                        c.going = Some(Move { from: c.pos, to: pos, ms, how, t0: None });
                    }
                    c.w.set_child_visible(true);
                    c.pos.on = true;
                }
                _ => {
                    c.going = None;
                    if c.pos == pos {
                        return;
                    }
                    let same = c.pos.on == pos.on;
                    c.pos = pos;
                    if !same {
                        c.w.set_child_visible(pos.on);
                    }
                }
            }
        }
        i.moved.set(glib::monotonic_time());
        self.queue_allocate();
        self.queue_draw();
        let going = i.children.borrow().iter().any(|c| c.going.is_some());
        if going && i.tick.borrow().is_none() {
            let id = self.add_tick_callback(|s, clock| s.step(clock.frame_time()));
            i.tick.replace(Some(id));
        }
    }

    fn step(&self, now: i64) -> glib::ControlFlow {
        let i = self.imp();
        let mut left = false;
        for c in i.children.borrow_mut().iter_mut() {
            let Some(m) = &mut c.going else { continue };
            let t0 = *m.t0.get_or_insert(now);
            let t = (now - t0) as f64 / 1000.0 / m.ms;
            c.pos = m.from.mix(m.to, if t >= 1.0 { 1.0 } else { (m.how)(t) });
            if t >= 1.0 {
                c.pos = m.to;
                c.w.set_child_visible(m.to.on);
                c.going = None;
            } else {
                left = true;
            }
        }
        i.moved.set(glib::monotonic_time());
        self.queue_allocate();
        self.queue_draw();
        if left {
            return glib::ControlFlow::Continue;
        }
        // Dropped rather than removed: it ends by itself.
        i.tick.replace(None);
        glib::ControlFlow::Break
    }
}

/// A number that goes somewhere, a frame at a time (a panel's height).
#[derive(Clone, Default)]
pub struct Going(Rc<RefCell<Option<gtk::TickCallbackId>>>);

impl Going {
    pub fn stop(&self) {
        if let Some(id) = self.0.borrow_mut().take() {
            id.remove();
        }
    }

    pub fn run(
        &self,
        w: &impl IsA<gtk::Widget>,
        (from, to): (f64, f64),
        ms: f64,
        f: impl Fn(f64) + 'static,
        done: impl FnOnce() + 'static,
    ) {
        self.stop();
        if from == to || !moves(w) {
            f(to);
            done();
            return;
        }
        let (me, t0, done) = (self.0.clone(), std::cell::Cell::new(None), RefCell::new(Some(Box::new(done) as Done)));
        let id = w.add_tick_callback(move |_, clock| {
            let now = clock.frame_time();
            let t = (now - t0.get().unwrap_or(now)) as f64 / 1000.0 / ms;
            t0.set(Some(t0.get().unwrap_or(now)));
            if t < 1.0 {
                f(from + (to - from) * ease(t));
                return glib::ControlFlow::Continue;
            }
            me.borrow_mut().take();
            f(to);
            if let Some(d) = done.borrow_mut().take() {
                d();
            }
            glib::ControlFlow::Break
        });
        self.0.replace(Some(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_move_starts_and_ends_where_it_should() {
        assert!(ease(0.0).abs() < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3);
        assert!(ease(0.3) > 0.7, "quick at first");
        assert!(soft(0.1) < 0.1 && soft(0.5) > 0.7 && soft(1.0) > 0.999, "gently off, and most of it soon");
        assert!(late(0.4) < 1e-3 && late(1.0) > 0.999, "nothing until the others are nearly there");
        let (a, b) = (Pos::FULL, Pos::at(10.0, -20.0, 0.5, 24.0).on(false));
        assert_eq!(a.mix(b, 1.0), b);
        let half = a.mix(b, 0.5);
        assert!(half.on && half.x == 5.0 && half.s == 0.75, "seen until it's there: {half:?}");
    }
}
