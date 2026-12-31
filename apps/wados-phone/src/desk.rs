//! Home's own home screen: pages of wadspaces, programs, groups and a clock,
//! and a dock. A tap opens a thing; held, it has a menu; and moved from there,
//! the menu goes and it comes along, to another place, onto another one (a
//! group), or away.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_gtk::picture::Picture;
use wad_gtk::{Icon, clock};

use crate::drag::{Drag, drag};
use crate::look::{self, col, cover, label, program_tile, row, space_tile};
use crate::phone::{Phone, Spot};
use crate::stage::{Pos, Stage};
use crate::store::{COLUMNS, IN_DOCK, Item, Saved, place};
use crate::words::{Line, Step};

const SIDE: f64 = 14.0;
const TOP: f64 = 40.0;
const DOCK: f64 = 76.0;
/// The least a row is tall: a clock and three rows of wadspaces are on the phone's screen.
const ROW: f64 = 88.0;
/// The room at a question's sides (phone.css, `.sheet`).
const SHEET: f64 = 18.0;
/// What the dock, the dots and the line take at the bottom.
const FOOT: f64 = 128.0;
/// How far a finger that held a thing goes before it takes it along: one that only trembles has its menu.
const PICK: f64 = 14.0;

/// A thing on the screen: how it was drawn (again only when that changes), and where it is.
struct Shown {
    w: gtk::Widget,
    how: String,
    at: Spot,
    dock: bool,
    page: usize,
}

struct Held {
    item: Item,
    ghost: gtk::Widget,
    /// Where on it the finger is.
    off: (f64, f64),
    before: Saved,
    /// The thing it's over the middle of: let go there, they're a group.
    aim: Option<String>,
    zone: Option<usize>,
    zones: gtk::Box,
    turning: Option<glib::SourceId>,
    at: (f64, f64),
}

/// One in the open group's sheet, that a finger holds.
struct Taken {
    item: Item,
    ghost: gtk::Widget,
    b: gtk::Button,
    /// Where it was, and where the sheet is.
    from: Spot,
    sheet: Spot,
    moved: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Pull {
    Pages,
    Drawer,
    Shade,
    /// It was held: its menu is there, and the finger still on it.
    Menu,
    Held,
    Done,
}

pub struct Desk {
    phone: Weak<Phone>,
    all: gtk::Overlay,
    wall: Picture,
    holder: Stage,
    board: Stage,
    dock: Stage,
    dots: gtk::Box,
    shown: RefCell<HashMap<String, Shown>>,
    page: Cell<usize>,
    pull: Cell<Option<Pull>>,
    pressed: RefCell<Option<String>>,
    hold: RefCell<Option<glib::SourceId>>,
    held: RefCell<Option<Held>>,
    taken: RefCell<Option<Taken>>,
    /// The finger on a group's sheet has taken one out of it, and carries it: where that sheet was.
    out: Cell<Option<(f64, f64)>>,
}

fn time(me: &Phone) -> String {
    clock::large(me.h24.get())
}

/// The day, as the clock says it: "Tuesday 29 December".
fn day() -> String {
    clock::say("%A %-d %B")
}

impl Desk {
    pub fn new(me: &Weak<Phone>) -> Self {
        let (holder, board, dock) = (Stage::new(), Stage::new(), Stage::new());
        board.set_overflow(gtk::Overflow::Visible);
        holder.add(&board, Pos::FULL);
        let dots = row(7, "");
        dots.set_halign(gtk::Align::Center);
        dots.set_valign(gtk::Align::End);
        dots.set_margin_bottom(112);
        dots.set_can_target(false);
        let tray = row(0, "dock");
        tray.set_valign(gtk::Align::End);
        tray.set_size_request(-1, DOCK as i32);
        tray.set_margin_start(14);
        tray.set_margin_end(14);
        tray.set_margin_bottom(32);
        let wall = Picture::new(&wad_model::Wallpaper::Empty, 0.0);
        let all = gtk::Overlay::builder().child(&wall).build();
        for w in [
            row(0, "shade-over").upcast_ref::<gtk::Widget>(),
            tray.upcast_ref(),
            holder.upcast_ref(),
            dock.upcast_ref(),
            dots.upcast_ref(),
        ] {
            all.add_overlay(w);
        }
        let d = Self {
            phone: me.clone(),
            all,
            wall,
            holder,
            board,
            dock,
            dots,
            shown: RefCell::default(),
            page: Cell::new(0),
            pull: Cell::new(None),
            pressed: RefCell::default(),
            hold: RefCell::default(),
            held: RefCell::default(),
            taken: RefCell::default(),
            out: Cell::default(),
        };
        d.gestures();
        d
    }

    pub fn widget(&self) -> gtk::Widget {
        self.all.clone().upcast()
    }

    /// Where a thing is on the screen: its picture, not its name. None when it isn't on this page.
    pub fn spot_of(&self, key: &str) -> Option<Spot> {
        let me = self.phone.upgrade()?;
        let shown = self.shown.borrow();
        let s = shown.get(key).filter(|s| s.dock || s.page == self.page.get());
        if let Some(s) = s {
            let pic = s.w.first_child().filter(gtk::prelude::WidgetExt::is_visible)?;
            return me.spot(&pic).or(Some(s.at));
        }
        // In a group: into that.
        let group = me.store.saved(|s| {
            s.pages.iter().chain([&s.dock]).flatten().find_map(|i| match i {
                Item::Group { items, .. } if items.iter().any(|x| x.key() == key) => Some(i.key()),
                _ => None,
            })
        })?;
        drop(shown);
        self.spot_of(&group)
    }

    fn cell(&self, me: &Phone) -> (f64, f64, usize) {
        let (w, h) = me.size();
        let cw = (w - 2.0 * SIDE) / COLUMNS as f64;
        let room = h - TOP - FOOT;
        let rows = (room / ROW).floor().max(3.0);
        (cw, (room / rows).floor().min(112.0), rows as usize)
    }

    /// The clock goes on.
    pub fn tick(&self) {
        let said = self.shown.borrow().get("clock").map(|s| s.how.clone());
        if self.phone.upgrade().is_some_and(|me| said.is_some_and(|s| s != how(&me, &Item::Clock))) {
            self.draw();
        }
    }

    /// Puts everything where it is now: what's new is drawn, what moved goes there.
    pub fn draw(&self) {
        let Some(me) = self.phone.upgrade() else { return };
        if me.root.width() == 0 {
            return;
        }
        let (cw, ch, room) = self.cell(&me);
        let (w, h) = me.size();
        let live: Vec<String> = me.store.live().into_iter().map(|w| w.id).collect();
        if self.held.borrow().is_none() {
            me.store.save(|s| {
                // Before wadd has said what there is, everything may still be there.
                if !live.is_empty() {
                    s.meet(&live);
                    s.tidy(&live, room);
                }
            });
        }
        self.wall.set_wallpaper(&me.store.home_wallpaper());
        let saved = me.store.saved(Clone::clone);
        self.page.set(self.page.get().min(saved.pages.len() - 1));
        let mut old = self.shown.take();
        let mut new = HashMap::new();
        let mut put = |i: &Item, at: Spot, dock: bool, page: usize| {
            let how = how(&me, i);
            let k = i.key();
            let stage = if dock { &self.dock } else { &self.board };
            let same = old.remove(&k).and_then(|s| {
                if s.dock == dock && s.how == how && (s.at.w, s.at.h) == (at.w, at.h) {
                    return Some(s.w);
                }
                (if s.dock { &self.dock } else { &self.board }).remove(&s.w);
                None
            });
            let pos = Pos { x: at.x, y: at.y, ..Pos::FULL };
            let w = match same {
                Some(w) => {
                    stage.glide(&w, pos, 260.0);
                    w
                }
                None => {
                    let w = draw(&me, i, if dock { As::Dock } else { As::Page });
                    w.set_halign(gtk::Align::Start);
                    w.set_valign(gtk::Align::Start);
                    w.set_size_request(at.w as i32, at.h as i32);
                    stage.add(&w, pos);
                    w
                }
            };
            let held = self.held.borrow().as_ref().is_some_and(|h| h.item.key() == k);
            w.set_opacity(if held { 0.0 } else { 1.0 });
            new.insert(k, Shown { w, how, at, dock, page });
        };
        for (p, items) in saved.pages.iter().enumerate() {
            for (i, (c, r)) in items.iter().zip(place(items)) {
                let (iw, ih) = i.cells();
                let at = Spot {
                    x: p as f64 * w + SIDE + c as f64 * cw,
                    y: TOP + r as f64 * ch,
                    w: iw as f64 * cw,
                    h: ih as f64 * ch,
                };
                put(i, at, false, p);
            }
        }
        let n = saved.dock.len().max(1) as f64;
        for (i, x) in saved.dock.iter().enumerate() {
            let dw = (w - 2.0 * SIDE) / n;
            put(x, Spot { x: SIDE + i as f64 * dw, y: h - 32.0 - DOCK, w: dw, h: DOCK }, true, 0);
        }
        for s in old.into_values() {
            (if s.dock { &self.dock } else { &self.board }).remove(&s.w);
        }
        self.shown.replace(new);
        self.draw_dots(saved.pages.len());
        self.slide(0.0, false);
    }

    fn draw_dots(&self, n: usize) {
        look::clear(&self.dots);
        for i in 0..if n > 1 { n } else { 0 } {
            self.dots.append(&row(0, if i == self.page.get() { "pdot on" } else { "pdot" }));
        }
    }

    fn slide(&self, dx: f64, anim: bool) {
        let Some(me) = self.phone.upgrade() else { return };
        let x = dx - self.page.get() as f64 * me.size().0;
        let pos = Pos { x, ..Pos::FULL };
        if anim { self.holder.glide(&self.board, pos, 380.0) } else { self.holder.set(&self.board, pos) }
    }

    pub fn set_page(&self, p: usize) {
        let Some(me) = self.phone.upgrade() else { return };
        let n = me.store.saved(|s| s.pages.len());
        self.page.set(p.min(n - 1));
        self.draw_dots(n);
        self.slide(0.0, true);
    }

    /// The thing under a point of the screen.
    fn under(&self, x: f64, y: f64) -> Option<String> {
        let me = self.phone.upgrade()?;
        let across = self.page.get() as f64 * me.size().0;
        let shown = self.shown.borrow();
        let hit = |s: &Shown| {
            let x = if s.dock { x } else { x + across };
            x >= s.at.x && x < s.at.x + s.at.w && y >= s.at.y && y < s.at.y + s.at.h
        };
        shown.iter().find(|(_, s)| hit(s)).map(|(k, _)| k.clone())
    }

    fn unhold(&self) {
        if let Some(id) = self.hold.borrow_mut().take() {
            id.remove();
        }
    }

    fn gestures(&self) {
        let (a, b, c) = (self.phone.clone(), self.phone.clone(), self.phone.clone());
        drag(
            &self.all,
            gtk::PropagationPhase::Capture,
            move |x, y| a.upgrade().is_some_and(|me| me.desk.press(&me, x, y)),
            move |d| b.upgrade().is_some_and(|me| me.desk.moved(&me, d)),
            move |d, whole| {
                if let Some(me) = c.upgrade() {
                    me.desk.let_go(&me, d, whole);
                }
            },
        );
    }

    fn press(&self, me: &Rc<Phone>, x: f64, y: f64) -> bool {
        self.pull.set(None);
        self.unhold();
        let key = self.under(x, y);
        self.pressed.replace(key.clone());
        // What begins at the top is quick settings'.
        if y < TOP {
            return true;
        }
        let weak = me.weak();
        let id = glib::timeout_add_local_once(Duration::from_millis(400), move || {
            let Some(me) = weak.upgrade() else { return };
            me.desk.hold.borrow_mut().take();
            match key {
                Some(k) => {
                    me.desk.pull.set(Some(Pull::Menu));
                    me.desk.menu(&me, &k);
                }
                None => {
                    me.desk.pull.set(Some(Pull::Done));
                    me.desk.bare_menu(&me, x, y);
                }
            }
        });
        self.hold.replace(Some(id));
        true
    }

    fn moved(&self, me: &Rc<Phone>, d: &Drag) -> bool {
        let (w, _) = me.size();
        match self.pull.get() {
            None => {
                let far = d.dx.hypot(d.dy);
                // A finger that's on its way isn't holding, however slow it is.
                if far > 5.0 {
                    self.unhold();
                }
                if far < 9.0 {
                    return false;
                }
                self.pull.set(Some(if d.dx.abs() > d.dy.abs() {
                    Pull::Pages
                } else if d.dy < 0.0 {
                    Pull::Drawer
                } else {
                    Pull::Shade
                }));
                return self.moved(me, d);
            }
            Some(Pull::Pages) => {
                let (p, n) = (self.page.get(), me.store.saved(|s| s.pages.len()));
                let end = (p == 0 && d.dx > 0.0) || (p + 1 == n && d.dx < 0.0);
                self.slide(if end { d.dx * 0.3 } else { d.dx.clamp(-w, w) }, false);
            }
            Some(Pull::Drawer) => me.drawer.pull(me, d.dy),
            Some(Pull::Shade) => me.shade.pull(me, d.dy),
            Some(Pull::Menu) if d.dx.hypot(d.dy) > PICK => {
                me.words.close();
                self.pull.set(Some(Pull::Held));
                self.lift(me, d);
                self.carry(me, d.x, d.y);
            }
            Some(Pull::Held) => self.carry(me, d.x, d.y),
            Some(Pull::Menu | Pull::Done) => {}
        }
        true
    }

    fn let_go(&self, me: &Rc<Phone>, d: &Drag, whole: bool) {
        self.unhold();
        let (w, _) = me.size();
        match self.pull.take() {
            None => {
                let k = self.pressed.take();
                if let Some(k) = k.filter(|_| whole) {
                    self.tap(me, &k);
                }
            }
            Some(Pull::Pages) => {
                let by = if d.dx < -w * 0.3 || d.vx < -0.3 {
                    1
                } else if d.dx > w * 0.3 || d.vx > 0.3 {
                    -1
                } else {
                    0
                };
                self.set_page(self.page.get().saturating_add_signed(by));
            }
            Some(Pull::Drawer) => me.drawer.let_go(me, d.dy < -80.0 || d.vy < -0.3),
            Some(Pull::Shade) => me.shade.let_go(me, d.dy > 70.0 || d.vy > 0.3),
            Some(Pull::Held) => self.drop(me),
            Some(Pull::Menu | Pull::Done) => {}
        }
    }

    fn tap(&self, me: &Rc<Phone>, k: &str) {
        let from = self.spot_of(k);
        if let Some(id) = k.strip_prefix("ws:") {
            me.open_space(id, from);
        } else if let Some(p) = k.strip_prefix("app:").and_then(look::program) {
            me.open_program(p, &[], from);
        } else if k.starts_with("group:") {
            self.open_group(me, k);
        }
    }

    /// Something on Home, in a group too.
    pub fn find(s: &Saved, k: &str) -> Option<Item> {
        s.pages.iter().chain([&s.dock]).flatten().find_map(|i| match i {
            i if i.key() == k => Some(i.clone()),
            Item::Group { items, .. } => items.iter().find(|x| x.key() == k).cloned(),
            _ => None,
        })
    }

    /// Changes one of its lists, where `k` is in it.
    fn change(me: &Phone, k: &str, f: impl FnOnce(&mut Vec<Item>, usize)) {
        me.store.save(|s| {
            for l in s.pages.iter_mut().chain([&mut s.dock]) {
                if let Some(i) = l.iter().position(|i| i.key() == k) {
                    return f(l, i);
                }
                for g in l.iter_mut() {
                    if let Item::Group { items, .. } = g
                        && let Some(i) = items.iter().position(|i| i.key() == k)
                    {
                        return f(items, i);
                    }
                }
            }
        });
    }

    pub fn take(me: &Rc<Phone>, k: &str) {
        let was = me.store.saved(Clone::clone);
        Self::change(me, k, |l, i| {
            l.remove(i);
        });
        me.desk.draw();
        Self::undoable(me, "Removed from Home", was);
    }

    fn undoable(me: &Rc<Phone>, text: &str, was: Saved) {
        let weak = me.weak();
        me.words.toast(
            text,
            Some(Rc::new(move || {
                if let Some(me) = weak.upgrade() {
                    me.store.save(|s| (s.pages, s.dock) = (was.pages.clone(), was.dock.clone()));
                    me.desk.draw();
                }
            })),
        );
    }

    fn menu(&self, me: &Rc<Phone>, k: &str) {
        let Some(item) = me.store.saved(|s| Self::find(s, k)) else { return };
        let Some(at) = self.spot_of(k) else { return };
        let act = |f: fn(&Rc<Phone>, &str)| {
            let (me, k) = (me.weak(), k.to_owned());
            move || {
                if let Some(me) = me.upgrade() {
                    f(&me, &k);
                }
            }
        };
        let gone = || me.home_line(&item, true);
        let lines = match &item {
            Item::Clock => vec![gone()],
            Item::App { .. } => {
                vec![Line::new("external-link", "Open", act(|me, k| me.desk.tap(me, k))), gone()]
            }
            Item::Group { .. } => vec![
                Line::new("layers", "Open", act(|me, k| me.desk.open_group(me, k))),
                Line::new("pencil", "Rename", act(Self::rename)),
                Line::new("layout-grid", "Ungroup", act(Self::ungroup)),
            ],
            Item::Wadspace { id } => me.space_menu(id, true),
        };
        me.words.menu(lines, at);
    }

    fn rename(me: &Rc<Phone>, k: &str) {
        let was = me.store.saved(|s| Self::find(s, k)).map(|i| title(me, &i)).unwrap_or_default();
        me.rename_group(k, &was);
    }

    /// Puts one that isn't on Home on the page that's shown.
    pub fn put(me: &Rc<Phone>, item: &Item) {
        let page = me.desk.page.get();
        me.store.save(|s| {
            if let Some(p) = s.pages.get_mut(page) {
                p.push(item.clone());
            }
        });
        me.desk.draw();
        me.words.toast("Added to Home", None);
    }

    /// Takes one out of its group, onto the page that's shown.
    fn ungroup_one(me: &Rc<Phone>, k: &str) {
        let page = me.desk.page.get();
        me.store.save(|s| {
            let all = s.pages.iter_mut().chain([&mut s.dock]).flatten();
            let one = all.into_iter().find_map(|i| match i {
                Item::Group { items, .. } => items.iter().position(|x| x.key() == k).map(|n| items.remove(n)),
                _ => None,
            });
            if let (Some(i), Some(p)) = (one, s.pages.get_mut(page)) {
                p.push(i);
            }
        });
        me.desk.draw();
    }

    fn ungroup(me: &Rc<Phone>, k: &str) {
        Self::change(me, k, |l, i| {
            if let Item::Group { items, .. } = l.remove(i) {
                l.splice(i..i, items);
            }
        });
        me.desk.draw();
    }

    fn bare_menu(&self, me: &Rc<Phone>, x: f64, y: f64) {
        let weak = me.weak();
        let all = Line::new("layers", "All wadspaces", move || {
            if let Some(me) = weak.upgrade() {
                me.drawer.let_go(&me, true);
            }
        });
        let act = |f: fn(&Rc<Phone>)| {
            let weak = me.weak();
            move || {
                if let Some(me) = weak.upgrade() {
                    f(&me);
                }
            }
        };
        let new = Line::new("plus", "New wadspace", act(|me| me.new_space()));
        let wall = Line::new("image", "Wallpaper", act(|me| me.wallpaper_sheet()));
        me.words.menu(vec![wall, new, all], Spot { x: x - 10.0, y: y - 10.0, w: 20.0, h: 20.0 });
    }

    /// What's in a group, in a sheet: as large as on a page. Held, one comes
    /// along, and out of the sheet it's on Home.
    fn open_group(&self, me: &Rc<Phone>, k: &str) {
        let Some(Item::Group { name, items, .. }) = me.store.saved(|s| Self::find(s, k)) else { return };
        let grid = gtk::Grid::builder().column_homogeneous(true).margin_top(6).margin_bottom(6).build();
        let mut all = Vec::new();
        let (cw, ch) = ((me.size().0 - 2.0 * SHEET) / COLUMNS as f64, self.cell(me).1);
        for (x, (c, r)) in items.iter().zip(place(&items)) {
            let (weak, key) = (me.weak(), x.key());
            let b = look::plain(&draw(me, x, As::Page), &title(me, x), move |b| {
                if let Some(me) = weak.upgrade() {
                    let from = me.spot(b);
                    me.words.close();
                    if let Some(id) = key.strip_prefix("ws:") {
                        me.open_space(id, from);
                    } else if let Some(p) = key.strip_prefix("app:").and_then(look::program) {
                        me.open_program(p, &[], from);
                    }
                }
            });
            let (iw, ih) = x.cells();
            b.set_size_request((cw * iw as f64) as i32, (ch * ih as f64) as i32);
            grid.attach(&b, c as i32, r as i32, iw as i32, ih as i32);
            all.push((x.clone(), b));
        }
        let body = col(0, "");
        body.append(&grid);
        let hint = label("Hold one and drag it out to put it on Home.", "mut small");
        hint.set_xalign(0.0);
        body.append(&hint);
        let pen = gtk::CenterBox::builder().center_widget(&Icon::new("pencil", 20)).css_classes(["ib"]).build();
        let (weak, key) = (me.weak(), k.to_owned());
        let pen = look::plain(&pen, "Rename", move |_| weak.upgrade().iter().for_each(|me| Self::rename(me, &key)));
        me.words.sheet_with(&name, Some(pen.upcast_ref()), &body);
        let weak = me.weak();
        me.words.set_taker(move |d, step| {
            let Some(me) = weak.upgrade() else { return false };
            match step {
                Step::Down => me.desk.press_in(&me, &all, d),
                Step::Along => me.desk.pull_out(&me, d),
                Step::Up(whole) => me.desk.put_down(&me, whole),
            }
        });
    }

    // ------------------------------------------------------------ carrying one

    /// The picture that comes along with the finger.
    fn ghost(me: &Phone, item: &Item, to: As, at: Spot) -> gtk::Widget {
        let ghost = draw(me, item, to);
        ghost.set_halign(gtk::Align::Start);
        ghost.set_valign(gtk::Align::Start);
        ghost.set_size_request(at.w as i32, at.h as i32);
        ghost.set_can_target(false);
        me.root.add(&ghost, Pos { x: at.x, y: at.y, ..Pos::FULL });
        ghost
    }

    /// A finger is down in the group's sheet: one that stays on something has it.
    fn press_in(&self, me: &Rc<Phone>, all: &[(Item, gtk::Button)], d: &Drag) -> bool {
        self.unhold();
        let Some(sheet) = me.spot(me.words.question()) else { return false };
        let (x, y) = (sheet.x + d.x, sheet.y + d.y);
        let on = |b: &gtk::Button| me.spot(b).is_some_and(|s| x >= s.x && x < s.x + s.w && y >= s.y && y < s.y + s.h);
        let Some((item, b)) = all.iter().find(|(_, b)| on(b)).cloned() else { return false };
        let weak = me.weak();
        let id = glib::timeout_add_local_once(Duration::from_millis(400), move || {
            let Some(me) = weak.upgrade() else { return };
            me.desk.hold.borrow_mut().take();
            me.words.claim();
            me.desk.take_hold(&me, &item, &b);
        });
        self.hold.replace(Some(id));
        false
    }

    /// One in the open group is held.
    fn take_hold(&self, me: &Rc<Phone>, item: &Item, b: &gtk::Button) {
        let (Some(from), Some(sheet)) = (me.spot(b), me.spot(me.words.question())) else { return };
        let ghost = Self::ghost(me, item, As::Page, from);
        me.root.glide(&ghost, Pos { x: from.x, y: from.y - 8.0, o: 0.92, ..Pos::FULL }, 120.0);
        b.set_opacity(0.0);
        let at = Taken { item: item.clone(), ghost, b: b.clone(), from, sheet, moved: false };
        self.taken.replace(Some(at));
    }

    /// A finger goes along in the group's sheet. Whether it has one of what's in there.
    fn pull_out(&self, me: &Rc<Phone>, d: &Drag) -> bool {
        let mut taken = self.taken.borrow_mut();
        let Some(t) = taken.as_mut() else {
            drop(taken);
            if d.dx.hypot(d.dy) > 5.0 {
                self.unhold();
            }
            let out = self.out.get();
            if let Some((x, y)) = out {
                self.carry(me, d.x + x, d.y + y);
            }
            return out.is_some();
        };
        t.moved |= d.dx.hypot(d.dy) > PICK;
        let (x, y) = (t.sheet.x + d.x, t.sheet.y + d.y);
        me.root.set(&t.ghost, Pos { x: t.from.x + d.dx, y: t.from.y + d.dy - 8.0, o: 0.92, ..Pos::FULL });
        if y >= t.sheet.y {
            return true;
        }
        // Over the sheet's edge: it's on Home from here on.
        let Some(t) = taken.take() else { return true };
        drop(taken);
        self.out.set(Some((t.sheet.x, t.sheet.y)));
        me.words.aside();
        let before = me.store.saved(Clone::clone);
        let (page, key) = (self.page.get(), t.item.key());
        me.store.save(|s| {
            for i in s.pages.iter_mut().chain([&mut s.dock]).flatten() {
                if let Item::Group { items, .. } = i {
                    items.retain(|x| x.key() != key);
                }
            }
            if let Some(p) = s.pages.get_mut(page) {
                p.push(t.item.clone());
            }
        });
        // As large as it's going to be.
        let ((cw, ch, _), (iw, ih)) = (self.cell(me), t.item.cells());
        t.ghost.set_size_request((cw * iw as f64) as i32, (ch * ih as f64) as i32);
        let off = (x - t.from.x - d.dx, y - t.from.y - d.dy + 8.0);
        self.carries(me, t.item, t.ghost, off, before, (x, y));
        self.carry(me, x, y);
        true
    }

    /// The finger in the group's sheet is gone. Whether it had something.
    fn put_down(&self, me: &Rc<Phone>, whole: bool) -> bool {
        self.unhold();
        if self.out.take().is_some() {
            me.words.close();
            self.drop(me);
            return true;
        }
        let Some(t) = self.taken.take() else { return false };
        let (root, ghost, b) = (me.root.clone(), t.ghost, t.b);
        root.glide(&ghost, Pos { x: t.from.x, y: t.from.y, ..Pos::FULL }, 180.0);
        glib::timeout_add_local_once(Duration::from_millis(190), move || {
            root.remove(&ghost);
            b.set_opacity(1.0);
        });
        if whole && !t.moved {
            let (weak, key) = (me.weak(), t.item.key());
            let out = move || weak.upgrade().iter().for_each(|me| Self::ungroup_one(me, &key));
            me.words.menu(vec![Line::new("house", "Put it back on Home", out)], t.from);
        }
        true
    }

    fn lift(&self, me: &Rc<Phone>, d: &Drag) {
        let Some(k) = self.pressed.borrow().clone() else { return };
        let Some(item) = me.store.saved(|s| Self::find(s, &k)) else { return };
        let (at, dock) = {
            let shown = self.shown.borrow();
            let Some(s) = shown.get(&k) else { return };
            (s.at, s.dock)
        };
        let x = if dock { at.x } else { at.x - self.page.get() as f64 * me.size().0 };
        let ghost = Self::ghost(me, &item, if dock { As::Dock } else { As::Page }, Spot { x, ..at });
        let off = (d.x - d.dx - x, d.y - d.dy - at.y);
        self.carries(me, item, ghost, off, me.store.saved(Clone::clone), (d.x, d.y));
    }

    /// `ghost` is `item`, and goes where the finger goes, that's `off` from its corner; `before`: how it all was.
    fn carries(&self, me: &Phone, item: Item, ghost: gtk::Widget, off: (f64, f64), before: Saved, at: (f64, f64)) {
        let zones = row(10, "zones");
        zones.set_valign(gtk::Align::Start);
        zones.set_homogeneous(true);
        zones.set_margin_top(38);
        zones.set_margin_start(14);
        zones.set_margin_end(14);
        let names: &[(&str, &str)] = match &item {
            Item::Wadspace { .. } => &[("x", "Take off Home"), ("trash", "Trash")],
            Item::Group { .. } => &[("layout-grid", "Ungroup")],
            _ => &[("x", "Take off Home")],
        };
        for (icon, name) in names {
            let b = row(9, "zone");
            if *name == "Trash" {
                b.add_css_class("bad");
            }
            let inner = row(9, "");
            inner.set_halign(gtk::Align::Center);
            inner.set_hexpand(true);
            inner.append(&Icon::new(icon, 20));
            inner.append(&label(name, ""));
            b.append(&inner);
            zones.append(&b);
        }
        me.root.add(&zones, Pos { y: -20.0, o: 0.0, ..Pos::FULL });
        me.root.glide(&zones, Pos::FULL, 200.0);
        me.root.raise(&ghost);
        // A page more, to put it on.
        me.store.save(|s| {
            if s.pages.last().is_none_or(|p| !p.is_empty()) {
                s.pages.push(vec![]);
            }
        });
        let held = Held { item, ghost, off, before, aim: None, zone: None, zones, turning: None, at };
        self.held.replace(Some(held));
        self.draw();
    }

    fn carry(&self, me: &Rc<Phone>, x: f64, y: f64) {
        let (w, h) = me.size();
        let (item, was_aim) = {
            let mut held = self.held.borrow_mut();
            let Some(g) = held.as_mut() else { return };
            g.at = (x, y);
            me.root.set(&g.ghost, Pos { x: x - g.off.0, y: y - g.off.1, o: 0.92, ..Pos::FULL });
            g.zone = None;
            let mut z = g.zones.first_child();
            for i in 0.. {
                let Some(b) = z else { break };
                let on = me.spot(&b).is_some_and(|s| x > s.x && x < s.x + s.w && y > s.y && y < s.y + s.h);
                if on {
                    g.zone = Some(i);
                    b.add_css_class("hot");
                } else {
                    b.remove_css_class("hot");
                }
                z = b.next_sibling();
            }
            (g.item.clone(), g.aim.clone())
        };
        if self.held.borrow().as_ref().is_some_and(|g| g.zone.is_some()) {
            return self.aim(None);
        }
        // At the edge of the screen: the next page, after a moment.
        let side = if x < 16.0 {
            -1
        } else if x > w - 16.0 {
            1
        } else {
            0
        };
        let waiting = self.held.borrow().as_ref().is_some_and(|g| g.turning.is_some());
        if side != 0 {
            if !waiting {
                let weak = me.weak();
                let id = glib::timeout_add_local_once(Duration::from_millis(480), move || {
                    let Some(me) = weak.upgrade() else { return };
                    if let Some(g) = me.desk.held.borrow_mut().as_mut() {
                        g.turning = None;
                    }
                    me.desk.set_page(me.desk.page.get().saturating_add_signed(side));
                });
                if let Some(g) = self.held.borrow_mut().as_mut() {
                    g.turning = Some(id);
                }
            }
            return;
        }
        if let Some(id) = self.held.borrow_mut().as_mut().and_then(|g| g.turning.take()) {
            id.remove();
        }
        let key = item.key();
        let dock = y > h - 32.0 - DOCK - 4.0;
        let across = if dock { 0.0 } else { self.page.get() as f64 * w };
        let x = x + across;
        // The nearest thing, by its own size.
        let near = {
            let shown = self.shown.borrow();
            let here =
                shown.iter().filter(|(k, s)| **k != key && s.dock == dock && (dock || s.page == self.page.get()));
            let far = |s: &Shown| ((x - s.at.x) / s.at.w - 0.5).hypot((y - s.at.y) / s.at.h - 0.5);
            here.map(|(k, s)| (k.clone(), s.at, far(s))).min_by(|a, b| a.2.total_cmp(&b.2))
        };
        if let Some((k, at, _)) = &near {
            let mid = (x - at.x - at.w / 2.0).abs() < at.w * 0.24 && (y - at.y - at.h / 2.0).abs() < at.h * 0.26;
            let both = !matches!(item, Item::Clock | Item::Group { .. }) && k != "clock" && !dock;
            if mid && both {
                return self.aim(Some(k));
            }
        }
        if was_aim.is_some() {
            self.aim(None);
        }
        if dock && item.cells().0 > 2 {
            return;
        }
        let page = self.page.get();
        let mut changed = false;
        me.store.save(|s| {
            let list = if dock { &s.dock } else { &s.pages[page.min(s.pages.len() - 1)] };
            let here = list.iter().position(|i| i.key() == key);
            if dock && here.is_none() && list.len() >= IN_DOCK {
                return;
            }
            let others: Vec<_> = list.iter().filter(|i| i.key() != key).collect();
            let to = match &near {
                Some((k, at, d)) if *d < 1.3 => {
                    let i = others.iter().position(|o| o.key() == *k).unwrap_or(others.len());
                    let after = y > at.y + at.h || (y >= at.y && x > at.x + at.w / 2.0);
                    i + usize::from(after)
                }
                _ => others.len(),
            };
            if here == Some(to) {
                return;
            }
            for l in s.pages.iter_mut().chain([&mut s.dock]) {
                l.retain(|i| i.key() != key);
            }
            let list = if dock { &mut s.dock } else { &mut s.pages[page] };
            list.insert(to.min(list.len()), item.clone());
            changed = true;
        });
        if changed {
            self.draw();
        }
    }

    fn aim(&self, k: Option<&str>) {
        let mut held = self.held.borrow_mut();
        let Some(g) = held.as_mut() else { return };
        if g.aim.as_deref() == k {
            return;
        }
        let shown = self.shown.borrow();
        let old = g.aim.take();
        for (k, on) in [(old.as_deref(), false), (k, true)] {
            if let Some(s) = k.and_then(|k| shown.get(k)) {
                if on { s.w.add_css_class("aim") } else { s.w.remove_css_class("aim") }
            }
        }
        g.aim = k.map(String::from);
    }

    fn drop(&self, me: &Rc<Phone>) {
        self.aim_kept();
        let Some(g) = self.held.take() else { return };
        if let Some(id) = g.turning {
            id.remove();
        }
        me.root.remove(&g.zones);
        let k = g.item.key();
        let back = || me.store.save(|s| (s.pages, s.dock) = (g.before.pages.clone(), g.before.dock.clone()));
        let away = |to: Option<Spot>| {
            let (root, ghost) = (me.root.clone(), g.ghost.clone());
            match to {
                Some(r) => root.glide(&ghost, Pos { x: r.x, y: r.y, ..Pos::FULL }, 240.0),
                None => root.glide(&ghost, Pos { o: 0.0, ..root.pos(&ghost).unwrap_or(Pos::GONE) }, 160.0),
            }
            glib::timeout_add_local_once(Duration::from_millis(if to.is_some() { 250 } else { 170 }), move || {
                root.remove(&ghost);
            });
        };
        match (g.zone, &g.item) {
            (Some(0), Item::Group { .. }) => {
                back();
                Self::ungroup(me, &k);
                return away(None);
            }
            (Some(0), _) => {
                back();
                Self::take(me, &k);
                return away(None);
            }
            (Some(_), Item::Wadspace { id }) => {
                back();
                self.draw();
                me.trash(id);
                return away(None);
            }
            _ => {}
        }
        if let Some(on) = &g.aim {
            let it = g.item.clone();
            me.store.save(|s| {
                for l in s.pages.iter_mut().chain([&mut s.dock]) {
                    l.retain(|i| i.key() != k);
                }
                let Some(t) = s.pages.iter_mut().flatten().find(|i| i.key() == *on) else { return };
                if let Item::Group { items, .. } = t {
                    items.push(it);
                } else {
                    let id = format!("{:x}", glib::random_int());
                    *t = Item::Group { id, name: "Group".into(), items: vec![t.clone(), it] };
                }
            });
            self.draw();
            return away(None);
        }
        self.draw();
        // It settles into its place, and then is that.
        let at = self.shown.borrow().get(&k).map(|s| (s.w.clone(), s.at, s.dock));
        let Some((w, at, dock)) = at else { return away(None) };
        let across = if dock { 0.0 } else { self.page.get() as f64 * me.size().0 };
        w.set_opacity(0.0);
        away(Some(Spot { x: at.x - across, ..at }));
        glib::timeout_add_local_once(Duration::from_millis(240), move || w.set_opacity(1.0));
    }

    /// The mark on what it's over goes; what it was is kept.
    fn aim_kept(&self) {
        let k = self.held.borrow().as_ref().and_then(|g| g.aim.clone());
        if let Some(s) = k.and_then(|k| self.shown.borrow().get(&k).map(|s| s.w.clone())) {
            s.remove_css_class("aim");
        }
    }
}

pub fn title(me: &Phone, i: &Item) -> String {
    match i {
        Item::Clock => String::new(),
        Item::App { key } => look::program(key).map_or(String::new(), |p| p.name.into()),
        Item::Wadspace { id } => me.store.wadspace(id).map_or(String::new(), |w| w.name),
        Item::Group { name, .. } => name.clone(),
    }
}

/// Everything a thing's picture is made of, in words: the same words, the same picture.
pub fn how(me: &Phone, i: &Item) -> String {
    match i {
        Item::Clock => format!("{} {}", time(me), day()),
        Item::App { key } => key.clone(),
        Item::Wadspace { id } => match me.store.wadspace(id) {
            Some(w) => {
                let apps: Vec<_> = w.chosen_apps().take(4).collect();
                format!("{} {:?} {apps:?} {}", w.name, w.look.wallpaper, me.space(id).is_some())
            }
            None => "gone".into(),
        },
        Item::Group { name, items, .. } => items
            .iter()
            .take(4)
            .fold(format!("{name} {}", items.len()), |s, i| format!("{s}|{}|{}", i.key(), how(me, i))),
    }
}

/// Where a thing is drawn: on a page or in a group (a wadspace is its cover there), or at the bottom.
#[derive(Clone, Copy, PartialEq)]
enum As {
    Page,
    Dock,
}

fn draw(me: &Phone, i: &Item, to: As) -> gtk::Widget {
    if *i == Item::Clock {
        let b = col(2, "over");
        b.set_margin_start(10);
        let (t, d) = (label("", "clock"), label(&day(), "date"));
        t.set_markup(&time(me));
        t.set_xalign(0.0);
        d.set_xalign(0.0);
        t.set_valign(gtk::Align::End);
        t.set_vexpand(true);
        d.set_valign(gtk::Align::Start);
        d.set_vexpand(true);
        b.append(&t);
        b.append(&d);
        return b.upcast();
    }
    if let Item::Wadspace { id } = i
        && to == As::Page
        && let Some(w) = me.store.wadspace(id)
    {
        let c = cover(&w, me.space(id).is_some());
        c.set_margin_start(6);
        c.set_margin_end(6);
        c.set_margin_top(6);
        c.set_margin_bottom(6);
        c.set_hexpand(true);
        c.set_vexpand(true);
        let b = col(0, "it");
        b.append(&c);
        return b.upcast();
    }
    if let Item::Group { name, items, .. } = i
        && to == As::Page
        && i.cells().0 == 2
    {
        return folder(me, name, items);
    }
    let dock = to == As::Dock;
    let b = col(6, "it over");
    let o = picture(me, i, 58);
    o.set_valign(if dock { gtk::Align::Center } else { gtk::Align::End });
    o.set_vexpand(true);
    b.append(&o);
    if !dock {
        let l = label(&title(me, i), "name");
        l.set_max_width_chars(1);
        l.set_hexpand(true);
        l.set_valign(gtk::Align::Start);
        l.set_vexpand(true);
        b.append(&l);
    }
    b.upcast()
}

/// A thing's tile, with a dot when it's open.
pub fn picture(me: &Phone, i: &Item, side: i32) -> gtk::Widget {
    let pic = match i {
        Item::App { key } => look::program(key).map(|p| program_tile(p, side)),
        Item::Wadspace { id } => me.store.wadspace(id).map(|w| space_tile(&w, side)),
        Item::Group { items, .. } => Some(group_tile(me, items)),
        Item::Clock => None,
    };
    let pic = pic.unwrap_or_else(|| look::tile(&Icon::new("app-window", side / 2), "c-plain", side));
    let o = gtk::Overlay::builder().child(&pic).halign(gtk::Align::Center).build();
    if matches!(i, Item::Wadspace { id } if me.space(id).is_some()) {
        let d = row(0, "run");
        d.set_halign(gtk::Align::End);
        d.set_valign(gtk::Align::Start);
        o.add_overlay(&d);
    }
    o.upcast()
}

/// A group with a wadspace in it, on a page: as large as one, with the first of what it has.
fn folder(me: &Phone, name: &str, items: &[Item]) -> gtk::Widget {
    let grid = gtk::Grid::builder().row_spacing(8).column_spacing(10).build();
    grid.set_halign(gtk::Align::Center);
    grid.set_valign(gtk::Align::Center);
    grid.set_vexpand(true);
    let shown = if items.len() > 4 { 3 } else { 4 };
    for (i, x) in (0..).zip(items.iter().take(shown)) {
        grid.attach(&picture(me, x, 54), i % 2, i / 2, 1, 1);
    }
    if items.len() > 4 {
        grid.attach(&look::tile(&label(&format!("+{}", items.len() - 3), "strong"), "group", 54), 1, 1, 1, 1);
    }
    let l = label(name, "display name");
    l.set_xalign(0.0);
    let c = col(6, "folder");
    for m in [gtk::Widget::set_margin_start, gtk::Widget::set_margin_end] {
        m(c.upcast_ref(), 6);
    }
    c.set_margin_top(6);
    c.set_margin_bottom(6);
    c.set_hexpand(true);
    c.set_vexpand(true);
    c.append(&grid);
    c.append(&l);
    let b = col(0, "it");
    b.append(&c);
    b.upcast()
}

fn group_tile(me: &Phone, items: &[Item]) -> gtk::Widget {
    let g = gtk::Grid::builder().row_spacing(4).column_spacing(4).build();
    for (i, x) in (0..).zip(items.iter().take(4)) {
        let p = match x {
            Item::Wadspace { id } => {
                let p = Picture::new(&me.store.wadspace(id).map(|w| w.look.wallpaper).unwrap_or_default(), 5.0);
                p.set_size_request(18, 18);
                p.upcast()
            }
            Item::App { key } => look::program(key).map_or_else(|| row(0, "").upcast(), |p| program_tile(p, 18)),
            _ => row(0, "").upcast::<gtk::Widget>(),
        };
        g.attach(&p, i % 2, i / 2, 1, 1);
    }
    look::tile(&g, "group", 58)
}
