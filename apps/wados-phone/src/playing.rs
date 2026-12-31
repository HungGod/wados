//! What plays inside the wadspaces (wadd's media.rs): its controls, on the
//! lock screen and under quick settings' sliders. A phone plays one thing at
//! a time: the last that began has the others pause.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use wad_gtk::Icon;
use wad_proto::{Player, PlayerAct};

use crate::look::{self, col, label, plain, row, space_tile};
use crate::phone::Phone;

/// The most that are shown at once: the one that plays, and the one before it.
const MOST: usize = 2;

pub struct Playing {
    pub widget: gtk::Box,
    /// What it's drawn from: drawn again only when that's something else.
    shown: RefCell<String>,
}

impl Playing {
    pub fn new() -> Self {
        let widget = col(8, "");
        widget.set_visible(false);
        Self { widget, shown: RefCell::default() }
    }

    /// `told`: what it plays is said, not only in which wadspace.
    pub fn draw(&self, me: &Rc<Phone>, told: bool) {
        let mut l = me.store.players();
        l.truncate(MOST);
        let names: Vec<_> = l.iter().map(|p| me.store.wadspace(&p.ws).map(|w| (w.name, w.look.wallpaper))).collect();
        let now = format!("{told} {l:?} {names:?}");
        if *self.shown.borrow() == now {
            return;
        }
        self.shown.replace(now);
        look::clear(&self.widget);
        for (i, p) in l.iter().enumerate() {
            self.widget.append(&card(me, p, told, i == 0));
        }
        self.widget.set_visible(!l.is_empty());
    }
}

/// What it's called, and the line under that.
fn words(p: &Player, ws: &str, told: bool) -> (String, String) {
    let title = if told { p.title.as_str() } else { "" };
    let artist = if told { p.artist.as_str() } else { "" };
    match (title, artist) {
        ("", _) => (ws.to_owned(), if p.playing { "Playing" } else { "Paused" }.to_owned()),
        (t, "") => (t.to_owned(), ws.to_owned()),
        (t, a) => (t.to_owned(), format!("{a} \u{b7} {ws}")),
    }
}

/// `whole`: with all it can do; else a row, to go on with it.
fn card(me: &Rc<Phone>, p: &Player, told: bool, whole: bool) -> gtk::Widget {
    let ws = me.store.wadspace(&p.ws);
    let (title, under) = words(p, ws.as_ref().map_or("", |w| &w.name), told);
    let act = |face: &gtk::Widget, name: &str, act: PlayerAct| {
        let (weak, p) = (me.weak(), p.clone());
        plain(face, &format!("{name}: {title}"), move |_| {
            if let Some(me) = weak.upgrade() {
                me.link.player(&p, act);
            }
        })
    };
    let round = |icon, size, class: &str| {
        let c = gtk::CenterBox::builder().center_widget(&Icon::new(icon, size)).css_classes(["pb"]).build();
        class.split_whitespace().for_each(|k| c.add_css_class(k));
        c.upcast::<gtk::Widget>()
    };

    let top = row(12, "");
    if let Some(w) = &ws {
        top.append(&space_tile(w, 40));
    }
    let said = col(1, "");
    said.set_hexpand(true);
    said.set_valign(gtk::Align::Center);
    for (t, c) in [(&title, "strong"), (&under, "mut small")] {
        let l = label(t, c);
        l.set_xalign(0.0);
        said.append(&l);
    }
    top.append(&said);
    let (icon, name, what) =
        if p.playing { ("pause", "Pause", PlayerAct::Pause) } else { ("play", "Play", PlayerAct::Play) };
    if !whole {
        top.append(&act(&round(icon, 20, "less"), name, what));
    }
    top.append(&act(&round("x", 18, "less"), "Stop", PlayerAct::Stop));
    let b = col(8, "note player");
    b.append(&top);
    if !whole {
        b.add_css_class("row");
        return b.upcast();
    }

    let keys = row(22, "");
    keys.set_halign(gtk::Align::Center);
    let back = act(&round("skip-back", 22, ""), "Previous", PlayerAct::Previous);
    back.set_sensitive(p.previous);
    let main = act(&round(icon, 24, "main"), name, what);
    let next = act(&round("skip-forward", 22, ""), "Next", PlayerAct::Next);
    next.set_sensitive(p.next);
    for b in [&back, &main, &next] {
        keys.append(b);
    }
    b.append(&keys);
    b.upcast()
}

impl Phone {
    /// wadd says what plays now.
    pub fn plays(self: &Rc<Self>) {
        let l = self.store.players();
        for p in wad_proto::media::over(&l) {
            self.link.player(p, PlayerAct::Pause);
        }
        self.shade.draw_players();
        self.lock.draw();
    }

    /// A key of a headphone's, or of a keyboard's: for what plays, or played last.
    pub fn player_key(&self, act: Option<PlayerAct>) {
        if let Some(p) = self.store.players().first() {
            let turn = if p.playing { PlayerAct::Pause } else { PlayerAct::Play };
            self.link.player(p, act.unwrap_or(turn));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_said_as_far_as_its_known() {
        let mut p = Player { title: "Song".into(), artist: "Band".into(), playing: true, ..Player::default() };
        let w = |p: &Player, told| {
            let (a, b) = words(p, "Music", told);
            format!("{a} / {b}")
        };
        assert_eq!(w(&p, true), "Song / Band \u{b7} Music");
        assert_eq!(w(&p, false), "Music / Playing");
        p.artist.clear();
        assert_eq!(w(&p, true), "Song / Music");
        (p.title, p.playing) = (String::new(), false);
        assert_eq!(w(&p, true), "Music / Paused");
    }
}
