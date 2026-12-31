//! What the phone asks from the bottom of the screen: a name, for how long to
//! focus, which picture, and what a wadspace can get at.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use wad_gtk::Icon;
use wad_gtk::picture::Picture;
use wad_model::types::ProjectKind;
use wad_model::wallpapers::PICTURES;
use wad_model::{Op, Wadspace};

use crate::desk::Desk;
use crate::look::{self, col, label, plain, row, two};
use crate::phone::Phone;
use crate::store::Change;
use crate::store::Item;
use crate::words::Line;

/// How long to focus for, as it's asked.
const MINUTES: [u32; 4] = [15, 25, 50, 90];
/// The one that's chosen until another is.
const USUAL: u32 = 25;

/// What a wadspace may use, as it is: a title, and what's so.
fn reach(w: &Wadspace) -> Vec<(&'static str, &'static str, String)> {
    let mut l = vec![
        ("globe", "Internet", "Every wadspace has it".to_owned()),
        ("mic", "Sound and the microphone", "Every wadspace has them".to_owned()),
    ];
    let slots = w.secrets.by_slot.values().chain(w.secrets.groups.iter().map(|g| &g.key));
    let mut keys: Vec<&str> = slots.map(|k| k.name.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    if !keys.is_empty() {
        l.push(("key-round", "Saved sign-ins", keys.join(", ")));
    }
    l
}

/// The folders it has from outside, and whether each is the phone's own, or a copy.
fn folders(w: &Wadspace) -> Vec<(&'static str, String)> {
    let icon = |k: &ProjectKind| match k {
        ProjectKind::Github { .. } => "git-branch",
        ProjectKind::Mount { .. } => "folder",
        ProjectKind::Copy { .. } => "copy",
    };
    w.look.projects.iter().map(|p| (icon(&p.kind), p.as_name.clone())).collect()
}

impl Phone {
    /// Asks for a name, with the keyboard up.
    pub fn ask_name(self: &Rc<Self>, title: &str, was: &str, ok: &str, done: impl Fn(&Rc<Phone>, String) + 'static) {
        let b = col(0, "");
        b.set_margin_top(14);
        let e = gtk::Entry::builder().text(was).css_classes(["fld"]).max_length(60).build();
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
        b.append(&two(self.shut(), &go));
        self.words.sheet(title, &b);
        e.set_position(-1);
        self.keys_for(&e, true);
    }

    /// The question goes.
    fn shut(&self) -> impl Fn() + 'static {
        let words = self.words.clone();
        move || {
            words.close();
        }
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

    /// Focus, from anywhere: on the wadspace you're in, or the one you choose.
    pub fn focus_somewhere(self: &Rc<Self>) {
        if self.held(None) {
            return;
        }
        if let Some(id) = self.at().id() {
            return self.focus_sheet(id);
        }
        let all = self.store.live().into_iter().map(|w| {
            let (weak, id) = (self.weak(), w.id.clone());
            let go = move || weak.upgrade().iter().for_each(|me| me.focus_sheet(&id));
            (Line::new("timer", &w.name, go), Some(look::space_tile(&w, 44)), "")
        });
        self.words.choose("Focus on which wadspace?", all.collect());
    }

    /// For how long to stay in one wadspace.
    pub fn focus_sheet(self: &Rc<Self>, id: &str) {
        if self.held(None) {
            return;
        }
        let Some(w) = self.store.wadspace(id) else { return };
        let b = col(0, "");
        b.set_margin_top(6);
        b.append(&words("You stay in it until the time is up. Everything else waits, still open."));
        let chosen = Rc::new(Cell::new(USUAL));
        let r = row(8, "");
        r.set_homogeneous(true);
        r.set_margin_top(18);
        let all: Vec<gtk::Button> = MINUTES
            .iter()
            .map(|m| {
                let c = plain(&label(&format!("{m} min"), ""), &format!("{m} minutes"), |_| {});
                c.add_css_class("chip");
                c.add_css_class("even");
                r.append(&c);
                c
            })
            .collect();
        let show = {
            let (all, chosen) = (all.clone(), chosen.clone());
            Rc::new(move || {
                for (c, m) in all.iter().zip(MINUTES) {
                    if m == chosen.get() { c.add_css_class("on") } else { c.remove_css_class("on") }
                }
            })
        };
        show();
        for (c, m) in all.iter().zip(MINUTES) {
            let (show, chosen) = (show.clone(), chosen.clone());
            c.connect_clicked(move |_| {
                chosen.set(m);
                show();
            });
        }
        b.append(&r);
        let go = gtk::Button::builder().label("Start").css_classes(["pill", "go"]).build();
        let (weak, id) = (self.weak(), id.to_owned());
        go.connect_clicked(move |_| {
            if let Some(me) = weak.upgrade() {
                me.words.close();
                me.focus_on(&id, chosen.get());
            }
        });
        b.append(&two(self.shut(), &go));
        self.words.sheet(&format!("Focus on {}", w.name), &b);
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

    /// A wadspace: what it is, what can be done with it, and what it may use.
    pub fn access_sheet(self: &Rc<Self>, id: &str) {
        let Some(w) = self.store.wadspace(id) else { return };
        let b = col(0, "");
        let top = row(14, "");
        top.append(&look::space_tile(&w, 58));
        let t = col(2, "");
        t.set_valign(gtk::Align::Center);
        t.set_hexpand(true);
        let name = label(&w.name, "h2");
        name.set_xalign(0.0);
        t.append(&name);
        t.append(&words("Its own files and sign-ins, apart from the rest"));
        top.append(&t);
        b.append(&top);

        let r = row(0, "");
        r.set_homogeneous(true);
        r.set_margin_top(18);
        type Do = fn(&Rc<Phone>, &str);
        let mut acts: Vec<(&'static str, &str, Do)> = vec![
            ("house", "Its home", |me, id| match me.space(id) {
                Some(t) if Rc::ptr_eq(&t, &me.at()) => me.go_inner(&t, 0),
                _ => me.open_space(id, None),
            }),
            ("timer", "Focus", |me, id| me.focus_sheet(id)),
            ("hammer", "Edit", |me, id| me.edit_space(id)),
        ];
        if self.space(id).is_some() {
            acts.push(("square", "Stop", |me, id| me.stop_space(id)));
        }
        for (icon, name, f) in acts {
            let (weak, id) = (self.weak(), id.to_owned());
            r.append(&plain(&look::act(icon, name, 20), name, move |_| {
                if let Some(me) = weak.upgrade() {
                    me.words.close();
                    f(&me, &id);
                }
            }));
        }
        b.append(&r);

        b.append(&head("It may use"));
        let list = col(0, "inbox");
        for (icon, title, what) in reach(&w) {
            let r = row(14, "fact");
            r.append(&Icon::new(icon, 21));
            let t = col(0, "");
            t.set_valign(gtk::Align::Center);
            t.set_hexpand(true);
            for (s, c) in [(title, "strong"), (&what, "mut small")] {
                let l = label(s, c);
                l.set_xalign(0.0);
                l.set_wrap(true);
                l.set_lines(2);
                t.append(&l);
            }
            r.append(&t);
            list.append(&r);
        }
        b.append(&list);
        b.append(&head("Folders it can open"));
        let all = folders(&w);
        if all.is_empty() {
            b.append(&words("None of the phone\u{2019}s"));
        } else {
            let f = gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .row_spacing(8)
                .column_spacing(8)
                .halign(gtk::Align::Start)
                .max_children_per_line(4)
                .build();
            for (icon, name) in all {
                let c = row(7, "chip still");
                c.append(&Icon::new(icon, 16));
                c.append(&label(&name, ""));
                f.append(&c);
            }
            b.append(&f);
        }
        self.words.sheet("", &b);
    }

    /// The Power button, held.
    pub fn power_menu(self: &Rc<Self>) {
        let line = |icon, name: &str, f: fn(&Rc<Phone>)| {
            let weak = self.weak();
            Line::new(icon, name, move || weak.upgrade().iter().for_each(f))
        };
        self.words.choose(
            "Power",
            vec![
                (line("lock", "Lock", |me| me.lock.lock(me)), None, ""),
                (line("rotate-ccw", "Restart", |me| me.turn_off(true)), None, "Open wadspaces are stopped first"),
                (line("power", "Turn off", |me| me.turn_off(false)), None, ""),
            ],
        );
    }

    pub fn turn_off(self: &Rc<Self>, restart: bool) {
        let words = self.words.clone();
        self.sys.power(restart, move |e| words.toast(&format!("That didn\u{2019}t work. {e}"), None));
    }

    /// Asks wadd to stop one, and takes it off the screen.
    pub fn stop_space(self: &Rc<Self>, id: &str) {
        let name = self.store.wadspace(id).map(|w| w.name);
        self.link.stop(id);
        self.drop_space(id);
        if let Some(n) = name {
            self.words.toast(&format!("{n} stopped"), None);
        }
    }

    /// What's on Home can be moved about.
    pub fn arrange_line(self: &Rc<Self>) -> Line {
        let weak = self.weak();
        Line::new("move", "Move things on Home", move || {
            if let Some(me) = weak.upgrade() {
                me.desk.arrange(true);
            }
        })
    }

    /// A thing's way onto Home, or off it.
    pub fn home_line(self: &Rc<Self>, item: &Item, on_home: bool) -> Line {
        let (weak, item) = (self.weak(), item.clone());
        let (icon, name) = if on_home { ("x", "Remove from Home") } else { ("house", "Add to Home") };
        Line::new(icon, name, move || {
            if let Some(me) = weak.upgrade() {
                if on_home { Desk::take(&me, &item.key()) } else { Desk::put(&me, &item) }
            }
        })
    }

    /// Streaming one to another screen. It needs wadd's streams, which the phone's image doesn't have yet.
    pub fn stream_space(&self) {
        self.words.toast("Streaming isn\u{2019}t on the phone yet", None);
    }

    /// What's done most with a wadspace, as large buttons in a row: it's stopped only when it's open.
    pub fn space_acts(self: &Rc<Self>, id: &str) -> Vec<gtk::Button> {
        type Do = fn(&Rc<Phone>, &str);
        let acts: [(&'static str, &str, Do); 3] = [
            ("timer", "Focus", |me, id| me.focus_sheet(id)),
            ("monitor-up", "Stream", |me, _| me.stream_space()),
            ("circle-stop", "Stop", |me, id| me.stop_space(id)),
        ];
        let open = self.space(id).is_some();
        let one = |(icon, name, f): (&'static str, &str, Do)| {
            let (weak, id) = (self.weak(), id.to_owned());
            let b = plain(&look::act(icon, name, 24), name, move |_| {
                if let Some(me) = weak.upgrade() {
                    me.words.close();
                    f(&me, &id);
                }
            });
            b.set_sensitive(name != "Stop" || open);
            b
        };
        acts.into_iter().map(one).collect()
    }

    /// What can be done with a wadspace, wherever its picture is held. `big`: it's on Home, large or small.
    pub fn space_sheet(self: &Rc<Self>, id: &str, on_home: bool, big: Option<bool>) {
        let Some(w) = self.store.wadspace(id) else { return };
        let act = |f: fn(&Rc<Phone>, &str)| {
            let (weak, id) = (self.weak(), id.to_owned());
            move || {
                if let Some(me) = weak.upgrade() {
                    f(&me, &id);
                }
            }
        };
        let open = self.space(id).is_some();
        let b = col(0, "");
        let top = row(14, "");
        top.append(&look::space_tile(&w, 58));
        let t = col(2, "");
        t.set_valign(gtk::Align::Center);
        t.set_hexpand(true);
        let name = label(&w.name, "h2");
        name.set_xalign(0.0);
        t.append(&name);
        t.append(&words(if open { "Open" } else { "Not open" }));
        top.append(&t);
        b.append(&top);

        let r = row(0, "large");
        r.set_homogeneous(true);
        r.set_margin_top(18);
        r.set_margin_bottom(12);
        let show = if open { "Show" } else { "Open" };
        let (weak, i) = (self.weak(), id.to_owned());
        r.append(&plain(&look::act("external-link", show, 24), show, move |_| {
            if let Some(me) = weak.upgrade() {
                me.words.close();
                me.open_space(&i, None);
            }
        }));
        self.space_acts(id).iter().for_each(|a| r.append(a));
        b.append(&r);

        let mut l = vec![
            Line::new("hammer", "Edit in the Builder", act(|me, id| me.edit_space(id))),
            Line::new("shield-check", "What it may use", act(|me, id| me.access_sheet(id))),
        ];
        if let Some(big) = big {
            let (icon, name) = if big { ("layout-grid", "Make small") } else { ("square", "Make large") };
            l.push(Line::new(icon, name, act(|me, id| Desk::resize(me, &format!("ws:{id}")))));
            l.push(self.arrange_line());
        }
        l.push(self.home_line(&Item::Wadspace { id: id.to_owned(), big: false }, on_home));
        l.push(Line::new("trash", "Move to Trash", act(|me, id| me.trash(id))).bad());
        b.append(&self.words.rows(l.into_iter().map(|l| (l, None, "")).collect()));
        self.words.sheet("", &b);
    }
}

fn head(s: &str) -> gtk::Label {
    let l = label(s, "mut strong");
    l.set_xalign(0.0);
    l.set_margin_top(20);
    l.set_margin_bottom(8);
    l
}

fn words(s: &str) -> gtk::Label {
    let l = label(s, "mut");
    l.set_ellipsize(gtk::pango::EllipsizeMode::None);
    l.set_wrap(true);
    l.set_xalign(0.0);
    l
}
