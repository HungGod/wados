//! The keyboard. Words go into the field being written in
//! (`text-input`), and keys to a program that has no such field.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::Icon;

use crate::look::{col, row};
use crate::phone::Phone;
use crate::server::{Field, Kind};
use crate::stage::{Pos, Stage};

/// How much of the screen it takes.
pub const HEIGHT: i32 = 286;

/// A key: its letter, or what it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    Char(char),
    Shift,
    Delete,
    Return,
    Signs,
    Hide,
    /// A key that types nothing, by its XKB code.
    Tap(u32),
    /// Held for the next key.
    Ctrl,
}

const LETTERS: [&str; 3] = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
const SIGNS: [&str; 3] = ["1234567890", "@#€_&-+()", "*\"':;!?"];
/// A terminal has other ones to hand.
const SHELL: [&str; 3] = ["1234567890", "@#$_&-+()", "*\"'~/|\\"];
/// With Shift.
const SHELL_MORE: [&str; 3] = ["!?:;%^=`<>", "[]{}$&|~-", "*\"'#/_\\"];
/// Over its letters: what a shell can't do without.
const SHELL_TOP: [(&str, &str, u32); 6] = [
    ("Esc", "Escape", 9),
    ("Tab", "Tab", 23),
    ("\u{2190}", "Left", 113),
    ("\u{2193}", "Down", 116),
    ("\u{2191}", "Up", 111),
    ("\u{2192}", "Right", 114),
];

/// The key of a US keyboard that types a character, by its XKB code, and whether it's with Shift.
fn code(c: char) -> Option<(u32, bool)> {
    const ROWS: [(u32, &str, &str); 4] = [
        (10, "1234567890-=", "!@#$%^&*()_+"),
        (24, "qwertyuiop[]", "QWERTYUIOP{}"),
        (38, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
        (51, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
    ];
    if c == ' ' {
        return Some((65, false));
    }
    ROWS.iter().find_map(|(first, plain, shifted)| {
        let at = |s: &str| s.chars().position(|x| x == c).and_then(|i| u32::try_from(i).ok());
        at(plain).map(|i| (first + i, false)).or_else(|| at(shifted).map(|i| (first + i, true)))
    })
}

const SHIFT: u32 = 50;
const BACKSPACE: u32 = 22;
const RETURN: u32 = 36;
const CONTROL: u32 = 37;

/// Whether the next letter is a capital one, from what's before it.
fn starts(before: &str) -> bool {
    let t = before.trim_end_matches(' ');
    t.is_empty() || t.ends_with('\n') || (t.len() < before.len() && t.ends_with(['.', '!', '?']))
}

/// How long a program may lag behind what was typed into it.
const LAG: Duration = Duration::from_secs(1);

/// What's before the cursor, for capitals. A program tells, but late, or never:
/// "nothing yet" often comes once more after the first letter, and a capital
/// one would follow it. So what's typed counts at once, and a program that says
/// less than that is only behind.
#[derive(Default)]
struct Before {
    /// What the program said last.
    said: Option<String>,
    now: String,
    typed: Option<Instant>,
}

impl Before {
    fn typed(&mut self, c: char, at: Instant) {
        self.now.push(c);
        self.typed = Some(at);
    }

    /// Something else happened to the text: the program knows best.
    fn unsure(&mut self) {
        self.now.pop();
        self.typed = None;
    }

    fn hear(&mut self, said: &str, at: Instant) {
        if self.said.as_deref() == Some(said) {
            return;
        }
        self.said = Some(said.to_owned());
        let behind = self.typed.is_some_and(|t| at.duration_since(t) < LAG)
            && self.now.len() > said.len()
            && self.now.starts_with(said);
        if !behind {
            self.now = said.to_owned();
        }
    }
}

pub struct Keys {
    panel: gtk::Box,
    phone: Weak<Phone>,
    on: Cell<bool>,
    shift: Cell<bool>,
    signs: Cell<bool>,
    ctrl: Cell<bool>,
    field: RefCell<Field>,
    before: RefCell<Before>,
    /// The shell's own field that's written in, when it isn't an app's.
    own: RefCell<Option<gtk::Entry>>,
    repeat: RefCell<Option<glib::SourceId>>,
    /// It goes in a moment, unless another field asks for it.
    pub leaves: Cell<bool>,
}

impl Keys {
    pub fn new(me: &Weak<Phone>) -> Self {
        let panel = col(7, "keys");
        panel.set_valign(gtk::Align::End);
        panel.set_size_request(-1, HEIGHT);
        // The line at the bottom goes on working under it.
        panel.set_margin_bottom(0);
        Self {
            panel,
            phone: me.clone(),
            on: Cell::new(false),
            leaves: Cell::new(false),
            shift: Cell::new(false),
            signs: Cell::new(false),
            ctrl: Cell::new(false),
            field: RefCell::default(),
            before: RefCell::default(),
            own: RefCell::default(),
            repeat: RefCell::default(),
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.panel
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    pub fn show(&self, root: &Stage, f: &Field) {
        if f.asked {
            self.leaves.set(false);
        }
        let was = self.field.replace(f.clone());
        let new = !self.on.replace(true);
        if new {
            self.before.take();
            self.ctrl.set(false);
        }
        self.before.borrow_mut().hear(&f.before, Instant::now());
        // Shift that was pressed stays, for as long as the words are the same.
        let same = !new && was.words == f.words && was.before == f.before;
        let shift = if same { self.shift.get() } else { self.capital() };
        if new || was.kind != f.kind || was.lines != f.lines || shift != self.shift.get() {
            if new || was.kind != f.kind {
                self.signs.set(matches!(f.kind, Kind::Number | Kind::Pin));
            }
            self.shift.set(shift);
            self.draw();
        }
        if new {
            if root.pos(&self.panel).is_none_or(|p| !p.on) {
                root.set(&self.panel, Pos { y: f64::from(HEIGHT), ..Pos::FULL });
            }
            root.glide(&self.panel, Pos::FULL, 220.0);
        }
    }

    fn capital(&self) -> bool {
        self.field.borrow().words && starts(&self.before.borrow().now)
    }

    /// For a field of the shell's own.
    pub fn show_own(&self, root: &Stage, e: &gtk::Entry, words: bool) {
        self.own.replace(Some(e.clone()));
        // A keyboard that's plugged in types into it too.
        e.grab_focus_without_selecting();
        self.show(root, &Field { words, before: e.text().into(), ..Field::default() });
    }

    /// Into a field of the shell's own; none: it's an app's that's written in.
    fn edit(&self, how: impl FnOnce(&gtk::Entry)) -> bool {
        let e = self.own.borrow().clone();
        e.as_ref().map(how).is_some()
    }

    fn delete(&self, me: &Rc<Phone>) {
        self.before.borrow_mut().unsure();
        let own = self.edit(|e| {
            if e.selection_bounds().is_some() {
                e.delete_selection();
            } else if e.position() > 0 {
                e.delete_text(e.position() - 1, e.position());
            }
        });
        if !own {
            me.handle.with(|s| s.tap_key(BACKSPACE));
        }
    }

    pub fn is_own(&self) -> bool {
        self.own.borrow().is_some()
    }

    /// Whether it was there.
    pub fn hide(&self, root: &Stage) -> bool {
        if !self.on.replace(false) {
            return false;
        }
        self.stop();
        self.own.take();
        root.glide(&self.panel, Pos { y: f64::from(HEIGHT), ..Pos::GONE }, 220.0);
        true
    }

    fn stop(&self) {
        if let Some(id) = self.repeat.borrow_mut().take() {
            id.remove();
        }
    }

    fn draw(&self) {
        crate::look::clear(&self.panel);
        let (signs, shift, kind) = (self.signs.get(), self.shift.get(), self.field.borrow().kind);
        let rows = match (signs, kind) {
            (true, Kind::Terminal) if shift => SHELL_MORE,
            (true, Kind::Terminal) => SHELL,
            (true, _) => SIGNS,
            _ => LETTERS,
        };
        let top = row(0, "");
        top.set_size_request(-1, 40);
        if kind == Kind::Terminal {
            for (i, (face, name, code)) in SHELL_TOP.into_iter().enumerate() {
                top.append(&self.key(gtk::Label::new(Some(face)).upcast_ref(), Do::Tap(code), name, "key w top"));
                if i == 1 {
                    let class = if self.ctrl.get() { "key w top on" } else { "key w top" };
                    top.append(&self.key(gtk::Label::new(Some("Ctrl")).upcast_ref(), Do::Ctrl, "Control", class));
                }
            }
        } else {
            top.append(&gtk::Box::builder().hexpand(true).build());
        }
        let hide = self.key(Icon::new("chevron-down", 22).upcast_ref(), Do::Hide, "Hide the keyboard", "");
        hide.set_size_request(48, 36);
        hide.set_hexpand(false);
        top.append(&hide);
        self.panel.append(&top);
        let letter = |c: char| {
            let c = if shift && !signs { c.to_ascii_uppercase() } else { c };
            self.key(gtk::Label::new(Some(&c.to_string())).upcast_ref(), Do::Char(c), &c.to_string(), "key")
        };
        // Every key has its part of the row; a gap between two is the nearest one's.
        let line = |keys: &[(gtk::Widget, i32)], side: i32| {
            let g = gtk::Grid::builder().column_homogeneous(true).column_spacing(0).vexpand(true).build();
            g.set_margin_start(side);
            g.set_margin_end(side);
            let mut at = 0;
            for (k, w) in keys {
                g.attach(k, at, 0, *w, 1);
                at += w;
            }
            self.panel.append(&g);
        };
        line(&rows[0].chars().map(|c| (letter(c), 2)).collect::<Vec<_>>(), 0);
        line(&rows[1].chars().map(|c| (letter(c), 2)).collect::<Vec<_>>(), 17);
        let icon = |n: &'static str| Icon::new(n, 20).upcast::<gtk::Widget>();
        let mut third = vec![];
        if signs && kind != Kind::Terminal {
            third.push((gtk::Box::builder().build().upcast(), 3));
        } else {
            let class = if shift { "key w on" } else { "key w" };
            let k = self.key(&icon("arrow-big-up"), Do::Shift, "Shift", class);
            third.push((k, 3));
        }
        third.extend(rows[2].chars().map(|c| (letter(c), 2)));
        let k = self.key(&icon("delete"), Do::Delete, "Delete", "key w");
        third.push((k, 3));
        line(&third, 0);
        let wide = |t: &str, d: Do, class: &str| self.key(gtk::Label::new(Some(t)).upcast_ref(), d, t, class);
        let near = match kind {
            Kind::Email => '@',
            Kind::Url | Kind::Terminal => '/',
            _ => ',',
        };
        let lines = self.field.borrow().lines;
        let (face, class) = if lines { ("corner-down-left", "key w") } else { ("arrow-right", "key w go") };
        let go = self.key(&icon(face), Do::Return, "Return", class);
        line(
            &[
                (wide(if signs { "ABC" } else { "?123" }, Do::Signs, "key w"), 3),
                (letter(near), 2),
                (wide("space", Do::Char(' '), "key sp"), 10),
                (letter('.'), 2),
                (go, 3),
            ],
            0,
        );
        // The bottom line's room.
        self.panel.append(&gtk::Box::builder().height_request(23).build());
    }

    fn key(&self, face: &gtk::Widget, what: Do, name: &str, class: &str) -> gtk::Widget {
        face.set_halign(gtk::Align::Center);
        face.set_valign(gtk::Align::Center);
        let cap = gtk::CenterBox::builder().center_widget(face).hexpand(true).vexpand(true).build();
        cap.set_margin_start(2);
        cap.set_margin_end(3);
        // The whole of its part takes the finger, not only what's drawn.
        let k = gtk::Box::builder().accessible_role(gtk::AccessibleRole::Button).build();
        k.append(&cap);
        k.update_property(&[gtk::accessible::Property::Label(name)]);
        let g = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let (me, c) = (self.phone.clone(), cap.clone());
        g.connect_pressed(move |_, _, _, _| {
            c.add_css_class("down");
            if let Some(me) = me.upgrade() {
                me.keys.press(&me, what);
            }
        });
        let (me, c) = (self.phone.clone(), cap.clone());
        let up = Rc::new(move || {
            c.remove_css_class("down");
            if let Some(me) = me.upgrade() {
                me.keys.stop();
            }
        });
        let u = up.clone();
        g.connect_released(move |_, _, _, _| u());
        g.connect_cancel(move |_, _| up());
        k.add_controller(g);
        class.split_whitespace().for_each(|c| cap.add_css_class(c));
        k.upcast()
    }

    fn press(&self, me: &Rc<Phone>, what: Do) {
        match what {
            Do::Char(c) => {
                self.type_char(me, c);
                self.before.borrow_mut().typed(c, Instant::now());
                let shift = self.capital();
                if self.shift.replace(shift) != shift {
                    self.redraw();
                }
            }
            Do::Shift => {
                self.shift.set(!self.shift.get());
                self.redraw();
            }
            Do::Signs => {
                self.signs.set(!self.signs.get());
                self.redraw();
            }
            Do::Tap(code) => self.with_ctrl(me, |s| s.tap_key(code)),
            Do::Ctrl => {
                self.ctrl.set(!self.ctrl.get());
                self.redraw();
            }
            Do::Hide => {
                let me = me.clone();
                glib::idle_add_local_once(move || me.keys_down());
            }
            Do::Return => {
                let lines = self.field.borrow().lines;
                let own = self.own.borrow().clone();
                match own {
                    // What's done with it says whether the keyboard goes.
                    Some(e) => {
                        glib::idle_add_local_once(move || e.emit_activate());
                        return;
                    }
                    None => me.handle.with(|s| s.tap_key(RETURN)),
                }
                {
                    let mut b = self.before.borrow_mut();
                    if lines {
                        b.typed('\n', Instant::now())
                    } else {
                        *b = Before { said: b.said.take(), ..Before::default() }
                    }
                }
                // In one line of text it does the thing, and the keyboard goes.
                if !lines && self.field.borrow().kind != Kind::Terminal {
                    me.keys_leave();
                }
            }
            Do::Delete => {
                self.delete(me);
                self.again(me, 400);
            }
        }
    }

    /// Delete goes on for as long as it's held.
    fn again(&self, me: &Rc<Phone>, ms: u64) {
        let weak = Rc::downgrade(me);
        let id = glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            let Some(me) = weak.upgrade() else { return };
            me.keys.repeat.borrow_mut().take();
            me.keys.delete(&me);
            me.keys.again(&me, 60);
        });
        self.repeat.replace(Some(id));
    }

    /// A key, with Control if that was pressed before it.
    fn with_ctrl(&self, me: &Rc<Phone>, f: impl FnOnce(&mut crate::server::Server)) {
        let ctrl = self.ctrl.replace(false);
        me.handle.with(|s| {
            if ctrl {
                s.key(CONTROL, true);
            }
            f(s);
            if ctrl {
                s.key(CONTROL, false);
            }
        });
        if ctrl {
            self.redraw();
        }
    }

    fn type_char(&self, me: &Rc<Phone>, c: char) {
        let own = self.edit(|e| {
            e.delete_selection();
            let mut at = e.position();
            e.insert_text(&c.to_string(), &mut at);
            e.set_position(at);
        });
        if own {
            return;
        }
        let terminal = self.field.borrow().kind == Kind::Terminal;
        self.with_ctrl(me, |s| {
            if !terminal && s.write(&c.to_string(), 0) {
                return;
            }
            let Some((code, shift)) = code(c) else {
                s.write(&c.to_string(), 0);
                return;
            };
            if shift {
                s.key(SHIFT, true);
            }
            s.tap_key(code);
            if shift {
                s.key(SHIFT, false);
            }
        });
    }

    /// The keys again, once the finger that changed them is done with.
    fn redraw(&self) {
        let me = self.phone.clone();
        glib::idle_add_local_once(move || {
            if let Some(me) = me.upgrade() {
                me.keys.draw();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_types() {
        for r in LETTERS.iter().chain(&SHELL).chain(&SHELL_MORE) {
            assert!(r.chars().all(|c| code(c).is_some()), "{r}");
        }
        assert_eq!(code('q'), Some((24, false)));
        assert_eq!(code('Q'), Some((24, true)));
        assert_eq!(code('/'), Some((61, false)));
        assert_eq!(code('€'), None, "only as text");
    }

    #[test]
    fn only_the_first_letter_is_a_capital() {
        let t = Instant::now();
        let mut b = Before::default();
        b.hear("", t);
        assert!(starts(&b.now));
        b.typed('H', t);
        // The program says its old words again, and then other old ones.
        b.hear("", t);
        assert!(!starts(&b.now));
        "i. ".chars().for_each(|c| b.typed(c, t));
        assert!(starts(&b.now), "before the program knows");
        b.typed('N', t);
        for old in ["H", "Hi. "] {
            b.hear(old, t);
            assert!(!starts(&b.now), "{old}");
        }
        b.hear("Hi. N", t);
        assert!(!starts(&b.now));
        // Sent, and the field is empty again.
        b.hear("", t + LAG);
        assert!(starts(&b.now));
        // One that never says what's in it, and one that did at once after Delete.
        b.typed('A', t + LAG);
        b.hear("", t + LAG * 9);
        assert!(!starts(&b.now));
        b.unsure();
        b.hear("Well", t + LAG);
        assert!(!starts(&b.now));
    }

    #[test]
    fn a_sentence_starts_with_a_capital() {
        assert!(starts("") && starts("Yes. ") && starts("one\n"));
        assert!(!starts("Yes.") && !starts("a word ") && !starts("wor"));
    }
}
