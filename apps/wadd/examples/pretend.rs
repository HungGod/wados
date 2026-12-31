//! wadd on a machine that's all in memory (fake.rs): wadspaces build in a
//! moment and run nothing, and each one's window is a `foot` in a colour of
//! its own. For trying the shell where podman can't run
//! (`TRY_PRETEND=1 apps/wados-shell/dev/try.sh`).
//!
//! `PRETEND_PHONE=<folder of launchers>`: as on a phone, where a wadspace's
//! window is its home screen (wadspaces-home, on PATH), through a socket made
//! for its sandbox as a real one's is (mobile/scripts/try.sh).
//!
//!   cargo run -p wadd --example pretend -- <wadd.toml> <socket> <state dir>
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wad_config::{Config, Profile};
use wad_gen::{BASE_IMAGE, labels};
use wadd::fake::{Fake, FakeHands};
use wadd::screen::{Compositor, Guard, Hands, Running};

/// The second: the processes whose session bus was asked for.
struct Windows(FakeHands, Mutex<Vec<u32>>);

/// A wadspace's windows (one per display, as its own labwc draws), gone with its socket.
struct Window(Vec<Child>);

impl Drop for Window {
    fn drop(&mut self) {
        for c in &mut self.0 {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// A wadspace on a phone: its home screen on a socket of its own.
fn phone(comp: &Compositor, socket: &Path, app_id: &str, instance: &str, launchers: &str) -> Result<Guard, String> {
    use wad_wayland::security_context::{Labels, Sandbox, listen};
    let sandbox = Sandbox { engine: wad_gen::units::SANDBOX_ENGINE, app_id, instance_id: instance };
    let guard = listen(&comp.socket, socket, &sandbox, None, &Labels { socket: None, file: None })?;
    let id = app_id.rsplit('.').next().unwrap_or(app_id);
    let n = id.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
    let art = ["aurora", "dunes", "fjord", "lagoon", "tide", "koi"][n % 6];
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/wallpapers/art");
    let home = Command::new("dbus-run-session")
        .args(["--", "wadspaces-home"])
        .env("WAYLAND_DISPLAY", socket)
        .env("TITLE", id)
        .env("WALLPAPER", format!("{root}/{art}.svg"))
        .env("DESKTOP_DIR", launchers)
        .env("WADOS_PHONE", "1")
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("wadspaces-home: {e}"))?;
    Ok(Box::new((guard, Window(vec![home]))))
}

impl Hands for Windows {
    fn prepare(&self, dir: &Path) -> Result<(), String> {
        self.0.prepare(dir)
    }

    fn listen(&self, comp: &Compositor, socket: &Path, app_id: &str, instance: &str) -> Result<Guard, String> {
        if let Ok(launchers) = std::env::var("PRETEND_PHONE") {
            return phone(comp, socket, app_id, instance, &launchers);
        }
        let _quiet = self.0.listen(comp, socket, app_id, instance)?;
        let hue =
            app_id.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into())).wrapping_mul(2_654_435_761)
                >> 8;
        let colour = format!("{:02x}{:02x}{:02x}", 30 + hue % 90, 30 + hue / 90 % 90, 60 + hue / 8100 % 90);
        let per: u32 = std::env::var("PRETEND_WINDOWS").ok().and_then(|n| n.parse().ok()).unwrap_or(1);
        let foot = || {
            Command::new("foot")
                .args(["--app-id", app_id, "--title", app_id, "-o", &format!("colors.background={colour}")])
                .args(["sh", "-c", &format!("echo; echo '   {app_id}'; exec sleep infinity")])
                .env("WAYLAND_DISPLAY", &comp.socket)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("foot: {e}"))
        };
        let feet = (0..per).map(|_| foot()).collect::<Result<Vec<_>, String>>()?;
        Ok(Box::new(Window(feet)))
    }

    fn remove(&self, socket: &Path) {
        self.0.remove(socket)
    }

    fn bind_pulse(&self, src: &Path, dst: &Path) -> Result<(), String> {
        self.0.bind_pulse(src, dst)
    }

    fn unbind_pulse(&self, dst: &Path) {
        self.0.unbind_pulse(dst)
    }

    fn bridge(&self, comp: &Compositor, id: &str, pid: u32) -> Result<Box<dyn Running>, String> {
        self.0.bridge(comp, id, pid)
    }

    /// `PRETEND_BUSES=<socket>:<socket>`: the session buses of the wadspaces, as they open.
    fn session_bus(&self, pid: u32) -> Result<(UnixStream, u32), String> {
        let all = std::env::var("PRETEND_BUSES").unwrap_or_default();
        let mut seen = self.1.lock().unwrap();
        let n = seen.iter().position(|p| *p == pid).unwrap_or_else(|| {
            seen.push(pid);
            seen.len() - 1
        });
        let bus = all.split(':').filter(|s| !s.is_empty()).nth(n).ok_or("no session bus here")?;
        // SAFETY: getuid can't fail.
        Ok((UnixStream::connect(bus).map_err(|e| e.to_string())?, unsafe { libc::getuid() }))
    }
}

fn main() {
    let mut args = std::env::args().skip(1).map(PathBuf::from);
    let mut next = || args.next().expect("pretend <wadd.toml> <socket> <state dir>");
    let (file, socket, state) = (next(), next(), next());
    let mut config = Config::load(Profile::User, &[file]).expect("wadd.toml");
    config.daemon.state_dir = state;
    let fake = Fake::new();
    fake.add_image(BASE_IMAGE, &[(labels::ABI, "fedora44.1"), (labels::EXTRAS, "1")]);
    // PRETEND_FAIL=<part of a Dockerfile>: builds with it fail (Activity's errors).
    if let Ok(f) = std::env::var("PRETEND_FAIL") {
        let mut st = fake.state.lock().unwrap();
        st.fail_builds.push(f);
        st.fail_lines = vec!["No match for argument: made-up-package".into(), "Error: Unable to find a match".into()];
    }
    let parts = wadd::Parts {
        backend: Arc::new(fake),
        hands: Arc::new(Windows(FakeHands::default(), Mutex::default())),
        poll: Duration::from_millis(50),
        sample: Some(Duration::from_millis(100)),
    };
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio");
    rt.block_on(async {
        let logs = wadd::logbuf::LogBuffer::new(100);
        let server = wadd::Server::with_parts(Profile::User, config, wadd::Listen::Path(socket), logs, parts);
        server.expect("wadd").serve().await.expect("serving");
    });
}
