//! What comes over everything: a menu beside a thing, a question from the
//! bottom, and a few words that go by themselves.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, pango};
use wad_gtk::Icon;

use crate::drag::Drag;
use crate::look::{clear, col, label, plain, row};
use crate::phone::Spot;
use crate::stage::{Pos, Stage};

type Act = Rc<dyn Fn()>;
/// Told of a finger on a question: says whether it has it, for what it takes out of there.
type Taker = Rc<dyn Fn(&Drag, Step) -> bool>;

/// What the finger does. Up: whether it was whole, or taken away.
#[derive(Clone, Copy, PartialEq)]
pub enum Step {
    Down,
    Along,
    Up(bool),
}

/// A line of a menu.
pub struct Line {
    pub icon: &'static str,
    pub name: String,
    pub bad: bool,
    pub act: Act,
}

impl Line {
    pub fn new(icon: &'static str, name: &str, act: impl Fn() + 'static) -> Self {
        Self { icon, name: name.into(), bad: false, act: Rc::new(act) }
    }

    pub fn bad(self) -> Self {
        Self { bad: true, ..self }
    }
}

struct Parts {
    root: RefCell<Option<Stage>>,
    scrim: gtk::Box,
    menu: gtk::Box,
    sheet: gtk::Box,
    toast: gtk::Box,
    /// What the question is in.
    scroll: RefCell<Option<gtk::ScrolledWindow>>,
    on: Cell<bool>,
    going: RefCell<Option<glib::SourceId>>,
    taker: RefCell<Option<Taker>>,
    /// The sheet's own gesture.
    finger: RefCell<Option<gtk::GestureDrag>>,
    /// Called when a menu or a question has come or gone.
    told: RefCell<Option<Act>>,
}

#[derive(Clone)]
pub struct Words(Rc<Parts>);

const WIDE: i32 = 216;

impl Words {
    pub fn new() -> Self {
        let (menu, sheet, toast) = (col(0, "menu"), col(0, "sheet"), row(10, "toast"));
        menu.set_halign(gtk::Align::Start);
        menu.set_valign(gtk::Align::Start);
        menu.set_size_request(WIDE, -1);
        sheet.set_valign(gtk::Align::End);
        toast.set_valign(gtk::Align::End);
        let w = Self(Rc::new(Parts {
            root: RefCell::default(),
            scrim: row(0, ""),
            menu,
            sheet,
            toast,
            scroll: RefCell::default(),
            on: Cell::new(false),
            going: RefCell::default(),
            taker: RefCell::default(),
            finger: RefCell::default(),
            told: RefCell::default(),
        }));
        // Any finger beside it, still or not, has it gone.
        let me = w.clone();
        let phase = gtk::PropagationPhase::Bubble;
        crate::drag::drag(
            &w.0.scrim,
            phase,
            |_, _| true,
            |_| true,
            move |_, _| {
                me.close();
            },
        );
        // Pulled down, a question goes.
        let (on, top) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let (a, b, c) = (w.clone(), w.clone(), w.clone());
        let (o0, o1, t0) = (on.clone(), on.clone(), top.clone());
        let finger = crate::drag::drag(
            &w.0.sheet,
            gtk::PropagationPhase::Capture,
            move |x, y| {
                o0.set(false);
                a.takes(&Drag { x, y, ..Drag::default() }, Step::Down);
                t0.set(a.0.scroll.borrow().as_ref().is_none_or(|s| s.vadjustment().value() <= 0.0));
                true
            },
            move |d| {
                if b.takes(d, Step::Along) {
                    return true;
                }
                if top.get() && d.dy > 12.0 && d.dy > d.dx.abs() * 1.5 {
                    o1.set(true);
                }
                if let Some(r) = b.root().filter(|_| o1.get()) {
                    r.set(&b.0.sheet, Pos { y: d.dy.max(0.0), ..Pos::FULL });
                }
                o1.get()
            },
            move |d, whole| {
                if c.takes(d, Step::Up(whole)) || !on.get() {
                    return;
                }
                if d.dy > 90.0 || d.vy > 0.5 {
                    c.close();
                } else if let Some(r) = c.root() {
                    r.glide(&c.0.sheet, Pos::FULL, 220.0);
                }
            },
        );
        w.0.finger.replace(Some(finger));
        w
    }

    fn takes(&self, d: &Drag, step: Step) -> bool {
        let f = self.0.taker.borrow().clone();
        f.is_some_and(|f| f(d, step))
    }

    /// Something in the question that's there can be taken out of it.
    pub fn set_taker(&self, f: impl Fn(&Drag, Step) -> bool + 'static) {
        self.0.taker.replace(Some(Rc::new(f)));
    }

    /// The finger that's on the question is its own from here on: no button's, no list's.
    pub fn claim(&self) {
        if let Some(g) = self.0.finger.borrow().as_ref() {
            g.set_state(gtk::EventSequenceState::Claimed);
        }
    }

    /// The question makes room for what a finger took out of it. It's still
    /// there, unseen, as the finger is its own until it's let go: then it closes.
    pub fn aside(&self) {
        if let Some(r) = self.root() {
            r.glide(&self.0.scrim, Pos::GONE.fade(0.0), 200.0);
            r.glide(&self.0.sheet, Pos { y: f64::from(self.0.sheet.height()), ..Pos::FULL }, 220.0);
        }
    }

    pub fn question(&self) -> &gtk::Box {
        &self.0.sheet
    }

    /// The menus and questions go on `root`; the toasts go over them, with [`Self::add_toast`].
    pub fn add(&self, root: &Stage, told: impl Fn() + 'static) {
        for w in [&self.0.scrim, &self.0.menu, &self.0.sheet] {
            root.add(w, Pos::GONE);
        }
        self.0.root.replace(Some(root.clone()));
        self.0.told.replace(Some(Rc::new(told)));
    }

    pub fn add_toast(&self, root: &Stage) {
        root.add(&self.0.toast, Pos::GONE);
    }

    fn turn(&self, on: bool) -> bool {
        let was = self.0.on.replace(on);
        let f = self.0.told.borrow().clone();
        if let Some(f) = f.filter(|_| was != on) {
            f();
        }
        was
    }

    /// What the keyboard covers of a question.
    pub fn set_keys(&self, h: i32) {
        self.0.sheet.set_margin_bottom(h);
    }

    fn root(&self) -> Option<Stage> {
        self.0.root.borrow().clone()
    }

    /// A menu or a question is there.
    pub fn is_on(&self) -> bool {
        self.0.on.get()
    }

    /// The menu or question goes. Whether there was one.
    pub fn close(&self) -> bool {
        let (true, Some(r)) = (self.turn(false), self.root()) else { return false };
        r.set(&self.0.menu, Pos::GONE);
        r.glide(&self.0.scrim, Pos::GONE.fade(0.0), 200.0);
        let h = f64::from(self.0.sheet.height());
        if r.pos(&self.0.sheet).is_some_and(|p| p.on) {
            r.glide(&self.0.sheet, Pos { y: h, ..Pos::GONE }, 260.0);
        }
        true
    }

    /// A menu beside `at`.
    pub fn menu(&self, lines: Vec<Line>, at: Spot) {
        let Some(r) = self.root() else { return };
        self.close();
        clear(&self.0.menu);
        for l in lines {
            let b = row(12, if l.bad { "bad" } else { "" });
            b.append(&Icon::new(l.icon, 20));
            b.append(&label(&l.name, ""));
            let (me, act) = (self.clone(), l.act.clone());
            self.0.menu.append(&plain(&b, &l.name, move |_| {
                me.close();
                act();
            }));
        }
        let (w, h) = (f64::from(r.width()), f64::from(r.height()));
        let tall = f64::from(self.0.menu.measure(gtk::Orientation::Vertical, WIDE).1);
        let wide = f64::from(self.0.menu.measure(gtk::Orientation::Horizontal, -1).1);
        let x = (at.x + at.w / 2.0 - wide / 2.0).clamp(12.0, (w - wide - 12.0).max(12.0));
        let above = at.y + at.h + tall + 16.0 > h - 20.0;
        let (x, y) = match above {
            false => (x, at.y + at.h + 10.0),
            true if at.y - tall - 10.0 >= 40.0 => (x, at.y - tall - 10.0),
            // No room over it, nor under: at its side, as far as there's room.
            true => {
                let left = at.x + at.w / 2.0 < w / 2.0;
                let x = if left { (at.x + at.w + 8.0).min(w - wide - 12.0) } else { (at.x - wide - 8.0).max(12.0) };
                (x, (at.y + at.h / 2.0 - tall / 2.0).clamp(40.0, (h - tall - 40.0).max(40.0)))
            }
        };
        self.0.scrim.set_css_classes(&[]);
        r.set(&self.0.scrim, Pos::FULL);
        r.set(&self.0.menu, Pos { x, y: y + if above { 8.0 } else { -8.0 }, o: 0.0, ..Pos::FULL });
        r.glide(&self.0.menu, Pos { x, y, ..Pos::FULL }, 180.0);
        self.turn(true);
    }

    /// Comes up from the bottom, with a title and what's under it.
    pub fn sheet(&self, title: &str, body: &impl IsA<gtk::Widget>) {
        self.sheet_with(title, None, body);
    }

    /// The same, with something at the title's end. No title: the body has its own.
    pub fn sheet_with(&self, title: &str, end: Option<&gtk::Widget>, body: &impl IsA<gtk::Widget>) {
        let Some(r) = self.root() else { return };
        self.close();
        self.0.taker.take();
        let s = &self.0.sheet;
        clear(s);
        let grip = row(0, "handle");
        grip.set_halign(gtk::Align::Center);
        grip.set_margin_top(10);
        grip.set_margin_bottom(14);
        let l = label(title, "h2");
        l.set_ellipsize(pango::EllipsizeMode::None);
        l.set_wrap(true);
        l.set_xalign(0.0);
        s.append(&grip);
        l.set_hexpand(true);
        let top = row(8, "");
        top.append(&l);
        if let Some(e) = end {
            top.append(e);
        }
        top.set_visible(!title.is_empty());
        s.append(&top);
        // One that's longer than there's room for scrolls.
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .propagate_natural_height(true)
            .max_content_height(r.height() * 82 / 100 - 110)
            .child(body)
            .build();
        s.append(&scroll);
        self.0.scroll.replace(Some(scroll));
        let tall = f64::from(s.measure(gtk::Orientation::Vertical, r.width()).1);
        self.0.scrim.set_css_classes(&["scrim"]);
        r.set(&self.0.scrim, Pos::FULL.fade(0.0));
        r.glide(&self.0.scrim, Pos::FULL, 250.0);
        r.set(s, Pos { y: tall, ..Pos::FULL });
        r.glide(s, Pos::FULL, 320.0);
        self.turn(true);
    }

    /// One of several, each a row: `lines`' names, with a picture of its own or an icon, and a few words under it.
    pub fn choose(&self, title: &str, lines: Vec<(Line, Option<gtk::Widget>, &str)>) {
        self.sheet(title, &self.rows(lines));
    }

    /// Its rows, for a sheet that has more than them.
    pub fn rows(&self, lines: Vec<(Line, Option<gtk::Widget>, &str)>) -> gtk::Box {
        let b = col(0, "rows");
        b.set_margin_top(8);
        for (l, pic, under) in lines {
            let r = row(14, if l.bad { "bad" } else { "" });
            r.append(&pic.unwrap_or_else(|| crate::look::square(l.icon)));
            let w = col(0, "");
            w.set_valign(gtk::Align::Center);
            for (t, c) in [(l.name.as_str(), "name"), (under, "mut small")] {
                if !t.is_empty() {
                    let t = label(t, c);
                    t.set_xalign(0.0);
                    w.append(&t);
                }
            }
            r.append(&w);
            let (me, act) = (self.clone(), l.act.clone());
            b.append(&plain(&r, &l.name, move |_| {
                me.close();
                act();
            }));
        }
        b
    }

    /// A few words, with an Undo when there's one.
    pub fn toast(&self, text: &str, undo: Option<Act>) {
        let Some(r) = self.root() else { return };
        let t = &self.0.toast;
        clear(t);
        let l = label(text, "");
        l.set_ellipsize(pango::EllipsizeMode::None);
        l.set_wrap(true);
        l.set_xalign(0.0);
        l.set_hexpand(true);
        l.set_margin_top(8);
        l.set_margin_bottom(8);
        t.append(&l);
        let long = undo.is_some();
        if let Some(f) = undo {
            let me = self.clone();
            let b = plain(&label("Undo", ""), "Undo", move |_| {
                me.quiet();
                f();
            });
            b.set_valign(gtk::Align::Center);
            t.append(&b);
        }
        let from = r.pos(t).filter(|p| p.on).unwrap_or(Pos { y: 30.0, o: 0.0, ..Pos::FULL });
        r.set(t, from);
        r.glide(t, Pos::FULL, 300.0);
        if let Some(id) = self.0.going.borrow_mut().take() {
            id.remove();
        }
        let me = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(if long { 5000 } else { 2600 }), move || {
            me.0.going.borrow_mut().take();
            me.quiet();
        });
        self.0.going.replace(Some(id));
    }

    /// The words that were said go away.
    pub fn quiet(&self) {
        if let Some(r) = self.root().filter(|r| r.pos(&self.0.toast).is_some_and(|p| p.on)) {
            r.glide(&self.0.toast, Pos { y: 30.0, o: 0.0, ..Pos::GONE }, 250.0);
        }
    }
}
