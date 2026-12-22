//! The launcher's layout, in points, from the screen's size (no GTK): under
//! the desktop's bar, its tabs, then what's typed to find one, all in the
//! middle; the row of square cards (the one in focus in the middle) and its
//! buttons in the middle of what's left.

/// A card beside the one in focus is this much of its size.
pub const SIDE: f64 = 0.62;
/// The tabs' height, and the find field's.
pub const BAR_H: f64 = 44.0;
pub const FIND_H: f64 = 40.0;
/// The buttons, with their names under them, and the room over them.
const ACTS: f64 = 90.0;
const ACTS_GAP: f64 = 26.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// The screen.
    pub w: f64,
    pub h: f64,
    /// The tabs' top.
    pub bar_top: f64,
    /// The find field's.
    pub find_top: f64,
    /// The card in focus's side.
    pub side: f64,
    /// The cards' top (the one in focus's).
    pub row_top: f64,
}

impl Layout {
    pub fn new(w: f64, h: f64) -> Self {
        let bar_top = crate::machine::BAR as f64 + 18.0;
        let find_top = bar_top + BAR_H + 12.0;
        let from = find_top + FIND_H + 24.0;
        let room = h - from - 24.0;
        let side = (h * 0.4).min(room - ACTS - ACTS_GAP).min(w * 0.3).clamp(130.0, 380.0).round();
        let row_top = (from + ((room - side - ACTS - ACTS_GAP) / 2.0).max(0.0)).round();
        Self { w, h, bar_top, find_top, side, row_top }
    }

    /// The buttons' top.
    pub fn acts_top(&self) -> f64 {
        self.row_top + self.side + ACTS_GAP
    }

    /// The tabs' text size.
    pub fn tab_font(&self) -> f64 {
        (self.h * 0.021).clamp(15.0, 21.0)
    }

    /// Where a card `d` places from the one in focus is (`d` fractional
    /// while the row moves).
    pub fn place(&self, d: f64) -> Placed {
        place(d, self.side)
    }
}

/// A card's place: its middle's offset from the screen's, its scale and opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub x: f64,
    pub scale: f64,
    pub opacity: f64,
}

/// Where a card `d` places from the one in focus is, for side `s`: the one
/// in focus at the middle, full size; the others 62% of it, 40 from it and
/// 24 apart, fading out past the third.
pub fn place(d: f64, s: f64) -> Placed {
    let a = d.abs();
    let first = s / 2.0 + 40.0 + s * SIDE / 2.0;
    let x = if a <= 1.0 { a * first } else { first + (a - 1.0) * (s * SIDE + 24.0) };
    let scale = 1.0 - (1.0 - SIDE) * a.min(1.0);
    let opacity = if a <= 1.0 {
        1.0 - 0.32 * a
    } else if a <= 3.0 {
        0.8 - 0.12 * a
    } else {
        (0.44 * (4.0 - a)).max(0.0)
    };
    Placed { x: x * d.signum(), scale, opacity }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn everything_fits_between_the_bar_and_the_bottom() {
        for (w, h) in [(1500.0, 1000.0), (1920.0, 1080.0), (1280.0, 800.0), (1024.0, 600.0), (3440.0, 1440.0)] {
            let l = Layout::new(w, h);
            assert!(l.bar_top > crate::machine::BAR as f64, "{w}x{h}");
            assert!(l.find_top >= l.bar_top + BAR_H && l.row_top >= l.find_top + FIND_H, "{w}x{h}");
            assert!(l.acts_top() + ACTS <= h, "{w}x{h}: {l:?}");
        }
        assert_eq!(Layout::new(1500.0, 1000.0).side, 380.0);
    }

    #[test]
    fn cards_sit_as_the_spikes_do() {
        let s = 380.0;
        assert_eq!(place(0.0, s), Placed { x: 0.0, scale: 1.0, opacity: 1.0 });
        let one = place(1.0, s);
        assert!(near(one.x, 190.0 + 40.0 + 117.8) && near(one.scale, SIDE) && near(one.opacity, 0.68));
        let left = place(-2.0, s);
        assert!(near(left.x, -(347.8 + 235.6 + 24.0)) && near(left.opacity, 0.56));
        assert!(near(place(3.0, s).opacity, 0.44));
        assert_eq!(place(4.0, s).opacity, 0.0);
        assert_eq!(place(7.0, s).opacity, 0.0);
        // Moving, it's in between.
        let half = place(0.5, s);
        assert!(near(half.x, 347.8 / 2.0) && near(half.scale, 0.81) && near(half.opacity, 0.84));
    }
}
