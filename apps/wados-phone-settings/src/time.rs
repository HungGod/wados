//! The clock: 12 or 24 hours, and where in the world it is. The zone and
//! whether the internet sets it are timedated's.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use wad_desk::settings::Settings;
use wad_gtk::clock;
use wad_pages::parts::{End, col, item, label};

use crate::ui::{Page, Ui};

const TIMEDATE: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";
/// Every zone, and what it's for where a country has several.
const TABLE: &str = "/usr/share/zoneinfo/zone1970.tab";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zone {
    pub id: String,
    pub about: String,
}

impl Zone {
    pub fn region(&self) -> &str {
        self.id.split_once('/').map_or("", |(r, _)| r)
    }

    pub fn city(&self) -> String {
        city(&self.id)
    }
}

/// "America/Argentina/Buenos_Aires": "Buenos Aires, Argentina".
pub fn city(id: &str) -> String {
    let id = id.split_once('/').map_or(id, |(_, c)| c).replace('_', " ");
    id.split_once('/').map_or(id.clone(), |(of, c)| format!("{c}, {of}"))
}

/// The zones of tzdata's table, by their city.
pub fn zones(table: &str) -> Vec<Zone> {
    let mut all: Vec<Zone> = table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut f = l.split('\t').skip(2);
            Some(Zone { id: f.next()?.to_owned(), about: f.next().unwrap_or_default().to_owned() })
        })
        .collect();
    all.sort_by_key(Zone::city);
    all
}

/// "GMT+11", "GMT+5:30", "GMT".
pub fn offset(secs: i64) -> String {
    let (sign, s) = (if secs < 0 { '-' } else { '+' }, secs.abs());
    match (s / 3600, s % 3600 / 60) {
        (0, 0) => "GMT".into(),
        (h, 0) => format!("GMT{sign}{h}"),
        (h, m) => format!("GMT{sign}{h}:{m:02}"),
    }
}

/// The time there, now, and how far that is from Greenwich.
fn there(id: &str, h24: bool) -> String {
    let now = glib::TimeZone::from_identifier(Some(id)).and_then(|z| glib::DateTime::now(&z).ok());
    let Some(d) = now else { return String::new() };
    let t = d.format(clock::long(h24)).map(|s| s.to_string()).unwrap_or_default();
    format!("{t}, {}", offset(d.utc_offset().as_seconds()))
}

async fn timedated(what: &str, on: &str, args: glib::Variant) -> Result<glib::Variant, String> {
    let bus = gio::bus_get_future(gio::BusType::System).await.map_err(|e| e.message().to_owned())?;
    let flags = gio::DBusCallFlags::NONE;
    bus.call_future(Some(TIMEDATE), PATH, on, what, Some(&args), None, flags, 20_000).await.map_err(|mut e| {
        gio::DBusError::strip_remote_error(&mut e);
        e.message().to_owned()
    })
}

impl Ui {
    /// Asks timedated whether the internet sets the clock.
    pub fn read_time(self: &Rc<Self>) {
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let r = timedated("Get", "org.freedesktop.DBus.Properties", (TIMEDATE, "NTP").to_variant()).await;
            let Some(me) = me.upgrade() else { return };
            let on = r.ok().and_then(|v| v.child_value(0).as_variant()).and_then(|v| v.get::<bool>());
            if me.ntp.replace(on) != on {
                me.f.redraw();
            }
        });
    }

    fn change_time(self: &Rc<Self>, what: &'static str, args: glib::Variant) {
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let r = timedated(what, TIMEDATE, args).await;
            let Some(me) = me.upgrade() else { return };
            if let Err(e) = r {
                me.f.say(&format!("It wasn\u{2019}t changed: {e}"), None);
            }
            me.tell_clock();
            me.read_time();
            me.f.redraw();
        });
    }

    /// The shell's clocks say it so from now.
    fn tell_clock(self: &Rc<Self>) {
        self.shell.set("clock", Settings::load().clock.h24, self.bad());
    }

    pub fn draw_time(self: &Rc<Self>) {
        let h24 = Settings::load().clock.h24;
        let b = col(2, "box lone");
        b.append(&label(&clock::say(clock::long(h24)), "code"));
        b.append(&label(&clock::say("%A %-d %B %Y"), "sub"));
        self.f.body.append(&b);
        let zone = clock::zone();
        let from = offset(clock::now().map_or(0, |d| d.utc_offset().as_seconds()));
        let under = if zone == "UTC" { "Universal time (UTC)".into() } else { format!("{}, {from}", city(&zone)) };
        self.lines(vec![
            self.turn(Some("clock"), "24-hour clock", "16:05 in place of 4:05 pm", h24, {
                move |me| {
                    me.save(|s| s.clock.h24 = !h24);
                    me.tell_clock();
                }
            }),
            self.to(Page::Zone, "globe", &under),
        ]);
        if let Some(on) = self.ntp.get() {
            let f = move |me: &Rc<Self>| me.change_time("SetNTP", (!on, false).to_variant());
            self.lines(vec![self.turn(Some("wifi"), "Set by itself", "From the internet", on, f)]);
        }
    }

    fn zones(&self) -> &[Zone] {
        self.zones.get_or_init(|| zones(&std::fs::read_to_string(TABLE).unwrap_or_default()))
    }

    /// The parts of the world.
    pub fn draw_zone(self: &Rc<Self>) {
        let mut regions: Vec<&str> = self.zones().iter().map(Zone::region).filter(|r| !r.is_empty()).collect();
        regions.sort_unstable();
        regions.dedup();
        let now = clock::zone();
        if self.setup.get() {
            let to = if now == "UTC" { "Universal time".to_owned() } else { city(&now) };
            self.note(&format!("For the clock. It\u{2019}s set to {to} now."));
        }
        let line = |r: &str| {
            let here = now.split_once('/').is_some_and(|(n, _)| n == r);
            let (to, under) = (r.to_owned(), if here { city(&now) } else { String::new() });
            let f = self.act(move |me| {
                me.region.replace(to.clone());
                me.go(Page::City);
            });
            item(None, r, &under, End::More, false, f).upcast()
        };
        self.lines(regions.into_iter().map(line).collect());
        self.lines(vec![self.zone_line("UTC", "Universal time (UTC)", "", now == "UTC")]);
    }

    /// One part's cities.
    pub fn draw_city(self: &Rc<Self>) {
        let (now, region) = (clock::zone(), self.region.borrow().clone());
        let h24 = Settings::load().clock.h24;
        let line = |z: &Zone| {
            let t = there(&z.id, h24);
            let under = if z.about.is_empty() { t } else { format!("{t}. {}", z.about) };
            self.zone_line(&z.id, &z.city(), &under, z.id == now)
        };
        self.lines(self.zones().iter().filter(|z| z.region() == region).map(line).collect());
    }

    fn zone_line(self: &Rc<Self>, id: &str, name: &str, under: &str, on: bool) -> gtk::Widget {
        let id = id.to_owned();
        let f = self.act(move |me| {
            me.change_time("SetTimezone", (id.as_str(), false).to_variant());
            if me.setup.get() { me.go(Page::Name) } else { me.go_back_to(Page::Time) }
        });
        item(None, name, under, if on { End::Check } else { End::Nothing }, on, f).upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zone_is_a_city_in_a_part_of_the_world() {
        let t = "# a comment\nUS\t+404251-0740023\tAmerica/New_York\tEastern (most areas)\nAR\t-3436-05827\tAmerica/Argentina/Buenos_Aires\tBuenos Aires (BA, CF)\nGB,GG\t+513030-0000731\tEurope/London\n";
        let z = zones(t);
        assert_eq!(z.iter().map(Zone::city).collect::<Vec<_>>(), ["Buenos Aires, Argentina", "London", "New York"]);
        assert_eq!((z[2].region(), z[2].about.as_str(), z[1].about.as_str()), ("America", "Eastern (most areas)", ""));
        assert_eq!([0, 39_600, 19_800, -12_600].map(offset), ["GMT", "GMT+11", "GMT+5:30", "GMT-3:30"]);
    }
}
