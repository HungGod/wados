//! Notifications: what wadd tells the person, and what the phone's own
//! programs do (`org.freedesktop.Notifications` on the session's bus; a
//! wadspace's programs have a bus of their own, and don't reach this one).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gio, glib};
use wad_gtk::Icon;
use wad_proto::NoticeAction;

use crate::drag::drag;
use crate::look::{clear, col, label, plain, row};
use crate::stage::{Pos, Stage};

/// How many are kept.
const MOST: usize = 50;
const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const XML: &str = r#"<node><interface name="org.freedesktop.Notifications">
<method name="GetCapabilities"><arg direction="out" type="as"/></method>
<method name="Notify"><arg direction="in" type="s"/><arg direction="in" type="u"/><arg direction="in" type="s"/>
<arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="as"/>
<arg direction="in" type="a{sv}"/><arg direction="in" type="i"/><arg direction="out" type="u"/></method>
<method name="CloseNotification"><arg direction="in" type="u"/></method>
<method name="GetServerInformation"><arg direction="out" type="s"/><arg direction="out" type="s"/>
<arg direction="out" type="s"/><arg direction="out" type="s"/></method>
<signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
<signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
</interface></node>"#;

/// Why one went, as the protocol counts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Person = 2,
    Program = 3,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub id: u32,
    /// Who says it ("WadOS", a program's name).
    pub from: String,
    pub icon: &'static str,
    pub title: String,
    pub body: String,
    /// When (milliseconds).
    pub at: i64,
    /// What a tap on wadd's does.
    pub act: Option<NoticeAction>,
    /// It's a program's, which hears of a tap and of its end.
    program: bool,
}

/// How long ago, in words.
pub fn ago(ms: i64) -> String {
    match ms / 60_000 {
        ..=0 => "Now".into(),
        m @ 1..60 => format!("{m} min"),
        m @ 60..1440 => format!("{} h", m / 60),
        m => format!("{} d", m / 1440),
    }
}

/// Text a program sent, on as many lines as there's room for, and no more of it than anyone reads.
fn tidy(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control() || *c == '\n').take(400).collect();
    s.trim().to_owned()
}

type Tell = Rc<dyn Fn(&Note, bool)>;

#[derive(Default)]
pub struct Notes {
    all: RefCell<Vec<Note>>,
    last: Cell<u32>,
    bus: RefCell<Option<gio::DBusConnection>>,
    /// Called when there's another list; with the new one, if it's that.
    tell: RefCell<Option<Tell>>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Notes {
    pub fn on(&self, new: impl Fn(&Note, bool) + 'static, changed: impl Fn() + 'static) {
        self.tell.replace(Some(Rc::new(new)));
        self.changed.replace(Some(Rc::new(changed)));
    }

    fn told(&self) {
        let f = self.changed.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// The newest first.
    pub fn list(&self) -> Vec<Note> {
        self.all.borrow().iter().rev().cloned().collect()
    }

    /// wadd's. `said`: it's shown as a toast by itself.
    pub fn add(&self, icon: &str, title: &str, body: &str, act: Option<NoticeAction>, said: bool) {
        let n = Note {
            id: 0,
            from: "WadOS".into(),
            icon: known(icon),
            title: title.into(),
            body: body.into(),
            at: glib::real_time() / 1000,
            act,
            program: false,
        };
        self.put(n, 0, said);
    }

    /// Puts one in, in `old`'s place when it's another word of the same.
    fn put(&self, mut n: Note, old: u32, said: bool) -> u32 {
        {
            let mut all = self.all.borrow_mut();
            n.id = if all.iter().any(|o| o.id == old && o.program == n.program) {
                old
            } else {
                self.last.set(self.last.get().checked_add(1).unwrap_or(1));
                self.last.get()
            };
            all.retain(|o| o.id != n.id);
            all.push(n.clone());
            if all.len() > MOST {
                all.remove(0);
            }
        }
        let f = self.tell.borrow().clone();
        if let Some(f) = f {
            f(&n, said);
        }
        self.told();
        n.id
    }

    pub fn remove(&self, id: u32) {
        self.end(id, Why::Person);
    }

    fn end(&self, id: u32, why: Why) {
        let gone = {
            let mut all = self.all.borrow_mut();
            all.iter().position(|n| n.id == id).map(|i| all.remove(i))
        };
        let Some(n) = gone else { return };
        if n.program {
            self.signal("NotificationClosed", &(id, why as u32).to_variant());
        }
        self.told();
    }

    pub fn clear(&self) {
        for n in self.all.take().into_iter().filter(|n| n.program) {
            self.signal("NotificationClosed", &(n.id, Why::Person as u32).to_variant());
        }
        self.told();
    }

    /// It was tapped: its program hears it.
    pub fn tapped(&self, n: &Note) {
        if n.program {
            self.signal("ActionInvoked", &(n.id, "default").to_variant());
        }
        self.remove(n.id);
    }

    fn signal(&self, name: &str, args: &glib::Variant) {
        if let Some(b) = &*self.bus.borrow()
            && let Err(e) = b.emit_signal(None, PATH, NAME, name, Some(args))
        {
            tracing::warn!("{name}: {e}");
        }
    }

    /// Takes the phone's programs' notifications.
    pub fn listen(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        gio::bus_own_name(
            gio::BusType::Session,
            NAME,
            gio::BusNameOwnerFlags::NONE,
            move |bus, _| {
                let Some(it) = me.upgrade() else { return };
                it.bus.replace(Some(bus.clone()));
                let info = match gio::DBusNodeInfo::for_xml(XML) {
                    Ok(n) => n.lookup_interface(NAME),
                    Err(e) => return tracing::error!("notifications: {e}"),
                };
                let Some(info) = info else { return };
                let me = me.clone();
                let r = bus
                    .register_object(PATH, &info)
                    .method_call(move |_, _, _, _, method, args, call| {
                        let r = me.upgrade().and_then(|me| me.answer(method, &args));
                        call.return_result(r.ok_or_else(|| glib::Error::new(gio::DBusError::InvalidArgs, method)));
                    })
                    .build();
                if let Err(e) = r {
                    tracing::error!("notifications: {e}");
                }
            },
            |_, _| {},
            |_, _| tracing::warn!("something else shows this session's notifications"),
        );
    }

    fn answer(&self, method: &str, args: &glib::Variant) -> Option<Option<glib::Variant>> {
        Some(match method {
            "GetCapabilities" => Some((vec!["body", "actions", "persistence"],).to_variant()),
            "GetServerInformation" => Some(("WadOS", "WadOS", env!("CARGO_PKG_VERSION"), "1.2").to_variant()),
            "CloseNotification" => {
                let (id,) = args.get::<(u32,)>()?;
                if self.all.borrow().iter().any(|n| n.id == id && n.program) {
                    self.end(id, Why::Program);
                }
                None
            }
            "Notify" => {
                type Args = (String, u32, String, String, String, Vec<String>, HashMap<String, glib::Variant>, i32);
                let (from, old, icon, title, body, _, _, _) = args.get::<Args>()?;
                let n = Note {
                    id: 0,
                    from: tidy(&from),
                    icon: known(&icon),
                    title: tidy(&title),
                    body: tidy(&body),
                    at: glib::real_time() / 1000,
                    act: None,
                    program: true,
                };
                Some((self.put(n, old, false),).to_variant())
            }
            _ => return None,
        })
    }
}

/// One of the shell's icons for a name; a bell for one it doesn't have.
fn known(icon: &str) -> &'static str {
    const ICONS: [&str; 21] = [
        "battery-low",
        "bluetooth",
        "circle-alert",
        "circle-check",
        "cloud-off",
        "download",
        "files",
        "folder",
        "hammer",
        "hard-drive",
        "key-round",
        "layers",
        "refresh-cw",
        "rotate-ccw",
        "shield-check",
        "timer",
        "trash",
        "triangle-alert",
        "usb",
        "users",
        "wifi",
    ];
    ICONS.iter().find(|i| **i == icon).copied().unwrap_or("bell")
}

/// What a list of cards is made of, in words: the same words, the same cards.
pub fn how(l: &[Note]) -> String {
    let now = glib::real_time() / 1000;
    l.iter().fold(String::new(), |s, n| format!("{s}|{} {} {} {} {}", n.id, n.at, ago(now - n.at), n.title, n.body))
}

/// A notification's card. Slid to a side it goes; tapped, it does its thing.
pub fn card(n: &Note, private: bool, notes: &Weak<Notes>, tap: impl Fn(&Note) + 'static) -> gtk::Widget {
    let b = row(12, "note");
    let i = gtk::CenterBox::builder().center_widget(&Icon::new(n.icon, 19)).css_classes(["ico", "small"]).build();
    i.set_valign(gtk::Align::Start);
    b.append(&i);
    let w = col(1, "");
    w.set_hexpand(true);
    let when = ago(glib::real_time() / 1000 - n.at);
    let mut lines = vec![(format!("{} \u{b7} {when}", n.from), "mut small", 1), (n.title.clone(), "strong", 2)];
    if !n.body.is_empty() && !private {
        lines.push((n.body.clone(), "said", 3));
    }
    if let Some(a) = n.act.as_ref().filter(|_| !private) {
        lines.push((a.label.clone(), "strong lime", 1));
    }
    for (t, c, most) in lines {
        let l = label(&t, c);
        l.set_xalign(0.0);
        if most > 1 {
            l.set_wrap(true);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_lines(most);
        }
        w.append(&l);
    }
    b.append(&w);
    let one = n.clone();
    let b = plain(&b, &n.title, move |_| tap(&one));
    b.add_css_class("notecard");
    // It's on a stage of its own as high as it is, to slide along.
    let stage = Stage::fitting();
    stage.set_overflow(gtk::Overflow::Visible);
    stage.add(&b, Pos::FULL);
    let along = |d: &crate::drag::Drag| d.dx.abs() > 9.0 && d.dx.abs() > d.dy.abs() * 1.3;
    let on = Rc::new(Cell::new(false));
    let (o1, o2, o3) = (on.clone(), on.clone(), on);
    let (s, c) = (stage.downgrade(), b.clone());
    let (s2, c2, id, notes) = (stage.downgrade(), b, n.id, notes.clone());
    drag(
        &stage,
        gtk::PropagationPhase::Capture,
        move |_, _| {
            o1.set(false);
            true
        },
        move |d| {
            if along(d) {
                o2.set(true);
            }
            if let Some(s) = s.upgrade().filter(|_| o2.get()) {
                s.set(&c, Pos { x: d.dx, o: 1.0 - (d.dx.abs() / 420.0).min(0.7), ..Pos::FULL });
            }
            o2.get()
        },
        move |d, whole| {
            let Some(s) = s2.upgrade().filter(|_| o3.get()) else { return };
            if !whole || (d.dx.abs() < 110.0 && d.vx.abs() < 0.5) {
                return s.glide(&c2, Pos::FULL, 220.0);
            }
            s.glide(&c2, Pos { x: d.dx.signum() * 420.0, o: 0.0, ..Pos::FULL }, 180.0);
            let notes = notes.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(190), move || {
                if let Some(n) = notes.upgrade() {
                    n.remove(id);
                }
            });
        },
    );
    stage.upcast()
}

/// Fills `into` with the newest `most`.
pub fn fill(into: &gtk::Box, notes: &Rc<Notes>, most: usize, private: bool, tap: impl Fn(&Note) + 'static) {
    clear(into);
    let tap = Rc::new(tap);
    for n in notes.list().iter().take(most) {
        let t = tap.clone();
        into.append(&card(n, private, &Rc::downgrade(notes), move |n| t(n)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notify(n: &Notes, old: u32, title: &str) -> u32 {
        let hints: HashMap<String, glib::Variant> = HashMap::new();
        let args = ("App", old, "", title, "", Vec::<String>::new(), hints, -1i32).to_variant();
        n.answer("Notify", &args).unwrap().unwrap().get::<(u32,)>().unwrap().0
    }

    #[test]
    fn another_word_of_the_same_takes_its_place() {
        let n = Notes::default();
        n.add("timer", "Focus is over", "", None, false);
        let a = notify(&n, 0, "One of two");
        assert_eq!(notify(&n, a, "Two of two"), a);
        let l = n.list();
        assert_eq!(l.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["Two of two", "Focus is over"]);
        // A program can't take one of wadd's place, or close it.
        let wadd = l[1].id;
        assert_ne!(notify(&n, wadd, "Mine"), wadd);
        n.answer("CloseNotification", &(wadd,).to_variant()).unwrap();
        assert_eq!(n.list().len(), 3);
        n.answer("CloseNotification", &(a,).to_variant()).unwrap();
        assert_eq!(n.list().len(), 2);
        assert!(n.answer("Notify", &(1u32,).to_variant()).is_none());
    }

    #[test]
    fn only_so_many_are_kept() {
        let n = Notes::default();
        for i in 0..60 {
            notify(&n, 0, &i.to_string());
        }
        assert_eq!((n.list().len(), n.list()[0].title.as_str()), (MOST, "59"));
    }

    #[test]
    fn how_long_ago() {
        assert_eq!([0, 90_000, 7_200_000, 180_000_000].map(ago), ["Now", "1 min", "2 h", "2 d"]);
        assert_eq!(tidy(" a\u{7}\nb "), "a\nb");
    }
}
