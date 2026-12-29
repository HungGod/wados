//! One finger that pulls something.

use std::cell::Cell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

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
    let at = |g: &gtk::GestureDrag, dx: f64, dy: f64, (vx, vy): (f64, f64)| {
        let (x, y) = g.start_point().unwrap_or_default();
        Drag { x: x + dx, y: y + dy, dx, dy, vx, vy }
    };
    let (s, o) = (speed.clone(), on.clone());
    g.connect_drag_begin(move |g, x, y| {
        s.begin();
        o.set(start(x, y));
        if !o.get() {
            g.set_state(gtk::EventSequenceState::Denied);
        }
    });
    let (s, o) = (speed.clone(), on.clone());
    g.connect_drag_update(move |g, dx, dy| {
        if !o.get() {
            return;
        }
        s.step(dx, dy, glib::monotonic_time());
        if mv(&at(g, dx, dy, s.v.get())) {
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    });
    let (s, o, e) = (speed.clone(), on.clone(), end.clone());
    g.connect_drag_end(move |g, dx, dy| {
        if o.take() {
            e(&at(g, dx, dy, s.end(glib::monotonic_time())), true);
        }
    });
    g.connect_cancel(move |g, _| {
        if on.take() {
            let (dx, dy) = g.offset().unwrap_or_default();
            end(&at(g, dx, dy, (0.0, 0.0)), false);
        }
    });
    w.add_controller(g.clone());
    g
}

#[cfg(test)]
mod tests {
    use super::*;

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
