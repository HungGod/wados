//! What the phone asks from the bottom of the screen: a name, for how long to
//! focus, which picture, and what a wadspace can get at.

use std::rc::Rc;

use gtk::prelude::*;
use wad_gtk::Icon;
use wad_gtk::picture::Picture;
use wad_model::types::ProjectKind;
use wad_model::wallpapers::PICTURES;
use wad_model::{Op, Wadspace};

use crate::look::{self, col, label, plain, row};
use crate::phone::Phone;
use crate::store::Change;
use crate::words::Line;

/// How long to focus for, as it's asked.
const MINUTES: [u32; 6] = [15, 25, 45, 60, 90, 120];

/// "25 min", "2 h".
fn time(m: u32) -> String {
    if m >= 60 && m.is_multiple_of(60) { format!("{} h", m / 60) } else { format!("{m} min") }
}

/// What a wadspace can get at, as it is: a title, and what's so.
fn reach(w: &Wadspace) -> Vec<(&'static str, String, String)> {
    let mut l = vec![];
    let mut folders = 0;
    for p in &w.look.projects {
        let (icon, what) = match &p.kind {
            ProjectKind::Github { repo, .. } => ("git-branch", format!("A copy of {repo}")),
            ProjectKind::Mount { .. } => {
                folders += 1;
                ("folder", "A folder of the phone\u{2019}s: what it changes there is changed".to_owned())
            }
            ProjectKind::Copy { .. } => ("file", "A copy: yours stays as it is".to_owned()),
        };
        l.push((icon, p.as_name.clone(), what));
    }
    let own = if folders == 0 { "It can\u{2019}t open the phone\u{2019}s" } else { "And the folders below" };
    l.insert(0, ("hard-drive", "Its own files".to_owned(), own.to_owned()));
    l.push(("globe", "The internet".into(), "Every wadspace has it".into()));
    l.push(("mic", "Sound and the microphone".into(), "Every wadspace has them".into()));
    let slots = w.secrets.by_slot.values().chain(w.secrets.groups.iter().map(|g| &g.key));
    let mut keys: Vec<&str> = slots.map(|k| k.name.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    if !keys.is_empty() {
        l.push(("key-round", "Saved sign-ins".into(), keys.join(", ")));
    }
    l
}

impl Phone {
    /// Asks for a name, with the keyboard up.
    pub fn ask_name(self: &Rc<Self>, title: &str, was: &str, ok: &str, done: impl Fn(&Rc<Phone>, String) + 'static) {
        let b = col(14, "");
        b.set_margin_top(14);
        let e = gtk::Entry::builder().text(was).css_classes(["find"]).max_length(60).build();
        e.update_property(&[gtk::accessible::Property::Label("Name")]);
        let go = gtk::Button::builder().label(ok).css_classes(["pill", "go"]).sensitive(!was.is_empty()).build();
        let g = go.clone();
        e.connect_changed(move |e| g.set_sensitive(!e.text().trim().is_empty()));
        let g = go.clone();
        e.connect_activate(move |_| g.emit_clicked());
        let (weak, f) = (self.weak(), e.clone());
        go.connect_clicked(move |_| {
            let name = f.text().trim().to_owned();
            if let Some(me) = weak.upgrade().filter(|_| !name.is_empty()) {
                me.words.close();
                done(&me, name);
            }
        });
        let tap = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let (weak, f) = (self.weak(), e.clone());
        tap.connect_pressed(move |_, _, _, _| {
            if let Some(me) = weak.upgrade() {
                me.keys_for(&f, true);
            }
        });
        e.add_controller(tap);
        b.append(&e);
        b.append(&go);
        self.words.sheet(title, &b);
        e.set_position(-1);
        self.keys_for(&e, true);
    }

    /// A new wadspace: its name, and then the Builder to put things in it.
    pub fn new_space(self: &Rc<Self>) {
        if self.held(None) {
            return;
        }
        self.put_away();
        self.ask_name("New wadspace", "", "Make it", |me, name| {
            let weak = me.weak();
            me.link.make(Op::Create { name: Some(name), category: None, machine: None }, move |id| {
                if let (Some(me), Some(id)) = (weak.upgrade(), id) {
                    me.edit_space(&id);
                }
            });
        });
    }

    /// The Builder, at one wadspace.
    pub fn edit_space(self: &Rc<Self>, id: &str) {
        if let Some(p) = look::program("builder") {
            self.open_program(p, &["--edit", id], None);
        }
    }

    pub fn rename_group(self: &Rc<Self>, key: &str, was: &str) {
        let key = key.to_owned();
        self.ask_name("Rename group", was, "Rename", move |me, new| {
            me.store.save(|s| {
                for i in s.pages.iter_mut().chain([&mut s.dock]).flatten().filter(|i| i.key() == key) {
                    if let crate::store::Item::Group { name, .. } = i {
                        *name = new.clone();
                    }
                }
            });
            me.desk.draw();
        });
    }

    /// For how long to stay in one wadspace.
    pub fn focus_sheet(self: &Rc<Self>, id: &str) {
        if self.held(None) {
            return;
        }
        let Some(w) = self.store.wadspace(id) else { return };
        let b = col(16, "");
        b.set_margin_top(6);
        b.append(&words("There\u{2019}s no leaving it until the time is up. Everything else waits, still open."));
        let g = gtk::Grid::builder().column_homogeneous(true).row_spacing(10).column_spacing(10).build();
        for (i, m) in (0..).zip(MINUTES) {
            let go = gtk::Button::builder().label(time(m)).css_classes(["pill", "wide"]).build();
            let (weak, id) = (self.weak(), id.to_owned());
            go.connect_clicked(move |_| {
                if let Some(me) = weak.upgrade() {
                    me.words.close();
                    me.focus_on(&id, m);
                }
            });
            g.attach(&go, i % 3, i / 3, 1, 1);
        }
        b.append(&g);
        self.words.sheet(&format!("Focus in {}", w.name), &b);
    }

    /// Home's picture, and the lock screen's.
    pub fn wallpaper_sheet(self: &Rc<Self>) {
        self.put_away();
        let now = self.store.home_wallpaper();
        let g = gtk::Grid::builder().column_homogeneous(true).row_spacing(10).column_spacing(10).build();
        for (i, p) in (0..).zip(&PICTURES) {
            let to = p.wallpaper();
            let pic = Picture::new(&to, 14.0);
            pic.set_size_request(-1, 104);
            let o = gtk::Overlay::builder().child(&pic).css_classes(["pick"]).build();
            if to == now {
                o.add_css_class("on");
            }
            let weak = self.weak();
            let b = plain(&o, p.name, move |_| {
                if let Some(me) = weak.upgrade() {
                    me.words.close();
                    me.store.save(|s| s.wallpaper = to.clone());
                    me.store.tell(&Change::Library);
                }
            });
            g.attach(&b, i % 4, i / 4, 1, 1);
        }
        g.set_margin_top(14);
        self.words.sheet("Wallpaper", &g);
    }

    /// What a wadspace can get at.
    pub fn access_sheet(self: &Rc<Self>, id: &str) {
        let Some(w) = self.store.wadspace(id) else { return };
        let b = col(4, "");
        b.set_margin_top(10);
        for (icon, title, what) in reach(&w) {
            let r = row(14, "fact");
            r.append(&Icon::new(icon, 21));
            let t = col(0, "");
            t.set_hexpand(true);
            for (s, c) in [(title, "strong"), (what, "mut small")] {
                let l = label(&s, c);
                l.set_xalign(0.0);
                l.set_wrap(true);
                l.set_lines(2);
                t.append(&l);
            }
            r.append(&t);
            b.append(&r);
        }
        let edit = gtk::Button::builder().label("Change its folders").css_classes(["pill"]).margin_top(12).build();
        let (weak, id) = (self.weak(), id.to_owned());
        edit.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.words.close();
                me.edit_space(&id);
            }
        });
        b.append(&edit);
        self.words.sheet(&format!("What {} can use", w.name), &b);
    }

    /// The Power button, held.
    pub fn power_menu(self: &Rc<Self>) {
        let r = row(0, "");
        r.set_homogeneous(true);
        r.set_margin_top(16);
        r.set_margin_bottom(4);
        type Do = fn(&Rc<Phone>);
        let all: [(&'static str, &str, Do); 3] = [
            ("lock", "Lock", |me| me.lock.lock(me)),
            ("rotate-ccw", "Restart", |me| me.turn_off(true)),
            ("power", "Turn off", |me| me.turn_off(false)),
        ];
        for (icon, name, f) in all {
            let weak = self.weak();
            r.append(&plain(&look::act(icon, name, 26), name, move |_| {
                if let Some(me) = weak.upgrade() {
                    me.words.close();
                    f(&me);
                }
            }));
        }
        self.words.sheet("Power", &r);
    }

    fn turn_off(self: &Rc<Self>, restart: bool) {
        let words = self.words.clone();
        self.sys.power(restart, move |e| words.toast(&format!("That didn\u{2019}t work. {e}"), None));
    }

    /// The lines a wadspace's menus have: to change it, and to stay in it.
    pub fn space_lines(self: &Rc<Self>, id: &str) -> Vec<Line> {
        let act = |f: fn(&Rc<Phone>, &str)| {
            let (weak, id) = (self.weak(), id.to_owned());
            move || {
                if let Some(me) = weak.upgrade() {
                    f(&me, &id);
                }
            }
        };
        vec![
            Line::new("pencil", "Edit", act(|me, id| me.edit_space(id))),
            Line::new("timer", "Focus", act(|me, id| me.focus_sheet(id))),
        ]
    }
}

fn words(s: &str) -> gtk::Label {
    let l = label(s, "mut");
    l.set_ellipsize(gtk::pango::EllipsizeMode::None);
    l.set_wrap(true);
    l.set_xalign(0.0);
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_said_short() {
        assert_eq!(MINUTES.map(time), ["15 min", "25 min", "45 min", "1 h", "90 min", "2 h"]);
    }
}
