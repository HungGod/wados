//! Everything there is on the phone, up from Home: its wadspaces and its own
//! apps as icons, found by name, or by an app that's in one.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use wad_gtk::Icon;

use crate::desk;
use crate::drag::drag;
use crate::look::{self, PROGRAMS, clear, col, held, label, plain, row};
use crate::phone::Phone;
use crate::stage::{Pos, moves};
use crate::store::Item;
use crate::words::Line;

const ACROSS: i32 = 4;

pub struct Drawer {
    phone: Weak<Phone>,
    pub widget: gtk::Box,
    find: gtk::Entry,
    chips: gtk::Box,
    list: gtk::Box,
    scroll: gtk::ScrolledWindow,
    on: Cell<bool>,
    /// The tag whose wadspaces are shown; none: all.
    tag: RefCell<Option<String>>,
    /// What the list shows, in words: it's made again only when that's something else.
    shown: RefCell<String>,
    /// What Return opens.
    first: RefCell<Option<Item>>,
}

impl Drawer {
    pub fn new(me: &Weak<Phone>) -> Self {
        let widget = col(0, "sheetish");
        let find = gtk::Entry::builder()
            .placeholder_text("Search wadspaces and apps")
            .css_classes(["find", "with-icon"])
            .build();
        let glass = Icon::new("search", 18);
        glass.set_halign(gtk::Align::Start);
        glass.set_margin_start(18);
        glass.set_can_target(false);
        glass.add_css_class("mut");
        let top = gtk::Overlay::builder()
            .child(&find)
            .margin_top(42)
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(12)
            .build();
        top.add_overlay(&glass);
        let chips = row(7, "");
        chips.set_margin_start(16);
        chips.set_margin_end(16);
        chips.set_margin_bottom(8);
        let along = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(&chips)
            .build();
        let list = col(0, "");
        list.set_margin_start(8);
        list.set_margin_end(8);
        list.set_margin_bottom(46);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .vexpand(true)
            .child(&list)
            .build();
        widget.append(&top);
        widget.append(&along);
        widget.append(&scroll);
        let weak = me.clone();
        find.connect_changed(move |_| {
            if let Some(me) = weak.upgrade() {
                me.drawer.fill(&me);
            }
        });
        let tap = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let weak = me.clone();
        tap.connect_pressed(move |_, _, _, _| {
            if let Some(me) = weak.upgrade() {
                me.keys_for(&me.drawer.find, false);
            }
        });
        find.add_controller(tap);
        let weak = me.clone();
        find.connect_activate(move |e| {
            let Some(me) = weak.upgrade() else { return };
            let first = me.drawer.first.borrow().clone();
            match first.filter(|_| !e.text().trim().is_empty()) {
                Some(i) => open(&me, &i, None),
                None => me.keys_down(),
            }
        });
        // At the top of the list, a pull down closes it.
        let (a, b, c) = (me.clone(), me.clone(), me.clone());
        let on = Rc::new(Cell::new(false));
        let (o1, o2, o3) = (on.clone(), on.clone(), on);
        drag(
            &widget,
            gtk::PropagationPhase::Capture,
            move |_, _| {
                o1.set(false);
                a.upgrade().is_some_and(|me| me.drawer.scroll.vadjustment().value() <= 0.0)
            },
            move |d| {
                let Some(me) = b.upgrade() else { return false };
                if !o2.get() && d.dy > 10.0 && d.dy > d.dx.abs() {
                    o2.set(true);
                }
                if o2.get() {
                    me.root.set(&me.drawer.widget, Pos { y: d.dy.max(0.0), ..Pos::FULL });
                }
                o2.get()
            },
            move |d, _| {
                if let Some(me) = c.upgrade()
                    && o3.get()
                {
                    me.drawer.let_go(&me, d.dy < 120.0 && d.vy < 0.5);
                }
            },
        );
        Self {
            phone: me.clone(),
            widget,
            find,
            chips,
            list,
            scroll,
            on: Cell::new(false),
            tag: RefCell::default(),
            shown: RefCell::default(),
            first: RefCell::default(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on.get()
    }

    /// What the keyboard covers of it.
    pub fn set_keys(&self, h: i32) {
        self.scroll.set_margin_bottom(h);
    }

    /// Follows the finger up from the bottom.
    pub fn pull(&self, me: &Rc<Phone>, dy: f64) {
        let h = me.size().1;
        self.begin(me);
        me.root.set(&self.widget, Pos { y: (h + dy * 1.6).clamp(0.0, h), ..Pos::FULL });
    }

    fn begin(&self, me: &Rc<Phone>) {
        if me.root.pos(&self.widget).is_none_or(|p| !p.on) {
            self.tag.take();
            self.find.set_text("");
            self.scroll.vadjustment().set_value(0.0);
            self.fill(me);
            me.root.set(&self.widget, Pos { y: me.size().1, ..Pos::FULL });
        }
    }

    /// All the way up, or away.
    pub fn let_go(&self, me: &Rc<Phone>, open: bool) {
        if open {
            self.begin(me);
            self.on.set(true);
            me.root.glide(&self.widget, Pos::FULL, 300.0);
        } else {
            self.on.set(false);
            self.away(me);
        }
        me.changed();
    }

    fn away(&self, me: &Phone) {
        me.keys_down();
        me.root.glide(&self.widget, Pos { y: me.size().1, ..Pos::GONE }, if moves(&me.root) { 300.0 } else { 0.0 });
    }

    /// Whether it was open.
    pub fn close(&self) -> bool {
        let was = self.on.replace(false);
        if let Some(me) = self.phone.upgrade().filter(|_| was) {
            self.away(&me);
        }
        was
    }

    /// As it is now, on the screen or not: it's there at once when it's pulled up.
    pub fn draw(&self) {
        if let Some(me) = self.phone.upgrade() {
            self.fill(&me);
            me.root.warm(&self.widget);
        }
    }

    fn fill(&self, me: &Rc<Phone>) {
        let q = self.find.text().trim().to_lowercase();
        let has = |s: &str| s.to_lowercase().contains(&q);
        let tags = me.store.tags();
        let tag = self.tag.borrow().clone().filter(|t| tags.iter().any(|(id, _)| id == t));
        let mut spaces = me.store.live();
        spaces.retain(|w| {
            (tag.is_none() || w.tag == tag)
                && (has(&w.name) || w.chosen_apps().any(|a| has(wad_model::catalog::app_name(a))))
        });
        let spaces: Vec<_> = spaces.into_iter().map(|w| Item::Wadspace { id: w.id, big: false }).collect();
        let programs: Vec<_> =
            PROGRAMS.iter().filter(|p| tag.is_none() && has(p.name)).map(|p| Item::App { key: p.key.into() }).collect();
        let all = || spaces.iter().chain(&programs);
        let how = all().fold(format!("{q}|{tag:?}|{tags:?}"), |s, i| format!("{s}|{}:{}", i.key(), desk::how(me, i)));
        self.first.replace(all().next().cloned());
        if *self.shown.borrow() == how {
            return;
        }
        self.shown.replace(how);

        clear(&self.chips);
        let on_top = q.is_empty() && !tags.is_empty();
        self.chips.set_visible(on_top);
        if on_top {
            let names = std::iter::once((None, "All".to_owned())).chain(tags.into_iter().map(|(id, n)| (Some(id), n)));
            for (id, name) in names {
                let weak = me.weak();
                let to = id.clone();
                let b = plain(&label(&name, ""), &name, move |_| {
                    if let Some(me) = weak.upgrade() {
                        me.drawer.tag.replace(to.clone());
                        me.drawer.fill(&me);
                    }
                });
                b.add_css_class("chip");
                if id == tag {
                    b.add_css_class("on");
                }
                self.chips.append(&b);
            }
        }

        clear(&self.list);
        let mut l: Vec<gtk::Widget> = spaces.iter().map(|i| one(me, i)).collect();
        if q.is_empty() {
            let plus = look::tile(&Icon::new("plus", 26), "dash", 58);
            let weak = me.weak();
            l.push(
                named(&plus, "New", "New wadspace", move |_| {
                    if let Some(me) = weak.upgrade() {
                        me.new_space();
                    }
                })
                .upcast(),
            );
        }
        if !l.is_empty() {
            self.list.append(&grid(&l));
        }
        if !programs.is_empty() {
            let t = label("The phone", "mut strong");
            t.set_xalign(0.0);
            t.set_margin_top(20);
            t.set_margin_bottom(8);
            t.set_margin_start(8);
            self.list.append(&t);
            self.list.append(&grid(&programs.iter().map(|i| one(me, i)).collect::<Vec<_>>()));
        }
        if self.list.first_child().is_none() {
            let t = label(&format!("Nothing called \u{201c}{}\u{201d}", self.find.text().trim()), "mut");
            t.set_margin_top(80);
            self.list.append(&t);
        }
    }
}

fn grid(all: &[gtk::Widget]) -> gtk::Grid {
    let g = gtk::Grid::builder().column_homogeneous(true).row_spacing(10).build();
    for (i, w) in (0..).zip(all) {
        g.attach(w, i % ACROSS, i / ACROSS, 1, 1);
    }
    // A row that isn't full is as wide as one that is.
    for i in all.len() as i32..ACROSS {
        g.attach(&row(0, ""), i, 0, 1, 1);
    }
    g
}

fn named(pic: &gtk::Widget, short: &str, name: &str, f: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = col(6, "it");
    b.append(pic);
    let l = label(short, "name");
    l.set_max_width_chars(1);
    l.set_hexpand(true);
    b.append(&l);
    b.set_margin_top(4);
    b.set_margin_bottom(4);
    plain(&b, name, f)
}

/// A wadspace or an app: a tap opens it, a finger that stays has its menu.
fn one(me: &Rc<Phone>, i: &Item) -> gtk::Widget {
    let (weak, to) = (me.weak(), i.clone());
    let name = desk::title(me, i);
    let b = named(&desk::picture(me, i, 58), &name, &name, move |b| {
        if let Some(me) = weak.upgrade() {
            let from = b.child().and_then(|c| c.first_child()).and_then(|p| me.spot(&p));
            open(&me, &to, from);
        }
    });
    let (weak, to) = (me.weak(), i.clone());
    held(&b, move |b| {
        let Some(me) = weak.upgrade() else { return };
        let Some(at) = b.first_child().and_then(|c| c.first_child()).and_then(|p| me.spot(&p)) else { return };
        let on_home = me.store.saved(|s| desk::Desk::find(s, &to.key())).is_some();
        let lines = match &to {
            Item::Wadspace { id, .. } => me.space_menu(id, on_home, None),
            i => {
                let (weak, i2) = (me.weak(), i.clone());
                let open = Line::new("external-link", "Open", move || {
                    if let Some(me) = weak.upgrade() {
                        open(&me, &i2, None);
                    }
                });
                vec![open, me.home_line(i, on_home)]
            }
        };
        me.words.menu(lines, at);
    });
    b.upcast()
}

fn open(me: &Rc<Phone>, i: &Item, from: Option<crate::phone::Spot>) {
    match i {
        Item::Wadspace { id, .. } => me.open_space(id, from),
        Item::App { key } => {
            if let Some(p) = look::program(key) {
                me.open_program(p, &[], from);
            }
        }
        _ => {}
    }
}
