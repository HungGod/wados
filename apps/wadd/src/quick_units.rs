//! A wadspace's unit made known to systemd without a reload, on a phone.
//!
//! A reload reads every unit on the machine again: a moment on a computer,
//! 7 to 9 seconds on the Moto G Play, each time a wadspace opens. systemd
//! also finds a unit it doesn't have yet when it's asked to start it, so the
//! phone's wadd runs quadlet itself and puts just the wadspace's service
//! where a reload would (`/run/systemd/generator`, so the next reload
//! replaces it with the same). systemd then says whether what it has loaded
//! is that file (`NeedDaemonReload`); if not, or if anything here is
//! unusual, the caller reloads as on any machine.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use wad_systemd::Systemd;

const GENERATOR: &str = "/usr/lib/systemd/system-generators/podman-system-generator";
/// Where systemd keeps what generators made.
const LIVE: &str = "/run/systemd/generator";
/// systemd looks for new files again when a unit folder has changed, and
/// doesn't count the generators' own: this one, in RAM too, is changed for it.
const NUDGE: &str = "/run/systemd/system";

/// The service quadlet makes of a unit file, for the kinds a wadspace has.
fn service(file: &str) -> Option<String> {
    let (name, kind) = file.rsplit_once('.')?;
    match kind {
        "container" => Some(format!("{name}.service")),
        "volume" => Some(format!("{name}-volume.service")),
        _ => None,
    }
}

/// Puts the services of `files` from `made` into `live`, and takes away those
/// of `remove`. The services `files` stand for; an error: reload instead.
fn put(made: &Path, live: &Path, files: &[(String, String)], remove: &[String]) -> Result<Vec<String>, String> {
    let mut services = Vec::new();
    let all = |n: &str| service(n).ok_or_else(|| format!("{n}: not a kind known here"));
    let mut texts = Vec::new();
    for (file, _) in files {
        let name = all(file)?;
        let text = fs::read(made.join(&name)).map_err(|e| format!("quadlet made no {name}: {e}"))?;
        texts.push((name, text));
    }
    let gone = remove.iter().map(|f| all(f)).collect::<Result<Vec<_>, _>>()?;
    for (name, text) in texts {
        let path = live.join(&name);
        if fs::read(&path).ok().as_ref() != Some(&text) {
            let tmp = live.join(format!(".{name}.wadd"));
            fs::write(&tmp, &text)
                .and_then(|_| fs::rename(&tmp, &path))
                .map_err(|e| format!("{}: {e}", path.display()))?;
        }
        services.push(name);
    }
    for name in gone.iter().filter(|n| !services.contains(n)) {
        match fs::remove_file(live.join(name)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(format!("{name}: {e}")),
            _ => {}
        }
    }
    Ok(services)
}

/// Changes `dir`'s time, by a file in it that comes and goes.
fn nudge(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let f = dir.join(".wadd-nudge");
    fs::write(&f, "")?;
    fs::remove_file(f)
}

/// A folder for quadlet's output, gone when dropped.
struct Made(PathBuf);

impl Made {
    fn new() -> std::io::Result<Self> {
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        // wadd's own /tmp (PrivateTmp).
        let d = Self(std::env::temp_dir().join(format!("wadd-units-{}-{n}", std::process::id())));
        for part in ["normal", "early", "late"] {
            fs::create_dir_all(d.0.join(part))?;
        }
        Ok(d)
    }
}

impl Drop for Made {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `files` (already in quadlet's folder) known to systemd, `remove` gone. An
/// error says why a reload is needed.
pub async fn apply(systemd: &Systemd, files: &[(String, String)], remove: &[String]) -> Result<(), String> {
    let s = |e: std::io::Error| e.to_string();
    let made = Made::new().map_err(s)?;
    if !files.is_empty() {
        let run = tokio::process::Command::new(GENERATOR)
            .args(["normal", "early", "late"].map(|p| made.0.join(p)))
            .kill_on_drop(true)
            .output();
        let out = tokio::time::timeout(std::time::Duration::from_secs(10), run)
            .await
            .map_err(|_| "quadlet took over 10 s".to_string())?
            .map_err(s)?;
        if !out.status.success() {
            return Err(format!("quadlet: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
    }
    let services = put(&made.0.join("normal"), Path::new(LIVE), files, remove)?;
    nudge(Path::new(NUDGE)).map_err(|e| format!("{NUDGE}: {e}"))?;
    for name in services {
        if !systemd.up_to_date(&name).await.map_err(|e| e.to_string())? {
            return Err(format!("systemd has an older {name}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(n: &str) -> (String, String) {
        (n.to_string(), String::new())
    }

    #[test]
    fn only_the_wadspaces_services_are_put_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let (made, live) = (d.path().join("made"), d.path().join("live"));
        fs::create_dir_all(&made).unwrap();
        fs::create_dir_all(&live).unwrap();
        for n in ["wad-a.service", "wad-a-display-volume.service", "wad-b.service"] {
            fs::write(made.join(n), "new").unwrap();
        }
        for n in ["wad-b.service", "wad-a-display.service"] {
            fs::write(live.join(n), "old").unwrap();
        }
        let files = [file("wad-a.container"), file("wad-a-display.volume")];
        let remove = ["wad-a-display.container".to_string(), "wad-a-secure.volume".to_string()];
        let services = put(&made, &live, &files, &remove).unwrap();
        assert_eq!(services, ["wad-a.service", "wad-a-display-volume.service"]);
        assert_eq!(fs::read_to_string(live.join("wad-a.service")).unwrap(), "new");
        // Another wadspace's is left as it is (it may be running).
        assert_eq!(fs::read_to_string(live.join("wad-b.service")).unwrap(), "old");
        assert!(!live.join("wad-a-display.service").exists());
        assert_eq!(fs::read_dir(&live).unwrap().count(), 3);
    }

    #[test]
    fn what_isnt_known_here_changes_nothing() {
        let d = tempfile::tempdir().unwrap();
        // quadlet refused it, so there's no service.
        assert!(put(d.path(), d.path(), &[file("wad-a.container")], &[]).is_err());
        fs::write(d.path().join("wad-a.service"), "x").unwrap();
        assert!(put(d.path(), d.path(), &[], &["wad-a.container".into(), "wad.network".into()]).is_err());
        assert!(d.path().join("wad-a.service").exists());
    }

    #[test]
    fn a_nudge_changes_the_folders_time_and_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("system");
        nudge(&dir).unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH;
        fs::File::open(&dir).unwrap().set_modified(old).unwrap();
        nudge(&dir).unwrap();
        assert!(fs::metadata(&dir).unwrap().modified().unwrap() > old);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    }
}
