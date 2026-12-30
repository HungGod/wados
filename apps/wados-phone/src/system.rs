//! The phone itself: its battery, its screen's light, its flashlight, how loud
//! it is, its screen on or off, and turning it off.
//!
//! What's read is from /sys (`WADOS_SYS` is another folder like /sys/class, for
//! tests); what's changed goes through logind, which lets the person at the
//! phone do it. `WADOS_LOGIND_DRY_RUN=1`: only said, never done.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc;

use gtk::prelude::*;
use gtk::{gio, glib};
use wad_desk::outputs::Outputs;
use wad_desk::sound;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u32,
    pub charging: bool,
}

impl Battery {
    pub fn icon(self) -> &'static str {
        match self {
            Self { charging: true, .. } => "battery-charging",
            Self { percent: 0..=15, .. } => "battery-low",
            _ => "battery",
        }
    }
}

/// Something with a brightness: the screen's light, or a lamp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Light {
    pub name: String,
    pub now: u32,
    pub max: u32,
}

impl Light {
    /// From 0 to 1, as the slider shows it: the eye sees the dark end finer than the light one.
    pub fn level(&self) -> f64 {
        (f64::from(self.now) / f64::from(self.max.max(1))).clamp(0.0, 1.0).sqrt()
    }

    /// The brightness for a place on the slider, never so dark that nothing's seen.
    pub fn at(&self, level: f64) -> u32 {
        let least = (self.max / 100).max(1);
        ((level.clamp(0.0, 1.0).powi(2) * f64::from(self.max)).round() as u32).clamp(least, self.max.max(least))
    }
}

fn read(p: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(p.join(name)).ok().map(|s| s.trim().to_owned())
}

fn number(p: &Path, name: &str) -> Option<u32> {
    read(p, name)?.parse().ok()
}

/// The folders in one, by name.
fn all(dir: &Path) -> Vec<PathBuf> {
    let mut l: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    l.sort();
    l
}

fn battery_in(sys: &Path) -> Option<Battery> {
    let l = all(&sys.join("power_supply"));
    // Not a mouse's or a pen's.
    let b = l
        .iter()
        .find(|p| read(p, "type").as_deref() == Some("Battery") && read(p, "scope").as_deref() != Some("Device"))?;
    let status = read(b, "status").unwrap_or_default();
    Some(Battery { percent: number(b, "capacity")?.min(100), charging: status == "Charging" || status == "Full" })
}

fn light(p: &Path) -> Option<Light> {
    let name = p.file_name()?.to_string_lossy().into_owned();
    Some(Light { name, now: number(p, "brightness")?, max: number(p, "max_brightness").filter(|m| *m > 0)? })
}

fn screen_in(sys: &Path) -> Option<Light> {
    all(&sys.join("backlight")).iter().find_map(|p| light(p))
}

/// The camera's flash, as a lamp.
fn torch_in(sys: &Path) -> Option<Light> {
    let l = all(&sys.join("leds"));
    let lamp = |p: &&PathBuf| {
        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        n.contains("flash") || n.contains("torch")
    };
    l.iter().find(lamp).and_then(|p| light(p))
}

enum Sound {
    Look,
    Set(f64),
    By(f64),
}

pub struct System {
    sys: PathBuf,
    bus: RefCell<Option<gio::DBusConnection>>,
    dry: bool,
    outputs: Option<Outputs>,
    sound: mpsc::Sender<Sound>,
    volume: Cell<Option<(f64, bool)>>,
    /// The battery, and when it was asked (µs).
    asked: Cell<Option<(i64, Option<Battery>)>>,
    floors: Vec<Floor>,
    /// Until when the processor doesn't go under its quick speed (µs); 0: it may.
    until: Cell<i64>,
}

/// How slow a cluster of the processor may go (cpufreq's scaling_min_freq,
/// which the phone's image lets this person write): as slow as it can, and as
/// it's wanted while the screen moves. Left to itself it speeds up some frames
/// after a finger began, and each time again.
struct Floor {
    file: PathBuf,
    slow: u32,
    quick: u32,
}

/// How long it stays quick after the last thing a finger did (µs).
const QUICK: i64 = 900_000;

fn floors_in(sys: &Path) -> Vec<Floor> {
    let floor = |p: &PathBuf| {
        let most = number(p, "cpuinfo_max_freq")?;
        let mut all: Vec<u32> =
            read(p, "scaling_available_frequencies")?.split_whitespace().filter_map(|f| f.parse().ok()).collect();
        all.sort_unstable();
        let quick = all.into_iter().find(|f| u64::from(*f) * 10 >= u64::from(most) * 7)?;
        Some(Floor { file: p.join("scaling_min_freq"), slow: number(p, "cpuinfo_min_freq")?, quick })
    };
    let cpu = sys.join("../devices/system/cpu/cpufreq");
    all(&cpu)
        .iter()
        .filter_map(floor)
        .filter(|f| std::fs::OpenOptions::new().write(true).open(&f.file).is_ok())
        .collect()
}

impl System {
    /// `loud` is called each time how loud it is was asked for or changed.
    pub fn new(loud: impl Fn() + 'static) -> Rc<Self> {
        let (tx, rx) = mpsc::channel::<Sound>();
        let (out, said) = async_channel::unbounded::<Option<(f64, bool)>>();
        // wpctl takes a moment: on a thread of its own, and only the last of what the slider said.
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let look = || {
                    let a = ["get-volume".to_owned(), sound::SINK.to_owned()];
                    sound::wpctl(&a).ok().and_then(|s| sound::parse_volume(&s))
                };
                let (mut set, mut by) = (None, 0.0);
                for m in std::iter::once(first).chain(rx.try_iter()) {
                    match m {
                        Sound::Set(v) => (set, by) = (Some(v), 0.0),
                        Sound::By(d) => by += d,
                        Sound::Look => {}
                    }
                }
                if set.is_some() || by != 0.0 {
                    let from = set.or_else(|| look().map(|v| if v.1 { 0.0 } else { v.0 }));
                    if let Some(v) = from
                        && let Err(e) = sound::set_volume(sound::SINK, v + by)
                    {
                        tracing::warn!("the volume: {e}");
                    }
                }
                if out.send_blocking(look()).is_err() {
                    return;
                }
            }
        });
        let outputs = wad_desk::outputs::start(|_| {}).map_err(|e| tracing::warn!("the screen's power: {e}")).ok();
        let sys = std::env::var_os("WADOS_SYS").map_or_else(|| "/sys/class".into(), PathBuf::from);
        let me = Rc::new(Self {
            floors: floors_in(&sys),
            until: Cell::new(0),
            sys,
            bus: RefCell::default(),
            dry: std::env::var("WADOS_LOGIND_DRY_RUN").is_ok_and(|v| v == "1"),
            outputs,
            sound: tx,
            volume: Cell::new(None),
            asked: Cell::new(None),
        });
        let weak = Rc::downgrade(&me);
        glib::spawn_future_local(async move {
            while let Ok(v) = said.recv().await {
                let Some(me) = weak.upgrade() else { return };
                me.volume.set(v);
                loud();
            }
        });
        me.look_sound();
        // One that ended while it was quick left it so.
        me.floor(false);
        me
    }

    fn floor(&self, quick: bool) {
        for f in &self.floors {
            if let Err(e) = std::fs::write(&f.file, if quick { f.quick } else { f.slow }.to_string()) {
                tracing::warn!("{}: {e}", f.file.display());
            }
        }
    }

    /// The processor is quick from now, and for a moment after the last time this was said.
    pub fn quick(self: &Rc<Self>) {
        if self.floors.is_empty() || self.until.replace(glib::monotonic_time() + QUICK) != 0 {
            return;
        }
        self.floor(true);
        let me = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let Some(me) = me.upgrade() else { return glib::ControlFlow::Break };
            if glib::monotonic_time() < me.until.get() {
                return glib::ControlFlow::Continue;
            }
            me.until.set(0);
            me.floor(false);
            glib::ControlFlow::Break
        });
    }

    /// As it was a few seconds ago at most: asking the battery itself takes a moment.
    pub fn battery(&self) -> Option<Battery> {
        let now = glib::monotonic_time();
        if let Some((_, b)) = self.asked.get().filter(|(at, _)| now - at < 4_000_000) {
            return b;
        }
        let b = battery_in(&self.sys);
        self.asked.set(Some((now, b)));
        b
    }

    pub fn screen(&self) -> Option<Light> {
        screen_in(&self.sys)
    }

    pub fn torch(&self) -> Option<Light> {
        torch_in(&self.sys)
    }

    /// How loud it is, and whether it's muted; none: there's no sound.
    pub fn volume(&self) -> Option<(f64, bool)> {
        self.volume.get()
    }

    pub fn look_sound(&self) {
        let _ = self.sound.send(Sound::Look);
    }

    pub fn set_volume(&self, v: f64) {
        let _ = self.sound.send(Sound::Set(v));
    }

    pub fn louder(&self, by: f64) {
        let _ = self.sound.send(Sound::By(by));
    }

    /// The screen's panel on or off.
    pub fn show(&self, on: bool) {
        if let Some(o) = &self.outputs {
            o.power(on);
        }
    }

    pub fn set_screen(&self, level: f64) {
        if let Some(l) = self.screen() {
            self.set_light("backlight", &l, l.at(level));
        }
    }

    pub fn set_torch(&self, on: bool) {
        if let Some(l) = self.torch() {
            self.set_light("leds", &l, if on { l.max } else { 0 });
        }
    }

    fn set_light(&self, kind: &str, l: &Light, to: u32) {
        let path = "/org/freedesktop/login1/session/auto";
        self.ask(path, "Session", "SetBrightness", (kind, l.name.as_str(), to).to_variant(), |_| {});
    }

    /// Restarts it, or turns it off; `bad` says why it couldn't.
    pub fn power(&self, restart: bool, bad: impl FnOnce(String) + 'static) {
        let how = if restart { "Reboot" } else { "PowerOff" };
        self.ask("/org/freedesktop/login1", "Manager", how, (false,).to_variant(), bad);
    }

    fn ask(&self, path: &str, on: &str, what: &str, args: glib::Variant, bad: impl FnOnce(String) + 'static) {
        if self.dry {
            tracing::info!("logind, not asked: {what}{args}");
            return;
        }
        let bus = match &mut *self.bus.borrow_mut() {
            Some(b) => b.clone(),
            none => match gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) {
                Ok(b) => none.insert(b).clone(),
                Err(e) => return bad(e.message().to_owned()),
            },
        };
        let call = bus.call_future(
            Some("org.freedesktop.login1"),
            path,
            &format!("org.freedesktop.login1.{on}"),
            what,
            Some(&args),
            None,
            gio::DBusCallFlags::NONE,
            10_000,
        );
        let what = what.to_owned();
        glib::spawn_future_local(async move {
            if let Err(e) = call.await {
                tracing::warn!("logind, {what}: {}", e.message());
                bad(e.message().to_owned());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(sys: &Path, dir: &str, files: &[(&str, &str)]) {
        let d = sys.join(dir);
        std::fs::create_dir_all(&d).unwrap();
        for (n, v) in files {
            std::fs::write(d.join(n), format!("{v}\n")).unwrap();
        }
    }

    #[test]
    fn it_finds_the_phones_own_battery_and_lights() {
        let tmp = tempfile::tempdir().unwrap();
        let sys = tmp.path();
        assert_eq!((battery_in(sys), screen_in(sys), torch_in(sys)), (None, None, None));
        put(sys, "power_supply/a-pen", &[("type", "Battery"), ("scope", "Device"), ("capacity", "9")]);
        put(sys, "power_supply/battery", &[("type", "Battery"), ("capacity", "64"), ("status", "Discharging")]);
        put(sys, "power_supply/usb", &[("type", "USB"), ("online", "1")]);
        put(sys, "backlight/panel0", &[("brightness", "1024"), ("max_brightness", "4095")]);
        put(sys, "leds/red:status", &[("brightness", "0"), ("max_brightness", "255")]);
        put(sys, "leds/white:flash", &[("brightness", "0"), ("max_brightness", "100")]);
        let b = battery_in(sys).unwrap();
        assert_eq!((b, b.icon()), (Battery { percent: 64, charging: false }, "battery"));
        assert_eq!(screen_in(sys).unwrap().name, "panel0");
        assert_eq!(torch_in(sys).unwrap().name, "white:flash");
    }

    #[test]
    fn the_processors_quick_speed_is_one_it_has() {
        let tmp = tempfile::tempdir().unwrap();
        let sys = tmp.path().join("class");
        std::fs::create_dir_all(&sys).unwrap();
        assert!(floors_in(&sys).is_empty());
        let files = [
            ("cpuinfo_max_freq", "2400000"),
            ("cpuinfo_min_freq", "806400"),
            ("scaling_available_frequencies", "806400 1305600 1766400 2400000 "),
            ("scaling_min_freq", "806400"),
        ];
        put(&sys, "../devices/system/cpu/cpufreq/policy4", &files);
        let f = &floors_in(&sys)[0];
        assert_eq!((f.slow, f.quick), (806_400, 1_766_400));
    }

    #[test]
    fn the_screen_is_never_all_dark() {
        let l = Light { name: "x".into(), now: 1024, max: 4095 };
        assert!((l.level() - 0.5).abs() < 0.01);
        assert_eq!((l.at(0.0), l.at(1.0)), (40, 4095));
        assert_eq!(Light { max: 1, ..l }.at(0.0), 1);
    }
}
