//! How smooth it is, in numbers: `WADOS_FRAMES=1` says for each stretch of
//! moving how many frames there were, how long this program took over them,
//! and how many the screen had to wait for.

use std::cell::Cell;
use std::rc::Rc;

use gtk::{gdk, glib};

/// A pause this long ends a stretch (µs).
const PAUSE: i64 = 120_000;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Stretch {
    from: i64,
    last: i64,
    frames: u32,
    /// The time spent in this program, all of it and the longest (µs).
    spent: i64,
    worst: i64,
    /// Of the longest: styling and laying out, before anything's drawn.
    laid: i64,
    late: u32,
}

impl Stretch {
    /// A frame at `at` that took `took`, on a screen that has one every `every`. The stretch that ended, if one did.
    fn add(&mut self, at: i64, (laid, took): (i64, i64), every: i64) -> Option<Self> {
        let gap = at - self.last;
        let old = (self.frames > 0 && gap > PAUSE).then(|| std::mem::take(self));
        if self.frames == 0 {
            self.from = at;
        } else {
            self.late += u32::from(gap > every * 3 / 2);
        }
        self.last = at;
        self.frames += 1;
        self.spent += took;
        if took > self.worst {
            (self.worst, self.laid) = (took, laid);
        }
        old
    }

    fn words(&self) -> String {
        let ms = |us: i64| us as f64 / 1000.0;
        format!(
            "{} frames in {:.0} ms, {} late; {:.1} ms each, the longest {:.1} ({:.1} to lay out)",
            self.frames,
            ms(self.last - self.from),
            self.late,
            ms(self.spent) / f64::from(self.frames),
            ms(self.worst),
            ms(self.laid)
        )
    }
}

pub fn watch(clock: &gdk::FrameClock) {
    if std::env::var_os("WADOS_FRAMES").is_none() {
        return;
    }
    let (began, laid, all) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)), Rc::new(Cell::new(Stretch::default())));
    let (b, l) = (began.clone(), laid.clone());
    // After GTK's own, that was there before.
    clock.connect_layout(move |_| l.set(glib::monotonic_time()));
    clock.connect_before_paint(move |_| b.set(glib::monotonic_time()));
    let a = all.clone();
    clock.connect_after_paint(move |c| {
        let mut s = a.get();
        let every = c.refresh_info(c.frame_time()).0.max(8_000);
        let old =
            s.add(c.frame_time(), ((laid.get() - began.get()).max(0), glib::monotonic_time() - began.get()), every);
        a.set(s);
        if let Some(o) = old.filter(|o| o.frames > 3) {
            tracing::info!("moving: {}", o.words());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pause_ends_a_stretch() {
        let mut s = Stretch::default();
        assert_eq!(s.add(0, (500, 2000), 16_000), None);
        assert_eq!(s.add(16_000, (3000, 4000), 16_000), None);
        assert_eq!(s.add(48_000, (0, 3000), 16_000), None);
        let o = s.add(500_000, (0, 1000), 16_000).unwrap();
        assert_eq!((o.frames, o.late, o.worst, s.frames), (3, 1, 4000, 1));
        assert_eq!(o.words(), "3 frames in 48 ms, 1 late; 3.0 ms each, the longest 4.0 (3.0 to lay out)");
    }
}
