//! One finger that pulls something.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};

/// How far the finger is from where it began, and how fast it goes (points a millisecond).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Drag {
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub vx: f64,
    pub vy: f64,
}

/// Follows a finger's speed.
#[derive(Default)]
struct Speed {
    last: Cell<(f64, f64, i64)>,
    v: Cell<(f64, f64)>,
}

impl Speed {
    fn begin(&self) {
        self.last.set((0.0, 0.0, glib::monotonic_time()));
        self.v.set((0.0, 0.0));
    }

    fn step(&self, dx: f64, dy: f64, now: i64) {
        let (lx, ly, t) = self.last.replace((dx, dy, now));
        let ms = ((now - t) as f64 / 1000.0).max(1.0);
        let (vx, vy) = self.v.get();
        self.v.set((0.6 * vx + 0.4 * (dx - lx) / ms, 0.6 * vy + 0.4 * (dy - ly) / ms));
    }

    /// The speed it was let go with: none, when it had stopped.
    fn end(&self, now: i64) -> (f64, f64) {
        if now - self.last.get().2 > 90_000 { (0.0, 0.0) } else { self.v.get() }
    }
}

/// A finger that has come to rest: it always trembles a little, so it rests
/// while it stays near one place for a moment, not only when it's still.
#[derive(Default)]
pub struct Rest(Cell<Option<(f64, f64)>>);

impl Rest {
    /// How far it may stray from where it rests.
    const NEAR: f64 = 10.0;
    /// How long it has to stay.
    pub const MS: u64 = 110;

    pub fn clear(&self) {
        self.0.set(None);
    }

    /// The finger is here now. Whether it's somewhere new: the moment begins again.
    pub fn moved(&self, x: f64, y: f64) -> bool {
        let new = self.0.get().is_none_or(|(a, b)| (x - a).hypot(y - b) > Self::NEAR);
        if new {
            self.0.set(Some((x, y)));
        }
        new
    }
}

/// Whether a sheet that was pulled `by` towards where it goes away, and let
/// go at the speed `v` that way, goes. One pushed back stays.
fn goes(by: f64, v: f64) -> bool {
    v > 0.3 || (by > 70.0 && v > -0.15)
}

/// A sheet over everything goes away the way it came, wherever it's pulled:
/// `way` is 1 for one that goes down, -1 for up. Its list scrolls first, and
/// a finger that gets to the end of it goes on with the sheet itself. `put`
/// has it so far from its place; `end` is told whether it goes.
pub fn sheet(
    w: &impl IsA<gtk::Widget>,
    scroll: &gtk::ScrolledWindow,
    way: f64,
    put: impl Fn(f64) + 'static,
    end: impl Fn(bool) + 'static,
) {
    let (put, end) = (Rc::new(put), Rc::new(end));
    let at_end = {
        let s = scroll.clone();
        move || {
            let v = s.vadjustment();
            if way > 0.0 { v.value() <= v.lower() + 0.5 } else { v.value() >= v.upper() - v.page_size() - 0.5 }
        }
    };
    let on = Rc::new(Cell::new(false));

    // From anywhere but a list that can still scroll that way. It takes the
    // finger before the list would (GTK's own begins at 8 points).
    let inside = {
        let (s, w) = (scroll.clone(), w.clone().upcast::<gtk::Widget>());
        move |x: f64, y: f64| s.compute_bounds(&w).is_some_and(|b| b.contains_point(&point(x, y)))
    };
    let (o0, o1, o2) = (on.clone(), on.clone(), on.clone());
    let (p, e, at) = (put.clone(), end.clone(), at_end.clone());
    drag(
        w,
        gtk::PropagationPhase::Capture,
        move |_, _| {
            o0.set(false);
            true
        },
        move |d| {
            let by = d.dy * way;
            if !o1.get() && by > 6.0 && by > d.dx.abs() && (at() || !inside(d.x - d.dx, d.y - d.dy)) {
                o1.set(true);
            }
            if o1.get() {
                p(by.max(0.0) * way);
            }
            o1.get()
        },
        move |d, whole| {
            if o2.take() {
                e(whole && goes(d.dy * way, d.vy * way));
            }
        },
    );

    // The list has the finger, and is at its end: from there on it's the sheet's.
    let c = gtk::EventControllerLegacy::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
    let speed = Speed::default();
    // Where the finger was as the list got to its end.
    let from: Cell<Option<f64>> = Cell::new(None);
    let last = Cell::new(0.0);
    let scroll = scroll.clone();
    c.connect_event(move |_, ev| {
        use gdk::EventType as T;
        let Some((_, y)) = ev.position() else { return glib::Propagation::Proceed };
        match ev.event_type() {
            T::TouchBegin => {
                speed.begin();
                from.set(None);
                last.set(y);
            }
            T::TouchUpdate if !on.get() => {
                let step = (y - last.replace(y)) * way;
                if from.get().is_none() && step > 0.0 && at_end() {
                    from.set(Some(y));
                }
                if let Some(y0) = from.get() {
                    speed.step(0.0, y - y0, glib::monotonic_time());
                    let by = (y - y0) * way;
                    put(by.max(0.0) * way);
                    if by > 0.0 {
                        // Pushed back a little, the sheet follows, not the list.
                        let v = scroll.vadjustment();
                        v.set_value(if way > 0.0 { v.lower() } else { v.upper() - v.page_size() });
                    } else {
                        from.set(None);
                    }
                }
            }
            T::TouchEnd | T::TouchCancel => {
                if let Some(y0) = from.take().filter(|_| !on.get()) {
                    let v = speed.end(glib::monotonic_time()).1;
                    end(ev.event_type() == T::TouchEnd && goes((last.get() - y0) * way, v * way));
                }
            }
            _ => {}
        }
        glib::Propagation::Proceed
    });
    w.add_controller(c);
}

/// Where a gesture's finger is on the window.
fn place(g: &gtk::GestureDrag) -> Option<(f64, f64)> {
    let seq = g.current_sequence();
    g.last_event(seq.as_ref())?.position()
}

fn point(x: f64, y: f64) -> gtk::graphene::Point {
    gtk::graphene::Point::new(x as f32, y as f32)
}

/// Follows a finger that begins on `w`. `start` may refuse it; `mv` says
/// whether the drag is this one's now (what's under it then forgets the
/// finger). `end` gets false for one that was taken away.
pub fn drag(
    w: &impl IsA<gtk::Widget>,
    phase: gtk::PropagationPhase,
    start: impl Fn(f64, f64) -> bool + 'static,
    mv: impl Fn(&Drag) -> bool + 'static,
    end: impl Fn(&Drag, bool) + 'static,
) -> gtk::GestureDrag {
    let g = gtk::GestureDrag::builder().propagation_phase(phase).build();
    let speed = Rc::new(Speed::default());
    let on = Rc::new(Cell::new(false));
    let end = Rc::new(end);
    // How far it went over the screen. GTK's own answer is over the widget,
    // which is wrong for one that moves along with the finger.
    let from: Rc<Cell<Option<(f64, f64)>>> = Rc::default();
    let far = {
        let from = from.clone();
        move |g: &gtk::GestureDrag, dx: f64, dy: f64| match (from.get(), place(g)) {
            (Some((x0, y0)), Some((x, y))) => (x - x0, y - y0),
            _ => (dx, dy),
        }
    };
    let at = |g: &gtk::GestureDrag, (dx, dy): (f64, f64), (vx, vy): (f64, f64)| {
        let (x, y) = g.start_point().unwrap_or_default();
        Drag { x: x + dx, y: y + dy, dx, dy, vx, vy }
    };
    let (s, o) = (speed.clone(), on.clone());
    g.connect_drag_begin(move |g, x, y| {
        s.begin();
        from.set(place(g));
        o.set(start(x, y));
        if !o.get() {
            g.set_state(gtk::EventSequenceState::Denied);
        }
    });
    let (s, o, f) = (speed.clone(), on.clone(), far.clone());
    g.connect_drag_update(move |g, dx, dy| {
        if !o.get() {
            return;
        }
        let d = f(g, dx, dy);
        s.step(d.0, d.1, glib::monotonic_time());
        if mv(&at(g, d, s.v.get())) {
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    let (s, o, e) = (speed.clone(), on.clone(), end.clone());
    g.connect_drag_end(move |g, dx, dy| {
        if o.take() {
            e(&at(g, far(g, dx, dy), s.end(glib::monotonic_time())), true);
        }
    });
    g.connect_cancel(move |g, _| {
        if on.take() {
            let (dx, dy) = g.offset().unwrap_or_default();
            end(&at(g, (dx, dy), (0.0, 0.0)), false);
        }
    });
    w.add_controller(g.clone());
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trembling_finger_rests_and_a_moving_one_doesnt() {
        let r = Rest::default();
        assert!(r.moved(0.0, -100.0));
        assert!(![(1.0, -102.0), (-2.0, -98.0), (3.0, -106.0)].iter().any(|(x, y)| r.moved(*x, *y)));
        assert!(r.moved(0.0, -111.0) && r.moved(0.0, -122.0));
        r.clear();
        assert!(r.moved(0.0, -122.0));
    }

    #[test]
    fn a_sheet_goes_with_a_flick_or_far_enough() {
        assert!(goes(20.0, 0.5) && goes(90.0, 0.0));
        assert!(!goes(40.0, 0.0) && !goes(200.0, -0.5));
    }

    #[test]
    fn a_finger_that_stopped_has_no_speed() {
        let s = Speed::default();
        s.begin();
        let t = s.last.get().2;
        s.step(0.0, -20.0, t + 16_000);
        s.step(0.0, -40.0, t + 32_000);
        assert!(s.end(t + 40_000).1 < -0.5);
        assert_eq!(s.end(t + 200_000), (0.0, 0.0));
    }
}
