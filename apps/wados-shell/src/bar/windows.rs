//! Settings, WadBrowser and Files, always there (one that isn't open is just
//! its icon: a click opens it), and what's open in a window on the desktop,
//! each a little window: the machine's own with its glyph, and the wadspaces
//! open in one, with their artwork (one tile, however many windows its
//! desktop draws).
//!
//! Click one to bring it up, or put it down when it's in front; its x (over
//! it as the pointer is) or a middle click closes it; right-click for its
//! menu (WadBrowser's icon has one too: it's a wadspace, web.rs). Before them, in the first pod, Show desktop puts them all down, and
//! brings the same ones back ([`Windows::show_desktop`]).

use std::cell::RefCell;
use std::rc::Rc;

use gtk::{gdk, prelude::*};
use wad_gtk::{Icon, Svg};
use wad_model::SessionDisplay;

use super::shared::{Shared, Topic};
use super::spaces::{art, display_connectors, windowed_menu};
use super::tasks::{self, MachineApp, in_front};
use super::ui::{self, Entry, entry};
use super::wm;
use crate::shell::Shell;
use crate::web::{self, How};
use crate::wm::{Cmd, Top, Which};

static BROWSER: &[u8] = include_bytes!("../../../../assets/brand/internet.svg");

/// One tile: a window, or a wadspace's.
#[derive(Debug, Clone, PartialEq)]
struct Open {
    /// `#<window>`, the wadspace's id, or a pinned app's name (it isn't open).
    key: String,
    name: String,
    ws: Option<String>,
    app_id: String,
    windows: Vec<u32>,
    front: bool,
    away: bool,
    /// The display it's on, if that isn't the primary (its number).
    on: Option<usize>,
    /// When its wadspace last changed (its artwork may have).
    look: i64,
}

fn which(id: u32) -> Which {
    Which(format!("#{id}"))
}

/// What Show desktop does with `windows` (the ones on the desktop, latest in
/// front first), having put `hidden` down before: down (the ones to put
/// down), or back up (the first of them last, so it's in front again).
fn show_desktop(windows: &[(u32, bool)], hidden: &[u32]) -> (Vec<u32>, Vec<u32>) {
    let up: Vec<u32> = windows.iter().filter(|(_, min)| !min).map(|(id, _)| *id).collect();
    if !up.is_empty() {
        return (up, vec![]);
    }
    let back = hidden.iter().rev().copied().filter(|id| windows.iter().any(|(x, _)| x == id)).collect();
    (vec![], back)
}

pub struct Windows {
    pub root: gtk::Box,
    shell: Rc<Shell>,
    shared: Rc<Shared>,
    scroll: gtk::ScrolledWindow,
    list: gtk::Box,
    tiles: RefCell<Vec<(Open, gtk::Button)>>,
    /// What Show desktop put down, the one in front first.
    hidden: RefCell<Vec<u32>>,
}

impl Windows {
    pub fn new(shell: &Rc<Shell>, shared: &Rc<Shared>) -> Rc<Self> {
        let root = gtk::Box::builder().css_classes(["wb-pod", "wb-windows"]).build();
        let list = gtk::Box::builder().spacing(4).valign(gtk::Align::Center).build();
        let scroll = ui::strip(&list);
        root.append(&scroll);
        let me = Rc::new(Self {
            root,
            shell: shell.clone(),
            shared: shared.clone(),
            scroll,
            list,
            tiles: RefCell::default(),
            hidden: RefCell::default(),
        });
        let w = Rc::downgrade(&me);
        shared.on(Topic::Windows, move || {
            if let Some(m) = w.upgrade() {
                m.fill();
            }
        });
        // A wadspace put in a window (or out of one) comes here (or goes).
        let w = Rc::downgrade(&me);
        shell.store.watch(move |_| {
            if let Some(m) = w.upgrade() {
                m.fill();
            }
        });
        me.fill();
        me
    }

    pub fn set_max(&self, max: i32) {
        self.scroll.set_max_content_width(max.max(60));
    }

    /// The windows on the desktop: not a full-screen wadspace's.
    fn on_desktop(&self) -> Vec<Top> {
        let s = &self.shell;
        let mut all = s.placer.windows();
        all.retain(|t| t.wadspace().is_none_or(|ws| s.store.display(ws) == Some(SessionDisplay::Window)));
        all
    }

    fn open_now(&self) -> Vec<Open> {
        let outputs = display_connectors(&self.shell);
        let mut out: Vec<Open> = vec![];
        let mut pinned: Vec<Vec<Open>> = vec![vec![]; MachineApp::PINNED.len()];
        for t in self.on_desktop() {
            let on =
                t.outputs.first().and_then(|o| outputs.iter().position(|c| c == o)).filter(|i| *i > 0).map(|i| i + 1);
            if let Some(ws) = t.wadspace() {
                if let Some(o) = out.iter_mut().find(|o| o.ws.as_deref() == Some(ws)) {
                    o.windows.push(t.id);
                    o.front |= in_front(&t);
                    o.away &= t.minimized;
                    continue;
                }
                let Some(x) = self.shell.store.wadspace(ws) else { continue };
                out.push(Open {
                    key: ws.into(),
                    name: x.name,
                    ws: Some(ws.into()),
                    app_id: String::new(),
                    windows: vec![t.id],
                    front: in_front(&t),
                    away: t.minimized,
                    on,
                    look: x.updated_at,
                });
                continue;
            }
            let pin = tasks::app_of(&t.app_id).and_then(|a| MachineApp::PINNED.iter().position(|p| *p == a));
            pin.map_or(&mut out, |i| &mut pinned[i]).push(Open {
                key: format!("#{}", t.id),
                name: tasks::title(&t),
                ws: None,
                app_id: t.app_id.clone(),
                windows: vec![t.id],
                front: in_front(&t),
                away: t.minimized,
                on,
                look: 0,
            });
        }
        // The pinned ones first, each in its place whether it's open or not.
        let mut all: Vec<Open> = vec![];
        for (app, open) in MachineApp::PINNED.into_iter().zip(pinned) {
            // WadBrowser's stays by a sign-in's window: it opens its wadspace.
            if open.is_empty() || in_a_wadspace(app) {
                all.push(Open {
                    key: app.name().to_lowercase(),
                    name: app.name().into(),
                    ws: None,
                    app_id: app.app_ids()[0].into(),
                    windows: vec![],
                    front: false,
                    away: false,
                    on: None,
                    look: 0,
                });
            }
            all.extend(open);
        }
        all.extend(out);
        all
    }

    fn fill(self: &Rc<Self>) {
        let now = self.open_now();
        let was: Vec<Open> = self.tiles.borrow().iter().map(|(o, _)| o.clone()).collect();
        if was == now {
            return;
        }
        // The same ones: only how they are changed (the pointer may be on one).
        let same = was.len() == now.len()
            && was
                .iter()
                .zip(&now)
                .all(|(a, b)| (&a.key, &a.app_id, a.on, a.look) == (&b.key, &b.app_id, b.on, b.look));
        if !same {
            while let Some(c) = self.list.first_child() {
                self.list.remove(&c);
            }
            let tiles = now.iter().map(|o| (o.clone(), self.tile(o))).collect();
            *self.tiles.borrow_mut() = tiles;
        }
        for ((o, b), n) in self.tiles.borrow_mut().iter_mut().zip(&now) {
            *o = n.clone();
            ui::set_class(b, "wb-front", o.front);
            ui::set_class(b, "wb-away", o.away);
            b.set_tooltip_text(Some(&if o.away { format!("{} (minimized)", o.name) } else { o.name.clone() }));
        }
    }

    fn tile(self: &Rc<Self>, o: &Open) -> gtk::Button {
        if o.windows.is_empty() {
            return self.pin(o);
        }
        let win = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["wb-win"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        let bar = gtk::Box::builder().spacing(2).css_classes(["wb-win-bar"]).build();
        for _ in 0..2 {
            bar.append(&gtk::Box::builder().css_classes(["wb-win-dot"]).valign(gtk::Align::Center).build());
        }
        win.append(&bar);
        let inside: gtk::Widget = match (&o.ws, tasks::app_of(&o.app_id)) {
            (Some(ws), _) => art(&self.shell, ws),
            (None, Some(MachineApp::Browser)) => Svg::new(BROWSER, 18, 18).upcast(),
            _ => Icon::new(tasks::glyph(&o.app_id), 15).upcast(),
        };
        inside.set_vexpand(true);
        if o.ws.is_none() {
            inside.set_halign(gtk::Align::Center);
            inside.set_valign(gtk::Align::Center);
        }
        win.append(&inside);
        let over = gtk::Overlay::new();
        over.set_child(Some(&win));
        if let Some(n) = o.on {
            over.add_overlay(&ui::display_number(n));
        }
        let button = gtk::Button::builder().child(&over).css_classes(["wb-window"]).build();
        let (w, key) = (Rc::downgrade(self), o.key.clone());
        button.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.pressed(&key);
            }
        });
        let (w, key) = (Rc::downgrade(self), o.key.clone());
        ui::on_right_click(&button, move |_, _| {
            if let Some(m) = w.upgrade() {
                m.menu(&key);
            }
        });
        let middle = gtk::GestureClick::builder().button(gdk::BUTTON_MIDDLE).build();
        let (w, key) = (Rc::downgrade(self), o.key.clone());
        middle.connect_released(move |g, _, _, _| {
            g.set_state(gtk::EventSequenceState::Claimed);
            if let Some(m) = w.upgrade() {
                m.close(&key);
            }
        });
        button.add_controller(middle);

        // Its x, at its corner: over the button, not in it (a button in a
        // button isn't pressed).
        let holder = gtk::Overlay::builder().css_classes(["wb-window-at"]).build();
        holder.set_child(Some(&button));
        let x = gtk::Button::builder()
            .child(&Icon::new("x", 11))
            .css_classes(["wb-shut"])
            .tooltip_text(format!("Close {}", o.name))
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .build();
        let (w, key) = (Rc::downgrade(self), o.key.clone());
        x.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.close(&key);
            }
        });
        holder.add_overlay(&x);
        self.list.append(&holder);
        button
    }

    /// One of the pinned apps, not open: its icon.
    fn pin(self: &Rc<Self>, o: &Open) -> gtk::Button {
        let icon: gtk::Widget = match tasks::app_of(&o.app_id) {
            Some(MachineApp::Browser) => Svg::new(BROWSER, 22, 22).upcast(),
            _ => Icon::new(tasks::glyph(&o.app_id), 20).upcast(),
        };
        let button = gtk::Button::builder()
            .child(&icon)
            .css_classes(["wb-tb", "wb-main", "wb-pin"])
            .valign(gtk::Align::Center)
            .build();
        let (w, key) = (Rc::downgrade(self), o.key.clone());
        button.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.pressed(&key);
            }
        });
        if tasks::app_of(&o.app_id).is_some_and(in_a_wadspace) {
            let (w, key) = (Rc::downgrade(self), o.key.clone());
            ui::on_right_click(&button, move |_, _| {
                if let Some(m) = w.upgrade() {
                    m.menu(&key);
                }
            });
        }
        self.list.append(&button);
        button
    }

    fn find(&self, key: &str) -> Option<(Open, gtk::Button)> {
        self.tiles.borrow().iter().find(|(o, _)| o.key == key).cloned()
    }

    /// Clicked: up, or down when it's in front already.
    fn pressed(&self, key: &str) {
        let Some((o, _)) = self.find(key) else { return };
        if o.windows.is_empty()
            && let Some(app) = tasks::app_of(&o.app_id)
        {
            launch(&self.shell, app);
        }
        for id in &o.windows {
            wm(&self.shell, if o.front { Cmd::Minimize(which(*id)) } else { Cmd::Activate(which(*id)) });
        }
    }

    /// Closed: a wadspace stops.
    fn close(&self, key: &str) {
        let Some((o, _)) = self.find(key) else { return };
        match &o.ws {
            Some(ws) => self.shell.stop(ws),
            None => o.windows.iter().for_each(|id| wm(&self.shell, Cmd::Close(which(*id)))),
        }
    }

    /// The desktop, with nothing on it; again, and what was there is back.
    pub fn show_desktop(&self) {
        let mut all = self.on_desktop();
        {
            let recent = self.shared.recent.borrow();
            all.sort_by_key(|t| recent.rank(t.id));
        }
        let now: Vec<(u32, bool)> = all.iter().map(|t| (t.id, t.minimized)).collect();
        let (down, up) = show_desktop(&now, &self.hidden.borrow());
        for id in &down {
            wm(&self.shell, Cmd::Minimize(which(*id)));
        }
        for id in &up {
            wm(&self.shell, Cmd::Activate(which(*id)));
        }
        *self.hidden.borrow_mut() = down;
        self.shell.keys_back();
    }

    pub fn menu(&self, key: &str) -> bool {
        let Some((o, b)) = self.find(key) else { return false };
        if o.windows.is_empty() {
            let its = tasks::app_of(&o.app_id).is_some_and(in_a_wadspace);
            if its {
                ui::menu(&self.root, &b, browser_menu(&self.shell), true);
            }
            return its;
        }
        let ids = o.windows.clone();
        let s = self.shell.clone();
        let mut rows = vec![if o.away {
            entry("Show it", "app-window", move || ids.iter().for_each(|id| wm(&s, Cmd::Activate(which(*id)))))
        } else {
            entry("Minimize", "minus", move || ids.iter().for_each(|id| wm(&s, Cmd::Minimize(which(*id)))))
        }];
        match &o.ws {
            Some(ws) => rows.extend(windowed_menu(&self.shell, ws)),
            None => {
                let (s, ids) = (self.shell.clone(), o.windows.clone());
                let close = move || ids.iter().for_each(|id| wm(&s, Cmd::Close(which(*id))));
                rows.extend([Entry::Sep, entry("Close", "x", close).danger()]);
            }
        }
        ui::menu(&self.root, &b, rows, true);
        true
    }

    pub fn click(&self, key: &str) -> bool {
        self.find(key).inspect(|(_, b)| b.emit_clicked()).is_some()
    }

    pub fn where_(&self, key: &str) -> Option<(f64, f64)> {
        ui::middle_of(&self.find(key)?.1)
    }

    pub fn describe(&self) -> String {
        let shown: Vec<String> = self
            .open_now()
            .iter()
            .filter(|o| !o.windows.is_empty())
            .map(|o| {
                let name = if o.ws.is_some() { o.key.clone() } else { format!("{}:{}", o.key, o.app_id) };
                format!("{name}{}{}", if o.front { "*" } else { "" }, if o.away { "_" } else { "" })
            })
            .collect();
        format!("windows=[{}]", shown.join(","))
    }
}

/// WadBrowser, where the machine's own only signs in: a wadspace (web.rs).
fn in_a_wadspace(app: MachineApp) -> bool {
    app == MachineApp::Browser && wad_wadd_client::signins_only()
}

/// WadBrowser's menu, by its icon: its wadspace full screen or in a window, or another.
fn browser_menu(shell: &Rc<Shell>) -> Vec<Entry> {
    let to = |how: How| {
        let s = shell.clone();
        move || web::open(&s, how, &[])
    };
    let s = shell.clone();
    vec![
        entry("Open full screen", "monitor-play", to(How::Screen)),
        entry("Open in a window", "app-window", to(How::Window)),
        Entry::Sep,
        entry("New WadBrowser wadspace", "plus", move || web::fresh(&s, How::AsSet, &[])),
    ]
}

/// Starts a machine app (the Builder: its window opened), or says it couldn't.
pub fn launch(shell: &Rc<Shell>, app: MachineApp) {
    if in_a_wadspace(app) {
        return web::open(shell, How::AsSet, &[]);
    }
    let Some(argv) = app.launch() else {
        if let Some(b) = shell.builder() {
            b.present();
        }
        return;
    };
    if !ui::spawn(argv) {
        shell.toast(wad_proto::Level::Warn, &format!("{} couldn't open", app.name()), None);
    }
}

#[cfg(test)]
mod tests {
    use super::show_desktop;

    #[test]
    fn show_desktop_puts_them_down_and_brings_the_same_ones_back() {
        // 3 in front, then 1; 2 was down already.
        let (down, up) = show_desktop(&[(3, false), (1, false), (2, true)], &[]);
        assert_eq!((down.as_slice(), up.as_slice()), (&[3, 1][..], &[][..]));
        // Again: those two, 3 last (in front); 2 stays down.
        let all = [(3, true), (1, true), (2, true)];
        assert_eq!(show_desktop(&all, &down), (vec![], vec![1, 3]));
        // One closed meanwhile.
        assert_eq!(show_desktop(&[(1, true), (2, true)], &down), (vec![], vec![1]));
        // A new one opened since: that one goes down.
        assert_eq!(show_desktop(&[(4, false), (3, true)], &down), (vec![4], vec![]));
        assert_eq!(show_desktop(&[], &[]), (vec![], vec![]));
    }
}
