//! An app's window, as a widget: its picture from the [`server`](crate::server),
//! and the fingers on it back to it.

use std::cell::{Cell, OnceCell, RefCell};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene};

use crate::server::{Handle, Id, Touch};

/// The status bar's room, and the bottom line's.
pub const TOP: i32 = 34;
pub const BOTTOM: i32 = 26;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct View {
        pub(super) handle: OnceCell<Handle>,
        pub(super) win: Cell<Option<Id>>,
        /// It has the whole screen, under the status bar too.
        pub(super) full: Cell<bool>,
        /// What the keyboard takes at the bottom.
        pub(super) keys: Cell<i32>,
        /// The mouse is a finger (on a computer).
        pub(super) finger: Cell<bool>,
        pub(super) fingers: RefCell<Vec<Option<gdk::EventSequence>>>,
        pub(super) drawn: Cell<bool>,
        pub(super) clock: RefCell<Option<(gdk::FrameClock, glib::SignalHandlerId)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for View {
        const NAME: &'static str = "WadosPhoneView";
        type Type = super::View;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for View {}

    impl WidgetImpl for View {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, _: i32, _: i32, _: i32) {
            self.obj().fit();
        }

        fn realize(&self) {
            self.parent_realize();
            let Some(clock) = self.obj().frame_clock() else { return };
            let me = self.obj().downgrade();
            let id = clock.connect_after_paint(move |_| {
                if let Some(me) = me.upgrade()
                    && me.imp().drawn.take()
                    && let (Some(h), Some(w)) = (me.imp().handle.get(), me.imp().win.get())
                {
                    h.with(|s| s.presented(w));
                }
            });
            self.clock.replace(Some((clock, id)));
        }

        fn unrealize(&self) {
            if let Some((clock, id)) = self.clock.take() {
                clock.disconnect(id);
            }
            self.parent_unrealize();
        }

        fn snapshot(&self, snap: &gtk::Snapshot) {
            let (Some(h), Some(w)) = (self.handle.get(), self.win.get()) else { return };
            let o = self.obj();
            let (_, y, rw, rh) = o.room();
            snap.push_clip(&graphene::Rect::new(0.0, y as f32, rw as f32, rh as f32));
            snap.save();
            snap.translate(&graphene::Point::new(0.0, y as f32));
            h.server.borrow().draw(w, snap);
            snap.restore();
            snap.pop();
            self.drawn.set(true);
        }
    }
}

glib::wrapper! {
    pub struct View(ObjectSubclass<imp::View>) @extends gtk::Widget, @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl View {
    pub fn new(handle: &Handle, full: bool, finger: bool) -> Self {
        let v: Self = glib::Object::builder().build();
        let _ = v.imp().handle.set(handle.clone());
        v.imp().full.set(full);
        v.imp().finger.set(finger);
        let c = gtk::EventControllerLegacy::new();
        let me = v.downgrade();
        c.connect_event(move |_, e| {
            let Some(v) = me.upgrade() else { return glib::Propagation::Proceed };
            if v.event(e) { glib::Propagation::Stop } else { glib::Propagation::Proceed }
        });
        v.add_controller(c);
        v
    }

    pub fn window(&self) -> Option<Id> {
        self.imp().win.get()
    }

    pub fn show(&self, w: Id) {
        self.imp().win.set(Some(w));
        self.fit();
        self.queue_draw();
    }

    /// What the keyboard covers.
    pub fn set_keys(&self, h: i32) {
        if self.imp().keys.replace(h) != h {
            self.fit();
        }
    }

    fn room(&self) -> (i32, i32, i32, i32) {
        let i = self.imp();
        let (top, bottom) = if i.full.get() { (0, 0) } else { (TOP, BOTTOM) };
        (0, top, self.width(), self.height() - top - bottom.max(i.keys.get()))
    }

    fn fit(&self) {
        let (_, _, w, h) = self.room();
        let (Some(handle), Some(id)) = (self.imp().handle.get(), self.window()) else { return };
        if w > 0 && h > 0 {
            handle.with(|s| s.set_room(id, w, h));
        }
    }

    /// Where an event is, in the app's own points.
    fn at(&self, e: &gdk::Event) -> Option<(f64, f64)> {
        let (x, y) = e.position()?;
        let native = self.native()?;
        let (nx, ny) = native.surface_transform();
        let p = graphene::Point::new((x - nx) as f32, (y - ny) as f32);
        let p = native.compute_point(self, &p)?;
        Some((f64::from(p.x()), f64::from(p.y()) - f64::from(self.room().1)))
    }

    /// A finger's number: the lowest one that's free, as phones do.
    fn finger(&self, seq: &gdk::EventSequence, new: bool) -> Option<u32> {
        let mut f = self.imp().fingers.borrow_mut();
        let i = match f.iter().position(|s| s.as_ref() == Some(seq)) {
            Some(i) => i,
            None if new => match f.iter().position(Option::is_none) {
                Some(i) => {
                    f[i] = Some(seq.clone());
                    i
                }
                None => {
                    f.push(Some(seq.clone()));
                    f.len() - 1
                }
            },
            None => return None,
        };
        u32::try_from(i).ok()
    }

    fn event(&self, e: &gdk::Event) -> bool {
        use gdk::EventType as T;
        let (Some(h), Some(w)) = (self.imp().handle.get(), self.window()) else { return false };
        let at = self.at(e);
        let kind = e.event_type();
        match kind {
            T::TouchBegin | T::TouchUpdate | T::TouchEnd => {
                let Some((x, y)) = at else { return false };
                let seq = e.event_sequence();
                let Some(n) = self.finger(&seq, kind == T::TouchBegin) else { return false };
                let t = match kind {
                    T::TouchBegin => Touch::Down(x, y),
                    T::TouchUpdate => Touch::Move(x, y),
                    _ => Touch::Up,
                };
                if kind == T::TouchEnd {
                    self.imp().fingers.borrow_mut()[n as usize] = None;
                }
                h.with(|s| s.touch(w, n, t));
            }
            T::TouchCancel => {
                self.imp().fingers.borrow_mut().clear();
                h.with(crate::server::Server::untouch);
            }
            T::ButtonPress | T::ButtonRelease => {
                let Some(b) = e.downcast_ref::<gdk::ButtonEvent>().map(gdk::ButtonEvent::button) else { return false };
                let down = kind == T::ButtonPress;
                if self.imp().finger.get() {
                    let Some((x, y)) = at.filter(|_| b == 1) else { return false };
                    h.with(|s| s.touch(w, 0, if down { Touch::Down(x, y) } else { Touch::Up }));
                } else {
                    // GTK's numbers to the kernel's.
                    let code = match b {
                        1 => 0x110,
                        2 => 0x112,
                        3 => 0x111,
                        n => 0x110 + n - 5,
                    };
                    h.with(|s| s.button(w, code, down));
                }
            }
            T::MotionNotify => {
                let Some((x, y)) = at else { return false };
                let finger = self.imp().finger.get();
                h.with(|s| if finger { s.touch(w, 0, Touch::Move(x, y)) } else { s.point(w, x, y) });
            }
            T::Scroll => {
                let Some(s) = e.downcast_ref::<gdk::ScrollEvent>() else { return false };
                let (dx, dy) = match s.direction() {
                    gdk::ScrollDirection::Up => (0.0, -1.0),
                    gdk::ScrollDirection::Down => (0.0, 1.0),
                    gdk::ScrollDirection::Left => (-1.0, 0.0),
                    gdk::ScrollDirection::Right => (1.0, 0.0),
                    _ => s.deltas(),
                };
                let Some((x, y)) = at else { return false };
                h.with(|s| {
                    s.point(w, x, y);
                    s.wheel(dx, dy);
                });
            }
            _ => return false,
        }
        true
    }
}
