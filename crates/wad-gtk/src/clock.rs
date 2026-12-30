//! The time, as a phone says it: in the zone it's set to now, in 12 or 24 hours.

use gtk::glib;

/// The zone's name (`Europe/London`): what /etc/localtime links to.
pub fn zone() -> String {
    std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| p.to_string_lossy().split_once("zoneinfo/").map(|(_, z)| z.to_owned()))
        .unwrap_or_else(|| "UTC".into())
}

/// Now. GLib reads the local zone once: one that was changed since is looked up by its name.
pub fn now() -> Option<glib::DateTime> {
    if std::env::var_os("TZ").is_some() {
        return glib::DateTime::now_local().ok();
    }
    glib::DateTime::now(&glib::TimeZone::from_identifier(Some(&zone()))?).ok()
}

/// Now, as strftime writes it.
pub fn say(format: &str) -> String {
    now().and_then(|d| d.format(format).ok()).map(Into::into).unwrap_or_default()
}

/// "4:05", or "16:05".
pub fn short(h24: bool) -> &'static str {
    if h24 { "%H:%M" } else { "%-I:%M" }
}

/// "4:05 pm", or "16:05".
pub fn long(h24: bool) -> &'static str {
    if h24 { "%H:%M" } else { "%-I:%M %P" }
}

/// Now as [`long`] says it, for a large label (Pango's markup): am and pm are smaller.
pub fn large(h24: bool) -> String {
    let t = say(long(h24));
    match t.split_once(' ') {
        Some((t, half)) => format!("{t}<span size=\"45%\" letter_spacing=\"0\"> {half}</span>"),
        None => t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_afternoon_both_ways() {
        let d = glib::DateTime::from_utc(2026, 12, 29, 16, 5, 0.0).unwrap();
        let f = |f| d.format(f).unwrap().to_string();
        assert_eq!([f(short(false)), f(short(true))], ["4:05", "16:05"]);
        assert_eq!([f(long(false)), f(long(true))], ["4:05 pm", "16:05"]);
    }
}
