//! The Customize tab's **How it opens**: full screen, in a window, or in
//! focus for a time that's typed in. It's what Open (and a double-click on
//! the desktop) does with this wadspace; the other ways are still in the
//! launcher and its menu.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use gtk::{glib, prelude::*};
use wad_model::Opens;

use crate::overlays::focus::preset_words;

/// What a focus is until a time's typed.
const FIRST: u32 = 25;

/// What each does, under them.
fn says(o: Opens) -> String {
    match o {
        Opens::Screen => "It has the whole screen, in a space of its own.".into(),
        Opens::Window => "It opens in a window on the desktop.".into(),
        Opens::Focus { minutes } => {
            format!("The whole screen for {}, with no leaving it until then.", preset_words(minutes))
        }
    }
}

/// The minutes typed ("50", "1:30", "1h 30", "2 h"), if they're a time a focus can have.
fn minutes_of(text: &str) -> Option<u32> {
    let t = text.trim().to_ascii_lowercase();
    let numbers: Vec<u32> = t
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().ok())
        .collect::<Option<_>>()?;
    let hours = t.contains('h') || t.contains(':');
    let m = match (numbers.as_slice(), hours) {
        ([m], false) => *m,
        ([h], true) => h.checked_mul(60)?,
        ([h, m], true) => h.checked_mul(60)?.checked_add(*m)?,
        _ => return None,
    };
    (1..=Opens::MOST).contains(&m).then_some(m)
}

pub struct Editor {
    me: Weak<Editor>,
    root: gtk::Box,
    /// Screen, window, focus.
    ways: [gtk::Button; 3],
    time: gtk::Box,
    entry: gtk::Entry,
    note: gtk::Label,
    now: Cell<Opens>,
    /// The last time it had, for when focus is picked again.
    minutes: Cell<u32>,
    on_pick: Box<dyn Fn(Opens)>,
}

fn way(icon: &'static str, name: &str) -> gtk::Button {
    let row = gtk::Box::builder().spacing(6).build();
    row.append(&wad_gtk::Icon::new(icon, 14));
    row.append(&gtk::Label::new(Some(name)));
    gtk::Button::builder().child(&row).css_classes(["cz-chip"]).build()
}

impl Editor {
    pub fn new(on_pick: impl Fn(Opens) + 'static) -> Rc<Self> {
        let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        let ways = [way("fullscreen", "Full screen"), way("app-window", "In a window"), way("timer", "Focus")];
        let row = super::Wrap::new(6, 6);
        row.add_css_class("cz-tags");
        ways.iter().for_each(|b| row.append(b));
        root.append(&row);
        let time = gtk::Box::builder().spacing(8).build();
        let entry = gtk::Entry::builder()
            .css_classes(["cz-title"])
            .width_chars(6)
            .max_width_chars(6)
            .input_purpose(gtk::InputPurpose::Digits)
            .tooltip_text("Minutes, or hours and minutes (1:30); 12 hours at the most")
            .build();
        time.append(&entry);
        time.append(&gtk::Label::builder().label("minutes").valign(gtk::Align::Center).css_classes(["cz-pk"]).build());
        root.append(&time);
        let note = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["cz-note"]).build();
        root.append(&note);
        let me = Rc::new_cyclic(|me: &Weak<Editor>| Self {
            me: me.clone(),
            root,
            ways,
            time,
            entry,
            note,
            now: Cell::default(),
            minutes: Cell::new(FIRST),
            on_pick: Box::new(on_pick),
        });
        for (i, b) in me.ways.iter().enumerate() {
            let w = me.me.clone();
            b.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    m.pick(m.at(i));
                }
            });
        }
        let w = me.me.clone();
        me.entry.connect_activate(move |_| {
            if let Some(m) = w.upgrade() {
                m.commit();
            }
        });
        let leave = gtk::EventControllerFocus::new();
        let w = me.me.clone();
        leave.connect_leave(move |_| {
            // After: what takes the keys may be another wadspace's.
            let w = w.clone();
            glib::idle_add_local_once(move || {
                if let Some(m) = w.upgrade() {
                    m.commit();
                }
            });
        });
        me.entry.add_controller(leave);
        me.paint();
        me
    }

    pub fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    fn at(&self, i: usize) -> Opens {
        match i {
            0 => Opens::Screen,
            1 => Opens::Window,
            _ => Opens::Focus { minutes: self.minutes.get() },
        }
    }

    /// The wadspace shown opens so.
    pub fn show(&self, o: Opens, editable: bool, other: bool) {
        self.ways.iter().for_each(|b| b.set_sensitive(editable));
        self.entry.set_editable(editable);
        if other {
            self.minutes.set(FIRST);
        }
        if let Opens::Focus { minutes } = o {
            self.minutes.set(minutes);
        }
        self.now.set(o);
        let typing = self.entry.state_flags().contains(gtk::StateFlags::FOCUS_WITHIN);
        if other || !typing {
            self.entry.set_text(&self.minutes.get().to_string());
        }
        self.paint();
    }

    fn paint(&self) {
        let o = self.now.get();
        let lit = match o {
            Opens::Screen => 0,
            Opens::Window => 1,
            Opens::Focus { .. } => 2,
        };
        for (i, b) in self.ways.iter().enumerate() {
            if i == lit {
                b.add_css_class("on");
            } else {
                b.remove_css_class("on");
            }
        }
        self.time.set_visible(lit == 2);
        self.note.set_label(&says(o));
    }

    pub fn pick(&self, o: Opens) {
        if o == self.now.get() {
            return;
        }
        self.now.set(o);
        self.paint();
        (self.on_pick)(o);
    }

    /// The time typed is its focus's; one that isn't a time goes back.
    fn commit(&self) {
        if !matches!(self.now.get(), Opens::Focus { .. }) {
            return;
        }
        if let Some(m) = minutes_of(&self.entry.text()) {
            self.minutes.set(m);
            self.pick(Opens::Focus { minutes: m });
        }
        self.entry.set_text(&self.minutes.get().to_string());
    }

    /// `wadsctl custom opens <screen|window|focus [time…]>`, as clicked and typed.
    pub fn answer(&self, how: &[&str]) -> Result<(), String> {
        match how {
            ["screen"] => self.pick(Opens::Screen),
            ["window"] => self.pick(Opens::Window),
            ["focus", time @ ..] => {
                if let Some(m) = minutes_of(&time.join(" ")) {
                    self.minutes.set(m);
                }
                self.pick(self.at(2));
            }
            _ => return Err("opens screen|window|focus [time]".into()),
        }
        Ok(())
    }

    pub fn describe(&self) -> String {
        match self.now.get() {
            Opens::Screen => "screen".into(),
            Opens::Window => "window".into(),
            Opens::Focus { minutes } => format!("focus:{minutes}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_as_its_typed() {
        for (text, m) in
            [("50", 50), (" 25 min ", 25), ("1:30", 90), ("1h 30", 90), ("2 h", 120), ("1h30m", 90), ("720", 720)]
        {
            assert_eq!(minutes_of(text), Some(m), "{text:?}");
        }
        for text in ["", "0", "soon", "721", "13h", "1 2 3", "99999999999", "4000000000h"] {
            assert_eq!(minutes_of(text), None, "{text:?}");
        }
    }

    #[test]
    fn it_says_what_each_does() {
        assert!(says(Opens::Focus { minutes: 90 }).starts_with("The whole screen for 1 h 30,"));
        assert!(says(Opens::Window).contains("window"));
    }
}
