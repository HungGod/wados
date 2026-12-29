//! Wi-Fi and Bluetooth: what's near, joining it, and what pairing asks.

use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use wad_pages::parts::{End, button, col, icon, item, label, words as say};
use wad_proto::bluetooth::BtAsk;
use wad_proto::{BtAnswer, BtDevice, BtPrompt, Network, WifiNetwork};

use crate::ui::{Page, Ui};
use crate::words;

/// Looked for again this often, while its page is up.
const AGAIN: Duration = Duration::from_secs(12);

impl Ui {
    /// The networks and devices near, for as long as their page is up.
    pub fn look_again(self: &Rc<Self>, p: Page) {
        if let Some(id) = self.look.take() {
            id.remove();
        }
        self.find(p);
        if matches!(p, Page::Wifi | Page::Bluetooth) {
            let me = Rc::downgrade(self);
            let id = glib::timeout_add_local(AGAIN, move || {
                if let Some(me) = me.upgrade()
                    && me.f.window.is_active()
                {
                    me.find(me.at());
                }
                glib::ControlFlow::Continue
            });
            self.look.replace(Some(id));
        }
    }

    fn find(self: &Rc<Self>, p: Page) {
        if p == Page::Wifi && self.state.borrow().net.as_ref().is_none_or(|n| n.wifi_on) {
            self.ask(
                "look",
                |w| async move { w.network().await },
                |me, r| {
                    if let Ok(n) = r {
                        me.state.borrow_mut().net = Some(n);
                    }
                },
            );
        }
        // Looked for only while the page is there: it's what makes the phone seen, too.
        let on = p == Page::Bluetooth;
        let (is_on, scanning) = self.state.borrow().bt.as_ref().map_or((false, false), |b| (b.on, b.scanning));
        if is_on && on != scanning {
            self.ask(
                "scan",
                move |w| async move { w.bt_scan(on).await },
                |me, r| {
                    if let Ok(b) = r {
                        me.state.borrow_mut().bt = Some(b);
                    }
                },
            );
        }
    }

    // ------------------------------------------------------------ Wi-Fi

    pub fn set_wifi(self: &Rc<Self>, on: bool) {
        if let Some(n) = &mut self.state.borrow_mut().net {
            n.wifi_on = on;
        }
        self.ask(
            "wifi",
            move |w| async move { w.set_wifi(on).await },
            |me, r| {
                me.keep(r, |s, n| s.net = Some(n));
                me.find(me.at());
            },
        );
    }

    pub fn set_airplane(self: &Rc<Self>, on: bool) {
        if let Some(n) = &mut self.state.borrow_mut().net {
            n.airplane = on;
        }
        self.ask("plane", move |w| async move { w.set_airplane(on).await }, |me, r| me.keep(r, |s, n| s.net = Some(n)));
    }

    pub fn draw_wifi(self: &Rc<Self>) {
        let s = self.state.borrow();
        let Some(n) = &s.net else { return self.nothing("wifi-off", "Waiting for WadOS") };
        let on = n.wifi_on;
        self.lines(vec![self.turn(None, "Use Wi-Fi", "", on, move |me| me.set_wifi(!on))]);
        if !on {
            return self.nothing("wifi-off", &format!("Wi-Fi is {}", words::wifi(Some(n)).to_lowercase()));
        }
        if n.portal {
            self.note("This network wants you to sign in on a page of its own first: open the browser in a wadspace.");
        }
        let (near, away): (Vec<_>, Vec<_>) = n.networks.iter().partition(|w| w.signal > 0 || w.active);
        self.section("Near you");
        if near.is_empty() {
            self.note(if self.is_busy("look") { "Looking" } else { "None found" });
        } else {
            self.lines(near.into_iter().map(|w| self.network(w)).collect());
        }
        let away: Vec<_> = away.into_iter().filter(|w| w.saved).map(|w| self.network(w)).collect();
        if !away.is_empty() {
            self.section("Saved");
            self.lines(away);
        }
    }

    fn network(self: &Rc<Self>, w: &WifiNetwork) -> gtk::Widget {
        let going = self.is_busy(&format!("join:{}", w.ssid));
        let under = match w {
            _ if going => "Connecting",
            w if w.signal == 0 && !w.active => "Not near",
            w => words::network(w),
        };
        let end = if w.active { End::Check } else { End::Nothing };
        let net = w.clone();
        let f = self.act(move |me| match &net {
            n if n.active || n.saved => me.about_network(n),
            n if n.secure => me.password(n),
            n => me.join(&n.ssid, None, None),
        });
        item(Some(icon(words::signal_icon(w.signal))), &w.ssid, under, end, w.active, f).upcast()
    }

    /// One that's known: joined, left or forgotten.
    fn about_network(self: &Rc<Self>, w: &WifiNetwork) {
        let b = col(12, "");
        let address = self.state.borrow().net.as_ref().and_then(|n: &Network| n.ip.clone());
        let mut about = vec![words::network(w).to_owned()];
        about.extend(w.security.clone());
        if w.active {
            about.extend(address.map(|a| format!("This phone is {a} on it")));
        }
        b.append(&say(&about.join("\n")));
        let ssid = w.ssid.clone();
        if w.active {
            b.append(&button(
                "Disconnect",
                "",
                self.act(|me| {
                    me.f.close_sheet();
                    me.ask(
                        "leave",
                        |w| async move { w.wifi_disconnect().await },
                        |me, r| me.keep(r, |s, n| s.net = Some(n)),
                    );
                }),
            ));
        } else if w.signal > 0 {
            let ssid = ssid.clone();
            b.append(&button(
                "Connect",
                "go",
                self.act(move |me| {
                    me.f.close_sheet();
                    me.join(&ssid, None, None);
                }),
            ));
        }
        if w.saved {
            b.append(&button(
                "Forget it",
                "bad",
                self.act(move |me| {
                    me.f.close_sheet();
                    let ssid = ssid.clone();
                    me.ask(
                        "forget",
                        move |w| async move { w.wifi_forget(&ssid).await },
                        |me, r| me.keep(r, |s, n| s.net = Some(n)),
                    );
                }),
            ));
        }
        self.f.show_sheet(&w.ssid, &b);
    }

    fn password(self: &Rc<Self>, w: &WifiNetwork) {
        let b = col(12, "");
        let e = gtk::Entry::builder().css_classes(["field"]).visibility(false).max_length(63).build();
        e.set_input_purpose(gtk::InputPurpose::Password);
        e.update_property(&[gtk::accessible::Property::Label("Password")]);
        b.append(&e);
        let wrong = label("", "wrong");
        wrong.set_wrap(true);
        wrong.set_visible(false);
        b.append(&wrong);
        b.append(&show_it(&[&e]));
        let (field, ssid) = (e.clone(), w.ssid.clone());
        let go = button(
            "Connect",
            "go",
            self.act(move |me| {
                let p = field.text().to_string();
                wrong.set_visible(p.chars().count() < 8);
                wrong.set_label("Wi-Fi passwords have 8 characters or more");
                if p.chars().count() >= 8 {
                    me.join(&ssid, Some(p), Some(wrong.clone()));
                }
            }),
        );
        let g = go.clone();
        e.connect_activate(move |_| g.emit_clicked());
        b.append(&go);
        self.f.show_sheet(&w.ssid, &b);
        e.grab_focus();
    }

    /// Joins one; what goes wrong is said at `wrong`, where a password was asked for.
    fn join(self: &Rc<Self>, ssid: &str, password: Option<String>, wrong: Option<gtk::Label>) {
        let id = ssid.to_owned();
        if let Some(l) = &wrong {
            l.set_label("Connecting");
            l.set_visible(true);
        }
        self.ask(
            &format!("join:{ssid}"),
            move |w| async move { w.wifi_connect(&id, password.as_deref()).await },
            move |me, r| {
                // The sheet may have been put away since.
                let wrong = wrong.filter(|l| l.is_mapped());
                match (r, wrong) {
                    (Ok(n), l) => {
                        me.state.borrow_mut().net = Some(n);
                        if l.is_some() {
                            me.f.close_sheet();
                        }
                    }
                    (Err(e), Some(l)) => l.set_label(&words::join_failed(e.status, &e.message)),
                    (Err(e), None) => me.f.say(&words::join_failed(e.status, &e.message), None),
                }
            },
        );
    }

    // ------------------------------------------------------------ Bluetooth

    pub fn set_bluetooth(self: &Rc<Self>, on: bool) {
        if let Some(b) = &mut self.state.borrow_mut().bt {
            b.on = on;
        }
        self.ask(
            "bluetooth",
            move |w| async move { w.set_bluetooth(on).await },
            |me, r| {
                me.keep(r, |s, b| s.bt = Some(b));
                me.find(me.at());
            },
        );
    }

    pub fn draw_bluetooth(self: &Rc<Self>) {
        let s = self.state.borrow();
        let Some(b) = &s.bt else { return self.nothing("bluetooth", "Waiting for WadOS") };
        let on = b.on;
        self.lines(vec![self.turn(None, "Use Bluetooth", "", on, move |me| me.set_bluetooth(!on))]);
        if !on {
            return self.nothing("bluetooth", "Bluetooth is off");
        }
        let (mine, near): (Vec<_>, Vec<_>) = b.devices.iter().partition(|d| d.paired);
        if !mine.is_empty() {
            self.section("Yours");
            self.lines(mine.into_iter().map(|d| self.device(d)).collect());
        }
        self.section("Near you");
        if near.is_empty() {
            self.note("Put a device in pairing mode, and it shows here.");
        } else {
            self.lines(near.into_iter().map(|d| self.device(d)).collect());
        }
        if !b.discoverable_name.is_empty() {
            self.note(&format!("While this page is open, others see this phone as {}.", b.discoverable_name));
        }
    }

    fn device(self: &Rc<Self>, d: &BtDevice) -> gtk::Widget {
        let going = self.is_busy(&format!("bt:{}", d.address));
        let under = match d {
            d if going && !d.paired => "Pairing".into(),
            _ if going => "Just a moment".into(),
            d if !d.paired => "Tap to pair".into(),
            d => words::device(d),
        };
        let end = if d.connected { End::Check } else { End::Nothing };
        let dev = d.clone();
        let f = self.act(move |me| if dev.paired { me.about_device(&dev) } else { me.to_device(&dev, Do::Pair) });
        item(Some(icon(words::kind_icon(d.kind))), &d.name, &under, end, d.connected, f).upcast()
    }

    fn about_device(self: &Rc<Self>, d: &BtDevice) {
        let b = col(12, "");
        b.append(&say(&words::device(d)));
        let line = |name: &str, class: &str, what: Do| {
            let d = d.clone();
            button(
                name,
                class,
                self.act(move |me| {
                    me.f.close_sheet();
                    me.to_device(&d, what);
                }),
            )
        };
        b.append(&if d.connected { line("Disconnect", "", Do::Leave) } else { line("Connect", "go", Do::Connect) });
        b.append(&line("Forget it", "bad", Do::Forget));
        self.f.show_sheet(&d.name, &b);
    }

    fn to_device(self: &Rc<Self>, d: &BtDevice, what: Do) {
        let a = d.address.clone();
        self.ask(
            &format!("bt:{a}"),
            move |w| async move {
                match what {
                    Do::Pair => w.bt_pair(&a).await,
                    Do::Connect => w.bt_connect(&a).await,
                    Do::Leave => w.bt_disconnect(&a).await,
                    Do::Forget => w.bt_forget(&a).await,
                }
            },
            |me, r| me.keep(r, |s, b| s.bt = Some(b)),
        );
    }

    /// What pairing asks. Put away, it's a no.
    pub fn ask_pair(self: &Rc<Self>, p: &BtPrompt) {
        if self.asked.borrow().as_ref() == Some(&p.id) {
            return;
        }
        // Another's question goes, unanswered.
        if self.asked.take().is_some() {
            self.f.answered();
        }
        let (title, text, code) = words::prompt(p);
        let b = col(12, "");
        b.append(&say(&text));
        if let Some(c) = code {
            let l = label(&c, "code");
            l.set_xalign(0.5);
            b.append(&l);
        }
        let pin = matches!(p.kind, BtAsk::Enter).then(|| {
            let e = gtk::Entry::builder().css_classes(["field"]).max_length(16).build();
            e.set_input_purpose(gtk::InputPurpose::Pin);
            e.update_property(&[gtk::accessible::Property::Label("PIN")]);
            b.append(&e);
            e
        });
        let yes = match p.kind {
            BtAsk::Confirm { .. } | BtAsk::Enter => Some("Pair"),
            BtAsk::Authorize => Some("Allow"),
            BtAsk::Show { .. } => None,
        };
        if let Some(y) = yes {
            let (id, field) = (p.id.clone(), pin.clone());
            b.append(&button(
                y,
                "go",
                self.act(move |me| {
                    let pin = field.as_ref().map(|e| e.text().trim().to_owned());
                    if pin.as_ref().is_some_and(String::is_empty) {
                        return;
                    }
                    me.asked.take();
                    me.f.answered();
                    me.answer(&id, BtAnswer { accept: true, pin });
                }),
            ));
        }
        b.append(&button("Cancel", "", self.act(|me| me.f.close_sheet())));
        self.f.show_sheet(&title, &b);
        self.asked.replace(Some(p.id.clone()));
        let (me, id) = (Rc::downgrade(self), p.id.clone());
        self.f.when_shut(move || {
            if let Some(me) = me.upgrade() {
                me.asked.take();
                me.answer(&id, BtAnswer { accept: false, pin: None });
            }
        });
        if let Some(e) = pin {
            e.grab_focus();
        }
    }

    fn answer(self: &Rc<Self>, id: &str, a: BtAnswer) {
        let id = id.to_owned();
        self.ask(
            "answer",
            move |w| async move { w.bt_answer(&id, &a).await },
            // Gone already (it timed out): there's nothing to say.
            |me, r| {
                if !matches!(&r, Err(e) if e.status == 404) {
                    me.keep(r, |s, b| s.bt = Some(b));
                }
            },
        );
    }
}

#[derive(Clone, Copy)]
enum Do {
    Pair,
    Connect,
    Leave,
    Forget,
}

/// "Show it": what's written in these, seen or not.
pub fn show_it(fields: &[&gtk::Entry]) -> gtk::CheckButton {
    let c = gtk::CheckButton::builder().label("Show it").focus_on_click(false).css_classes(["show"]).build();
    let fields: Vec<_> = fields.iter().map(|e| (*e).clone()).collect();
    c.connect_toggled(move |c| fields.iter().for_each(|e| e.set_visibility(c.is_active())));
    c
}
