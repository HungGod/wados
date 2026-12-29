//! Pulled down from the top: the time, the switches, brightness and sound,
//! and what has come in.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::Icon;

use crate::drag::drag;
use crate::look::{self, clear, col, label, plain, row};
use crate::phone::Phone;
use crate::stage::Pos;

/// Turns one of its tiles on or off.
type Turn = fn(&Rc<Phone>, bool);

/// A wide bar that's filled as far as it's slid.
#[derive(Clone)]
pub struct Slider {
    pub widget: gtk::Overlay,
    scale: gtk::Scale,
    icon: Icon,
    /// When a finger last moved it (µs): what's heard just after is older than that.
    moved: Rc<Cell<i64>>,
}

impl Slider {
    pub fn new(icon: &'static str, name: &str, f: impl Fn(f64) + 'static) -> Self {
        let scale = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.05);
        scale.set_css_classes(&["slide"]);
        scale.set_draw_value(false);
        scale.update_property(&[gtk::accessible::Property::Label(name)]);
        let moved: Rc<Cell<i64>> = Rc::default();
        let m = moved.clone();
        scale.connect_change_value(move |_, _, v| {
            m.set(glib::monotonic_time());
            f(v.clamp(0.0, 1.0));
            glib::Propagation::Proceed
        });
        let icon = Icon::new(icon, 21);
        icon.set_halign(gtk::Align::Start);
        icon.set_valign(gtk::Align::Center);
        icon.set_margin_start(18);
        icon.set_can_target(false);
        let widget = gtk::Overlay::builder().child(&scale).build();
        widget.add_overlay(&icon);
        Self { widget, scale, icon, moved }
    }

    /// What it is now; not while it's being moved.
    pub fn say(&self, v: Option<f64>) {
        self.widget.set_visible(v.is_some());
        if let Some(v) = v.filter(|_| glib::monotonic_time() - self.moved.get() > 700_000) {
            self.scale.set_value(v);
        }
        // The icon is on what's filled, or beside it.
        if self.scale.value() > 0.13 {
            self.icon.add_css_class("filled");
        } else {
            self.icon.remove_css_class("filled");
        }
    }
}

/// How loud it is, over everything for a moment, when its keys are pressed.
pub struct Loud {
    pub widget: gtk::Box,
    slider: Slider,
    going: Cell<Option<glib::SourceId>>,
}

impl Loud {
    pub fn new(me: &Weak<Phone>) -> Self {
        let weak = me.clone();
        let slider = Slider::new("volume-2", "Volume", move |v| {
            if let Some(me) = weak.upgrade() {
                me.sys.set_volume(v);
                me.loud.stay(&me);
            }
        });
        let widget = row(0, "loud");
        widget.set_valign(gtk::Align::Start);
        widget.set_margin_top(44);
        widget.set_margin_start(28);
        widget.set_margin_end(28);
        slider.widget.set_hexpand(true);
        widget.append(&slider.widget);
        Self { widget, slider, going: Cell::new(None) }
    }

    pub fn show(&self, me: &Rc<Phone>) {
        self.say(me);
        if me.root.pos(&self.widget).is_none_or(|p| !p.on) {
            me.root.set(&self.widget, Pos { y: -24.0, o: 0.0, ..Pos::FULL });
        }
        me.root.glide(&self.widget, Pos::FULL, 180.0);
        self.stay(me);
    }

    fn stay(&self, me: &Rc<Phone>) {
        if let Some(id) = self.going.take() {
            id.remove();
        }
        let weak = me.weak();
        let id = glib::timeout_add_local_once(Duration::from_millis(1600), move || {
            if let Some(me) = weak.upgrade() {
                me.loud.going.set(None);
                me.root.glide(&me.loud.widget, Pos { y: -24.0, o: 0.0, ..Pos::GONE }, 200.0);
            }
        });
        self.going.set(Some(id));
    }

    pub fn say(&self, me: &Phone) {
        self.slider.say(me.sys.volume().map(|(v, muted)| if muted { 0.0 } else { v }));
    }
}

pub struct Shade {
    phone: Weak<Phone>,
    pub widget: gtk::Box,
    top: gtk::Box,
    tiles: gtk::Grid,
    light: Slider,
    loud: Slider,
    head: gtk::Box,
    notes: gtk::Box,
    scroll: gtk::ScrolledWindow,
    on: Cell<bool>,
}

impl Shade {
    pub fn new(me: &Weak<Phone>) -> Self {
        let widget = col(0, "sheetish");
        let body = col(8, "");
        body.set_margin_top(40);
        body.set_margin_start(16);
        body.set_margin_end(16);
        body.set_vexpand(true);
        let top = row(8, "");
        top.set_margin_bottom(8);
        let tiles = gtk::Grid::builder().column_homogeneous(true).row_spacing(8).column_spacing(8).build();
        let w = me.clone();
        let light = Slider::new("sun", "Brightness", move |v| {
            if let Some(me) = w.upgrade() {
                me.sys.set_screen(v);
            }
        });
        let w = me.clone();
        let loud = Slider::new("volume-2", "Volume", move |v| {
            if let Some(me) = w.upgrade() {
                me.sys.set_volume(v);
            }
        });
        let head = row(0, "");
        head.set_margin_top(14);
        let notes = col(8, "");
        notes.set_margin_bottom(46);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .vexpand(true)
            .child(&notes)
            .build();
        for w in [
            top.upcast_ref::<gtk::Widget>(),
            tiles.upcast_ref(),
            light.widget.upcast_ref(),
            loud.widget.upcast_ref(),
            head.upcast_ref(),
            scroll.upcast_ref(),
        ] {
            body.append(w);
        }
        widget.append(&body);
        let (a, b, c) = (me.clone(), me.clone(), me.clone());
        let on = Rc::new(Cell::new(false));
        let (o0, o1) = (on.clone(), on.clone());
        drag(
            &widget,
            gtk::PropagationPhase::Capture,
            move |_, y| {
                o0.set(false);
                // A list that's longer than its room scrolls.
                a.upgrade().is_some_and(|me| {
                    let v = me.shade.scroll.vadjustment();
                    let long = v.upper() > v.page_size() + 1.0;
                    !(long && me.spot(&me.shade.scroll).is_some_and(|s| y > s.y && y < s.y + s.h))
                })
            },
            move |d| {
                if d.dy < -12.0 && d.dy.abs() > d.dx.abs() {
                    o1.set(true);
                }
                if let Some(me) = b.upgrade().filter(|_| o1.get()) {
                    me.root.set(&me.shade.widget, Pos { y: d.dy.min(0.0), ..Pos::FULL });
                }
                o1.get()
            },
            move |d, _| {
                if let Some(me) = c.upgrade()
                    && on.get()
                {
                    me.shade.let_go(&me, d.dy > -90.0 && d.vy > -0.4);
                }
            },
        );
        Self { phone: me.clone(), widget, top, tiles, light, loud, head, notes, scroll, on: Cell::new(false) }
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
            // What was just said is in here too.
            me.words.quiet();
            me.sys.look_sound();
            self.fill(me);
            self.scroll.vadjustment().set_value(0.0);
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

    /// The notifications alone.
    pub fn draw_notes(&self) {
        if let Some(me) = self.phone.upgrade().filter(|_| self.on.get()) {
            self.fill_notes(&me);
        }
    }

    pub fn say_loud(&self, me: &Phone) {
        self.loud.say(me.sys.volume().map(|(v, muted)| if muted { 0.0 } else { v }));
    }

    fn fill(&self, me: &Rc<Phone>) {
        let now =
            |f: &str| glib::DateTime::now_local().and_then(|d| d.format(f)).map_or_else(|_| String::new(), Into::into);
        clear(&self.top);
        let words = col(0, "");
        words.set_hexpand(true);
        let mut under = now("%A %-d %B");
        if let Some(b) = me.sys.battery() {
            under.push_str(&format!(", {}%{}", b.percent, if b.charging { " charging" } else { "" }));
        }
        let (t, d) = (label(&now("%H:%M"), "h1"), label(&under, "mut small"));
        t.set_xalign(0.0);
        d.set_xalign(0.0);
        words.append(&t);
        words.append(&d);
        self.top.append(&words);
        let round = |icon, name: &str, f: fn(&Rc<Phone>)| {
            let weak = me.weak();
            let b = plain(
                &gtk::CenterBox::builder().center_widget(&Icon::new(icon, 22)).css_classes(["round"]).build(),
                name,
                move |_| {
                    if let Some(me) = weak.upgrade() {
                        f(&me);
                    }
                },
            );
            b.set_valign(gtk::Align::Center);
            self.top.append(&b);
        };
        round("settings", "Settings", |me| {
            if let Some(p) = look::program("settings") {
                me.open_program(p, &[], None);
            }
        });
        round("power", "Power", |me| {
            me.shade.close();
            me.power_menu();
        });

        clear(&self.tiles);
        let r = me.store.radios();
        let word = |on: bool| if on { "On".to_owned() } else { "Off".to_owned() };
        let quiet = me.store.saved(|s| s.quiet);
        let mut tiles: Vec<(&'static str, &str, String, bool, bool, Turn)> = vec![
            ("wifi", "Wi-Fi", r.wifi_name(), r.wifi == Some(true), r.wifi.is_some(), |me, on| me.link.set_wifi(on)),
            ("bluetooth", "Bluetooth", r.bt_name(), r.bt == Some(true), r.bt.is_some(), |me, on| {
                me.link.set_bluetooth(on);
            }),
            ("moon", "Quiet", word(quiet), quiet, true, |me, on| {
                me.store.save(|s| s.quiet = on);
                me.shade.draw();
            }),
        ];
        if let Some(l) = me.sys.torch() {
            let on = l.now > 0;
            tiles.push(("flashlight", "Flashlight", word(on), on, true, |me, on| {
                me.sys.set_torch(on);
                // The lamp says so itself, a moment after.
                let weak = me.weak();
                glib::timeout_add_local_once(Duration::from_millis(150), move || {
                    if let Some(me) = weak.upgrade() {
                        me.shade.draw();
                    }
                });
            }));
        }
        // Focus is for the wadspace you're in.
        let left = me.focus_left();
        if me.at().id().is_some() || left.is_some() {
            let on = left.is_some();
            tiles.push(("timer", "Focus", left.unwrap_or_else(|| "Off".into()), on, !on, |me, _| {
                let t = me.at();
                me.shade.close();
                if let Some(id) = t.id() {
                    me.focus_sheet(id);
                }
            }));
        }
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
            self.tiles.attach(&b, i % 2, i / 2, 1, 1);
        }
        self.light.say(me.sys.screen().map(|l| l.level()));
        self.say_loud(me);
        self.fill_notes(me);
    }

    fn fill_notes(&self, me: &Rc<Phone>) {
        clear(&self.head);
        let weak = me.weak();
        crate::notes::fill(&self.notes, &me.notes, 50, false, move |n| {
            if let Some(me) = weak.upgrade() {
                me.note_tapped(n);
            }
        });
        let any = !me.notes.list().is_empty();
        let l = label(if any { "Notifications" } else { "No notifications" }, "mut strong");
        l.set_xalign(0.0);
        l.set_hexpand(true);
        self.head.append(&l);
        if any {
            let weak = me.weak();
            let b = plain(&label("Clear all", "strong"), "Clear all", move |_| {
                if let Some(me) = weak.upgrade() {
                    me.notes.clear();
                }
            });
            b.set_size_request(-1, 40);
            self.head.append(&b);
        }
    }
}
