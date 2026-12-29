//! Pulled down from the top: the time, the switches, brightness and sound.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::Icon;

use crate::drag::drag;
use crate::look::{self, clear, col, label, plain, row};
use crate::phone::Phone;
use crate::stage::Pos;

/// Turns one of its tiles on or off.
type Turn = fn(&Rc<Phone>, bool);

pub struct Shade {
    phone: Weak<Phone>,
    pub widget: gtk::Box,
    body: gtk::Box,
    on: Cell<bool>,
}

impl Shade {
    pub fn new(me: &Weak<Phone>) -> Self {
        let widget = col(0, "sheetish");
        let body = col(8, "");
        body.set_margin_top(40);
        body.set_margin_start(16);
        body.set_margin_end(16);
        widget.append(&body);
        let (b, c) = (me.clone(), me.clone());
        drag(
            &widget,
            gtk::PropagationPhase::Capture,
            |_, _| true,
            move |d| {
                let up = d.dy < -12.0 && d.dy.abs() > d.dx.abs();
                if let Some(me) = b.upgrade().filter(|_| up) {
                    me.root.set(&me.shade.widget, Pos { y: d.dy, ..Pos::FULL });
                }
                up
            },
            move |d, _| {
                if let Some(me) = c.upgrade()
                    && d.dy < -12.0
                {
                    me.shade.let_go(&me, d.dy > -90.0 && d.vy > -0.4);
                }
            },
        );
        Self { phone: me.clone(), widget, body, on: Cell::new(false) }
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    pub fn pull(&self, me: &Rc<Phone>, dy: f64) {
        let h = me.size().1;
        self.begin(me);
        me.root.set(&self.widget, Pos { y: (-h + dy * 1.8).clamp(-h, 0.0), ..Pos::FULL });
    }

    fn begin(&self, me: &Rc<Phone>) {
        if me.root.pos(&self.widget).is_none_or(|p| !p.on) {
            self.fill(me);
            me.root.set(&self.widget, Pos { y: -me.size().1, ..Pos::FULL });
        }
    }

    pub fn let_go(&self, me: &Rc<Phone>, open: bool) {
        self.on.set(open);
        if open {
            self.begin(me);
            me.root.glide(&self.widget, Pos::FULL, 380.0);
        } else {
            me.root.glide(&self.widget, Pos { y: -me.size().1, ..Pos::GONE }, 380.0);
        }
        me.changed();
    }

    /// Whether it was open.
    pub fn close(&self) -> bool {
        let was = self.on.replace(false);
        if let Some(me) = self.phone.upgrade().filter(|_| was) {
            me.root.glide(&self.widget, Pos { y: -me.size().1, ..Pos::GONE }, 380.0);
        }
        was
    }

    pub fn draw(&self) {
        if let Some(me) = self.phone.upgrade().filter(|_| self.on.get()) {
            self.fill(&me);
        }
    }

    fn fill(&self, me: &Rc<Phone>) {
        let now =
            |f: &str| glib::DateTime::now_local().and_then(|d| d.format(f)).map_or_else(|_| String::new(), Into::into);
        clear(&self.body);
        let top = row(4, "");
        let words = col(0, "");
        words.set_hexpand(true);
        let (t, d) = (label(&now("%H:%M"), "h1"), label(&now("%A %-d %B"), "mut small"));
        t.set_xalign(0.0);
        d.set_xalign(0.0);
        words.append(&t);
        words.append(&d);
        top.append(&words);
        let weak = me.weak();
        let set = plain(
            &gtk::CenterBox::builder().center_widget(&Icon::new("settings", 22)).css_classes(["round"]).build(),
            "Settings",
            move |_| {
                if let (Some(me), Some(p)) = (weak.upgrade(), look::program("settings")) {
                    me.open_program(p, &[], None);
                }
            },
        );
        set.set_valign(gtk::Align::Center);
        top.append(&set);
        top.set_margin_bottom(8);
        self.body.append(&top);
        let r = me.store.radios();
        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(8).column_spacing(8).build();
        let tiles: [(&'static str, &str, String, bool, bool, Turn); 2] = [
            ("wifi", "Wi-Fi", r.wifi_name(), r.wifi == Some(true), r.wifi.is_some(), |me, on| me.link.set_wifi(on)),
            ("bluetooth", "Bluetooth", r.bt_name(), r.bt == Some(true), r.bt.is_some(), |me, on| {
                me.link.set_bluetooth(on);
            }),
        ];
        for (i, (icon, name, state, on, there, f)) in (0..).zip(tiles) {
            let b = row(12, if on { "qs on" } else { "qs" });
            b.append(&Icon::new(icon, 22));
            let w = col(0, "");
            w.set_valign(gtk::Align::Center);
            for (t, c) in [(name, "strong"), (state.as_str(), "small sub")] {
                let l = label(t, c);
                l.set_xalign(0.0);
                l.set_max_width_chars(12);
                w.append(&l);
            }
            b.append(&w);
            let weak = me.weak();
            let b = plain(&b, name, move |_| {
                if let Some(me) = weak.upgrade() {
                    f(&me, !on);
                }
            });
            b.set_sensitive(there);
            grid.attach(&b, i % 2, i / 2, 1, 1);
        }
        self.body.append(&grid);
    }
}
