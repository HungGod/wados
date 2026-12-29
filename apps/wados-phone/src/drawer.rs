//! Every wadspace, up from Home: found by name, or by an app that's in it.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use gtk::prelude::*;

use crate::drag::drag;
use crate::look::{PROGRAMS, clear, col, cover, label, plain, program_tile, row};
use crate::phone::Phone;
use crate::stage::{Pos, moves};
use crate::switch::item;

pub struct Drawer {
    phone: Weak<Phone>,
    pub widget: gtk::Box,
    find: gtk::Entry,
    list: gtk::Box,
    scroll: gtk::ScrolledWindow,
    on: Cell<bool>,
}

impl Drawer {
    pub fn new(me: &Weak<Phone>) -> Self {
        let widget = col(0, "sheetish");
        let find = gtk::Entry::builder()
            .placeholder_text("Search wadspaces and apps")
            .css_classes(["find"])
            .margin_top(42)
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(12)
            .build();
        let list = col(0, "");
        list.set_margin_start(16);
        list.set_margin_end(16);
        list.set_margin_bottom(46);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .vexpand(true)
            .child(&list)
            .build();
        widget.append(&find);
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
        find.connect_activate(move |_| {
            if let Some(me) = weak.upgrade() {
                me.keys_down();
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
        Self { phone: me.clone(), widget, find, list, scroll, on: Cell::new(false) }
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
            me.root.glide(&self.widget, Pos::FULL, 380.0);
        } else {
            self.on.set(false);
            self.away(me);
        }
        me.changed();
    }

    fn away(&self, me: &Phone) {
        me.keys_down();
        me.root.glide(&self.widget, Pos { y: me.size().1, ..Pos::GONE }, if moves(&me.root) { 380.0 } else { 0.0 });
    }

    /// Whether it was open.
    pub fn close(&self) -> bool {
        let was = self.on.replace(false);
        if let Some(me) = self.phone.upgrade().filter(|_| was) {
            self.away(&me);
        }
        was
    }

    pub fn draw(&self) {
        if let Some(me) = self.phone.upgrade().filter(|_| self.on.get()) {
            self.fill(&me);
        }
    }

    fn fill(&self, me: &Rc<Phone>) {
        clear(&self.list);
        let q = self.find.text().trim().to_lowercase();
        let has = |s: &str| s.to_lowercase().contains(&q);
        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(10).column_spacing(10).build();
        let mut n = 0;
        for w in me.store.live() {
            if !has(&w.name) && !w.chosen_apps().any(|a| has(wad_model::catalog::app_name(a))) {
                continue;
            }
            let c = cover(&w, me.space(&w.id).is_some(), false);
            c.set_size_request(-1, 128);
            let (weak, id) = (me.weak(), w.id.clone());
            let b = plain(&c, &w.name, move |b| {
                if let Some(me) = weak.upgrade() {
                    me.open_space(&id, me.spot(b));
                }
            });
            grid.attach(&b, n % 2, n / 2, 1, 1);
            n += 1;
        }
        if n == 1 {
            grid.attach(&row(0, ""), 1, 0, 1, 1);
        }
        if q.is_empty() {
            let new = col(8, "cover dash");
            new.set_size_request(-1, 128);
            let inner = col(8, "");
            inner.set_valign(gtk::Align::Center);
            inner.set_vexpand(true);
            inner.append(&wad_gtk::Icon::new("plus", 28));
            inner.append(&label("New wadspace", "strong"));
            new.append(&inner);
            let weak = me.weak();
            let b = plain(&new, "New wadspace", move |_| {
                if let Some(me) = weak.upgrade() {
                    me.new_space();
                }
            });
            grid.attach(&b, n % 2, n / 2, 1, 1);
        }
        self.list.append(&grid);
        let programs: Vec<_> = PROGRAMS.iter().filter(|p| has(p.name)).collect();
        if !programs.is_empty() {
            let l = label("The phone", "mut strong");
            l.set_xalign(0.0);
            l.set_margin_top(20);
            l.set_margin_bottom(8);
            self.list.append(&l);
            let g = gtk::Grid::builder().column_homogeneous(true).build();
            for i in 0..4 {
                g.attach(&row(0, ""), i, 0, 1, 1);
            }
            for (i, p) in (0..).zip(&programs) {
                let (weak, p) = (me.weak(), *p);
                g.attach(
                    &item(&program_tile(p, 58), p.name, -1, false, move |b| {
                        if let Some(me) = weak.upgrade() {
                            me.open_program(p, &[], me.spot(b));
                        }
                    }),
                    i % 4,
                    1 + i / 4,
                    1,
                    1,
                );
            }
            self.list.append(&g);
        } else if n == 0 {
            let l = label(&format!("Nothing called \u{201c}{}\u{201d}", self.find.text().trim()), "mut");
            l.set_margin_top(80);
            self.list.append(&l);
        }
    }
}
