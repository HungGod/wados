//! A new phone's first start: Wi-Fi, the time zone, its name and a PIN, a page
//! each, and then Home. The shell opens it in place of the lock screen for as
//! long as there's a key in [`DIR`] (`apps/wados-phone/src/setup.rs`).
//!
//! The install (mobile/scripts/install.sh) gives the phone's person a password
//! nobody knows, and leaves it here for them alone: with it, `passwd` takes the
//! first PIN. What only root may do (the phone's name) is done once `done` is
//! there, by mobile/os/usr/libexec/wados-phone/setup-done, which also clears
//! the folder away.

use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use wad_gtk::Icon;
use wad_pages::parts::{button, col, label, row, words as say};

use crate::ui::{Page, Ui};

const DIR: &str = "/var/lib/wados-phone/setup";
/// The longest name a phone has: a Bluetooth device shows about as much.
const LONGEST: i32 = 32;
const ORDER: [Page; 6] = [Page::Hello, Page::Wifi, Page::Zone, Page::Name, Page::Pin, Page::Ready];

fn dir() -> PathBuf {
    // For a test, in a build that isn't for a phone.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("WADOS_TEST_SETUP") {
        return d.into();
    }
    DIR.into()
}

/// The password until there's a PIN.
pub fn key() -> Option<String> {
    let k = std::fs::read_to_string(dir().join("key")).ok()?;
    Some(k.trim_end_matches('\n').to_owned()).filter(|k| !k.is_empty())
}

/// The page after `p`, or before it.
fn beside(p: Page, by: isize) -> Page {
    if p == Page::City {
        return if by < 0 { Page::Zone } else { Page::Name };
    }
    let i = ORDER.iter().position(|q| *q == p).unwrap_or(0);
    ORDER[i.saturating_add_signed(by).min(ORDER.len() - 1)]
}

impl Ui {
    pub fn set_up(self: &Rc<Self>) {
        if !self.setup.replace(true) {
            self.go(Page::Hello);
        }
    }

    /// The page before this one.
    pub fn before(&self) -> Page {
        beside(self.at(), -1)
    }

    fn next(self: &Rc<Self>) {
        if self.at() == Page::Name && self.called.borrow().trim().is_empty() {
            return;
        }
        self.f.keyboard_away();
        self.go(beside(self.at(), 1));
    }

    /// The button at the bottom, on the pages that have one.
    pub fn draw_next(self: &Rc<Self>) {
        let on = self.state.borrow().net.as_ref().is_some_and(|n| n.networks.iter().any(|w| w.active));
        let text = match self.at() {
            Page::Hello => "Start",
            Page::Wifi if !on => "Not now",
            Page::Wifi | Page::Zone | Page::Name => "Next",
            Page::Ready => "Go to Home",
            _ => return,
        };
        let quiet = self.at() == Page::Wifi && !on;
        let b = button(text, if quiet { "" } else { "go" }, self.act(|me| me.pressed_next()));
        b.set_hexpand(true);
        let foot = row(0, "foot setup");
        foot.append(&b);
        self.f.foot.append(&foot);
    }

    fn pressed_next(self: &Rc<Self>) {
        if self.at() != Page::Ready {
            return self.next();
        }
        // The shell goes Home, and this is over.
        let me = self.clone();
        self.shell.call("SetUp", None, self.bad());
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || me.f.window.close());
    }

    /// There's a PIN: the rest is root's to do.
    pub fn finish(self: &Rc<Self>) {
        let d = dir();
        let name = self.called.borrow().trim().to_owned();
        let r = std::fs::write(d.join("name"), format!("{name}\n")).and_then(|()| std::fs::write(d.join("done"), ""));
        if let Err(e) = r {
            tracing::error!("{}: {e}", d.display());
            self.f.say("The phone\u{2019}s name wasn\u{2019}t kept", None);
        }
        self.go(Page::Ready);
    }

    fn big(&self, pic: &'static str, title: &str, under: &str) {
        let b = col(14, "");
        b.set_margin_top(120);
        let face = gtk::CenterBox::builder().center_widget(&Icon::new(pic, 40)).css_classes(["hello"]).build();
        face.set_halign(gtk::Align::Center);
        b.append(&face);
        let t = label(title, "hi");
        t.set_xalign(0.5);
        t.set_margin_top(10);
        b.append(&t);
        let l = say(under);
        l.set_xalign(0.5);
        l.set_justify(gtk::Justification::Center);
        l.set_margin_start(16);
        l.set_margin_end(16);
        b.append(&l);
        self.f.body.append(&b);
    }

    pub fn draw_hello(self: &Rc<Self>) {
        self.big("sparkles", "Welcome to WadOS", "Four short questions, and the phone is yours.");
    }

    pub fn draw_name(self: &Rc<Self>) {
        let e = gtk::Entry::builder().css_classes(["field"]).max_length(LONGEST).build();
        e.set_placeholder_text(Some("Moto G Play"));
        e.set_text(&self.called.borrow());
        e.update_property(&[gtk::accessible::Property::Label("The phone\u{2019}s name")]);
        let keep = self.with(|me, name: String| {
            me.called.replace(name);
        });
        e.connect_changed(move |e| keep(e.text().to_string()));
        let f = self.act(Self::next);
        e.connect_activate(move |_| f());
        self.note("Your other devices and the WadSpaces account show it by this name.");
        self.f.body.append(&e);
        e.grab_focus();
    }

    pub fn draw_ready(self: &Rc<Self>) {
        self.big("check", "It\u{2019}s ready", "");
        let how = [
            ("chevron-up", "Swipe up from the bottom line", "Back to the home screen of where you are"),
            ("layers", "Swipe up and hold", "Your open apps and wadspaces"),
            ("chevron-down", "Pull down from the top", "Quick settings"),
        ];
        let line = |(pic, name, under)| {
            let b = row(14, "item");
            let i = wad_pages::parts::icon(pic);
            i.set_valign(gtk::Align::Center);
            b.append(&i);
            let w = col(0, "");
            w.set_valign(gtk::Align::Center);
            let (n, u) = (label(name, "strong"), say(under));
            u.add_css_class("sub");
            w.append(&n);
            w.append(&u);
            b.append(&w);
            b.upcast()
        };
        self.lines(how.into_iter().map(line).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_come_in_a_row() {
        let mut p = Page::Hello;
        for want in [Page::Wifi, Page::Zone, Page::Name, Page::Pin, Page::Ready, Page::Ready] {
            p = beside(p, 1);
            assert_eq!(p, want);
        }
        assert_eq!([Page::Pin, Page::City, Page::Wifi].map(|p| beside(p, -1)), [Page::Name, Page::Zone, Page::Hello]);
        assert_eq!(beside(Page::City, 1), Page::Name);
        assert_eq!(beside(Page::Hello, -1), Page::Hello);
    }
}
