//! What's plugged in by USB, and handing it to a wadspace (`/v1/usb`).
//!
//! sysfs says what's there (looked at every [`EVERY`]). A device the person
//! gave to a wadspace is put into its container while it runs: a node for
//! it, which only that wadspace's user may open, mounted at the usual
//! `/dev/bus/usb/<bus>/<device>`, where adb looks. Its unit allows opening
//! such nodes (wad-gen's `device_rules`, [`RULE`]), and it can't make any.
//! Unplugged and plugged in again, a device has another number: it's given
//! again, by its key (its ids and serial number). Taken back, the node goes,
//! and the kernel drops whoever still holds the device.
//!
//! Only what WadOS doesn't use itself: not keyboards, disks, sound, cameras
//! or Bluetooth.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wad_gen::units::{USERNS_BASE, container_name};
use wad_proto::{ApiError, Event, Level, Usb, UsbDevice, UsbKind, UsbUse};

use crate::backend::Backend;
use crate::events::Bus;
use crate::library::Docs;
use crate::runs::Runs;

/// A wadspace's cgroup rule: USB devices' nodes may be opened (189: usb_device).
pub const RULE: &str = "c 189:* rw";
const EVERY: Duration = Duration::from_secs(2);
/// wadd.service's RuntimeDirectory: the nodes, before they're in a wadspace.
const RUN_DIR: &str = "/run/wados/usb";
const SYSFS: &str = "/sys/bus/usb/devices";
const MAJOR: u32 = 189;

/// A device, as sysfs has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plugged {
    pub key: String,
    pub name: String,
    pub kind: UsbKind,
    pub debugging: bool,
    pub bus: u32,
    pub dev: u32,
    /// Its folder in sysfs (`1-4`).
    pub port: String,
}

/// What touches the machine (faked in tests and with the sample).
pub trait Hands: Send + Sync + 'static {
    fn plugged(&self) -> Vec<Plugged>;
    /// Can devices be given here (a machine's wadd, which is root)?
    fn gives(&self) -> bool;
    /// Into the container whose first process is `pid`.
    fn give(&self, pid: u32, d: &Plugged) -> Result<(), String>;
    /// Out of it. `still`: it's plugged in, so whoever holds it is dropped too.
    fn take(&self, pid: u32, bus: u32, dev: u32, still: Option<&str>);
}

// ------------------------------------------------------------ sysfs

fn read(p: PathBuf) -> Option<String> {
    let s = std::fs::read_to_string(p).ok()?;
    let s: String = s.trim().chars().filter(|c| !c.is_control()).collect();
    (!s.is_empty()).then_some(s)
}

/// An interface: its class, subclass and protocol, and its name ("MTP").
struct Interface(u8, u8, u8, String);

fn is_adb(i: &Interface) -> bool {
    (i.0, i.1, i.2) == (0xff, 0x42, 1)
}

/// What it is, from its interfaces (a phone first: it may be several things).
fn kind_of(class: u8, ifs: &[Interface]) -> UsbKind {
    let has = |c: u8| ifs.iter().any(|i| i.0 == c);
    let mtp = ifs.iter().any(|i| i.3.contains("MTP") || (i.0, i.1, i.2) == (6, 1, 1));
    if ifs.iter().any(is_adb) || mtp {
        UsbKind::Phone
    } else if class == 0xe0 || has(0xe0) {
        UsbKind::Bluetooth
    } else if has(0x08) {
        UsbKind::Storage
    } else if has(0x0e) {
        UsbKind::Camera
    } else if has(0x01) {
        UsbKind::Audio
    } else if has(0x07) {
        UsbKind::Printer
    } else if has(0x03) {
        UsbKind::Input
    } else {
        UsbKind::Other
    }
}

fn usable(k: UsbKind) -> bool {
    matches!(k, UsbKind::Phone | UsbKind::Printer | UsbKind::Other)
}

/// The devices in `dir` (sysfs's), hubs left out.
pub fn plugged_in(dir: &Path) -> Vec<Plugged> {
    let names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    let hex = |p: PathBuf| read(p).and_then(|s| u8::from_str_radix(&s, 16).ok());
    let mut out: Vec<Plugged> = vec![];
    for port in names.iter().filter(|n| !n.contains(':')) {
        let d = dir.join(port);
        let class = hex(d.join("bDeviceClass")).unwrap_or(0);
        let num = |f: &str| read(d.join(f)).and_then(|s| s.parse::<u32>().ok());
        let (Some(vendor), Some(product), Some(bus), Some(dev)) =
            (read(d.join("idVendor")), read(d.join("idProduct")), num("busnum"), num("devnum"))
        else {
            continue;
        };
        if class == 9 {
            continue;
        }
        let ifs: Vec<Interface> = names
            .iter()
            .filter(|n| n.strip_prefix(port.as_str()).is_some_and(|r| r.starts_with(':')))
            .map(|n| {
                let i = dir.join(n);
                let of = |f: &str| hex(i.join(f)).unwrap_or(0);
                Interface(
                    of("bInterfaceClass"),
                    of("bInterfaceSubClass"),
                    of("bInterfaceProtocol"),
                    read(i.join("interface")).unwrap_or_default(),
                )
            })
            .collect();
        let kind = kind_of(class, &ifs);
        let maker = read(d.join("manufacturer"));
        let name = match (read(d.join("product")), maker) {
            (Some(p), Some(m)) if !p.to_lowercase().starts_with(&m.to_lowercase()) => format!("{m} {p}"),
            (Some(p), _) => p,
            (None, Some(m)) => m,
            _ if kind == UsbKind::Bluetooth => "Bluetooth".into(),
            _ => "USB device".into(),
        };
        // A serial number tells two of a kind apart; without one, the port does.
        let which = read(d.join("serial")).unwrap_or_else(|| format!("port-{port}"));
        out.push(Plugged {
            key: format!("{vendor}:{product}:{which}"),
            name,
            kind,
            debugging: ifs.iter().any(is_adb),
            bus,
            dev,
            port: port.clone(),
        });
    }
    out.sort_by(|a, b| (!usable(a.kind), &a.name, &a.key).cmp(&(!usable(b.kind), &b.name, &b.key)));
    out
}

// ------------------------------------------------------------ the machine's

pub struct SystemHands {
    /// Root, on a machine: the uid wadspaces' user is (none: can't give).
    pub uid: Option<u32>,
}

fn place(bus: u32, dev: u32) -> PathBuf {
    PathBuf::from(format!("/dev/bus/usb/{bus:03}/{dev:03}"))
}

impl SystemHands {
    fn node(&self, uid: u32, d: &Plugged) -> Result<PathBuf, String> {
        use std::os::unix::fs::PermissionsExt;
        let dir = Path::new(RUN_DIR);
        std::fs::create_dir_all(dir).map_err(|e| format!("{RUN_DIR}: {e}"))?;
        // Its nodes are the wadspaces' user's, who is the machine's: not by this way.
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
        let p = dir.join(format!("{:03}-{:03}", d.bus, d.dev));
        let _ = std::fs::remove_file(&p);
        let of = |what: &str, e: &dyn std::fmt::Display| format!("{what} {}: {e}", p.display());
        let rdev = nix::sys::stat::makedev(MAJOR.into(), ((d.bus - 1) * 128 + d.dev - 1).into());
        nix::sys::stat::mknod(
            &p,
            nix::sys::stat::SFlag::S_IFCHR,
            nix::sys::stat::Mode::from_bits_truncate(0o600),
            rdev,
        )
        .map_err(|e| of("making", &e))?;
        std::os::unix::fs::chown(&p, Some(uid), Some(uid)).map_err(|e| of("owning", &e))?;
        crate::selinux::label(&p, crate::selinux::CONTAINER_FILE).map_err(|e| of("labelling", &e))?;
        Ok(p)
    }
}

impl Hands for SystemHands {
    fn plugged(&self) -> Vec<Plugged> {
        plugged_in(Path::new(SYSFS))
    }

    fn gives(&self) -> bool {
        self.uid.is_some()
    }

    fn give(&self, pid: u32, d: &Plugged) -> Result<(), String> {
        let uid = self.uid.ok_or("only a machine's wadd gives devices")?;
        if d.bus == 0 || d.dev == 0 || d.dev > 128 {
            return Err(format!("no such device: {}/{}", d.bus, d.dev));
        }
        let node = self.node(uid, d)?;
        let to = place(d.bus, d.dev);
        let tree = crate::mounts::device_tree(&node)?;
        crate::mounts::inside(pid, move || {
            // One from before (wadd restarted) goes first.
            let _ = crate::mounts::unmount(&to);
            // Its /dev is its own user namespace's: root's of it makes files there.
            crate::mounts::as_user(USERNS_BASE, || {
                let dir = to.parent().expect("a folder");
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                std::fs::write(&to, b"").map_err(|e| format!("{}: {e}", to.display()))
            })?;
            crate::mounts::place(&tree, &to)
        })
    }

    fn take(&self, pid: u32, bus: u32, dev: u32, still: Option<&str>) {
        let to = place(bus, dev);
        let r = crate::mounts::inside(pid, move || {
            crate::mounts::unmount(&to)?;
            crate::mounts::as_user(USERNS_BASE, || std::fs::remove_file(&to).map_err(|e| e.to_string()))
        });
        if let Err(e) = r {
            tracing::debug!("usb: taking {bus}/{dev} out: {e}");
        }
        let _ = std::fs::remove_file(Path::new(RUN_DIR).join(format!("{bus:03}-{dev:03}")));
        // Whoever has it open keeps it past the node: the kernel lets go of
        // it, and takes it up again.
        if let Some(port) = still {
            let p = Path::new(SYSFS).join(port).join("authorized");
            for v in ["0", "1"] {
                if let Err(e) = std::fs::write(&p, v) {
                    tracing::warn!("usb: {}: {e}", p.display());
                }
            }
        }
    }
}

// ------------------------------------------------------------ who has what

/// A device in a wadspace now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Given {
    ws: String,
    pid: u32,
    bus: u32,
    dev: u32,
}

#[derive(Default)]
struct Inner {
    plugged: Vec<Plugged>,
    /// Looked at once: what's plugged in after that is news.
    looked: bool,
    /// Whose each is, by key (kept in `usb.json`).
    whose: BTreeMap<String, String>,
    given: HashMap<String, Given>,
    /// What went wrong, said once.
    said: HashSet<(String, u32)>,
}

pub struct MachineUsb {
    file: PathBuf,
    hands: Arc<dyn Hands>,
    backend: Arc<dyn Backend>,
    docs: Arc<Docs>,
    runs: Arc<Runs>,
    bus: Bus,
    inner: Mutex<Inner>,
    /// One look (or change) at a time.
    one: tokio::sync::Mutex<()>,
}

impl MachineUsb {
    pub fn new(
        state_dir: &Path,
        hands: Arc<dyn Hands>,
        backend: Arc<dyn Backend>,
        docs: Arc<Docs>,
        runs: Arc<Runs>,
        bus: Bus,
    ) -> Arc<Self> {
        let file = state_dir.join("usb.json");
        let whose = match std::fs::read(&file) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                tracing::warn!("{}: {e}", file.display());
                BTreeMap::new()
            }),
            Err(_) => BTreeMap::new(),
        };
        let inner = Mutex::new(Inner { whose, ..Inner::default() });
        Arc::new(Self { file, hands, backend, docs, runs, bus, inner, one: tokio::sync::Mutex::default() })
    }

    pub fn status(&self) -> Usb {
        let s = self.inner.lock().unwrap();
        let gives = self.hands.gives();
        let devices = s
            .plugged
            .iter()
            .map(|d| UsbDevice {
                key: d.key.clone(),
                name: d.name.clone(),
                kind: d.kind,
                usable: gives && usable(d.kind),
                debugging: d.debugging,
                ws: s.whose.get(&d.key).cloned(),
                given: s.given.contains_key(&d.key),
            })
            .collect();
        Usb { devices }
    }

    /// Gives a device to a wadspace, or takes it back.
    pub async fn assign(&self, req: UsbUse) -> Result<Usb, ApiError> {
        if let Some(ws) = &req.ws
            && !self.docs.live().iter().any(|w| w.id == *ws)
        {
            return Err(ApiError::not_found(format!("no wadspace {ws:?}")));
        }
        {
            let _one = self.one.lock().await;
            let was = self.status();
            let d = was.devices.iter().find(|d| d.key == req.key);
            let d = d.ok_or_else(|| ApiError::not_found("That device isn't plugged in any more"))?;
            if !d.usable && req.ws.is_some() {
                return Err(ApiError::conflict(format!("WadOS uses {} itself", d.name)));
            }
            let whose = {
                let mut s = self.inner.lock().unwrap();
                match &req.ws {
                    Some(ws) => s.whose.insert(req.key.clone(), ws.clone()),
                    None => s.whose.remove(&req.key),
                };
                s.said.clear();
                s.whose.clone()
            };
            let json = serde_json::to_vec_pretty(&whose).expect("a map is JSON");
            crate::store::write_atomic(&self.file, &json).map_err(|e| ApiError::internal(e.to_string()))?;
        }
        self.look().await;
        Ok(self.status())
    }

    /// What's plugged in now, and each where it belongs.
    pub async fn look(&self) {
        let _one = self.one.lock().await;
        let was = self.status();
        let hands = self.hands.clone();
        let Ok(plugged) = tokio::task::spawn_blocking(move || hands.plugged()).await else { return };
        let (new, first) = {
            let mut s = self.inner.lock().unwrap();
            let had: HashSet<&String> = s.plugged.iter().map(|d| &d.key).collect();
            let new: Vec<Plugged> = plugged.iter().filter(|d| !had.contains(&d.key)).cloned().collect();
            s.plugged = plugged.clone();
            (new, !std::mem::replace(&mut s.looked, true))
        };
        if self.hands.gives() {
            self.settle(&plugged).await;
        }
        let now = self.status();
        if now != was || first {
            self.bus.publish(Event::Usb(Box::new(now.clone())));
        }
        if !first {
            for d in new {
                self.say(&now, &d.key);
            }
        }
    }

    async fn settle(&self, plugged: &[Plugged]) {
        // The wadspaces on the screen, with their containers' first processes.
        let (whose, given) = {
            let s = self.inner.lock().unwrap();
            (s.whose.clone(), s.given.clone())
        };
        let mut pids: HashMap<String, u32> = HashMap::new();
        if !given.is_empty() || plugged.iter().any(|d| whose.contains_key(&d.key)) {
            for (id, _) in self.runs.on_screen() {
                if let Ok(Some(pid)) = self.backend.container_pid(&container_name(&id)).await {
                    pids.insert(id, pid);
                }
            }
        }
        let want: HashMap<&str, (Given, &Plugged)> = plugged
            .iter()
            .filter(|d| usable(d.kind))
            .filter_map(|d| {
                let ws = whose.get(&d.key)?;
                let pid = *pids.get(ws)?;
                Some((d.key.as_str(), (Given { ws: ws.clone(), pid, bus: d.bus, dev: d.dev }, d)))
            })
            .collect();
        for (key, g) in &given {
            if want.get(key.as_str()).is_some_and(|(w, _)| w == g) {
                continue;
            }
            // Its container still runs: out of it. (Gone, it went with it.)
            if pids.get(&g.ws) == Some(&g.pid) {
                let still = plugged.iter().find(|d| d.key == *key && (d.bus, d.dev) == (g.bus, g.dev));
                let (hands, g, port) = (self.hands.clone(), g.clone(), still.map(|d| d.port.clone()));
                let _ = tokio::task::spawn_blocking(move || hands.take(g.pid, g.bus, g.dev, port.as_deref())).await;
            }
            self.inner.lock().unwrap().given.remove(key);
        }
        for (key, (g, d)) in want {
            if self.inner.lock().unwrap().given.get(key) == Some(&g) {
                continue;
            }
            let (hands, d2, pid) = (self.hands.clone(), d.clone(), g.pid);
            let r = tokio::task::spawn_blocking(move || hands.give(pid, &d2)).await;
            let mut s = self.inner.lock().unwrap();
            match r.unwrap_or_else(|e| Err(e.to_string())) {
                Ok(()) => {
                    tracing::info!("usb: {} is in {}", d.name, g.ws);
                    s.given.insert(key.to_string(), g);
                }
                // Tried again at the next look; said once.
                Err(e) => {
                    if s.said.insert((key.to_string(), pid)) {
                        tracing::warn!("usb: {} isn't in {}: {e}", d.name, g.ws);
                    }
                }
            }
        }
    }

    /// Plugged in just now: the person hears of it, if a wadspace can have it.
    fn say(&self, now: &Usb, key: &str) {
        let Some(d) = now.devices.iter().find(|d| d.key == key && d.usable) else { return };
        let name = d.ws.as_ref().and_then(|ws| self.docs.wadspace(ws)).map(|w| w.name);
        let body = match (&name, d.given) {
            (Some(n), true) => format!("It’s in {n}."),
            (Some(n), false) => format!("It goes to {n} when that’s open."),
            (None, _) => "To use it in a wadspace, pick one under Devices, at the top right.".into(),
        };
        self.bus.publish(Event::Notice {
            level: Level::Info,
            title: format!("{} is plugged in", d.name),
            undo: None,
            body: Some(body),
            icon: Some(if d.kind == UsbKind::Phone { "smartphone" } else { "usb" }.into()),
            action: None,
            toast: true,
        });
    }

    pub async fn run(self: Arc<Self>) {
        loop {
            self.look().await;
            tokio::time::sleep(EVERY).await;
        }
    }
}

// ------------------------------------------------------------ the sample's

/// Made-up devices: the sample's, and the tests' (plugged in and out there).
#[derive(Default)]
pub struct FakeUsb {
    pub plugged: Mutex<Vec<Plugged>>,
    /// Where each is: (pid, bus, device).
    pub inside: Mutex<HashSet<(u32, u32, u32)>>,
}

impl FakeUsb {
    pub fn sample() -> Self {
        let d = |key: &str, name: &str, kind, debugging, dev| Plugged {
            key: key.into(),
            name: name.into(),
            kind,
            debugging,
            bus: 1,
            dev,
            port: format!("1-{dev}"),
        };
        Self {
            plugged: Mutex::new(vec![
                d("18d1:4ee7:PX8", "Google Pixel 8", UsbKind::Phone, true, 5),
                d("0951:16e6:port-1-1", "HyperX Alloy Origins Core", UsbKind::Input, false, 2),
                d("0781:5583:SD1", "SanDisk Ultra Fit", UsbKind::Storage, false, 3),
            ]),
            inside: Mutex::default(),
        }
    }
}

impl Hands for FakeUsb {
    fn plugged(&self) -> Vec<Plugged> {
        self.plugged.lock().unwrap().clone()
    }
    fn gives(&self) -> bool {
        true
    }
    fn give(&self, pid: u32, d: &Plugged) -> Result<(), String> {
        self.inside.lock().unwrap().insert((pid, d.bus, d.dev));
        Ok(())
    }
    fn take(&self, pid: u32, bus: u32, dev: u32, _: Option<&str>) {
        self.inside.lock().unwrap().remove(&(pid, bus, dev));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(dir: &Path, port: &str, files: &[(&str, &str)], ifs: &[[&str; 4]]) {
        let d = dir.join(port);
        std::fs::create_dir_all(&d).unwrap();
        for (f, v) in files {
            std::fs::write(d.join(f), format!("{v}\n")).unwrap();
        }
        for (n, i) in ifs.iter().enumerate() {
            let d = dir.join(format!("{port}:1.{n}"));
            std::fs::create_dir_all(&d).unwrap();
            let names = ["bInterfaceClass", "bInterfaceSubClass", "bInterfaceProtocol", "interface"];
            for (f, v) in names.iter().zip(i) {
                std::fs::write(d.join(f), format!("{v}\n")).unwrap();
            }
        }
    }

    #[test]
    fn reads_what_is_plugged_in() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path();
        let ids = |v, i, n| [("idVendor", v), ("idProduct", i), ("busnum", "1"), ("devnum", n), ("bDeviceClass", "00")];
        device(
            p,
            "usb1",
            &[("bDeviceClass", "09"), ("idVendor", "1d6b"), ("idProduct", "0002"), ("busnum", "1"), ("devnum", "1")],
            &[],
        );
        device(
            p,
            "1-1",
            &[&ids("1532", "0099", "9")[..], &[("manufacturer", "Razer"), ("product", "Razer Basilisk V3")]].concat(),
            &[["03", "01", "02", ""]],
        );
        device(
            p,
            "1-4",
            &[&ids("18d1", "4ee7", "12")[..], &[("manufacturer", "Google"), ("product", "Pixel 8"), ("serial", "ABC")]]
                .concat(),
            &[["ff", "ff", "00", "MTP"], ["ff", "42", "01", "ADB Interface"]],
        );
        // A port whose number starts with another's: its interfaces are its own.
        device(p, "1-14", &ids("8087", "0aa7", "7"), &[["e0", "01", "01", ""]]);
        let all = plugged_in(p);
        let said: Vec<_> = all.iter().map(|d| (d.name.as_str(), d.kind, d.debugging, d.dev)).collect();
        assert_eq!(
            said,
            [
                ("Google Pixel 8", UsbKind::Phone, true, 12),
                ("Bluetooth", UsbKind::Bluetooth, false, 7),
                ("Razer Basilisk V3", UsbKind::Input, false, 9),
            ]
        );
        assert_eq!(all[0].key, "18d1:4ee7:ABC");
        assert_eq!(all[2].key, "1532:0099:port-1-1");
    }

    /// A phone only charging still says what it is by its maker's MTP.
    #[test]
    fn a_phone_without_debugging_is_still_a_phone() {
        let i = |c, s, p, n: &str| Interface(c, s, p, n.into());
        assert_eq!(kind_of(0, &[i(6, 1, 1, "MTP")]), UsbKind::Phone);
        assert_eq!(kind_of(0, &[i(8, 6, 0x50, "")]), UsbKind::Storage);
        assert_eq!(kind_of(0, &[i(1, 1, 0, ""), i(3, 0, 0, "")]), UsbKind::Audio);
        assert_eq!(kind_of(0xff, &[i(0xff, 0, 0, "")]), UsbKind::Other);
        assert!(!usable(UsbKind::Input) && !usable(UsbKind::Storage) && usable(UsbKind::Phone));
    }
}
