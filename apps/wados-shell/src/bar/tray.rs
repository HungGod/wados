//! The tray, at the bar's right end (`Tray.svelte`, `Flyout.svelte`,
//! `Notifications.svelte`): "show hidden icons", this machine's streams while it streams, the clipboard, what's plugged in, Bluetooth, brightness, sound, the
//! network, the bell (Activity: the notices and the jobs in one, with a ring
//! while something builds) and the clock; and, on a machine that has one, its
//! battery, and a new version of WadOS when there's one. Each opens its
//! flyout under it.
//!
//! Real where the machine says: wadd's jobs (with Cancel; a sign-in waiting
//! in the browser, with Show the browser), this session's notices (with
//! Undo), the time, the tailnet (More's Tailscale tile: how many machines,
//! a pip with how many devices ask to be trusted, Settings ▸ Network on a
//! click; the asks under it, with Deny and Trust), the streams (More's
//! Streams tile, how many are live; the Streams flyout: each one, its Link
//! and Stop), read-only the network,
//! Bluetooth and the battery, and the volume and the brightness as their
//! keys leave them. What isn't here yet says so.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::{glib, prelude::*};
use wad_gtk::{Icon, Svg};
use wad_model::{JobKind, JobStatus};
use wad_proto::{SignInProvider, Tailnet, TailnetAsk, TailnetState};

use super::shared::{Shared, Topic};
use super::system;
use super::ui::{self, label, later, set_class};
use crate::shell::Shell;
use crate::store::Change;

/// The bell's flyout: the notices, and what's building and downloading.
mod activity;
/// The Devices flyout: what's plugged in by USB.
mod devices;
/// The network and Bluetooth flyouts (wadd's).
mod radios;

/// What the Tailscale tile says under its name: how many of my machines are
/// online when it runs, else where it is (Settings' words).
pub fn tailscale_sub(t: Option<&Tailnet>, online: usize) -> String {
    match t.map(|t| t.state) {
        Some(TailnetState::Running) => format!("{online} machine{}", if online == 1 { "" } else { "s" }),
        Some(s) => state_word(s).into(),
        None => "Not answering".into(),
    }
}

/// What the Updates tile says under its name (the spike's Flyout).
pub fn updates_sub(u: Option<&wad_proto::Updates>) -> &'static str {
    match u {
        Some(u) if u.staged.is_some() => "Restart to update",
        Some(u) if u.checking => "Checking…",
        _ => "Up to date",
    }
}

/// The Updates tile's tooltip.
pub const UPDATES_TIP: &str = "Updates: check for one, or restart into it";

/// A tailnet state as Settings words it (`panels/tailnet.ts`).
pub fn state_word(s: TailnetState) -> &'static str {
    match s {
        TailnetState::Off => "Off",
        TailnetState::NeedsLogin => "Not signed in",
        TailnetState::LoggingIn => "Waiting for you to sign in",
        TailnetState::NeedsApproval => "Waiting for approval",
        TailnetState::Stopped => "Disconnected",
        TailnetState::Starting => "Starting…",
        TailnetState::Running => "Connected",
    }
}

/// The sign-in a job waits on in the browser, while its stage is held.
pub fn waiting_sign_in(j: &wad_model::Job) -> Option<SignInProvider> {
    if j.status != JobStatus::Running {
        return None;
    }
    let s = j.stages.get(j.cursor).filter(|s| s.held)?;
    [SignInProvider::Github, SignInProvider::Tailscale].into_iter().find(|p| s.label == p.held_label()).or(
        match j.kind {
            JobKind::Github => Some(SignInProvider::Github),
            JobKind::Tailnet => Some(SignInProvider::Tailscale),
            _ => None,
        },
    )
}

const WIDTH: i32 = 332;

/// The Tailscale tile's pip, and an ask (Flyout.svelte's `.pip`, `.ask`).
const CSS: &str = r#"
.wb-pip { min-width: 6px; min-height: 16px; padding: 0 5px; margin: 8px 8px 0 0; border-radius: 99px; background-color: var(--accent); color: var(--accent-fg); font-size: 10.5px; font-weight: 700; }
.wb-ask { margin-top: 6px; padding: 10px; border-radius: 12px; background-color: var(--warn-soft); border: 1px solid rgb(232 195 106 / 0.3); font-size: 13px; }
.wb-ask > wad-icon { color: var(--warn); }
"#;

thread_local! {
    static CSS_ADDED: Cell<bool> = const { Cell::new(false) };
}

/// The flyouts, by name (what `wadsctl bar flyout <name>` opens).
pub const FLYOUTS: [&str; 11] = [
    "hidden",
    "battery",
    "streams",
    "clipboard",
    "devices",
    "bluetooth",
    "brightness",
    "volume",
    "network",
    "activity",
    "clock",
];

/// A flyout by the name it goes by now (the jobs and the notifications were two).
fn known_as(name: &str) -> &str {
    match name {
        "jobs" | "notifications" => "activity",
        n => n,
    }
}

struct Fly {
    name: &'static str,
    button: gtk::Button,
    pop: gtk::Popover,
    closed_at: Cell<Option<Instant>>,
}

pub struct Tray {
    pub root: gtk::Box,
    shell: Rc<Shell>,
    shared: Rc<Shared>,
    flys: RefCell<Vec<Rc<Fly>>>,
    /// What a flyout shows (the hidden icons' flyout can show the streams').
    showing: RefCell<Vec<(&'static str, &'static str)>>,
    jobs_ring: Ring,
    /// What the jobs were when Activity was last drawn, and their bars in it.
    jobs_shape: RefCell<String>,
    moving: RefCell<Vec<activity::Moving>>,
    /// When Activity was last opened, and cleared (ms).
    seen: Cell<i64>,
    cleared: Cell<i64>,
    streams_n: gtk::Label,
    net_icon: Icon,
    bt_icon: Icon,
    vol_icon: Icon,
    bell_badge: gtk::Box,
    hidden_badge: gtk::Box,
    clock_t: gtk::Label,
    clock_d: gtk::Label,
    battery_icon: Icon,
    battery_text: gtk::Label,
    /// The sound and display flyouts (levels.rs).
    levels: Rc<super::levels::Levels>,
}

impl Tray {
    pub fn new(shell: &Rc<Shell>, shared: &Rc<Shared>) -> Rc<Self> {
        if !CSS_ADDED.with(|c| c.replace(true))
            && let Some(d) = gtk::gdk::Display::default()
        {
            wad_gtk::kit::install(&d);
            wad_gtk::theme::add_css(&d, CSS);
            wad_gtk::theme::add_css(&d, radios::CSS);
            wad_gtk::theme::add_css(&d, devices::CSS);
            wad_gtk::theme::add_css(&d, activity::CSS);
        }
        let root = gtk::Box::builder().spacing(1).valign(gtk::Align::Center).build();
        let jobs_ring = Ring::new(18);
        let me = Rc::new(Self {
            root,
            shell: shell.clone(),
            shared: shared.clone(),
            flys: RefCell::default(),
            showing: RefCell::default(),
            jobs_ring,
            jobs_shape: RefCell::default(),
            moving: RefCell::default(),
            seen: Cell::new(glib::real_time() / 1000),
            cleared: Cell::new(0),
            streams_n: gtk::Label::builder().css_classes(["st-tray-n"]).build(),
            net_icon: Icon::new("wifi", 17),
            bt_icon: Icon::new("bluetooth", 17),
            vol_icon: Icon::new("volume-2", 17),
            bell_badge: gtk::Box::builder()
                .css_classes(["wb-badge"])
                .halign(gtk::Align::End)
                .valign(gtk::Align::Start)
                .visible(false)
                .build(),
            hidden_badge: gtk::Box::builder()
                .css_classes(["wb-badge"])
                .halign(gtk::Align::End)
                .valign(gtk::Align::Start)
                .visible(false)
                .can_target(false)
                .build(),
            clock_t: gtk::Label::builder().css_classes(["wb-clock-t"]).xalign(1.0).build(),
            clock_d: gtk::Label::builder().css_classes(["wb-clock-d"]).xalign(1.0).build(),
            battery_icon: Icon::new("battery", 18),
            battery_text: gtk::Label::builder().css_classes(["wb-battery-n"]).build(),
            levels: super::levels::Levels::new(shell),
        });

        let hidden = gtk::Overlay::new();
        hidden.set_child(Some(&Icon::new("chevron-down", 16)));
        hidden.add_overlay(&me.hidden_badge);
        me.add("hidden", hidden.upcast(), "More: Tailscale, updates, activity, streams and the battery");
        // A new version of WadOS: straight to Settings' Updates (More has its tile too).
        let new = gtk::Overlay::new();
        let new_icon = Icon::new("download", 17);
        new_icon.set_size_request(18, 36);
        new.set_child(Some(&new_icon));
        new.add_overlay(
            &gtk::Box::builder().css_classes(["wb-badge"]).halign(gtk::Align::End).valign(gtk::Align::Start).build(),
        );
        me.add("updates", new.upcast(), "");
        if let Some(b) = me.button("updates") {
            b.set_visible(false);
        }
        let live = gtk::Box::builder().spacing(4).valign(gtk::Align::Center).build();
        live.append(&Icon::new("radio", 16));
        live.append(&me.streams_n);
        me.add("streams", live.upcast(), "Streams");
        if let Some(b) = me.button("streams") {
            b.add_css_class("st-tray");
            b.set_visible(false);
        }
        let charge = gtk::Box::builder().spacing(5).valign(gtk::Align::Center).build();
        charge.append(&me.battery_icon);
        charge.append(&me.battery_text);
        me.add("battery", charge.upcast(), "");
        if let Some(b) = me.button("battery") {
            b.set_visible(false);
        }
        me.add("clipboard", Icon::new("clipboard-list", 17).upcast(), "Clipboard: what you've copied lately");
        me.add("devices", Icon::new("usb", 17).upcast(), "Devices: what’s plugged in by USB");
        me.add("bluetooth", me.bt_icon.clone().upcast(), "Bluetooth");
        me.add("brightness", Icon::new("sun-medium", 17).upcast(), "Brightness and night light");
        me.add("volume", me.vol_icon.clone().upcast(), "Sound");
        me.add("network", me.net_icon.clone().upcast(), "Network");
        let bell = gtk::Overlay::new();
        let bell_icon = Icon::new("bell", 17);
        bell_icon.set_size_request(18, 36);
        bell.set_child(Some(&bell_icon));
        bell.add_overlay(&me.bell_badge);
        let bell_and_ring = gtk::Box::builder().spacing(6).build();
        me.jobs_ring.area.set_valign(gtk::Align::Center);
        bell_and_ring.append(&me.jobs_ring.area);
        bell_and_ring.append(&bell);
        me.add("activity", bell_and_ring.upcast(), "Activity");
        let clock = gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).build();
        clock.append(&me.clock_t);
        clock.append(&me.clock_d);
        me.add("clock", clock.upcast(), "");
        if let Some(b) = me.button("clock") {
            b.remove_css_class("wb-tb");
            b.add_css_class("wb-tb");
            b.add_css_class("wb-clock");
        }

        let w = Rc::downgrade(&me);
        shared.on(Topic::Jobs, move || {
            if let Some(m) = w.upgrade() {
                m.jobs_changed();
            }
        });
        let w = Rc::downgrade(&me);
        shared.on(Topic::System, move || {
            if let Some(m) = w.upgrade() {
                m.system_changed();
            }
        });
        let w = Rc::downgrade(&me);
        shared.on(Topic::Notices, move || {
            if let Some(m) = w.upgrade() {
                m.bell_badge.set_visible(m.news() > 0);
                m.refill_open("activity");
                m.refill_open("hidden");
            }
        });
        let w = Rc::downgrade(&me);
        shell.store.watch(move |c| {
            let Some(m) = w.upgrade() else { return };
            if matches!(c, Change::Tailnet | Change::Peers | Change::Connected(_)) {
                m.tailnet_changed();
            }
            if matches!(c, Change::SignIn(_) | Change::PeerSpaces(_)) {
                m.refill_open("activity");
                m.refill_open("hidden");
            }
            if matches!(c, Change::Streams | Change::PeerSpaces(_) | Change::Peers | Change::Library) {
                m.streams_changed();
            }
            // The Updates tile, and its icon.
            if matches!(c, Change::Updates) {
                m.updates_changed();
                m.refill_open("hidden");
            }
            if matches!(c, Change::Network | Change::Bluetooth) {
                m.radios_changed();
            }
            if matches!(c, Change::Usb) {
                m.refill_open("devices");
            }
            // Focusing: the bell's countdown, and the bar's Focus button.
            if matches!(c, Change::Focus) {
                m.refill_open("activity");
            }
        });
        me.jobs_changed();
        me.streams_changed();
        me.system_changed();
        me.tailnet_changed();
        me.updates_changed();
        let w = Rc::downgrade(&me);
        let tick = move || {
            let Some(m) = w.upgrade() else { return glib::ControlFlow::Break };
            m.tick();
            glib::ControlFlow::Continue
        };
        me.tick();
        glib::timeout_add_seconds_local(5, tick);
        me
    }

    fn add(self: &Rc<Self>, name: &'static str, child: gtk::Widget, tip: &str) {
        let button = gtk::Button::builder().child(&child).css_classes(["wb-tb"]).build();
        if !tip.is_empty() {
            button.set_tooltip_text(Some(tip));
        }
        let pop = ui::popover(&button, &[], true);
        let fly = Rc::new(Fly { name, button: button.clone(), pop: pop.clone(), closed_at: Cell::new(None) });
        let f = Rc::downgrade(&fly);
        pop.connect_closed(move |_| {
            if let Some(f) = f.upgrade() {
                f.closed_at.set(Some(Instant::now()));
                f.button.remove_css_class("wb-on");
            }
        });
        let (w, f) = (Rc::downgrade(self), Rc::downgrade(&fly));
        button.connect_clicked(move |_| {
            let (Some(me), Some(f)) = (w.upgrade(), f.upgrade()) else { return };
            // The click that closed it (outside it, on its button) doesn't open it again.
            if f.closed_at.get().is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
                return;
            }
            me.open(f.name);
        });
        self.root.append(&button);
        self.flys.borrow_mut().push(fly);
    }

    /// Closes whatever's open (a flyout's own button that leaves it).
    fn closer(self: &Rc<Self>) -> Rc<dyn Fn()> {
        let w = Rc::downgrade(self);
        Rc::new(move || {
            if let Some(m) = w.upgrade() {
                m.close_all();
            }
        })
    }

    fn fly(&self, name: &str) -> Option<Rc<Fly>> {
        self.flys.borrow().iter().find(|f| f.name == name).cloned()
    }

    fn button(&self, name: &str) -> Option<gtk::Button> {
        self.fly(name).map(|f| f.button.clone())
    }

    pub fn close_all(&self) {
        for f in self.flys.borrow().iter() {
            f.pop.popdown();
        }
    }

    /// Opens a flyout (closing the others).
    pub fn open(self: &Rc<Self>, name: &str) -> bool {
        if name == "updates" {
            crate::peers::open_app(&self.shell, &["wados-settings", "--page", "updates"]);
            return true;
        }
        let name = known_as(name);
        let Some(f) = self.fly(name) else { return false };
        if !f.button.is_visible() {
            // The streams' isn't there with nothing streaming: the hidden icons show them.
            if name == "streams" {
                return self.open_as("hidden", name);
            }
            return false;
        }
        self.open_as(f.name, f.name)
    }

    fn open_as(self: &Rc<Self>, at: &str, what: &str) -> bool {
        let Some(f) = self.fly(at) else { return false };
        for o in self.flys.borrow().iter() {
            if o.name != at {
                o.pop.popdown();
            }
        }
        let what = FLYOUTS.into_iter().find(|n| *n == what).unwrap_or(f.name);
        {
            let mut s = self.showing.borrow_mut();
            s.retain(|(a, _)| *a != f.name);
            s.push((f.name, what));
        }
        f.pop.set_child(Some(&self.content(what)));
        f.button.add_css_class("wb-on");
        ui::aim(&f.pop, &f.button, self.root.parent(), true, 10);
        f.pop.popup();
        if what == "activity" {
            self.seen.set(glib::real_time() / 1000);
            self.shared.notices.borrow_mut().read_all();
            self.shared.emit(Topic::Notices);
        }
        true
    }

    /// A flyout showing `what` is drawn again (its data changed), unless
    /// some of its text is selected (to copy it): the next change does.
    fn refill_open(self: &Rc<Self>, what: &str) {
        self.refill(what, false);
    }

    fn refill(self: &Rc<Self>, what: &str, selected_too: bool) {
        let open: Vec<&'static str> =
            self.showing.borrow().iter().filter(|(_, w)| *w == what).map(|(a, _)| *a).collect();
        for at in open {
            if let Some(f) = self.fly(at)
                && f.pop.is_visible()
                && (selected_too || !f.pop.child().is_some_and(|c| activity::selected(&c)))
            {
                f.pop.set_child(Some(&self.content(what)));
            }
        }
    }

    fn tick(self: &Rc<Self>) {
        let Ok(n) = glib::DateTime::now_local() else { return };
        let t = n.format("%-I:%M %P").map(|s| s.to_string()).unwrap_or_default();
        let d = n.format("%a, %-d %b").map(|s| s.to_string()).unwrap_or_default();
        self.clock_t.set_label(&t);
        self.clock_d.set_label(&d);
        if let Some(b) = self.button("clock") {
            let long = n.format("%A, %-d %B").map(|s| s.to_string()).unwrap_or_default();
            b.set_tooltip_text(Some(&format!("{long}: the calendar")));
        }
    }

    /// This machine's streams: the tray's button (how many), and the flyouts.
    fn streams_changed(self: &Rc<Self>) {
        let mine = self.shell.store.streams().into_iter().filter(|s| s.peer.is_none()).count();
        if let Some(b) = self.button("streams") {
            let was = b.is_visible();
            b.set_visible(mine > 0);
            self.streams_n.set_label(&mine.to_string());
            b.set_tooltip_text(Some(&format!("Streams: {mine} from this machine")));
            if was
                && mine == 0
                && let Some(f) = self.fly("streams")
            {
                f.pop.popdown();
            }
        }
        self.refill_open("streams");
        self.refill_open("hidden");
    }

    /// The asks: More's dot, and its flyout.
    fn tailnet_changed(self: &Rc<Self>) {
        let asks = self.asks().len();
        self.hidden_badge.set_visible(asks > 0);
        if let Some(b) = self.button("hidden") {
            b.set_tooltip_text(Some(&if asks > 0 {
                format!(
                    "More: {asks} device{} asking to be trusted, Tailscale, updates, activity, streams and the battery",
                    if asks == 1 { "" } else { "s" }
                )
            } else {
                "More: Tailscale, updates, activity, streams and the battery".into()
            }));
        }
        self.refill_open("hidden");
    }

    /// The devices asking to be trusted, while the tailnet runs.
    fn asks(&self) -> Vec<TailnetAsk> {
        self.shell.store.tailnet().filter(|t| t.state == TailnetState::Running).map(|t| t.asks).unwrap_or_default()
    }

    /// The icons it shows, by name (`wadsctl bar tray`).
    pub fn names(&self) -> Vec<&'static str> {
        self.flys.borrow().iter().filter(|f| f.button.is_visible()).map(|f| f.name).collect()
    }

    /// A new version, ready or to download: its icon.
    fn updates_changed(&self) {
        let u = self.shell.store.updates();
        let tip = u.and_then(|u| match (u.staged, u.available) {
            (Some(v), _) => Some(format!("WadOS {} is ready: restart to update", v.version)),
            (None, Some(v)) => Some(format!("WadOS {} is out: download it in Settings", v.version)),
            _ => None,
        });
        if let Some(b) = self.button("updates") {
            b.set_visible(tip.is_some());
            b.set_tooltip_text(tip.as_deref());
        }
    }

    fn system_changed(self: &Rc<Self>) {
        let st = self.shared.system.borrow().clone();
        if let Some(b) = self.button("battery") {
            b.set_visible(st.battery.is_some());
            if let Some(x) = &st.battery {
                self.battery_icon.set(system::battery_icon(x));
                let text = system::battery_text(x);
                self.battery_text.set_label(text.split(' ').next().unwrap_or_default());
                b.set_tooltip_text(Some(&format!("Battery: {text}")));
            }
        }
        self.radio_icons(&st);
        self.vol_icon.set(system::volume_icon(st.volume.as_ref()));
        if let Some(b) = self.button("volume") {
            b.set_tooltip_text(Some(&system::volume_tip(st.volume.as_ref())));
        }
        // Sound's and Display's flyouts show it in place (a slider may be held).
        self.levels.update(&st);
        for n in ["network", "bluetooth", "hidden", "battery"] {
            self.refill_open(n);
        }
    }

    // ------------------------------------------------------------ what each shows

    fn content(self: &Rc<Self>, what: &str) -> gtk::Widget {
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        col.set_size_request(if what == "activity" { 420 } else { WIDTH }, -1);
        let st = self.shared.system.borrow().clone();
        match what {
            "network" => self.network_content(&col, &st),
            // levels.rs: the sliders, the outputs, night light.
            "volume" => self.levels.volume(&col, &st, self.closer()),
            "brightness" => self.levels.brightness(&col, &st, self.closer()),
            "bluetooth" => self.bluetooth_content(&col, &st),
            "devices" => self.devices_content(&col),
            "clipboard" => {
                col.append(&head("Clipboard", None));
                col.append(&later("Your copied items aren't kept yet."));
            }
            "streams" => self.streams_content(&col),
            "activity" => self.activity_content(&col),
            "clock" => self.clock_content(&col),
            _ => self.hidden_content(&col, &st),
        }
        col.upcast()
    }

    /// The Streams flyout: each stream (here, and from my other machines), how it is, its Link and Stop.
    fn streams_content(self: &Rc<Self>, col: &gtk::Box) {
        col.append(&head("Streams", None));
        let store = &self.shell.store;
        let list = store.streams();
        if list.is_empty() {
            col.append(&ui::label(crate::streams::NOTHING, &["wb-p"]));
            return;
        }
        let rows = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
        for s in list {
            let key = crate::store::stream_key(&s);
            let r = gtk::Box::builder().spacing(10).css_classes(["st-row"]).build();
            r.set_widget_name(&format!("stream-{key}"));
            let dot = gtk::Box::builder().css_classes(["st-dot"]).valign(gtk::Align::Center).build();
            if !s.mode.is_public() {
                dot.add_css_class("priv");
            }
            r.append(&dot);
            let t = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
            t.append(&label(&crate::streams::name_of(store, &key), &["st-row-name"]));
            let peer = crate::streams::peer_name(store, &s);
            t.append(&label(&crate::streams::flyout_sub(&s, peer.as_deref()), &["wb-small-t"]));
            r.append(&t);
            if s.live {
                let link = wad_gtk::kit::button("Link", wad_gtk::kit::Variant::Ghost, Some("link"), true);
                link.set_valign(gtk::Align::Center);
                let (w, k) = (Rc::downgrade(self), key.clone());
                link.connect_clicked(move |_| {
                    if let Some(m) = w.upgrade() {
                        m.close_all();
                    }
                    crate::streams::share(&k);
                });
                r.append(&link);
            }
            let stop = wad_gtk::kit::button("Stop", wad_gtk::kit::Variant::Danger, None, true);
            stop.set_valign(gtk::Align::Center);
            stop.connect_clicked(move |b| {
                b.set_sensitive(false);
                crate::streams::stop(&key);
            });
            r.append(&stop);
            rows.append(&r);
        }
        col.append(&rows);
    }

    fn clock_content(self: &Rc<Self>, col: &gtk::Box) {
        let Ok(n) = glib::DateTime::now_local() else { return };
        let head = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["wb-fly-head"]).build();
        head.append(&label(&n.format("%-I:%M %P").map(|s| s.to_string()).unwrap_or_default(), &["wb-h3"]));
        head.append(&label(&n.format("%A, %-d %B").map(|s| s.to_string()).unwrap_or_default(), &["wb-small-t"]));
        col.append(&head);
        let cal = gtk::Grid::builder()
            .column_homogeneous(true)
            .row_spacing(2)
            .column_spacing(2)
            .css_classes(["wb-cal"])
            .build();
        let name = gtk::Label::builder()
            .label(n.format("%B %Y").map(|s| s.to_string()).unwrap_or_default())
            .css_classes(["wb-cal-name"])
            .build();
        cal.attach(&name, 0, 0, 7, 1);
        for (i, d) in ["M", "T", "W", "T", "F", "S", "S"].iter().enumerate() {
            cal.attach(&gtk::Label::builder().label(*d).css_classes(["wb-dow"]).build(), i as i32, 1, 1, 1);
        }
        let (lead, days) = month_of(&n);
        for (i, c) in cells(lead, days).into_iter().enumerate() {
            if c == 0 {
                continue;
            }
            let l = gtk::Label::builder().label(c.to_string()).css_classes(["wb-day"]).build();
            if c == n.day_of_month() as u32 {
                l.add_css_class("wb-today");
            }
            cal.attach(&l, (i % 7) as i32, 2 + (i / 7) as i32, 1, 1);
        }
        col.append(&cal);
        let foot = gtk::Box::builder().halign(gtk::Align::End).css_classes(["wb-foot"]).build();
        let b = quiet("bell", "Activity");
        let w = Rc::downgrade(self);
        b.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.open("activity");
            }
        });
        foot.append(&b);
        col.append(&foot);
    }

    fn hidden_content(self: &Rc<Self>, col: &gtk::Box, st: &system::Status) {
        col.append(&head("More", None));
        let grid = gtk::Grid::builder().column_homogeneous(true).row_spacing(6).column_spacing(6).build();
        let tile = |icon: gtk::Widget, name: &str, sub: &str| {
            let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
            icon.set_halign(gtk::Align::Start);
            b.append(&icon);
            b.append(&label(name, &[]));
            b.append(&label(sub, &["wb-small-t"]));
            gtk::Button::builder().child(&b).css_classes(["wb-tile"]).build()
        };
        let jobs = self.shared.running_jobs().len();
        let news = self.news();
        let asks = self.asks();
        let online = self.shell.store.peers().iter().filter(|p| p.peer.online).count();
        let tailnet = self.shell.store.tailnet();
        let tailscale =
            tile(Svg::new(ui::TAILSCALE, 20, 20).upcast(), "Tailscale", &tailscale_sub(tailnet.as_ref(), online));
        let tailscale_tile = gtk::Overlay::new();
        tailscale_tile.set_child(Some(&tailscale));
        if !asks.is_empty() {
            let pip = label(&asks.len().to_string(), &["wb-pip"]);
            pip.set_halign(gtk::Align::End);
            pip.set_valign(gtk::Align::Start);
            pip.set_xalign(0.5);
            pip.set_can_target(false);
            tailscale_tile.add_overlay(&pip);
        }
        tailscale.set_tooltip_text(Some("Tailscale: your machines on it, and who wants in"));
        let (w, s) = (Rc::downgrade(self), self.shell.clone());
        tailscale.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.close_all();
            }
            crate::peers::open_app(&s, &["wados-settings", "--page", "tailscale"]);
        });
        grid.attach(&tailscale_tile, 0, 0, 1, 1);
        let tiles = [
            {
                // Updates (Settings' System ▸ Updates); a pip when one's staged.
                let u = self.shell.store.updates();
                let b = tile(Icon::new("download", 20).upcast(), "Updates", updates_sub(u.as_ref()));
                if u.is_some_and(|u| u.staged.is_some())
                    && let Some(inner) = b.child()
                {
                    b.set_child(None::<&gtk::Widget>);
                    let o = gtk::Overlay::new();
                    o.set_child(Some(&inner));
                    let pip = label("", &["wb-pip"]);
                    pip.set_halign(gtk::Align::End);
                    pip.set_valign(gtk::Align::Start);
                    pip.set_can_target(false);
                    o.add_overlay(&pip);
                    b.set_child(Some(&o));
                }
                (b, Some("updates"), UPDATES_TIP)
            },
            (
                tile(
                    Icon::new("bell", 20).upcast(),
                    "Activity",
                    &if jobs > 0 { format!("{jobs} running") } else { format!("{news} new") },
                ),
                Some("activity"),
                "Activity: what’s happened, and what’s building or downloading",
            ),
            (
                tile(
                    Icon::new("radio", 20).upcast(),
                    "Streams",
                    &crate::streams::tile_sub(&self.shell.store.streams()),
                ),
                Some("streams"),
                crate::streams::TILE_TIP,
            ),
            (
                tile(
                    Icon::new(st.battery.as_ref().map(system::battery_icon).unwrap_or("plug"), 20).upcast(),
                    "Battery",
                    &st.battery.as_ref().map(system::battery_text).unwrap_or_else(|| "No battery".into()),
                ),
                None,
                "The battery (UPower)",
            ),
        ];
        for (i, (b, goes, tip)) in tiles.into_iter().enumerate() {
            let i = i + 1;
            b.set_tooltip_text(Some(tip));
            match goes {
                Some("updates") => {
                    let (w, s) = (Rc::downgrade(self), self.shell.clone());
                    b.connect_clicked(move |_| {
                        if let Some(m) = w.upgrade() {
                            m.close_all();
                        }
                        crate::peers::open_app(&s, &["wados-settings", "--page", "updates"]);
                    });
                }
                Some(what @ "streams") => {
                    let w = Rc::downgrade(self);
                    b.connect_clicked(move |_| {
                        if let Some(m) = w.upgrade() {
                            m.open_as("hidden", what);
                        }
                    });
                }
                Some(other) => {
                    let (w, other) = (Rc::downgrade(self), other.to_string());
                    b.connect_clicked(move |_| {
                        if let Some(m) = w.upgrade() {
                            m.open(&other);
                        }
                    });
                }
                None => b.set_can_target(false),
            }
            grid.attach(&b, (i % 3) as i32, (i / 3) as i32, 1, 1);
        }
        col.append(&grid);
        // Who wants in: Deny, or Trust.
        for a in asks {
            col.append(&self.ask_row(&a));
        }
    }

    /// A device asking to be trusted (Flyout.svelte's `.ask`).
    fn ask_row(self: &Rc<Self>, a: &TailnetAsk) -> gtk::Box {
        let r = gtk::Box::builder().spacing(10).css_classes(["wb-ask"]).build();
        r.set_widget_name(&format!("ask-{}", a.id));
        let ic = Icon::new(crate::overlays::device_icon(a.kind), 18);
        ic.set_valign(gtk::Align::Center);
        r.append(&ic);
        let t = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
        let what = gtk::Label::builder().xalign(0.0).wrap(true).build();
        what.set_markup(&format!("<b>{}</b> wants to manage this machine", glib::markup_escape_text(&a.device)));
        t.append(&what);
        t.append(&label(&format!("{} · {}", wad_gtk::kit::os_name(&a.os), a.ip), &["wb-small-t"]));
        r.append(&t);
        let deny = wad_gtk::kit::button("Deny", wad_gtk::kit::Variant::Ghost, None, true);
        let trust = wad_gtk::kit::button("Trust", wad_gtk::kit::Variant::Primary, None, true);
        for (b, yes) in [(&deny, false), (&trust, true)] {
            b.set_valign(gtk::Align::Center);
            let (s, id) = (self.shell.clone(), a.id.clone());
            b.connect_clicked(move |b| {
                b.set_sensitive(false);
                let (sh, id) = (s.clone(), id.clone());
                s.link.call(
                    move |w| async move { if yes { w.trust_device(&id).await } else { w.deny_ask(&id).await } },
                    move |r| {
                        if let Err(e) = r {
                            sh.toast(wad_proto::Level::Error, &e.message, None);
                        }
                    },
                );
            });
            r.append(b);
        }
        r
    }
}

fn head(title: &str, extra: Option<&gtk::Widget>) -> gtk::Box {
    let h = gtk::Box::builder().css_classes(["wb-fly-head"]).build();
    let t = label(title, &["wb-h3"]);
    t.set_hexpand(true);
    h.append(&t);
    if let Some(e) = extra {
        h.append(e);
    }
    h
}

/// A row of a flyout: its icon, a title and what's under it.
fn row(icon: &'static str, title: &str, sub: &str, on: bool) -> gtk::Box {
    let r = gtk::Box::builder().spacing(12).css_classes(["wb-row"]).build();
    r.append(&Icon::new(icon, 18));
    let t =
        gtk::Box::builder().orientation(gtk::Orientation::Vertical).valign(gtk::Align::Center).hexpand(true).build();
    t.append(&label(title, &[]));
    if !sub.is_empty() {
        t.append(&label(sub, &["wb-small-t"]));
    }
    r.append(&t);
    set_class(&r, "wb-on-row", on);
    r
}

fn quiet(icon: &'static str, text: &str) -> gtk::Button {
    let r = gtk::Box::builder().spacing(6).build();
    r.append(&Icon::new(icon, 14));
    r.append(&gtk::Label::new(Some(text)));
    gtk::Button::builder().child(&r).css_classes(["wb-quiet"]).build()
}

/// The first of the month's weekday (Monday 0) and how many days it has.
fn month_of(n: &glib::DateTime) -> (u32, u32) {
    let (y, m) = (n.year(), n.month());
    let first = glib::DateTime::from_local(y, m, 1, 0, 0, 0.0).map(|d| d.day_of_week() as u32 - 1).unwrap_or(0);
    let next = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let days = glib::DateTime::from_local(next.0, next.1, 1, 0, 0, 0.0)
        .ok()
        .and_then(|d| d.add_days(-1).ok())
        .map(|d| d.day_of_month() as u32)
        .unwrap_or(30);
    (first, days)
}

/// A month's cells, Monday first: blanks (0) before the 1st, then each day.
pub fn cells(lead: u32, days: u32) -> Vec<u32> {
    std::iter::repeat_n(0, lead as usize).chain(1..=days).collect()
}

/// A size, as the spike says it ("12 KB", "3.4 MB", "1.20 GB").
pub fn bytes(n: u64) -> String {
    const K: f64 = 1024.0;
    let f = n as f64;
    if f < K {
        format!("{n} B")
    } else if f < K * K {
        format!("{:.0} KB", f / K)
    } else if f < K * K * K {
        if f < 10.0 * K * K { format!("{:.1} MB", f / K / K) } else { format!("{:.0} MB", f / K / K) }
    } else {
        format!("{:.2} GB", f / K / K / K)
    }
}

/// A ring that fills as something goes (`ui/Ring.svelte`).
pub struct Ring {
    pub area: gtk::DrawingArea,
    value: Rc<Cell<f64>>,
}

impl Ring {
    pub fn new(size: i32) -> Self {
        let area = gtk::DrawingArea::builder().content_width(size).content_height(size).build();
        let value = Rc::new(Cell::new(0.0_f64));
        let v = value.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
            let r = cx.min(cy) - 2.0;
            cr.set_line_width(2.5);
            cr.set_source_rgba(240.0 / 255.0, 234.0 / 255.0, 250.0 / 255.0, 0.18);
            cr.arc(cx, cy, r, 0.0, std::f64::consts::TAU);
            let _ = cr.stroke();
            let p = v.get().clamp(0.0, 1.0);
            if p > 0.0 {
                cr.set_source_rgb(198.0 / 255.0, 1.0, 31.0 / 255.0);
                cr.set_line_cap(gtk::cairo::LineCap::Round);
                let start = -std::f64::consts::FRAC_PI_2;
                cr.arc(cx, cy, r, start, start + p * std::f64::consts::TAU);
                let _ = cr.stroke();
            }
        });
        Self { area, value }
    }

    pub fn set(&self, p: f64) {
        if (self.value.replace(p) - p).abs() > f64::EPSILON {
            self.area.queue_draw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_month_starts_on_its_weekday() {
        // November 2026 starts on a Sunday: six blanks, then 1 to 30.
        let c = cells(6, 30);
        assert_eq!(c.len(), 36);
        assert_eq!(&c[..7], &[0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(c.last(), Some(&30));
        assert_eq!(cells(0, 28)[0], 1);
    }

    #[test]
    fn the_tailscale_tile_says_how_many_machines_or_where_it_is() {
        let mut t = Tailnet { state: TailnetState::Running, ..Tailnet::default() };
        assert_eq!(tailscale_sub(Some(&t), 1), "1 machine");
        assert_eq!(tailscale_sub(Some(&t), 2), "2 machines");
        t.state = TailnetState::NeedsLogin;
        assert_eq!(tailscale_sub(Some(&t), 2), "Not signed in");
        assert_eq!(tailscale_sub(None, 0), "Not answering");
        assert_eq!(state_word(TailnetState::LoggingIn), "Waiting for you to sign in");
    }

    #[test]
    fn the_updates_tile_says_whether_to_restart() {
        let mut u: wad_proto::Updates = serde_json::from_value(serde_json::json!({
            "online": true, "checking": true, "booted": {"version": "44.20261104.0", "image": "x"}
        }))
        .unwrap();
        assert_eq!(updates_sub(Some(&u)), "Checking…");
        u.staged = Some(u.booted.clone());
        assert_eq!(updates_sub(Some(&u)), "Restart to update");
        assert_eq!(updates_sub(None), "Up to date");
    }

    #[test]
    fn a_held_sign_in_stage_offers_the_browser() {
        use wad_model::{Job, JobStage, PartState};
        let stage = |id: &str, label: String, held: bool| JobStage {
            id: id.into(),
            label,
            state: PartState::Working,
            bytes: 0,
            done: 0,
            lines: vec![],
            held,
            error: None,
        };
        let mut j: Job = serde_json::from_value(serde_json::json!({
            "id": "j1", "kind": "github", "status": "running", "title": "Signing in to WadSpaces",
            "progress": 0.3, "cursor": 1, "startedAt": 1, "source": "machine", "visible": true
        }))
        .unwrap();
        j.stages = vec![
            stage("code", "Asking GitHub for a code".into(), false),
            stage("signin", SignInProvider::Github.held_label(), true),
        ];
        assert_eq!(waiting_sign_in(&j), Some(SignInProvider::Github));
        // Not held (yet, or any more), or the job's over: nothing to show.
        j.stages[1].held = false;
        assert_eq!(waiting_sign_in(&j), None);
        j.stages[1].held = true;
        j.status = JobStatus::Done;
        assert_eq!(waiting_sign_in(&j), None);
        // A Tailnet job's own words.
        j.status = JobStatus::Running;
        j.stages[1].label = SignInProvider::Tailscale.held_label();
        assert_eq!(waiting_sign_in(&j), Some(SignInProvider::Tailscale));
    }

    #[test]
    fn sizes() {
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(12 * 1024), "12 KB");
        assert_eq!(bytes(3_565_158), "3.4 MB");
        assert_eq!(bytes(52_428_800), "50 MB");
        assert_eq!(bytes(1_288_490_189), "1.20 GB");
    }
}
