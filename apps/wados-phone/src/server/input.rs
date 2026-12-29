//! Fingers, a mouse and keys, for the apps.

use smithay::backend::input::{Axis, AxisSource, ButtonState, KeyState, TouchSlot};
use smithay::input::keyboard::{FilterResult, Keycode};
use smithay::input::pointer::{self, AxisFrame, ButtonEvent};
use smithay::input::touch::{self, DownEvent, UpEvent};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, SERIAL_COUNTER};

use super::{Id, Server};

/// The fingers that are down on an app, by the slot each has.
#[derive(Default)]
pub(super) struct Touches(Vec<u32>);

/// What a finger does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touch {
    Down(f64, f64),
    Move(f64, f64),
    Up,
}

impl Server {
    /// Closes the open menus a tap at `hit` is beside. Whether there were any: that tap does nothing else.
    fn beside(&mut self, hit: Option<&(WlSurface, Point<f64, Logical>, bool)>) -> bool {
        if hit.is_some_and(|h| h.2) || !self.popups.iter().any(|p| p.grab) {
            return false;
        }
        for p in self.popups.iter().rev().filter(|p| p.grab) {
            p.surface.send_popup_done();
        }
        true
    }

    /// A finger on an app, in the app's own points.
    pub fn touch(&mut self, id: Id, finger: u32, t: Touch) {
        let Some(touch) = self.seat.get_touch() else { return };
        let (slot, time) = (TouchSlot::from(Some(finger)), self.now());
        let down = self.touches.0.contains(&finger);
        match t {
            Touch::Down(x, y) if !down => {
                let p = Point::from((x, y));
                let hit = self.under(id, p);
                if self.beside(hit.as_ref()) {
                    return;
                }
                self.touches.0.push(finger);
                let e = DownEvent { slot, location: p, serial: SERIAL_COUNTER.next_serial(), time };
                touch.down(self, hit.map(|h| (h.0, h.1)), &e);
            }
            Touch::Move(x, y) if down => {
                touch.motion(self, None, &touch::MotionEvent { slot, location: (x, y).into(), time });
            }
            Touch::Up if down => {
                self.touches.0.retain(|f| *f != finger);
                touch.up(self, &UpEvent { slot, serial: SERIAL_COUNTER.next_serial(), time });
            }
            _ => return,
        }
        touch.frame(self);
    }

    /// The shell took the fingers for a gesture of its own: the app forgets them.
    pub fn untouch(&mut self) {
        if self.touches.0.is_empty() {
            return;
        }
        self.touches.0.clear();
        if let Some(t) = self.seat.get_touch() {
            t.cancel(self);
        }
    }

    /// The mouse over an app.
    pub fn point(&mut self, id: Id, x: f64, y: f64) {
        let Some(m) = self.seat.get_pointer() else { return };
        let p = Point::from((x, y));
        let hit = self.under(id, p).map(|h| (h.0, h.1));
        let e = pointer::MotionEvent { location: p, serial: SERIAL_COUNTER.next_serial(), time: self.now() };
        m.motion(self, hit, &e);
        m.frame(self);
    }

    /// One of the mouse's buttons, where the mouse is.
    pub fn button(&mut self, id: Id, button: u32, down: bool) {
        let Some(m) = self.seat.get_pointer() else { return };
        let hit = self.under(id, m.current_location());
        if down && self.beside(hit.as_ref()) {
            return;
        }
        let state = if down { ButtonState::Pressed } else { ButtonState::Released };
        m.button(self, &ButtonEvent { serial: SERIAL_COUNTER.next_serial(), time: self.now(), button, state });
        m.frame(self);
    }

    pub fn wheel(&mut self, dx: f64, dy: f64) {
        let Some(m) = self.seat.get_pointer() else { return };
        let mut f = AxisFrame::new(self.now()).source(AxisSource::Wheel);
        for (axis, v) in [(Axis::Horizontal, dx), (Axis::Vertical, dy)] {
            if v != 0.0 {
                f = f.value(axis, v * 15.0).v120(axis, (v * 120.0) as i32);
            }
        }
        m.axis(self, f);
        m.frame(self);
    }

    /// A key, by its XKB code, for the window that has the keys.
    pub fn key(&mut self, code: u32, down: bool) {
        let Some(k) = self.seat.get_keyboard() else { return };
        let state = if down { KeyState::Pressed } else { KeyState::Released };
        let (serial, time) = (SERIAL_COUNTER.next_serial(), self.now());
        k.input::<(), _>(self, Keycode::new(code), state, serial, time, |_, _, _| FilterResult::Forward);
    }

    /// A key pressed and let go.
    pub fn tap_key(&mut self, code: u32) {
        self.key(code, true);
        self.key(code, false);
    }
}
