//! The lock screen: the time and what has come in, and then the PIN (or a
//! password). It's this program's own, drawn over everything it draws, and no
//! app gets a finger or a key while it's there. The shell starts locked, so one
//! that ended and came back doesn't let anyone in.
//!
//! PAM says whether it's the right one (`/etc/pam.d/wados-lock`,
//! `WADOS_PAM_SERVICE` for another), on a thread of its own: it takes its time.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_desk::settings::Settings;
use wad_gtk::picture::Picture;
use wad_gtk::{Icon, clock};

use crate::drag::drag;
use crate::look::{clear, col, label, plain, row};
use crate::phone::Phone;
use crate::playing::Playing;
use crate::stage::{Pos, Stage};

/// The longest PIN or password it takes.
const LONGEST: usize = 128;

/// How long the next try waits after `wrong` wrong ones, in seconds.
fn wait(wrong: u32) -> i64 {
    match wrong {
        0..=4 => 0,
        5 => 30,
        6 => 60,
        7 => 300,
        _ => 900,
    }
}

/// The seconds left to wait at `now`. A clock that was set back can't make it longer than it was.
fn left(wrong: u32, until: i64, now: i64) -> i64 {
    (until - now).clamp(0, wait(wrong))
}

fn now() -> i64 {
    glib::real_time() / 1_000_000
}

fn check(typed: &str) -> bool {
    // For a test, in a build that isn't for a phone.
    #[cfg(debug_assertions)]
    if let Ok(pin) = std::env::var("WADOS_TEST_PIN") {
        return typed == pin;
    }
    let service = std::env::var("WADOS_PAM_SERVICE").unwrap_or_else(|_| "wados-lock".into());
    let who = glib::user_name().to_string_lossy().into_owned();
    wad_desk::pam::check(&service, &who, typed).map_err(|e| tracing::info!("not unlocked: {e}")).is_ok()
}

/// What a key of the PIN's does.
type Act = Box<dyn Fn(&Lock, &Rc<Phone>)>;

/// The most dots there are.
const DOTS: usize = 12;
/// How many digits the PIN has that this phone was set up with (mobile/scripts/ram.sh,
/// and the installer): the shell can't know it otherwise until it was changed or entered once.
const FIRST: &str = "/var/lib/wados-phone/pin-digits";
/// So many wrong ones, and the PIN may have another length than it had.
const UNSURE: u32 = 3;

/// How many digits the first PIN has.
pub fn first_length() -> u8 {
    #[cfg(debug_assertions)]
    if let Ok(pin) = std::env::var("WADOS_TEST_PIN") {
        return first(&pin.len().to_string());
    }
    std::fs::read_to_string(FIRST).map_or(0, |s| first(&s))
}

/// The length in [`FIRST`].
fn first(said: &str) -> u8 {
    said.trim().parse().ok().filter(|n| (4..=LONGEST as u8).contains(n)).unwrap_or(0)
}

/// Whether the lock screen says what has come in, and what plays.
pub fn tells() -> bool {
    Settings::load().lock.notifications
}

pub struct Lock {
    phone: Weak<Phone>,
    pub widget: gtk::Overlay,
    wall: Picture,
    stage: Stage,
    front: gtk::Overlay,
    time: gtk::Label,
    date: gtk::Label,
    playing: Playing,
    notes: gtk::Box,
    lamp: gtk::Button,
    pad: gtk::Box,
    dots: gtk::Box,
    say: gtk::Label,
    digits: gtk::Grid,
    /// Beside 0: the letters, or a tick for a PIN whose length isn't known.
    side: Icon,
    letters: gtk::Label,
    entry: gtk::Entry,
    other: gtk::Button,
    pin: RefCell<String>,
    on: Cell<bool>,
    /// The PIN's side is up.
    asks: Cell<bool>,
    /// A password is typed, not a PIN.
    words: Cell<bool>,
    busy: Cell<bool>,
    /// What the notifications are drawn from: drawn again only when that's something else.
    shown: RefCell<String>,
    /// It never locks (WADOS_NO_LOCK: a test).
    never: bool,
}

impl Lock {
    pub fn new(me: &Weak<Phone>) -> Self {
        let wall = Picture::new(&wad_model::Wallpaper::Empty, 0.0);
        let stage = Stage::new();
        let widget = gtk::Overlay::builder().child(&wall).css_classes(["lock"]).build();
        widget.add_overlay(&row(0, "lock-dim"));
        widget.add_overlay(&stage);

        // What has come in is right under the time: the thumb that unlocks is at the bottom.
        let clock = col(6, "");
        clock.set_valign(gtk::Align::Start);
        clock.set_margin_top(72);
        let (time, date) = (label("", "clock big"), label("", "date big"));
        time.set_justify(gtk::Justification::Center);
        clock.append(&time);
        clock.append(&date);
        let (playing, notes, low) = (Playing::new(), col(8, ""), col(8, ""));
        low.append(&playing.widget);
        low.append(&notes);
        low.set_margin_start(14);
        low.set_margin_end(14);
        low.set_margin_top(22);
        clock.append(&low);
        let foot = gtk::CenterBox::new();
        foot.set_valign(gtk::Align::End);
        foot.set_margin_start(24);
        foot.set_margin_end(24);
        foot.set_margin_bottom(34);
        foot.set_center_widget(Some(&label("Swipe up to unlock", "date small")));
        let weak = me.clone();
        let face = gtk::CenterBox::builder()
            .center_widget(&Icon::new("flashlight", 22))
            .css_classes(["round", "glass"])
            .build();
        let lamp = plain(&face, "Flashlight", move |_| {
            if let Some(me) = weak.upgrade() {
                me.turn_torch();
            }
        });
        foot.set_start_widget(Some(&lamp));
        // As wide as the lamp's: the words stay in the middle.
        let other_side = row(0, "");
        other_side.set_size_request(48, 48);
        foot.set_end_widget(Some(&other_side));
        let front = gtk::Overlay::new();
        for w in [clock.upcast_ref::<gtk::Widget>(), foot.upcast_ref()] {
            front.add_overlay(w);
        }
        stage.add(&front, Pos::FULL);

        let pad = col(0, "pinpage");
        let inner = col(0, "");
        inner.set_valign(gtk::Align::End);
        inner.set_vexpand(true);
        inner.set_margin_start(24);
        inner.set_margin_end(24);
        inner.set_margin_bottom(60);
        pad.append(&inner);
        let say = label("Enter your PIN", "h2");
        say.set_ellipsize(gtk::pango::EllipsizeMode::None);
        say.set_wrap(true);
        say.set_justify(gtk::Justification::Center);
        let dots = row(16, "");
        dots.set_halign(gtk::Align::Center);
        dots.set_margin_top(26);
        dots.set_margin_bottom(32);
        for _ in 0..DOTS {
            let d = row(0, "pd");
            d.set_visible(false);
            dots.append(&d);
        }
        let entry = gtk::Entry::builder()
            .css_classes(["find"])
            .visibility(false)
            .max_length(LONGEST as i32)
            .placeholder_text("Password")
            .margin_top(26)
            .margin_bottom(20)
            .visible(false)
            .build();
        let weak = me.clone();
        entry.connect_activate(move |e| {
            if let Some(me) = weak.upgrade() {
                me.lock.enter(&me, e.text().to_string());
            }
        });
        let digits = gtk::Grid::builder()
            .column_homogeneous(true)
            .row_spacing(14)
            .column_spacing(20)
            .halign(gtk::Align::Center)
            .build();
        // It's typed as the finger comes down, not as it leaves.
        let key = |face: &gtk::Widget, name: &str, class: &str, f: Act| {
            let c = gtk::CenterBox::builder().center_widget(face).css_classes(["pinkey"]).build();
            class.split_whitespace().for_each(|k| c.add_css_class(k));
            let b = plain(&c, name, |_| {});
            let g = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
            let weak = me.clone();
            g.connect_pressed(move |_, _, _, _| {
                if let Some(me) = weak.upgrade() {
                    f(&me.lock, &me);
                }
            });
            b.add_controller(g);
            b
        };
        for d in 1..=10u8 {
            let c = char::from(b'0' + d % 10);
            let b =
                key(label(&c.to_string(), "").upcast_ref(), &c.to_string(), "", Box::new(move |l, me| l.digit(me, c)));
            let i = i32::from(d) - 1;
            let (x, y) = if d == 10 { (1, 3) } else { (i % 3, i / 3) };
            digits.attach(&b, x, y, 1, 1);
        }
        let del = key(
            Icon::new("delete", 24).upcast_ref(),
            "Delete",
            "side",
            Box::new(|l, _| {
                l.pin.borrow_mut().pop();
                l.draw_dots();
            }),
        );
        let (side, letters) = (Icon::new("check", 26), label("ABC", ""));
        let faces = gtk::Overlay::builder().child(&letters).build();
        faces.add_overlay(&side);
        let way = key(
            faces.upcast_ref(),
            "Letters, or done",
            "side",
            Box::new(|l, me| {
                let p = l.pin.borrow().clone();
                if p.is_empty() {
                    l.words.set(true);
                    l.show_way(me);
                } else if !l.sure() {
                    l.enter(me, p);
                }
            }),
        );
        digits.attach(&way, 0, 3, 1, 1);
        digits.attach(&del, 2, 3, 1, 1);
        let weak = me.clone();
        let other =
            gtk::Button::builder().label("Use the PIN keys").css_classes(["bare", "strong"]).height_request(44).build();
        other.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.lock.words.set(false);
                me.lock.show_way(&me);
            }
        });
        for w in [
            say.upcast_ref::<gtk::Widget>(),
            dots.upcast_ref(),
            entry.upcast_ref(),
            digits.upcast_ref(),
            other.upcast_ref(),
        ] {
            inner.append(w);
        }
        stage.add(&pad, Pos::GONE);
        Self::gestures(me, &widget);
        Self {
            phone: me.clone(),
            widget,
            wall,
            stage,
            front,
            time,
            date,
            playing,
            notes,
            lamp,
            pad,
            dots,
            say,
            digits,
            side,
            letters,
            entry,
            other,
            pin: RefCell::default(),
            on: Cell::new(false),
            asks: Cell::new(false),
            words: Cell::new(false),
            busy: Cell::new(false),
            shown: RefCell::default(),
            never: std::env::var_os("WADOS_NO_LOCK").is_some(),
        }
    }

    fn gestures(me: &Weak<Phone>, w: &gtk::Overlay) {
        let (a, b) = (me.clone(), me.clone());
        let on = Rc::new(Cell::new(false));
        let (o0, o1) = (on.clone(), on.clone());
        drag(
            w,
            gtk::PropagationPhase::Capture,
            move |_, _| {
                o0.set(false);
                true
            },
            move |d| {
                let Some(me) = a.upgrade() else { return false };
                let l = &me.lock;
                let way = if l.asks.get() { d.dy } else { -d.dy };
                if way > 10.0 && way > d.dx.abs() {
                    o1.set(true);
                }
                if o1.get() && !l.asks.get() {
                    let f = (way / 260.0).clamp(0.0, 1.0);
                    l.stage.set(&l.front, Pos { y: d.dy.min(0.0) * 0.1, o: 1.0 - f * 0.7, ..Pos::FULL });
                }
                o1.get()
            },
            move |d, whole| {
                let Some(me) = b.upgrade().filter(|_| on.get()) else { return };
                let asks = me.lock.asks.get();
                let way = if asks { d.dy } else { -d.dy };
                me.lock.ask(&me, asks != (whole && way > 90.0));
            },
        );
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    /// Locks it, at once.
    pub fn lock(&self, me: &Rc<Phone>) {
        // Before its first PIN there's nothing to lock it with.
        if self.never || me.setup.get() || self.on.replace(true) {
            me.shade.close();
            return self.draw();
        }
        me.put_away();
        me.keys_down();
        self.ask(me, false);
        self.draw();
        me.root.set(&self.widget, Pos::FULL);
        me.changed();
        // The PIN's side comes at once, too.
        self.stage.warm(&self.pad);
    }

    fn unlock(&self, me: &Rc<Phone>) {
        self.on.set(false);
        self.pin.borrow_mut().clear();
        self.entry.set_text("");
        me.keys_down();
        me.root.glide(&self.widget, Pos::GONE.fade(0.0), 260.0);
        me.changed();
    }

    /// The PIN's side, or the front.
    fn ask(&self, me: &Rc<Phone>, asks: bool) {
        self.asks.set(asks);
        self.pin.borrow_mut().clear();
        self.draw_dots();
        self.entry.set_text("");
        if asks {
            // A lock that isn't digits is typed.
            self.words.set(self.length() == 0);
            if self.stage.pos(&self.pad).is_none_or(|p| !p.on) {
                self.stage.set(&self.pad, Pos::FULL.fade(0.0));
            }
            self.stage.glide(&self.pad, Pos::FULL, 220.0);
            self.stage.glide(&self.front, Pos::GONE.fade(0.0), 160.0);
            self.show_way(me);
            self.count();
        } else {
            me.keys_down();
            self.stage.glide(&self.pad, Pos::GONE.fade(0.0), 160.0);
            self.stage.glide(&self.front, Pos::FULL, 200.0);
        }
    }

    /// The PIN's keys, or a field and the keyboard.
    fn show_way(&self, me: &Rc<Phone>) {
        let words = self.words.get();
        self.digits.set_visible(!words);
        self.dots.set_visible(!words);
        self.entry.set_visible(words);
        self.other.set_visible(words);
        self.say.set_label(if words { "Enter your password" } else { "Enter your PIN" });
        if words {
            me.keys_for(&self.entry, false);
        } else {
            me.keys_down();
        }
    }

    /// How many digits the PIN has; 0: it's a password.
    fn length(&self) -> usize {
        self.phone.upgrade().map_or(0, |me| me.store.saved(|s| usize::from(s.pin.unwrap_or(0))))
    }

    /// The last digit is the last of the PIN's: there's nothing more to press.
    fn sure(&self) -> bool {
        self.length() > 0 && self.phone.upgrade().is_some_and(|me| me.store.saved(|s| s.wrong < UNSURE))
    }

    fn digit(&self, me: &Rc<Phone>, c: char) {
        if self.busy.get() || self.pin.borrow().len() >= LONGEST {
            return;
        }
        self.pin.borrow_mut().push(c);
        self.draw_dots();
        let p = self.pin.borrow().clone();
        if p.len() == self.length() && self.sure() {
            self.enter(me, p);
        }
    }

    fn draw_dots(&self) {
        let (typed, all) = (self.pin.borrow().len(), self.length());
        let shown = all.max(typed).min(DOTS);
        let mut d = self.dots.first_child();
        let mut i = 0;
        while let Some(w) = d {
            w.set_visible(i < shown);
            if i < typed {
                w.add_css_class("on")
            } else {
                w.remove_css_class("on")
            }
            (d, i) = (w.next_sibling(), i + 1);
        }
        let done = typed > 0 && !self.sure();
        self.side.set_visible(done);
        self.letters.set_visible(typed == 0);
    }

    fn enter(&self, me: &Rc<Phone>, typed: String) {
        if typed.is_empty() || self.busy.get() || self.waits(me) > 0 {
            return;
        }
        self.busy.set(true);
        let digits = typed.len() >= 4 && typed.bytes().all(|b| b.is_ascii_digit());
        let length = if digits { u8::try_from(typed.len()).unwrap_or(0) } else { 0 };
        let (tx, rx) = async_channel::bounded(1);
        std::thread::spawn(move || tx.send_blocking(check(&typed)));
        // Said only when it takes long enough to wonder.
        let weak = me.weak();
        glib::timeout_add_local_once(Duration::from_millis(400), move || {
            if let Some(me) = weak.upgrade().filter(|me| me.lock.busy.get()) {
                me.lock.say.set_label("Checking");
            }
        });
        let weak = me.weak();
        glib::spawn_future_local(async move {
            // A check that fell over isn't a yes.
            let ok = rx.recv().await.unwrap_or(false);
            let Some(me) = weak.upgrade() else { return };
            me.lock.busy.set(false);
            me.lock.entry.set_text("");
            if ok {
                me.store.save(|s| (s.wrong, s.wait_until, s.pin) = (0, 0, Some(length)));
                return me.lock.unlock(&me);
            }
            me.store.save(|s| {
                s.wrong = s.wrong.saturating_add(1);
                s.wait_until = now() + wait(s.wrong);
            });
            me.lock.pin.borrow_mut().clear();
            me.lock.draw_dots();
            me.lock.say.set_label("That isn\u{2019}t it. Try again");
            me.lock.shake();
            me.lock.count();
        });
    }

    fn waits(&self, me: &Phone) -> i64 {
        me.store.saved(|s| left(s.wrong, s.wait_until, now()))
    }

    /// Says how long there's to wait, for as long as there is.
    fn count(&self) {
        let Some(me) = self.phone.upgrade() else { return };
        let n = self.waits(&me);
        self.digits.set_sensitive(n == 0);
        self.entry.set_sensitive(n == 0);
        if n == 0 {
            return;
        }
        let t = if n > 90 { format!("{} minutes", (n + 59) / 60) } else { format!("{n} seconds") };
        self.say.set_label(&format!("Too many tries. Wait {t}"));
        let weak = me.weak();
        glib::timeout_add_local_once(Duration::from_secs(1), move || {
            if let Some(me) = weak.upgrade().filter(|me| me.lock.on.get() && me.lock.asks.get()) {
                me.lock.count();
                if me.lock.waits(&me) == 0 {
                    me.lock.say.set_label("Try again");
                }
            }
        });
    }

    fn shake(&self) {
        self.stage.set(&self.pad, Pos { x: 18.0, ..Pos::FULL });
        self.stage.glide(&self.pad, Pos::FULL, 300.0);
    }

    /// What it says, as it is now.
    pub fn draw(&self) {
        let Some(me) = self.phone.upgrade().filter(|_| self.on.get()) else { return };
        self.time.set_markup(&clock::large(me.h24.get()));
        self.date.set_label(&clock::say("%A %-d %B"));
        self.wall.set_wallpaper(&me.store.home_wallpaper());
        let lamp = me.sys.torch();
        self.lamp.set_visible(lamp.is_some());
        if let Some(c) = self.lamp.child() {
            if lamp.is_some_and(|l| l.now > 0) { c.add_css_class("on") } else { c.remove_css_class("on") }
        }
        let list = me.notes.list();
        let told = tells();
        self.playing.draw(&me, told);
        // As many as there's room for, over the line that says how to unlock.
        let most = if me.store.players().is_empty() { 3 } else { 2 };
        let now = format!("{told} {most} {}", crate::notes::how(&list));
        if *self.shown.borrow() == now {
            return;
        }
        self.shown.replace(now);
        let weak = me.weak();
        if told {
            crate::notes::fill(&self.notes, &me.notes, most, true, move |_| {
                if let Some(me) = weak.upgrade() {
                    me.lock.ask(&me, true);
                }
            });
        } else {
            clear(&self.notes);
        }
        let shown = self.notes.observe_children().n_items() as usize;
        if list.len() > shown {
            let more = list.len() - shown;
            let what = if more == 1 { "notification" } else { "notifications" };
            self.notes.append(&label(&format!("{more} {}{what}", if shown > 0 { "more " } else { "" }), "date small"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_pins_length_is_read_and_nonsense_isnt() {
        assert_eq!(["4\n", "6", "", "3", "x", "200"].map(first), [4, 6, 0, 0, 0, 0]);
    }

    #[test]
    fn wrong_ones_make_it_wait() {
        assert_eq!([0, 4, 5, 6, 7, 99].map(wait), [0, 0, 30, 60, 300, 900]);
        assert_eq!(left(5, 130, 100), 30);
        assert_eq!(left(5, 130, 131), 0);
        assert_eq!(left(5, 130, -9000), 30, "the clock set back");
        assert_eq!(left(0, 130, 100), 0);
    }
}
