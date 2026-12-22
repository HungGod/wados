//! Sound through PipeWire's command-line tools (the person's own sound:
//! no root, no D-Bus): `wpctl` for the outputs and inputs (sinks and
//! sources), their volume, mute and which is the default; `pw-play` for
//! the speaker test (a chime left, then right, then both, written as a WAV);
//! `pw-record` for the input level, read from the default input as it comes.
//!
//! The shell's volume keys use [`wpctl`] and [`parse_volume`] too.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

pub const SINK: &str = "@DEFAULT_AUDIO_SINK@";
pub const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";

/// An output (sink) or input (source).
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// wpctl's id for it.
    pub id: u32,
    pub name: String,
    pub default: bool,
    pub volume: f64,
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Status {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
}

/// An output of a card nothing says is plugged in: usable all the same (a
/// graphics driver may not pass on that a monitor is there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undetected {
    /// wpctl's id for its card.
    pub card: u32,
    /// The card's profile that uses it.
    pub profile: u32,
    pub name: String,
    pub card_name: String,
}

/// What PipeWire has when it has no output at all: nobody hears it.
const DUMMY: &str = "Dummy Output";

impl Status {
    pub fn output(&self) -> Option<&Device> {
        self.outputs.iter().find(|d| d.default).or(self.outputs.first())
    }

    pub fn input(&self) -> Option<&Device> {
        self.inputs.iter().find(|d| d.default).or(self.inputs.first())
    }
}

/// `wpctl status`'s Audio sinks and sources.
pub fn parse_status(s: &str) -> Status {
    #[derive(PartialEq)]
    enum In {
        Other,
        Sinks,
        Sources,
    }
    let mut st = Status::default();
    let mut audio = false;
    let mut at = In::Other;
    for line in s.lines() {
        // A section ("Audio", "Video", "Settings") starts at the line's start.
        if !line.starts_with(' ') && !line.trim().is_empty() {
            audio = line.trim() == "Audio";
            at = In::Other;
            continue;
        }
        if !audio {
            continue;
        }
        let t = line.trim_start_matches([' ', '│', '├', '└', '─']).trim();
        if t.ends_with(':') {
            at = match t {
                "Sinks:" => In::Sinks,
                "Sources:" => In::Sources,
                _ => In::Other,
            };
            continue;
        }
        if at == In::Other || t.is_empty() {
            continue;
        }
        let (default, t) = match t.strip_prefix('*') {
            Some(r) => (true, r.trim_start()),
            None => (false, t),
        };
        let Some((id, rest)) = t.split_once('.') else { continue };
        let Ok(id) = id.trim().parse::<u32>() else { continue };
        let (name, vol) = match rest.rfind('[') {
            Some(i) if rest.trim_end().ends_with(']') => {
                (rest[..i].trim(), rest[i + 1..].trim_end().trim_end_matches(']'))
            }
            _ => (rest.trim(), ""),
        };
        let mut words = vol.split_whitespace();
        let (volume, muted) = match words.next() {
            Some("vol:") => (words.next().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0), vol.contains("MUTED")),
            _ => (0.0, false),
        };
        let d = Device { id, name: name.to_string(), default, volume, muted };
        if at == In::Sources {
            st.inputs.push(d)
        } else if d.name != DUMMY {
            st.outputs.push(d)
        }
    }
    st
}

/// `wpctl get-volume`'s answer: "Volume: 0.45" or "Volume: 0.45 [MUTED]" (level, muted).
pub fn parse_volume(out: &str) -> Option<(f64, bool)> {
    let rest = out.trim().strip_prefix("Volume:")?.trim();
    let mut words = rest.split_whitespace();
    let level = words.next()?.parse::<f64>().ok()?;
    let muted = words.any(|w| w == "[MUTED]");
    Some((level.clamp(0.0, 1.5), muted))
}

/// Runs `wpctl args…`: what it printed, or why it failed in words.
pub fn wpctl(args: &[String]) -> Result<String, String> {
    let out = Command::new("wpctl").args(args).output().map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "there's no wpctl (PipeWire) on this machine".to_string(),
        _ => format!("wpctl: {e}"),
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { format!("wpctl {} failed", args.join(" ")) } else { format!("wpctl: {err}") });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn s(a: &[&str]) -> Vec<String> {
    a.iter().map(|x| x.to_string()).collect()
}

/// The sound as it is.
pub fn status() -> Result<Status, String> {
    let out = wpctl(&s(&["status"]))?;
    Ok(parse_status(&out))
}

/// `pw-dump`'s cards that have nothing detected, and the outputs they'd
/// have: stereo ones, but for the one in use.
pub fn parse_undetected(dump: &str) -> Result<Vec<Undetected>, String> {
    let all: Vec<Value> = serde_json::from_str(dump).map_err(|e| format!("pw-dump: {e}"))?;
    let mut out = vec![];
    for o in &all {
        let (props, params) = (&o["info"]["props"], &o["info"]["params"]);
        if props["media.class"] != "Audio/Device" {
            continue;
        }
        let Some(card) = o["id"].as_u64() else { continue };
        let none = vec![];
        let profiles = params["EnumProfile"].as_array().unwrap_or(&none);
        let name = |p: &Value| p["name"].as_str().unwrap_or_default().to_string();
        let real = |p: &&Value| !matches!(name(p).as_str(), "" | "off" | "pro-audio");
        // Something's detected: WirePlumber uses that.
        if profiles.iter().filter(real).any(|p| p["available"] != "no") {
            continue;
        }
        let active = params["Profile"][0]["index"].as_u64();
        for p in profiles.iter().filter(real) {
            let (n, Some(index)) = (name(p), p["index"].as_u64()) else { continue };
            let Some(kind) = n.strip_prefix("output:").filter(|k| !k.contains('+') && !k.contains("surround")) else {
                continue;
            };
            if active == Some(index) {
                continue;
            }
            let name = match kind.strip_prefix("hdmi-stereo") {
                Some("") => "HDMI / DisplayPort 1".to_string(),
                Some(extra) => match extra.strip_prefix("-extra").and_then(|x| x.parse::<u32>().ok()) {
                    Some(x) => format!("HDMI / DisplayPort {}", x + 1),
                    None => p["description"].as_str().unwrap_or(kind).to_string(),
                },
                None => p["description"].as_str().unwrap_or(kind).to_string(),
            };
            out.push(Undetected {
                card: card as u32,
                profile: index as u32,
                name,
                card_name: props["device.description"].as_str().unwrap_or("Sound card").to_string(),
            });
        }
    }
    Ok(out)
}

/// The outputs that aren't detected.
pub fn undetected() -> Result<Vec<Undetected>, String> {
    parse_undetected(&dump()?)
}

fn dump() -> Result<String, String> {
    let out = Command::new("pw-dump").output().map_err(|e| format!("pw-dump: {e}"))?;
    if !out.status.success() {
        return Err(format!("pw-dump: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// `pw-dump`'s output of a card with this profile in use: once the card has
/// changed to it, and not the one it had before.
pub fn parse_sink_of(dump: &str, card: u32, profile: u32) -> Option<u32> {
    let all: Vec<Value> = serde_json::from_str(dump).ok()?;
    let c = all.iter().find(|o| o["id"] == card)?;
    if c["info"]["params"]["Profile"][0]["index"] != profile {
        return None;
    }
    let of = |o: &&Value| {
        let p = &o["info"]["props"];
        p["media.class"] == "Audio/Sink" && p["device.id"] == card
    };
    all.iter().filter(of).filter_map(|o| o["id"].as_u64()).max().map(|id| id as u32)
}

/// Its volume at least, when it's chosen: a new output starts very low.
const HEARD: f64 = 0.6;

/// Uses an output though it isn't detected (kept across restarts by
/// host/usr/share/wireplumber/scripts/wados/chosen-output.lua): the card's
/// changed to it, then it's the default (another output may have been, and
/// kept the sound), not muted and loud enough to hear.
pub fn use_undetected(o: &Undetected) -> Result<(), String> {
    wpctl(&s(&["set-profile", &o.card.to_string(), &o.profile.to_string()]))?;
    // It's there a moment after.
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let Some(id) = parse_sink_of(&dump()?, o.card, o.profile) else { continue };
        // The one before it goes as this one comes: the newest, once it answers.
        let id_s = id.to_string();
        let Ok(v) = wpctl(&s(&["get-volume", &id_s])) else { continue };
        set_default(id)?;
        let now = parse_volume(&v).map_or(0.0, |(v, _)| v);
        return set_volume(&id_s, now.max(HEARD));
    }
    Err(format!("{} didn’t start", o.name))
}

pub fn set_default(id: u32) -> Result<(), String> {
    wpctl(&s(&["set-default", &id.to_string()])).map(|_| ())
}

/// `id`'s volume (0 to 1), unmuting it.
pub fn set_volume(id: &str, v: f64) -> Result<(), String> {
    wpctl(&s(&["set-volume", "-l", "1.0", id, &format!("{:.2}", v.clamp(0.0, 1.0))]))?;
    set_mute(id, false)
}

pub fn set_mute(id: &str, muted: bool) -> Result<(), String> {
    wpctl(&s(&["set-mute", id, if muted { "1" } else { "0" }])).map(|_| ())
}

/// An output's glyph (the spike's `outputIcon`).
pub fn output_icon(name: &str) -> &'static str {
    let n = name.to_lowercase();
    if ["xm5", "headphones", "headset", "buds"].iter().any(|w| n.contains(w)) {
        "headphones"
    } else if ["hdmi", "displayport"].iter().any(|w| n.contains(w)) {
        "monitor"
    } else {
        "speaker"
    }
}

// ------------------------------------------------------------ the speaker test

/// The test's rate.
const RATE: u32 = 48000;

/// Which speaker the test sounds at `t` seconds in: left, right, both, then done.
pub fn test_channel(t: f64) -> Option<Channel> {
    match t {
        t if t < 0.0 => None,
        t if t < 1.0 => Some(Channel::Left),
        t if t < 2.0 => Some(Channel::Right),
        t if t < 3.0 => Some(Channel::Both),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Left,
    Right,
    Both,
}

/// The test's sound: a soft two-note chime in each second, left, right, both (16-bit stereo WAV).
pub fn test_wav() -> Vec<u8> {
    let n = RATE as usize * 3;
    let mut pcm = Vec::with_capacity(n * 4);
    for i in 0..n {
        let t = i as f64 / RATE as f64;
        let within = t.fract();
        // Two notes (E5, then A5), each fading out.
        let (f, start) = if within < 0.5 { (659.25, 0.0) } else { (880.0, 0.5) };
        let since = within - start;
        let env = (-since * 7.0).exp() * (since * 400.0).min(1.0);
        let v = (2.0 * std::f64::consts::PI * f * t).sin() * env * 0.35;
        let sample = (v * i16::MAX as f64) as i16;
        let (l, r) = match test_channel(t) {
            Some(Channel::Left) => (sample, 0),
            Some(Channel::Right) => (0, sample),
            _ => (sample, sample),
        };
        pcm.extend_from_slice(&l.to_le_bytes());
        pcm.extend_from_slice(&r.to_le_bytes());
    }
    wav(&pcm, 2, RATE)
}

fn wav(pcm: &[u8], channels: u16, rate: u32) -> Vec<u8> {
    let mut w = Vec::with_capacity(44 + pcm.len());
    let block = channels * 2;
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&channels.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * block as u32).to_le_bytes());
    w.extend_from_slice(&block.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(pcm);
    w
}

/// Plays the test on the default output (`pw-play`), writing it to `file` first.
pub fn play_test(file: &Path) -> Result<Child, String> {
    std::fs::write(file, test_wav()).map_err(|e| format!("{}: {e}", file.display()))?;
    Command::new("pw-play")
        .args(["--media-role", "Notification"])
        .arg(file)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "there's no pw-play (pipewire-utils) on this machine".to_string(),
            _ => format!("pw-play: {e}"),
        })
}

// ------------------------------------------------------------ the input level

/// The loudest of `samples` (16-bit, little-endian), 0 to 1, on a scale
/// that reads as a meter does (a talking voice well up it).
pub fn level_of(samples: &[u8]) -> f64 {
    let peak = samples.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c).unsigned_abs()).max().unwrap_or(0);
    if peak == 0 {
        return 0.0;
    }
    // -60 dBFS at the bottom, 0 at the top.
    let db = 20.0 * (peak as f64 / i16::MAX as f64).log10();
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// The default input's level, as it comes (`pw-record`, 16 kHz mono): `on`
/// gets it about 20 times a second, in a thread, until the [`Listening`]'s dropped.
pub struct Listening {
    child: Child,
    stop: Arc<AtomicBool>,
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn listen(on: impl Fn(f64) + Send + 'static) -> Result<Listening, String> {
    let mut child = Command::new("pw-record")
        .args(["--rate", "16000", "--channels", "1", "--format", "s16", "--raw", "--media-role", "Communication", "-"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => "there's no pw-record (pipewire-utils) on this machine".to_string(),
            _ => format!("pw-record: {e}"),
        })?;
    let mut out = child.stdout.take().ok_or("pw-record gave no output")?;
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    std::thread::Builder::new()
        .name("input-level".into())
        .spawn(move || {
            // 50 ms at 16 kHz, 2 bytes a sample.
            let mut buf = vec![0u8; 1600];
            while !s.load(Ordering::Relaxed) {
                match out.read_exact(&mut buf) {
                    Ok(()) => on(level_of(&buf)),
                    Err(_) => return,
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Listening { child, stop })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATUS: &str = "PipeWire 'pipewire-0' [1.6.11, sam@wados, cookie:1]
 └─ Clients:
        33. WirePlumber                         [1.6.11, sam@wados, pid:1618]

Audio
 ├─ Devices:
 │      44. Built-in Audio                      [alsa]
 │
 ├─ Sinks:
 │      47. HDMI / DisplayPort 1 Output          [vol: 1.00]
 │  *   48. Built-in Audio Analog Stereo        [vol: 0.40]
 │
 ├─ Sources:
 │  *   49. Built-in Audio Analog Stereo        [vol: 0.00 MUTED]
 │
 ├─ Filters:
 │
 └─ Streams:
        90. Firefox
             91. output_FL       > Built-in Audio:playback_FL	[active]

Video
 ├─ Devices:
 │      53. ipu3-imgu                           [v4l2]
 ├─ Sources:
 │  *   78. Built-in Front Camera
";

    #[test]
    fn wpctl_status_s_outputs_and_inputs() {
        let s = parse_status(STATUS);
        assert_eq!(s.outputs.len(), 2);
        assert_eq!(
            s.outputs[1],
            Device { id: 48, name: "Built-in Audio Analog Stereo".into(), default: true, volume: 0.4, muted: false }
        );
        assert_eq!(s.outputs[0].name, "HDMI / DisplayPort 1 Output");
        assert!(!s.outputs[0].default);
        assert_eq!(s.output().unwrap().id, 48);
        assert_eq!(
            s.inputs,
            [Device { id: 49, name: "Built-in Audio Analog Stereo".into(), default: true, volume: 0.0, muted: true }]
        );
        assert_eq!(parse_status(""), Status::default());
        assert!(parse_status("").output().is_none());
    }

    #[test]
    fn the_dummy_output_is_no_output() {
        let st = parse_status("Audio\n ├─ Sinks:\n │  *   35. Dummy Output       [vol: 1.00]\n │\n ├─ Sources:\n");
        assert_eq!(st, Status::default());
    }

    #[test]
    fn outputs_that_arent_detected() {
        let p = |i: u32, n: &str, a: &str| serde_json::json!({"index": i, "name": n, "description": format!("{n}!"), "available": a});
        let card = |id: u32, active: u32, profiles: Vec<Value>| {
            serde_json::json!({"id": id, "info": {
                "props": {"media.class": "Audio/Device", "device.description": "TU106"},
                "params": {"EnumProfile": profiles, "Profile": [{"index": active}]}}})
        };
        // The RTX 2070 on nouveau, both monitors on: nothing's detected.
        let hdmi = |first: &str| {
            vec![
                p(0, "off", "yes"),
                p(1, "output:hdmi-stereo", first),
                p(2, "output:hdmi-stereo-extra1", "no"),
                p(3, "output:hdmi-surround", "no"),
                p(4, "pro-audio", "yes"),
            ]
        };
        let analog = vec![
            p(0, "off", "yes"),
            p(1, "output:analog-stereo+input:analog-stereo", "no"),
            p(2, "output:analog-stereo", "no"),
            p(3, "input:analog-stereo", "no"),
        ];
        let read = |v: Vec<Value>| parse_undetected(&Value::from(v).to_string()).unwrap();
        let found =
            read(vec![card(43, 0, hdmi("no")), card(44, 0, analog), serde_json::json!({"id": 1, "info": null})]);
        let got: Vec<_> = found.iter().map(|o| (o.card, o.profile, o.name.as_str())).collect();
        assert_eq!(
            got,
            [(43, 1, "HDMI / DisplayPort 1"), (43, 2, "HDMI / DisplayPort 2"), (44, 2, "output:analog-stereo!")]
        );
        assert_eq!(found[0].card_name, "TU106");
        // One used anyway: the others stay on offer.
        let got: Vec<_> = read(vec![card(43, 1, hdmi("no"))]).iter().map(|o| o.profile).collect();
        assert_eq!(got, [2]);
        // Detected: nothing to offer.
        assert!(read(vec![card(43, 1, hdmi("yes"))]).is_empty());
        assert!(parse_undetected("nope").is_err());
    }

    #[test]
    fn the_output_a_card_has_with_a_profile() {
        let dump = r#"[
            {"id": 40, "info": {"props": {"media.class": "Audio/Device"}, "params": {"Profile": [{"index": 3}]}}},
            {"id": 51, "info": {"props": {"media.class": "Audio/Sink", "device.id": 41}}},
            {"id": 60, "info": {"props": {"media.class": "Audio/Sink", "device.id": 40}}},
            {"id": 61, "info": {"props": {"media.class": "Audio/Source", "device.id": 40}}}
        ]"#;
        assert_eq!(parse_sink_of(dump, 40, 3), Some(60));
        // Not changed to it yet, or no such card.
        assert_eq!(parse_sink_of(dump, 40, 4), None);
        assert_eq!(parse_sink_of(dump, 9, 3), None);
    }

    #[test]
    fn wpctl_s_volume() {
        assert_eq!(parse_volume("Volume: 0.40\n"), Some((0.4, false)));
        assert_eq!(parse_volume("Volume: 0.45 [MUTED]"), Some((0.45, true)));
        assert_eq!(parse_volume("nope"), None);
    }

    #[test]
    fn output_glyphs() {
        assert_eq!(output_icon("WH-1000XM5"), "headphones");
        assert_eq!(output_icon("HDMI / DisplayPort 1 Output"), "monitor");
        assert_eq!(output_icon("Built-in Audio Analog Stereo"), "speaker");
    }

    #[test]
    fn the_speaker_test() {
        assert_eq!(test_channel(0.2), Some(Channel::Left));
        assert_eq!(test_channel(1.5), Some(Channel::Right));
        assert_eq!(test_channel(2.9), Some(Channel::Both));
        assert_eq!(test_channel(3.0), None);
        let w = test_wav();
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(w.len(), 44 + 48000 * 3 * 4);
        // The first second's right channel is silent, its left isn't.
        let frame = |i: usize| {
            let o = 44 + i * 4;
            (i16::from_le_bytes([w[o], w[o + 1]]), i16::from_le_bytes([w[o + 2], w[o + 3]]))
        };
        assert!((100..2000).any(|i| frame(i).0 != 0));
        assert!((100..2000).all(|i| frame(i).1 == 0));
        assert!((48100..50000).all(|i| frame(i).0 == 0));
    }

    #[test]
    fn the_input_level() {
        assert_eq!(level_of(&[]), 0.0);
        assert_eq!(level_of(&[0, 0, 0, 0]), 0.0);
        assert_eq!(level_of(&i16::MAX.to_le_bytes()), 1.0);
        let quiet = level_of(&33i16.to_le_bytes());
        assert!(quiet > 0.0 && quiet < 0.1, "{quiet}");
        let half = level_of(&(-16384i16).to_le_bytes());
        assert!(half > 0.85 && half < 0.95, "{half}");
    }
}
