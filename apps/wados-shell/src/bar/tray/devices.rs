//! The tray's Devices flyout: what's plugged in by USB (wadd's `usb`
//! event), and which wadspace uses it. A click on a phone (or anything
//! WadOS doesn't use itself) lists the wadspaces, the open ones first; the
//! one picked has it from then on, until it's taken back.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use wad_gtk::Icon;
use wad_proto::{UsbDevice, UsbKind};

use super::{Tray, head, row};
use crate::bar::ui::{self, label, set_class};

pub const CSS: &str = r#"
.wb-dev-in { padding: 0 0 6px 30px; }
.wb-dev-in .wb-small-t { padding: 4px 12px; }
.wb-dev-h { padding: 10px 12px 2px; font-size: 12px; color: var(--muted); }
"#;

thread_local! {
    /// The device whose wadspaces are listed (kept across redraws).
    static OPEN: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn icon(k: UsbKind) -> &'static str {
    match k {
        UsbKind::Phone => "smartphone",
        UsbKind::Input => "keyboard",
        UsbKind::Storage => "hard-drive",
        UsbKind::Audio => "headphones",
        UsbKind::Camera => "camera",
        UsbKind::Bluetooth => "bluetooth",
        UsbKind::Printer | UsbKind::Other => "usb",
    }
}

/// The line under a device's name. `ws`: the name of the wadspace it's for.
fn says(d: &UsbDevice, ws: Option<&str>) -> String {
    match ws {
        Some(n) if d.given => format!("In {n}"),
        Some(n) => format!("Goes to {n} when that’s open"),
        None if !d.usable => "WadOS uses it".into(),
        None if d.kind == UsbKind::Phone && d.debugging => "USB debugging is on · Pick a wadspace".into(),
        None if d.kind == UsbKind::Phone => "USB debugging is off: adb won’t find it".into(),
        None => "Pick a wadspace to use it in".into(),
    }
}

impl Tray {
    pub(super) fn devices_content(self: &Rc<Self>, col: &gtk::Box) {
        col.append(&head("Devices", None));
        let all = self.shell.store.usb().unwrap_or_default().devices;
        let (mine, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|d| d.usable);
        if mine.is_empty() {
            col.append(&ui::label(
                "No phone or other device to use in a wadspace is plugged in. If yours should be here, unlock it and \
                 try another cable: some only charge.",
                &["wb-p"],
            ));
        }
        for d in &mine {
            self.device(col, d);
        }
        if !others.is_empty() {
            col.append(&label("Used by WadOS", &["wb-dev-h"]));
            for d in &others {
                col.append(&row(icon(d.kind), &d.name, "", false));
            }
        }
    }

    fn device(self: &Rc<Self>, col: &gtk::Box, d: &UsbDevice) {
        let store = &self.shell.store;
        let name = d.ws.as_ref().map(|id| store.wadspace(id).map_or_else(|| id.clone(), |w| w.name));
        let r = row(icon(d.kind), &d.name, &says(d, name.as_deref()), false);
        r.remove_css_class("wb-row");
        let open = OPEN.with(|o| o.borrow().as_deref() == Some(d.key.as_str()));
        r.append(&Icon::new(if open { "chevron-up" } else { "chevron-down" }, 14));
        let b = gtk::Button::builder().child(&r).css_classes(["wb-row"]).build();
        b.set_widget_name(&format!("device-{}", d.key));
        set_class(&b, "wb-on-row", d.given);
        let (w, key) = (Rc::downgrade(self), d.key.clone());
        b.connect_clicked(move |_| {
            OPEN.with(|o| {
                let mut o = o.borrow_mut();
                *o = (o.as_deref() != Some(key.as_str())).then(|| key.clone());
            });
            if let Some(m) = w.upgrade() {
                m.refill_open("devices");
            }
        });
        col.append(&b);
        if !open {
            return;
        }
        let list =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["wb-dev-in"]).spacing(2).build();
        let mut spaces = store.live();
        spaces.sort_by_key(|w| (store.display(&w.id).is_none(), w.name.to_lowercase()));
        if spaces.is_empty() {
            list.append(&label("There’s no wadspace yet.", &["wb-small-t"]));
        }
        for ws in spaces {
            let on = d.ws.as_deref() == Some(ws.id.as_str());
            let r = gtk::Box::builder().spacing(10).build();
            let n = label(&ws.name, &[]);
            n.set_hexpand(true);
            r.append(&n);
            if on {
                r.append(&Icon::new("check", 14));
            } else if store.display(&ws.id).is_some() {
                r.append(&label("Open", &["wb-small-t"]));
            }
            let b = gtk::Button::builder().child(&r).css_classes(["wb-row"]).build();
            b.set_widget_name(&format!("device-to-{}", ws.id));
            self.give(&b, &d.key, (!on).then(|| ws.id.clone()));
            list.append(&b);
        }
        if let Some(n) = &name {
            let b = gtk::Button::builder().label(format!("Take it back from {n}")).css_classes(["wb-ghost"]).build();
            b.set_halign(gtk::Align::Start);
            b.set_widget_name("device-back");
            self.give(&b, &d.key, None);
            list.append(&b);
        }
        col.append(&list);
    }

    /// `b` gives the device to a wadspace, or takes it back (none).
    fn give(self: &Rc<Self>, b: &gtk::Button, key: &str, ws: Option<String>) {
        let (w, key) = (Rc::downgrade(self), key.to_string());
        b.connect_clicked(move |b| {
            b.set_sensitive(false);
            OPEN.with(|o| *o.borrow_mut() = None);
            if let Some(m) = w.upgrade() {
                let (key, ws) = (key.clone(), ws.clone());
                m.radio_call(move |wadd| async move { wadd.usb_use(&key, ws).await });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_says_where_it_is() {
        let mut d = UsbDevice {
            key: "k".into(),
            name: "Pixel 8".into(),
            kind: UsbKind::Phone,
            usable: true,
            debugging: true,
            ws: None,
            given: false,
        };
        assert_eq!(says(&d, None), "USB debugging is on · Pick a wadspace");
        assert_eq!(says(&d, Some("Dev")), "Goes to Dev when that’s open");
        d.given = true;
        assert_eq!(says(&d, Some("Dev")), "In Dev");
        (d.usable, d.kind) = (false, UsbKind::Input);
        assert_eq!(says(&d, None), "WadOS uses it");
    }
}
