//! What wadd asks of the machine to build and run wadspaces: podman (images,
//! builds, pulls, containers), systemd (the wadspaces' quadlet units) and a
//! download (CI's package index). A trait, so building and running are
//! tested against a fake ([`crate::fake`]).
//!
//! Every failure is the words to show (a `String`): what failed and why.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::{FutureExt, StreamExt};
use serde_json::{Map, Value};
use wad_podman::Podman;
pub use wad_podman::{ExecOut, ImageInfo};
use wad_systemd::Systemd;

pub type Res<T> = Result<T, String>;
/// Lines from a build, as they come.
pub type OnLine = Box<dyn FnMut(&str) + Send>;
/// A download's bytes so far, and in all.
pub type OnBytes = Box<dyn FnMut(u64, u64) + Send>;

/// What a container's status is when there's no such container.
pub const MISSING: &str = "missing";
pub const RUNNING: &str = "running";

#[async_trait]
pub trait Backend: Send + Sync + 'static {
    /// Podman answers.
    async fn available(&self) -> bool;

    /// Until a wadspace's unit or the images may have changed; where nothing
    /// says so, after `every`.
    async fn changed(&self, every: Duration) {
        tokio::time::sleep(every).await;
    }

    // ------------------------------------------------------------ images
    /// An image's id, size, labels and names; None if it isn't here.
    async fn image_info(&self, image: &str) -> Res<Option<ImageInfo>>;
    /// The images that carry a label.
    async fn images_labelled(&self, label: &str) -> Res<Vec<ImageInfo>>;
    /// Builds `tag` from a tar build context (its `Dockerfile`), with these
    /// build arguments and labels; returns the image's id. Dropping the
    /// future stops the build.
    async fn build(
        &self,
        context: Vec<u8>,
        tag: &str,
        args: Map<String, Value>,
        labels: Map<String, Value>,
        on_line: OnLine,
    ) -> Res<String>;
    /// Downloads an image unless it's here (`auth`: an X-Registry-Auth
    /// value); returns its id. Dropping the future stops it.
    async fn pull(&self, reference: &str, auth: Option<String>, on_bytes: OnBytes) -> Res<String>;
    /// Gives an image another name ("repo:tag").
    async fn tag(&self, image: &str, target: &str) -> Res<()>;
    /// Takes a name off an image (the image goes with its last name). False if there was none.
    async fn remove_image(&self, image: &str) -> Res<bool>;
    /// Free space where images are kept, in GB (None: unknown).
    async fn free_gb(&self) -> Option<f64>;
    /// The names of podman's secrets.
    async fn secret_names(&self) -> Res<Vec<String>>;
    /// A secret's value, for wadd's own use (signing in to a registry).
    async fn secret_value(&self, name: &str) -> Res<Option<String>>;
    /// Makes a secret, replacing one of that name (the GitHub sign-in's
    /// token). The value only ever goes to podman.
    async fn create_secret(&self, name: &str, value: &[u8]) -> Res<()>;
    /// Deletes a secret. False if there was none.
    async fn delete_secret(&self, name: &str) -> Res<bool>;
    /// A document from the network (`https://`) or a file (`file://`): CI's package index.
    async fn fetch(&self, url: &str) -> Res<Vec<u8>>;

    // ------------------------------------------------------------ containers
    /// A container's status: running, exited, ... ([`MISSING`]: there's none).
    async fn container_status(&self, name: &str) -> Res<String>;
    /// Every container's status, in one question. An error: podman isn't answering.
    async fn container_statuses(&self) -> Res<HashMap<String, String>>;
    /// A running container's first process, on the machine.
    async fn container_pid(&self, name: &str) -> Res<Option<u32>>;
    /// A container's last lines of output.
    async fn container_logs(&self, name: &str, lines: usize) -> Res<Option<String>>;
    /// Removes a volume (a stream's display, once it's over). False if there
    /// was none; an error while a container still uses it ([`drop_volume`]
    /// waits for them).
    async fn remove_volume(&self, name: &str) -> Res<bool>;
    /// The names of podman's volumes.
    async fn volume_names(&self) -> Res<Vec<String>>;
    /// When a volume was made (None: there's none): which one it is, as one
    /// made again has the same name.
    async fn volume_created(&self, name: &str) -> Res<Option<String>>;
    /// Runs a command in a running container as `user` (a wadspace's
    /// `wadspaces-session switch`): its exit code and output.
    async fn exec(&self, name: &str, user: &str, cmd: &[&str]) -> Res<ExecOut>;
    /// A secret's new value in a running container, at /run/secrets/<secret>
    /// (podman gives a container its secrets as they were when it was made).
    async fn give_secret(&self, container: &str, secret: &str, value: &str) -> Res<()>;
    /// Whether a running wadspace's desktop is up: its nested labwc runs and
    /// answers on its own socket, so it's connected to the compositor wadd
    /// served it and has made its window there.
    async fn desktop_up(&self, name: &str) -> Res<bool>;

    // ------------------------------------------------------------ units
    /// Writes these unit files (name, text) and removes the files named in
    /// `remove`, in the units folder; systemd reloads (quadlet makes their
    /// services) when anything changed. True if it did.
    async fn write_units(&self, files: &[(String, String)], remove: &[String]) -> Res<bool>;
    async fn start(&self, unit: &str) -> Res<()>;
    async fn stop(&self, unit: &str) -> Res<()>;
    /// Forgets a unit's failure (`systemctl reset-failed`).
    async fn reset_failed(&self, unit: &str) -> Res<()>;
}

/// A quadlet volume (`<name>.volume`, its `VolumeName=` `volume`) gone for
/// sure, deterministically: once each of `users` (its containers) has really
/// gone (podman has removed it, polled every `poll` for `wait` at most), the
/// unit files `files` removed and systemd reloaded, the volume's oneshot
/// (`<name>-volume.service`, which stays active) stopped and its failure
/// forgotten, then the volume removed, tried again while podman says it's
/// still in use. What's left, said.
pub async fn drop_volume(
    b: &dyn Backend,
    volume: &str,
    unit: &str,
    files: &[String],
    users: &[String],
    poll: Duration,
    wait: Duration,
) -> Res<()> {
    let deadline = tokio::time::Instant::now() + wait;
    for c in users {
        loop {
            match b.container_status(c).await {
                Ok(s) if s == MISSING => break,
                Ok(_) => {}
                Err(e) => return Err(format!("{c}: {e}")),
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(format!("{c} is still there after {} s, so its volume {volume} stays", wait.as_secs()));
            }
            tokio::time::sleep(poll).await;
        }
    }
    b.write_units(&[], files).await?;
    let oneshot = format!("{}-volume.service", unit.trim_end_matches(".volume"));
    let _ = b.stop(&oneshot).await;
    let _ = b.reset_failed(&oneshot).await;
    let mut tries = 0;
    loop {
        match b.remove_volume(volume).await {
            Ok(_) => return Ok(()),
            Err(e) if tries < 10 && in_use(&e) => {
                tries += 1;
                tokio::time::sleep(poll.max(Duration::from_millis(200))).await;
            }
            Err(e) => return Err(format!("{volume}: {e}")),
        }
    }
}

/// Podman's word for a volume something still uses.
fn in_use(e: &str) -> bool {
    let e = e.to_lowercase();
    e.contains("in use") || e.contains("being used")
}

/// A desktop is up: its labwc's pid file names a live process, and one of
/// its sockets (`$XDG_RUNTIME_DIR/wayland-N`) answers. labwc makes its
/// socket only after its backend has connected to the display under it, and
/// its window comes with the backend's start, a moment later; a socket left
/// from an earlier labwc doesn't answer.
const DESKTOP_UP: &str = r#"p="$(cat /run/wadspaces-labwc.pid 2> /dev/null)" && kill -0 "$p" 2> /dev/null && exec python3 -c '
import glob, socket, sys
for s in glob.glob("/config/.XDG/wayland-[0-9]*"):
    if s.endswith(".lock"):
        continue
    try:
        socket.socket(socket.AF_UNIX).connect(s)
        sys.exit(0)
    except OSError:
        pass
sys.exit(1)'"#;

/// The machine's podman and systemd: rootful and the system manager on a
/// machine, yours (rootless, your user manager) on a laptop. systemd is
/// connected to on first use.
pub struct Real {
    pub podman: Podman,
    systemd: tokio::sync::OnceCell<Systemd>,
    user: bool,
    /// A phone, where a reload takes seconds ([`crate::quick_units`]).
    phone: bool,
    pub units_dir: PathBuf,
    pub start_timeout: Duration,
    http: reqwest::Client,
    /// systemd's word on its units, listened to by [`Backend::changed`].
    units: tokio::sync::Mutex<Option<zbus::MessageStream>>,
    /// Podman's list of images, and when it was last written.
    images: tokio::sync::Mutex<(Option<PathBuf>, Option<std::time::SystemTime>)>,
}

impl Real {
    pub fn new(config: &wad_config::Config, profile: wad_config::Profile) -> Self {
        let d = &config.daemon;
        Self {
            podman: Podman::new(&d.podman_socket),
            systemd: tokio::sync::OnceCell::new(),
            user: profile == wad_config::Profile::User,
            phone: std::env::var("WADOS_PHONE").is_ok_and(|v| v == "1"),
            units_dir: d.units_dir.clone(),
            start_timeout: Duration::from_secs(d.ready_timeout_s.max(30)),
            http: reqwest::Client::new(),
            units: Default::default(),
            images: Default::default(),
        }
    }

    /// Whether podman's list of images was written since this was last asked.
    /// A look at one file's time: podman itself isn't started for it.
    async fn images_written(&self) -> bool {
        let mut i = self.images.lock().await;
        if i.0.is_none() {
            i.0 = self
                .podman
                .graph_root()
                .await
                .ok()
                .flatten()
                .map(|r| PathBuf::from(r).join("overlay-images/images.json"));
        }
        let Some(file) = &i.0 else { return false };
        let at = tokio::fs::metadata(file).await.and_then(|m| m.modified()).ok();
        std::mem::replace(&mut i.1, at) != at
    }

    async fn systemd(&self) -> Res<&Systemd> {
        self.systemd
            .get_or_try_init(|| async { if self.user { Systemd::user().await } else { Systemd::system().await } })
            .await
            .map_err(|e| e.to_string())
    }
}

/// What podman's just saved, on the disk before anything goes on. Podman
/// syncs its list of layers but not each layer's own files: a machine that
/// stops in the next half minute comes back with a listed layer whose `lower`
/// and `link` are empty, and then podman can't list its images at all
/// ("readlink …/overlay: invalid argument"), so nothing builds. Said if it
/// can't be done, never a failure: the image is here.
pub async fn flush_images(podman: &Podman) {
    let root = match podman.graph_root().await {
        Ok(Some(r)) => PathBuf::from(r),
        Ok(None) => return,
        Err(e) => return tracing::warn!("images: not flushed to the disk: {e}"),
    };
    let at = root.clone();
    match tokio::task::spawn_blocking(move || sync_filesystem(&at)).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::warn!("images: {} not flushed to the disk: {e}", root.display()),
        Err(e) => tracing::warn!("images: not flushed to the disk: {e}"),
    }
}

/// Everything written to the filesystem `dir` is on, on the disk.
fn sync_filesystem(dir: &std::path::Path) -> std::io::Result<()> {
    Ok(nix::unistd::syncfs(std::fs::File::open(dir)?)?)
}

fn s(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Writes a secret (`$1`) from the environment, readable as podman makes them.
const GIVE_SECRET: &str = r#"umask 022; mkdir -p /run/secrets && printf %s "$WADOS_SECRET" > "/run/secrets/$1""#;

#[async_trait]
impl Backend for Real {
    async fn changed(&self, every: Duration) {
        /// How often the time of podman's list of images is looked at.
        const IMAGES: Duration = Duration::from_secs(30);
        let mut units = self.units.lock().await;
        if units.is_none()
            // A connection of its own: what isn't read yet holds nothing else up.
            && let Ok(s) = if self.user { Systemd::user().await } else { Systemd::system().await }
        {
            *units = s.unit_changes().await.inspect_err(|e| tracing::warn!("units: {e}")).ok();
        }
        let Some(said) = units.as_mut() else { return tokio::time::sleep(every).await };
        loop {
            tokio::select! {
                m = said.next() => match m {
                    Some(Ok(m)) if wad_systemd::is_unit(&m, "wad-") => {
                        // Several come together, and its container goes with it.
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        while let Some(Some(_)) = said.next().now_or_never() {}
                        return;
                    }
                    Some(_) => {}
                    None => {
                        *units = None;
                        return tokio::time::sleep(every).await;
                    }
                },
                _ = tokio::time::sleep(IMAGES) => if self.images_written().await { return },
            }
        }
    }

    async fn available(&self) -> bool {
        // Socket-activated podman stops its API service after a few idle
        // seconds and starts it again on the next call; a call that lands
        // just as it stops goes unanswered. Asked again before giving up.
        if self.podman.ping().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.podman.ping().await
    }

    async fn image_info(&self, image: &str) -> Res<Option<ImageInfo>> {
        self.podman.image_info(image).await.map_err(s)
    }

    async fn images_labelled(&self, label: &str) -> Res<Vec<ImageInfo>> {
        self.podman.images_labelled(label).await.map_err(s)
    }

    async fn build(
        &self,
        context: Vec<u8>,
        tag: &str,
        args: Map<String, Value>,
        labels: Map<String, Value>,
        mut on_line: OnLine,
    ) -> Res<String> {
        let id = self.podman.build(context, tag, &args, &labels, |l| on_line(l)).await.map_err(s)?;
        flush_images(&self.podman).await;
        if !id.is_empty() {
            return Ok(id);
        }
        // An answer without the id line: the image under its name says.
        Ok(self.podman.image_info(tag).await.map_err(s)?.map(|i| i.id).unwrap_or_default())
    }

    async fn pull(&self, reference: &str, auth: Option<String>, on_bytes: OnBytes) -> Res<String> {
        let id = self.podman.pull(reference, auth.as_deref(), on_bytes).await.map_err(s)?;
        flush_images(&self.podman).await;
        Ok(id)
    }

    async fn tag(&self, image: &str, target: &str) -> Res<()> {
        self.podman.tag(image, target).await.map_err(s)
    }

    async fn remove_image(&self, image: &str) -> Res<bool> {
        self.podman.remove_image(image).await.map_err(s)
    }

    async fn free_gb(&self) -> Option<f64> {
        let root = self.podman.graph_root().await.ok().flatten().map(PathBuf::from);
        let path = root.filter(|r| r.is_dir()).unwrap_or_else(|| "/".into());
        let st = nix::sys::statvfs::statvfs(&path).ok()?;
        Some(st.blocks_available() as f64 * st.fragment_size() as f64 / 1e9)
    }

    async fn secret_names(&self) -> Res<Vec<String>> {
        self.podman.secret_names().await.map_err(s)
    }

    async fn secret_value(&self, name: &str) -> Res<Option<String>> {
        self.podman.secret_value(name).await.map_err(s)
    }

    async fn create_secret(&self, name: &str, value: &[u8]) -> Res<()> {
        self.podman.create_secret(name, value).await.map_err(s)
    }

    async fn delete_secret(&self, name: &str) -> Res<bool> {
        self.podman.delete_secret(name).await.map_err(s)
    }

    async fn fetch(&self, url: &str) -> Res<Vec<u8>> {
        if let Some(path) = url.strip_prefix("file://") {
            return std::fs::read(path).map_err(|e| format!("{path}: {e}"));
        }
        let res =
            self.http.get(url).timeout(Duration::from_secs(15)).send().await.map_err(|e| format!("{url}: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("{url}: HTTP {}", res.status()));
        }
        Ok(res.bytes().await.map_err(|e| format!("{url}: {e}"))?.to_vec())
    }

    async fn container_status(&self, name: &str) -> Res<String> {
        self.podman.container_status(name).await.map_err(s)
    }

    async fn container_statuses(&self) -> Res<HashMap<String, String>> {
        // Asked again before giving up, as in `available`.
        if let Ok(all) = self.podman.container_statuses().await {
            return Ok(all);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        self.podman.container_statuses().await.map_err(s)
    }

    async fn container_pid(&self, name: &str) -> Res<Option<u32>> {
        let info = self.podman.inspect_container(name).await.map_err(s)?;
        Ok(info
            .and_then(|i| i.pointer("/State/Pid").and_then(Value::as_u64))
            .filter(|p| *p > 0)
            .and_then(|p| u32::try_from(p).ok()))
    }

    async fn container_logs(&self, name: &str, lines: usize) -> Res<Option<String>> {
        self.podman.container_logs(name, lines).await.map_err(s)
    }

    async fn remove_volume(&self, name: &str) -> Res<bool> {
        self.podman.remove_volume(name).await.map_err(s)
    }

    async fn volume_names(&self) -> Res<Vec<String>> {
        self.podman.volume_names().await.map_err(s)
    }

    async fn volume_created(&self, name: &str) -> Res<Option<String>> {
        self.podman.volume_created(name).await.map_err(s)
    }

    async fn exec(&self, name: &str, user: &str, cmd: &[&str]) -> Res<ExecOut> {
        self.podman.exec(name, user, cmd, &[]).await.map_err(s)
    }

    async fn give_secret(&self, container: &str, secret: &str, value: &str) -> Res<()> {
        // In its environment, not its words, which any process could read.
        // Written in place: the file is a mount, so another can't be moved over it.
        let cmd = ["sh", "-c", GIVE_SECRET, "sh", secret];
        let out = self.podman.exec(container, "root", &cmd, &[("WADOS_SECRET", value)]).await.map_err(s)?;
        match out.code {
            0 => Ok(()),
            _ => Err(out.stderr.trim().to_string()),
        }
    }

    async fn desktop_up(&self, name: &str) -> Res<bool> {
        let out = self.podman.exec(name, "abc", &["sh", "-c", DESKTOP_UP], &[]).await.map_err(s)?;
        Ok(out.code == 0)
    }

    async fn write_units(&self, files: &[(String, String)], remove: &[String]) -> Res<bool> {
        let changed = write_unit_files(&self.units_dir, files, remove)?;
        if changed {
            if self.phone && !self.user {
                match crate::quick_units::apply(self.systemd().await?, files, remove).await {
                    Ok(()) => return Ok(true),
                    Err(e) => tracing::info!("reloading systemd: {e}"),
                }
            }
            self.systemd().await?.reload().await.map_err(s)?;
        }
        Ok(changed)
    }

    async fn start(&self, unit: &str) -> Res<()> {
        self.systemd().await?.start(unit, self.start_timeout).await.map_err(s)
    }

    async fn stop(&self, unit: &str) -> Res<()> {
        self.systemd().await?.stop(unit, Duration::from_secs(120)).await.map_err(s)
    }

    async fn reset_failed(&self, unit: &str) -> Res<()> {
        self.systemd().await?.reset_failed(unit).await.map_err(s)
    }
}

/// The unit files in `dir` as asked: each of `files` written (atomically,
/// when its text changed), each of `remove` gone. True if anything changed.
pub fn write_unit_files(dir: &std::path::Path, files: &[(String, String)], remove: &[String]) -> Res<bool> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut changed = false;
    for (name, text) in files {
        if name.contains('/') || name.starts_with('.') {
            return Err(format!("not a unit's name: {name:?}"));
        }
        let path = dir.join(name);
        if std::fs::read_to_string(&path).ok().as_deref() == Some(text.as_str()) {
            continue;
        }
        let tmp = dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, text)
            .and_then(|_| std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o644)))
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        changed = true;
    }
    for name in remove.iter().filter(|n| !n.contains('/') && !files.iter().any(|(f, _)| f == *n)) {
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => changed = true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", dir.join(name).display())),
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folders_filesystem_is_flushed_and_a_missing_one_said() {
        let d = tempfile::tempdir().unwrap();
        sync_filesystem(d.path()).unwrap();
        assert!(sync_filesystem(&d.path().join("gone")).is_err());
    }

    #[test]
    fn unit_files_are_written_once_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let files = vec![("wad-a.container".to_string(), "[Container]\n".to_string())];
        assert!(write_unit_files(d.path(), &files, &[]).unwrap());
        // The same again: nothing to reload.
        assert!(!write_unit_files(d.path(), &files, &[]).unwrap());
        assert!(write_unit_files(d.path(), &[], &["wad-a.container".into()]).unwrap());
        assert!(!d.path().join("wad-a.container").exists());
        assert!(!write_unit_files(d.path(), &[], &["wad-a.container".into()]).unwrap());
        assert!(write_unit_files(d.path(), &[("../x".into(), String::new())], &[]).is_err());
    }
}
