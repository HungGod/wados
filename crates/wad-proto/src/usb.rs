//! What's plugged in by USB, and which wadspace uses it.
//!
//! | Route | What |
//! |---|---|
//! | `GET /v1/usb` | [`Usb`] (also the `usb` event) |
//! | `POST /v1/usb/use` | gives a device to a wadspace, or takes it back ([`UsbUse`]) |
//!
//! One wadspace has a device at a time. It's remembered: the device goes to
//! it again when it's plugged in, and when that wadspace opens on the screen.

use serde::{Deserialize, Serialize};

/// `GET /v1/usb` (the `usb` event).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usb {
    #[serde(default)]
    pub devices: Vec<UsbDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbDevice {
    /// What the routes know it by: its ids and serial number, or its port.
    pub key: String,
    pub name: String,
    pub kind: UsbKind,
    /// A wadspace can have it (WadOS itself uses the others: a keyboard, a disk).
    pub usable: bool,
    /// A phone's USB debugging is on: adb finds it.
    #[serde(default)]
    pub debugging: bool,
    /// The wadspace it's for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ws: Option<String>,
    /// It's in it now (that wadspace is open).
    #[serde(default)]
    pub given: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UsbKind {
    Phone,
    Input,
    Storage,
    Audio,
    Camera,
    Printer,
    Bluetooth,
    Other,
}

/// `POST /v1/usb/use`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbUse {
    pub key: String,
    /// The wadspace; none: it's taken back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ws: Option<String>,
}
