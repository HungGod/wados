//! Pulled down from the top: the time, the switches, brightness and sound,
//! and what has come in.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::Icon;

use crate::drag::drag;
use crate::look::{self, col, label, plain, row};
use crate::phone::Phone;
use crate::stage::Pos;

/// What a tap on a tile does; whether it's on.
type Turn = fn(&Rc<Phone>, bool);

/// A switch: its icon, its name, and how it is now.
struct Tile {
    button: gtk::Button,
    face: gtk::Box,
    under: gtk::Label,
    on: Rc<Cell<bool>>,
}

impl Tile {
    fn new(me: &Weak<Phone>, icon: &'static str, name: &str, f: Turn) -> Self {
        let face = row(12, "qs");
        face.append(&Icon::new(icon, 22));
        let w = col(0, "");
        w.set_valign(gtk::Align::Center);
        let (n, under) = (label(name, "strong"), label("", "small sub"));
        for l in [&n, &under] {
            l.set_xalign(0.0);
            l.set_max_width_chars(12);
            w.append(l);
        }
        face.append(&w);
        let on = Rc::new(Cell::new(false));
        let (weak, now) = (me.clone(), on.clone());
        let button = plain(&face, name, move |_| {
            if let Some(me) = weak.upgrade() {
                f(&me, !now.get());
            }
        });
        Self { button, face, under, on }
    }

    fn say(&self, there: bool, on: bool, how: &str) {
        self.button.set_sensitive(there);
        self.under.set_label(how);
        if self.on.replace(on) != on {
            if on { self.face.add_css_class("on") } else { self.face.remove_css_class("on") }
        }
    }
}

const WIFI: usize = 0;
const BLUETOOTH: usize = 1;
const FOCUS: usize = 2;
const QUIET: usize = 3;
const TORCH: usize = 4;
const SAVER: usize = 5;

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
        let icon = Icon::new(icon, 20);
        icon.set_halign(gtk::Align::Start);
        icon.set_valign(gtk::Align::Center);
        icon.set_margin_start(16);
        icon.set_can_target(false);
        let widget = gtk::Overlay::builder().child(&scale).build();
        widget.add_overlay(&icon);
        Self { widget, scale, icon, moved }
    }

    /// Its icon, dark on what's filled.
    fn shade_icon(&self) {
        if self.scale.value() > 0.13 {
            self.icon.add_css_class("filled");
        } else {
            self.icon.remove_css_class("filled");
        }
    }

    /// What it is now; not while it's being moved.
    pub fn say(&self, v: Option<f64>) {
        self.widget.set_visible(v.is_some());
        if let Some(v) = v.filter(|_| glib::monotonic_time() - self.moved.get() > 700_000) {
            self.scale.set_value(v);
        }
        self.shade_icon();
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
    time: gtk::Label,
    under: gtk::Label,
    tiles: Vec<Tile>,
    light: Slider,
    loud: Slider,
    head: gtk::Box,
    none: gtk::Label,
    notes: gtk::Box,
    scroll: gtk::ScrolledWindow,
    on: Cell<bool>,
    /// What the notifications are drawn from: drawn again only when that's something else.
    shown: RefCell<String>,
}

impl Shade {
    pub fn new(me: &Weak<Phone>) -> Self {
        let widget = col(0, "sheetish");
        let body = col(8, "");
        body.set_margin_top(40);
        body.set_margin_start(16);
        body.set_margin_end(16);
        body.set_vexpand(true);
        let top = row(4, "");
        top.set_margin_bottom(4);
        top.set_margin_start(4);
        let words = col(0, "");
        words.set_hexpand(true);
        let (time, under) = (label("", "h1"), label("", "mut small"));
        for l in [&time, &under] {
            l.set_xalign(0.0);
            words.append(l);
        }
        top.append(&words);
        let round = |icon, name: &str, f: fn(&Rc<Phone>)| {
            let weak = me.clone();
            let b = plain(
                &gtk::CenterBox::builder().center_widget(&Icon::new(icon, 22)).css_classes(["ib"]).build(),
                name,
                move |_| {
                    if let Some(me) = weak.upgrade() {
                        f(&me);
                    }
                },
            );
            b.set_valign(gtk::Align::Center);
            top.append(&b);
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
        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(8).column_spacing(8).build();
        // In the order they're WIFI, BLUETOOTH and so on.
        let tiles = vec![
            Tile::new(me, "wifi", "Wi-Fi", |me, on| me.link.set_wifi(on)),
            Tile::new(me, "bluetooth", "Bluetooth", |me, on| me.link.set_bluetooth(on)),
            Tile::new(me, "timer", "Focus", |me, _| {
                me.shade.close();
                me.focus_somewhere();
            }),
            Tile::new(me, "ban", "Quiet", |me, on| me.set_quiet(on)),
            Tile::new(me, "flashlight", "Flashlight", |me, _| me.turn_torch()),
            Tile::new(me, "leaf", "Battery saver", |me, on| me.set_saver(on)),
        ];
        for (i, t) in (0..).zip(&tiles) {
            grid.attach(&t.button, i % 2, i / 2, 1, 1);
        }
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
        head.set_margin_top(12);
        let l = label("Notifications", "mut strong");
        l.set_xalign(0.0);
        l.set_hexpand(true);
        head.append(&l);
        let weak = me.clone();
        let clear_all = plain(&label("Clear all", ""), "Clear all", move |_| {
            if let Some(me) = weak.upgrade() {
                me.notes.clear();
            }
        });
        clear_all.add_css_class("chip");
        clear_all.add_css_class("low");
        clear_all.set_valign(gtk::Align::Center);
        head.append(&clear_all);
        let none = label("No notifications", "mut strong");
        none.set_margin_top(34);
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
            grid.upcast_ref(),
            light.widget.upcast_ref(),
            loud.widget.upcast_ref(),
            head.upcast_ref(),
            none.upcast_ref(),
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
        Self {
            phone: me.clone(),
            widget,
            time,
            under,
            tiles,
            light,
            loud,
            head,
            none,
            notes,
            scroll,
            on: Cell::new(false),
            shown: RefCell::default(),
        }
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
            me.root.glide(&self.widget, Pos::FULL, 300.0);
        } else {
            me.root.glide(&self.widget, Pos { y: -me.size().1, ..Pos::GONE }, 300.0);
        }
        me.changed();
    }

    /// Whether it was open.
    pub fn close(&self) -> bool {
        let was = self.on.replace(false);
        if let Some(me) = self.phone.upgrade().filter(|_| was) {
            me.root.glide(&self.widget, Pos { y: -me.size().1, ..Pos::GONE }, 300.0);
        }
        was
    }

    /// As it is now, on the screen or not: it's there at once when it's pulled down.
    pub fn draw(&self) {
        if let Some(me) = self.phone.upgrade() {
            self.fill(&me);
            me.root.warm(&self.widget);
        }
    }

    /// The notifications alone.
    pub fn draw_notes(&self) {
        if let Some(me) = self.phone.upgrade() {
            self.fill_notes(&me);
            me.root.warm(&self.widget);
        }
    }

    pub fn say_loud(&self, me: &Phone) {
        self.loud.say(me.sys.volume().map(|(v, muted)| if muted { 0.0 } else { v }));
    }

    fn fill(&self, me: &Rc<Phone>) {
        let now =
            |f: &str| glib::DateTime::now_local().and_then(|d| d.format(f)).map_or_else(|_| String::new(), Into::into);
        let mut under = now("%A %-d %B");
        if let Some(b) = me.sys.battery() {
            under.push_str(&format!(", {}%{}", b.percent, if b.charging { " charging" } else { "" }));
        }
        self.time.set_label(&now("%H:%M"));
        self.under.set_label(&under);
        let r = me.store.radios();
        let word = |on: bool| if on { "On" } else { "Off" };
        let (quiet, saver) = me.store.saved(|s| (s.quiet, s.saver));
        let t = &self.tiles;
        t[WIFI].say(r.wifi.is_some(), r.wifi == Some(true), &r.wifi_name());
        t[BLUETOOTH].say(r.bt.is_some(), r.bt == Some(true), &r.bt_name());
        let left = me.focus_left();
        let words = left.as_ref().map_or_else(|| "Off".to_owned(), |l| format!("{l} left"));
        t[FOCUS].say(true, left.is_some(), &words);
        t[QUIET].say(true, quiet, word(quiet));
        let lamp = me.sys.torch().map(|l| l.now > 0);
        t[TORCH].say(lamp.is_some(), lamp == Some(true), lamp.map_or("Not there", word));
        t[SAVER].say(true, saver, word(saver));
        self.light.say(me.sys.screen().map(|l| l.level()));
        self.say_loud(me);
        self.fill_notes(me);
    }

    fn fill_notes(&self, me: &Rc<Phone>) {
        let list = me.notes.list();
        let now = format!("{} {}", list.len(), crate::notes::how(&list));
        if *self.shown.borrow() == now {
            return;
        }
        self.shown.replace(now);
        self.head.set_visible(!list.is_empty());
        self.none.set_visible(list.is_empty());
        let weak = me.weak();
        crate::notes::fill(&self.notes, &me.notes, 50, false, move |n| {
            if let Some(me) = weak.upgrade() {
                me.note_tapped(n);
            }
        });
    }
}
