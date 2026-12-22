//! Split, or arrange: the displays as they'd be, each with one wadspace or
//! two (side by side, or one above the other). Pick a place, then what goes
//! there; it's done as it's picked (stops.rs keeps it). The share each has is
//! dragged on the screen itself (hover.rs's divider).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use wad_gtk::Icon;

use super::spaces::art;
use super::ui;
use crate::shell::Shell;
use crate::stops::{Layout, Side};

/// `l` with `ws` at `at` (a side's place in the displays, then in it),
/// taken from wherever else it was.
fn put(l: &Layout, display: usize, at: usize, ws: &str) -> Layout {
    let mut l = l.clone();
    // Already in it: the two change places.
    let there = l.sides.iter().find(|s| s.display == display).and_then(|s| s.spaces.get(at)).cloned();
    let from = l.sides.iter().position(|s| s.spaces.iter().any(|x| x == ws));
    match (from, &there) {
        (Some(_), Some(old)) => {
            for s in &mut l.sides {
                for x in &mut s.spaces {
                    if x == ws {
                        *x = old.clone();
                    } else if x == old {
                        *x = ws.to_string();
                    }
                }
            }
            return l;
        }
        (Some(i), None) => l.sides[i].spaces.retain(|x| x != ws),
        _ => {}
    }
    match l.sides.iter_mut().find(|s| s.display == display) {
        Some(s) if at < s.spaces.len() => s.spaces[at] = ws.into(),
        Some(s) => s.spaces.push(ws.into()),
        None => l.sides.push(Side { display, column: false, ratio: 500, spaces: vec![ws.into()] }),
    }
    l.sides.retain(|s| !s.spaces.is_empty());
    l.sides.sort_by_key(|s| s.display);
    l
}

/// `l` without what's at (`display`, `at`).
fn take(l: &Layout, display: usize, at: usize) -> Layout {
    let mut l = l.clone();
    if let Some(s) = l.sides.iter_mut().find(|s| s.display == display)
        && at < s.spaces.len()
    {
        s.spaces.remove(at);
    }
    l.sides.retain(|s| !s.spaces.is_empty());
    l
}

struct Panel {
    shell: Rc<Shell>,
    pop: gtk::Popover,
    col: gtk::Box,
    now: RefCell<Layout>,
    /// The place being filled: a display, and which of its two.
    slot: Cell<(usize, usize)>,
}

/// The panel for `ws` (and what it shares the screen with), by `at`.
pub fn open(shell: &Rc<Shell>, ws: &str, at: &gtk::Widget) {
    let now = shell.stops.layout_of(ws).unwrap_or_else(|| Layout {
        sides: vec![Side { display: 0, column: false, ratio: 500, spaces: vec![ws.into()] }],
    });
    let pop = ui::popover(at, &["wb-arrange"], true);
    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).build();
    col.set_size_request(400, -1);
    pop.set_child(Some(&col));
    let first = now.sides.iter().find(|s| s.spaces.len() < 2).map_or((0, 0), |s| (s.display, s.spaces.len()));
    let me =
        Rc::new(Panel { shell: shell.clone(), pop: pop.clone(), col, now: RefCell::new(now), slot: Cell::new(first) });
    me.fill();
    // It lives as long as its popover.
    let keep = RefCell::new(Some(me));
    pop.connect_closed(move |p| {
        keep.borrow_mut().take();
        let p = p.clone();
        gtk::glib::idle_add_local_once(move || p.unparent());
    });
    pop.popup();
}

impl Panel {
    fn set(self: &Rc<Self>, l: Layout) {
        let was = self.now.replace(l.clone());
        if l.spaces().len() > 1 {
            self.shell.arrange(l);
        } else if let Some(left) = l.spaces().first()
            && was.spaces().len() > 1
        {
            self.shell.separate(left);
        }
        self.fill();
    }

    fn fill(self: &Rc<Self>) {
        while let Some(c) = self.col.first_child() {
            self.col.remove(&c);
        }
        let l = self.now.borrow().clone();
        let head = gtk::Box::builder().build();
        let title = ui::label("Share the screen", &["wb-h3"]);
        title.set_hexpand(true);
        head.append(&title);
        self.col.append(&head);

        // The displays.
        let maps = gtk::Box::builder().spacing(12).homogeneous(true).build();
        let displays = self.shell.displays();
        for (d, shown) in displays.iter().enumerate() {
            let side = l.sides.iter().find(|s| s.display == d);
            let column = side.is_some_and(|s| s.column);
            let cell = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
            if displays.len() > 1 {
                cell.append(&ui::label(&format!("{}: {}", shown.n, shown.name), &["wb-small-t"]));
            }
            let way = if column { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal };
            let map = gtk::Box::builder().orientation(way).spacing(4).homogeneous(true).css_classes(["wb-map"]).build();
            map.set_size_request(-1, if displays.len() > 1 { 118 } else { 200 });
            let spaces = side.map(|s| s.spaces.clone()).unwrap_or_default();
            for at in 0..2 {
                match spaces.get(at) {
                    Some(ws) => map.append(&self.taken(d, at, ws)),
                    None if at == spaces.len() => map.append(&self.free(d, at)),
                    None => {}
                }
            }
            cell.append(&map);
            if spaces.len() == 2 {
                let b = gtk::Button::builder()
                    .label(if column { "Put side by side" } else { "Put one above the other" })
                    .css_classes(["wb-quiet"])
                    .halign(gtk::Align::Start)
                    .build();
                let w = Rc::downgrade(self);
                b.connect_clicked(move |_| {
                    if let Some(m) = w.upgrade() {
                        let mut l = m.now.borrow().clone();
                        if let Some(s) = l.sides.iter_mut().find(|s| s.display == d) {
                            s.column = !s.column;
                        }
                        m.set(l);
                    }
                });
                cell.append(&b);
            }
            maps.append(&cell);
        }
        self.col.append(&maps);

        // What can go in the place picked.
        let (d, at) = self.slot.get();
        let grid = gtk::Grid::builder().column_spacing(2).row_spacing(2).column_homogeneous(true).build();
        let mut spaces = self.shell.store.live();
        let store = &self.shell.store;
        spaces.sort_by_key(|w| (!store.is_running(&w.id), std::cmp::Reverse(w.last_launched.unwrap_or(0))));
        let there = l.sides.iter().find(|s| s.display == d).and_then(|s| s.spaces.get(at)).cloned();
        for (i, ws) in spaces.iter().filter(|w| Some(&w.id) != there.as_ref()).enumerate() {
            let tile = wad_gtk::WadspaceTile::new(0.85, true);
            tile.set(ws, &store.tile_state(&ws.id));
            let b = gtk::Button::builder()
                .child(&tile.root)
                .css_classes(["wb-res"])
                .tooltip_text(format!("Put {} there", ws.name))
                .build();
            let (w, id) = (Rc::downgrade(self), ws.id.clone());
            b.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    let l = put(&m.now.borrow(), d, at, &id);
                    m.set(l);
                }
            });
            grid.attach(&b, (i % 4) as i32, (i / 4) as i32, 1, 1);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(230)
            .child(&grid)
            .build();
        self.col.append(&scroll);
        let foot = gtk::Box::builder().halign(gtk::Align::End).build();
        let done = wad_gtk::kit::button("Done", wad_gtk::kit::Variant::Primary, None, false);
        let p = self.pop.downgrade();
        done.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.popdown();
            }
        });
        foot.append(&done);
        self.col.append(&foot);
    }

    /// A place with `ws` in it: click to put another there, its x to take it away.
    fn taken(self: &Rc<Self>, d: usize, at: usize, ws: &str) -> gtk::Widget {
        let over = gtk::Overlay::builder().overflow(gtk::Overflow::Hidden).css_classes(["wb-map-part"]).build();
        let name = self.shell.store.wadspace(ws).map(|w| w.name).unwrap_or_default();
        over.set_child(Some(&art(&self.shell, ws)));
        let b = gtk::Button::builder().label(&name).css_classes(["wb-map-name"]).build();
        ui::set_class(&b, "wb-picked", self.slot.get() == (d, at));
        let w = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.slot.set((d, at));
                m.fill();
            }
        });
        over.add_overlay(&b);
        if self.now.borrow().spaces().len() > 1 {
            let x = gtk::Button::builder()
                .child(&Icon::new("x", 13))
                .css_classes(["wb-x", "wb-map-x"])
                .tooltip_text(format!("Take {name} out"))
                .halign(gtk::Align::End)
                .valign(gtk::Align::Start)
                .build();
            let w = Rc::downgrade(self);
            x.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    m.slot.set((d, at));
                    let l = take(&m.now.borrow(), d, at);
                    m.set(l);
                }
            });
            over.add_overlay(&x);
        }
        over.upcast()
    }

    /// An empty place.
    fn free(self: &Rc<Self>, d: usize, at: usize) -> gtk::Widget {
        let on = self.slot.get() == (d, at);
        let b = gtk::Button::builder()
            .label(if on { "Pick one below" } else { "Add one here" })
            .css_classes(["wb-map-free"])
            .build();
        ui::set_class(&b, "wb-picked", on);
        let w = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.slot.set((d, at));
                m.fill();
            }
        });
        b.upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_takes_what_is_put_there() {
        let one = Layout { sides: vec![Side { display: 0, column: false, ratio: 500, spaces: vec!["a".into()] }] };
        let two = put(&one, 0, 1, "b");
        assert_eq!(two.spaces(), ["a", "b"]);
        // Another in its place; one that's there already changes places.
        assert_eq!(put(&two, 0, 1, "c").spaces(), ["a", "c"]);
        assert_eq!(put(&two, 0, 0, "b").spaces(), ["b", "a"]);
        // On the other display, or moved to it (never in two places).
        let across = put(&one, 1, 0, "b");
        assert_eq!(across.sides.iter().map(|s| (s.display, s.spaces.len())).collect::<Vec<_>>(), [(0, 1), (1, 1)]);
        let moved = put(&two, 1, 0, "a");
        assert_eq!(moved.spaces(), ["b", "a"]);
        assert_eq!(take(&two, 0, 0).spaces(), ["b"]);
        assert_eq!(take(&across, 1, 0).sides.len(), 1);
    }
}
