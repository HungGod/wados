//! What the pages say, from what they know.

use std::cmp::Ordering;

use wad_desk::pam::Refused;
use wad_model::{Built, Job, JobStatus};
use wad_proto::bluetooth::{BtAsk, BtDevice, BtKind, BtPrompt};
use wad_proto::network::{Network, WifiNetwork};
use wad_proto::updates::{Updates, Version};

/// A PIN's fewest digits (the image's pwquality has the same).
pub const PIN_LEN: usize = 6;

pub fn signal_icon(s: u8) -> &'static str {
    match s {
        67.. => "wifi",
        34..=66 => "wifi-high",
        _ => "wifi-low",
    }
}

/// Wi-Fi's own few words: the network it's on, or why there's none.
pub fn wifi(n: Option<&Network>) -> String {
    match n {
        None => String::new(),
        Some(n) if n.airplane => "Off in airplane mode".into(),
        Some(n) if !n.wifi_on => "Off".into(),
        Some(n) => n.connected.clone().unwrap_or_else(|| "Not connected".into()),
    }
}

pub fn network(n: &WifiNetwork) -> &'static str {
    match n {
        n if n.active => "Connected",
        n if n.saved => "Saved",
        n if n.secure => "Needs its password",
        _ => "Open: anyone near can see what you send",
    }
}

/// What a join that failed says (401: the password).
pub fn join_failed(status: u16, message: &str) -> String {
    if status == 401 { "That password didn\u{2019}t work".into() } else { message.into() }
}

pub fn kind_icon(k: BtKind) -> &'static str {
    match k {
        BtKind::Headphones => "headphones",
        BtKind::Mouse => "mouse",
        BtKind::Keyboard => "keyboard",
        BtKind::Phone => "smartphone",
        BtKind::Speaker => "speaker",
        BtKind::Controller => "gamepad-2",
        BtKind::Other => "bluetooth",
    }
}

pub fn device(d: &BtDevice) -> String {
    match (d.connected, d.battery) {
        (true, Some(b)) => format!("Connected, battery {b}%"),
        (true, None) => "Connected".into(),
        _ => "Not connected".into(),
    }
}

/// What pairing asks: its title, its words, and the code it shows.
pub fn prompt(p: &BtPrompt) -> (String, String, Option<String>) {
    let n = &p.name;
    match &p.kind {
        BtAsk::Confirm { code } => {
            (format!("Pair with {n}?"), format!("Check that {n} shows this code too."), Some(code.clone()))
        }
        BtAsk::Show { code } => {
            (format!("Pair with {n}"), format!("Type this code on {n}, then press Enter."), Some(code.clone()))
        }
        BtAsk::Enter => {
            (format!("Pair with {n}"), format!("Enter the PIN {n} asks for. Older devices often use 0000."), None)
        }
        BtAsk::Authorize => (format!("Let {n} connect?"), format!("{n} wants to connect to this phone."), None),
    }
}

/// "820 MB", "2.4 GB", as a phone's box counts them.
pub fn size(bytes: u64) -> String {
    let mb = bytes as f64 / 1e6;
    match mb {
        100_000.0.. => format!("{:.0} GB", mb / 1000.0),
        1000.0.. => format!("{:.1} GB", mb / 1000.0),
        _ => format!("{mb:.0} MB"),
    }
}

pub fn built(b: Built) -> &'static str {
    match b {
        Built::Never => "Not built yet",
        Built::Update => "Changes not built yet",
        Built::Built => "Built",
    }
}

/// What a storage of so many bytes was sold as.
pub fn sold(bytes: u64) -> String {
    let gb = bytes as f64 / 1e9;
    let of = [16.0, 32.0, 64.0, 128.0, 256.0, 512.0, 1000.0].into_iter().find(|s| gb <= *s);
    of.map_or_else(|| size(bytes), |s| format!("{s:.0} GB"))
}

/// /proc/meminfo's total, as it was sold.
pub fn memory(meminfo: &str) -> Option<String> {
    let kb: f64 = meminfo.lines().find_map(|l| l.strip_prefix("MemTotal:")?.split_whitespace().next()?.parse().ok())?;
    let gb = kb / 1024.0 / 1024.0;
    let sold = [2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0].into_iter().find(|s| gb <= *s);
    Some(format!("{:.0} GB", sold.unwrap_or(gb)))
}

pub fn os_release(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().trim_matches('"').to_owned()))
}

/// What's wrong with a PIN, before it's tried.
pub fn pin(now: &str, new: &str, again: &str) -> Option<String> {
    if now.is_empty() {
        Some("Your PIN now, first".into())
    } else if new.chars().count() < PIN_LEN {
        Some(format!("A new PIN has {PIN_LEN} digits or more"))
    } else if new == now {
        Some("That\u{2019}s the PIN you have".into())
    } else if new != again {
        Some("The two new ones aren\u{2019}t the same".into())
    } else {
        None
    }
}

pub fn refused(r: &Refused) -> String {
    match r {
        Refused::Wrong => "That isn\u{2019}t your PIN now".into(),
        Refused::Weak(why) => format!("Choose another: {why}"),
        Refused::Failed(why) => format!("It wasn\u{2019}t changed: {why}"),
    }
}

/// How WadOS's own image is.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// It doesn't update itself (started from memory).
    Fixed,
    Current,
    Offline,
    Failed(String),
    Available(Version),
    /// Its own words, and how far (0 to 1).
    Going(&'static str, f64),
    /// For the next start; `back`: it's the one before.
    Ready {
        to: Version,
        back: bool,
    },
}

pub fn live(j: &Job) -> bool {
    matches!(j.status, JobStatus::Queued | JobStatus::Running)
}

pub fn phase(u: &Updates, job: Option<&Job>) -> Phase {
    if let Some(j) = job.filter(|j| live(j)) {
        let what = match j.stages.get(j.cursor).map(|s| s.id.as_str()) {
            Some("check") => "Looking for an update",
            Some("download") => "Downloading",
            _ => "Getting it ready for the next start",
        };
        let p = match u.progress {
            Some(p) if p.total_bytes > 0 => p.done_bytes as f64 / p.total_bytes as f64,
            _ => j.progress,
        };
        return Phase::Going(what, p.clamp(0.0, 1.0));
    }
    if u.checking {
        return Phase::Going("Looking for an update", 0.0);
    }
    if let Some(s) = &u.staged {
        let same = u.rollback.as_ref().is_some_and(|r| r.version == s.version);
        return Phase::Ready { to: s.clone(), back: same || older(&s.version, &u.booted.version) };
    }
    if u.booted.image.is_empty() && u.booted.version.is_empty() {
        Phase::Fixed
    } else if let Some(a) = &u.available {
        Phase::Available(a.clone())
    } else if !u.online {
        Phase::Offline
    } else if let Some(e) = &u.error {
        Phase::Failed(e.clone())
    } else {
        Phase::Current
    }
}

/// `44.20261028.0` is before `44.20261104.0`.
fn older(a: &str, b: &str) -> bool {
    let parts = |s: &str| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a).cmp(&parts(b)) == Ordering::Less
}

/// Updates' few words on the first page.
pub fn update(p: &Phase) -> &'static str {
    match p {
        Phase::Fixed => "",
        Phase::Current => "Up to date",
        Phase::Offline => "No connection",
        Phase::Failed(_) => "The last one didn\u{2019}t work",
        Phase::Available(_) => "There\u{2019}s a newer WadOS",
        Phase::Going(what, _) => what,
        Phase::Ready { .. } => "Ready: restart to finish",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version { version: s.into(), image: "x".into(), digest: None }
    }

    #[test]
    fn a_pin_is_looked_at_before_its_tried() {
        assert_eq!(pin("1234", "135790", "135790"), None);
        for (now, new, again) in [
            ("", "135790", "135790"),
            ("1234", "1357", "1357"),
            ("135790", "135790", "135790"),
            ("1234", "135790", "1"),
        ] {
            assert!(pin(now, new, again).is_some(), "{now} {new} {again}");
        }
    }

    #[test]
    fn it_says_what_the_box_did() {
        assert_eq!(memory("MemTotal:        3767444 kB\nMemFree: 1 kB").as_deref(), Some("4 GB"));
        assert_eq!(sold(62_500_000_000), "64 GB");
        assert_eq!(size(820_000_000), "820 MB");
        assert_eq!(size(2_440_000_000), "2.4 GB");
        assert_eq!(os_release("NAME=\"WadOS\"\nID=wados", "NAME").as_deref(), Some("WadOS"));
    }

    #[test]
    fn an_update_from_nothing_to_ready() {
        let mut u = Updates::default();
        assert_eq!(phase(&u, None), Phase::Fixed);
        u.booted = v("44.20261104.0");
        assert_eq!(phase(&u, None), Phase::Offline);
        u.online = true;
        assert_eq!(phase(&u, None), Phase::Current);
        u.error = Some("no".into());
        assert_eq!(phase(&u, None), Phase::Failed("no".into()));
        u.available = Some(v("44.20261110.0"));
        assert!(matches!(phase(&u, None), Phase::Available(_)));
        u.staged = Some(v("44.20261110.0"));
        assert!(matches!(phase(&u, None), Phase::Ready { back: false, .. }));
        u.staged = Some(v("44.20261028.0"));
        assert!(matches!(phase(&u, None), Phase::Ready { back: true, .. }));
    }
}
