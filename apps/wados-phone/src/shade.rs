//! Pulled down from the top: the time, the switches, brightness and sound,
//! and what has come in.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::{Icon, clock};

use crate::drag::{drag, sheet};
use crate::look::{col, label, plain, row};
use crate::phone::Phone;
use crate::playing::Playing;
use crate::stage::Pos;

/// What a tap on a tile does; whether it's on.
type Turn = fn(&Rc<Phone>, bool);

/// Whether only what's safe in anybody's hands is there: the light, the sound,
/// the flashlight. Not what cuts the phone off, nor what has come in.
pub fn shut(me: &Phone) -> bool {
    me.lock.is_on() || me.setup.get()
}

/// A switch: its icon, its name, and how it is now.
struct Tile {
    button: gtk::Button,
    face: gtk::Box,
    under: gtk::Label,
    on: Rc<Cell<bool>>,
}

impl Tile {
    fn new(me: &Weak<Phone>, icon: &'static str, name: &str, safe: bool, f: Turn) -> Self {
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
            if let Some(me) = weak.upgrade().filter(|me| safe || !shut(me)) {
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
        let f = Rc::new(f);
        let g = f.clone();
        scale.connect_change_value(move |_, _, v| {
            m.set(glib::monotonic_time());
            g(v.clamp(0.0, 1.0));
            glib::Propagation::Proceed
        });
        // A finger slides it along from where it is, or taps where it should
        // be; one that goes up or down isn't for it.
        scale.set_can_target(false);
        let icon = Icon::new(icon, 20);
        icon.set_halign(gtk::Align::Start);
        icon.set_valign(gtk::Align::Center);
        icon.set_margin_start(16);
        icon.set_can_target(false);
        let widget = gtk::Overlay::builder().child(&scale).build();
        widget.add_overlay(&icon);
        let (on, v0) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(0.0)));
        let to = {
            let (s, m) = (scale.clone(), moved.clone());
            move |v: f64| {
                let v = v.clamp(0.0, 1.0);
                m.set(glib::monotonic_time());
                s.set_value(v);
                f(v);
            }
        };
        let (s, o, v, to2) = (scale.clone(), on.clone(), v0.clone(), to.clone());
        let (s0, o0, v00) = (scale.clone(), on.clone(), v0);
        let wide = move || f64::from(s0.width().max(1));
        let wide2 = wide.clone();
        drag(
            &widget,
            gtk::PropagationPhase::Bubble,
            move |_, _| {
                o0.set(false);
                v00.set(s.value());
                true
            },
            move |d| {
                if !on.get() && d.dx.abs() > 5.0 && d.dx.abs() > d.dy.abs() {
                    on.set(true);
                }
                if on.get() {
                    to(v.get() + d.dx / wide());
                }
                on.get()
            },
            move |d, whole| {
                if whole && !o.get() && d.dx.hypot(d.dy) < 6.0 {
                    to2(d.x / wide2());
                }
            },
        );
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
    gear: gtk::Button,
    tiles: Vec<Tile>,
    light: Slider,
    loud: Slider,
    playing: Playing,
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
            b
        };
        let gear = round("settings", "Settings", |me| {
            if !shut(me) {
                me.settings(None);
            }
        });
        round("power", "Power", |me| {
            me.shade.close();
            me.power_menu();
        });
        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(8).column_spacing(8).build();
        // In the order they're WIFI, BLUETOOTH and so on.
        let tiles = vec![
            Tile::new(me, "wifi", "Wi-Fi", false, |me, on| me.link.set_wifi(on)),
            Tile::new(me, "bluetooth", "Bluetooth", false, |me, on| me.link.set_bluetooth(on)),
            Tile::new(me, "timer", "Focus", false, |me, _| {
                me.shade.close();
                me.focus_somewhere();
            }),
            Tile::new(me, "ban", "Quiet", true, |me, on| me.set_quiet(on)),
            Tile::new(me, "flashlight", "Flashlight", true, |me, _| me.turn_torch()),
            Tile::new(me, "leaf", "Battery saver", true, |me, on| me.set_saver(on)),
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
        let playing = Playing::new();
        let head = row(0, "");
        head.set_margin_top(12);
        let l = label("Notifications", "mut strong");
        l.set_xalign(0.0);
        l.set_hexpand(true);
        head.append(&l);
        let weak = me.clone();
        let clear_all = plain(&label("Clear all", ""), "Clear all", move |_| {
            if let Some(me) = weak.upgrade().filter(|me| !shut(me)) {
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
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .propagate_natural_height(true)
            .child(&notes)
            .build();
        // Room under a long list, too, to push it all up by.
        let grip = row(0, "handle");
        grip.set_halign(gtk::Align::Center);
        grip.set_valign(gtk::Align::End);
        let foot = col(0, "");
        foot.set_vexpand(true);
        foot.set_size_request(-1, 72);
        grip.set_vexpand(true);
        grip.set_margin_bottom(38);
        foot.append(&grip);
        for w in [
            top.upcast_ref::<gtk::Widget>(),
            grid.upcast_ref(),
            light.widget.upcast_ref(),
            loud.widget.upcast_ref(),
            playing.widget.upcast_ref(),
            head.upcast_ref(),
            none.upcast_ref(),
            scroll.upcast_ref(),
            foot.upcast_ref(),
        ] {
            body.append(w);
        }
        widget.append(&body);
        let (a, b) = (me.clone(), me.clone());
        sheet(
            &widget,
            &scroll,
            -1.0,
            move |y| {
                if let Some(me) = a.upgrade().filter(|me| me.shade.is_on()) {
                    me.root.set(&me.shade.widget, Pos { y, ..Pos::FULL });
                }
            },
            move |gone| {
                if let Some(me) = b.upgrade().filter(|me| me.shade.is_on()) {
                    me.shade.let_go(&me, !gone);
                }
            },
        );
        Self {
            phone: me.clone(),
            widget,
            time,
            under,
            gear,
            tiles,
            light,
            loud,
            playing,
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

    /// What plays, alone.
    pub fn draw_players(&self) {
        if let Some(me) = self.phone.upgrade() {
            self.fill_players(&me);
            me.root.warm(&self.widget);
        }
    }

    fn fill_players(&self, me: &Rc<Phone>) {
        // Over the lock screen it says no more than that does.
        self.playing.draw(me, !shut(me) || crate::lock::tells());
    }

    pub fn say_loud(&self, me: &Phone) {
        self.loud.say(me.sys.volume().map(|(v, muted)| if muted { 0.0 } else { v }));
    }

    fn fill(&self, me: &Rc<Phone>) {
        let mut under = clock::say("%A %-d %B");
        if let Some(b) = me.sys.battery() {
            under.push_str(&format!(", {}%{}", b.percent, if b.charging { " charging" } else { "" }));
        }
        self.time.set_label(&clock::say(clock::long(me.h24.get())));
        self.under.set_label(&under);
        let shut = shut(me);
        self.gear.set_visible(!shut);
        let r = me.store.radios();
        let word = |on: bool| if on { "On" } else { "Off" };
        let (quiet, saver) = me.store.saved(|s| (s.quiet, s.saver));
        let t = &self.tiles;
        t[WIFI].say(!shut && r.wifi.is_some(), r.wifi == Some(true), &r.wifi_name());
        t[BLUETOOTH].say(!shut && r.bt.is_some(), r.bt == Some(true), &r.bt_name());
        let left = me.focus_left();
        let words = left.as_ref().map_or_else(|| "Off".to_owned(), |l| format!("{l} left"));
        t[FOCUS].say(!shut, left.is_some(), &words);
        t[QUIET].say(true, quiet, word(quiet));
        let lamp = me.sys.torch().map(|l| l.now > 0);
        t[TORCH].say(lamp.is_some(), lamp == Some(true), lamp.map_or("Not there", word));
        t[SAVER].say(true, saver, word(saver));
        self.light.say(me.sys.screen().map(|l| l.level()));
        self.say_loud(me);
        self.fill_players(me);
        self.fill_notes(me);
    }

    fn fill_notes(&self, me: &Rc<Phone>) {
        let list = me.notes.list();
        let shut = shut(me);
        let now = format!("{shut} {} {}", list.len(), crate::notes::how(&list));
        if *self.shown.borrow() == now {
            return;
        }
        self.shown.replace(now);
        self.head.set_visible(!shut && !list.is_empty());
        self.none.set_visible(!shut && list.is_empty());
        self.scroll.set_visible(!shut);
        let weak = me.weak();
        crate::notes::fill(&self.notes, &me.notes, 50, false, move |n| {
            if let Some(me) = weak.upgrade().filter(|me| !crate::shade::shut(me)) {
                me.note_tapped(n);
            }
        });
    }
}
