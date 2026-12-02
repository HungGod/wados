//! wadd's API (`/v1` on `/run/wadd/wadd.sock`) as types: what the shell, the
//! machine's apps and (over the tailnet) the phone send and get back.
//!
//! The documents themselves are `wad_model`'s: a [`wad_model::Wadspace`] goes
//! over the wire as it's saved. Edits are [`wad_model::edit::Op`]s, applied
//! by wadd (`POST /v1/ops`), so every surface edits the same way.

pub mod account;
pub mod bluetooth;
mod error;
pub mod github;
pub mod install;
pub mod network;
pub mod notice;
pub mod peers;
pub mod signin;
pub mod storage;
pub mod streams;
pub mod tailnet;
pub mod updates;

pub use account::{
    AccountLink, AccountState, SecretFile, SecretFileAnswer, SecretFileAsk, SecretFileAskKind, SecretFileKeep,
    SecretFiles, SecretOrigin,
};
pub use bluetooth::{Bluetooth, BtAnswer, BtAsk, BtDevice, BtKind, BtPrompt};
pub use error::{ApiError, ErrorCode};
pub use github::{GithubAccount, Repo, SignInRequest};
pub use install::{
    DiscAdd, Install, InstallDisk, InstallRequest, Setup, SetupDesign, SetupStep, SteamAccount, SteamGame, SteamPush,
    SteamSignIn,
};
pub use network::{
    Ethernet, ExitNode, ExitNodeChoice, Network, Switch, WifiBand, WifiConnect, WifiForget, WifiNetwork,
};
pub use notice::NoticeAction;
pub use peers::PeerInfo;
pub use signin::SignInProvider;
pub use storage::{Storage, WadspaceStorage};
pub use streams::{Availability, StreamInfo, StreamList, StreamRequest, StreamShare, StreamsAvailability};
pub use tailnet::{
    Answer, DeviceKind, DriveState, RemoteHello, RemoteMachine, RemoteNotice, RemoteTrust, Tailnet, TailnetAsk,
    TailnetDevice, TailnetState, TrustAnswer, TrustBook,
};
pub use updates::{Base, Bases, UpdateProgress, UpdateSource, Updates, Version};

/// The edits themselves (wad_model's), for callers that only depend on wad-proto.
pub mod wad_model_op {
    pub use wad_model::edit::{Library, Op, Payload};
}

/// The documents and machines (wad_model's), for callers that only depend on wad-proto.
pub mod wad_model_doc {
    pub use wad_model::{Peer, PeerKind, Wadspace};
}

/// What builds, runs and jobs are made of (wad_model's), for callers that only depend on wad-proto.
pub mod wad_model_run {
    pub use wad_model::{BuildState, Built, Job, JobStage, JobStatus, PartState, Phase, RunState, SessionDisplay};
}

use serde::{Deserialize, Serialize};
use wad_model::edit::{Library, Op};
use wad_model::{BuildState, Job, RunState, SessionDisplay, Wadspace};

/// Whose wadd this is: a machine's (root, the system's podman) or a laptop's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profile {
    System,
    User,
}

/// The machine wadd runs on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineInfo {
    /// Its stable id (`<id>.wadspaces.com`).
    pub id: String,
    pub name: String,
    /// wadd's version.
    pub version: String,
    pub profile: Profile,
}

/// `GET /v1/agents`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Agents {
    pub agents: Vec<wad_model::agents::Agent>,
    pub sandboxes: Vec<wad_model::agents::Sandbox>,
}

/// Where an allowed sandbox is shown: here, in a window, or streamed to
/// whoever accepted it (a phone, another machine).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentDisplay {
    /// A window on this machine's screen: the person is here.
    #[default]
    Local,
    /// Streamed (privately, over the tailnet) to the accepter's `share`.
    Stream,
}

/// `POST /v1/agents`, a word to one (`.../say`), and an `allow`: where its
/// sandbox is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSend {
    #[serde(default)]
    pub ws: String,
    /// None for the actions (`{}`): only `say` has any.
    #[serde(default)]
    pub text: String,
    /// `allow`: a window here, or streamed to the caller.
    #[serde(default)]
    pub display: AgentDisplay,
}

/// `POST /v1/agents/{id}/allow`: the sandbox made, and how to watch it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAllowed {
    /// Its wadspace (`sandbox-1`).
    pub sandbox: String,
    /// Its stream's one-tap link, when it was allowed to be streamed (the
    /// person isn't at this machine's screen).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<crate::StreamShare>,
}

#[cfg(test)]
mod agent_wire {
    use super::AgentSend;

    #[test]
    fn an_action_is_an_empty_body() {
        let a: AgentSend = serde_json::from_str("{}").expect("Allow, Stop and Ship send {}");
        assert_eq!((a.ws.as_str(), a.text.as_str()), ("", ""));
        assert_eq!(a.display, super::AgentDisplay::Local, "a window here, unless it says");
        let a: AgentSend = serde_json::from_str(r#"{"display":"stream"}"#).unwrap();
        assert_eq!(a.display, super::AgentDisplay::Stream);
    }
}

/// A verdict on a checklist's item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemMark {
    pub item: String,
    pub verdict: Option<wad_model::agents::Verdict>,
    #[serde(default)]
    pub note: String,
}

/// `GET|POST /v1/server`: server mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub on: bool,
}

/// `POST /v1/focus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FocusRequest {
    pub ws: String,
    pub minutes: u32,
}

/// `POST /v1/ops`: one edit, as the spike's actions are.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpRequest {
    pub op: Op,
}

/// What an edit did (`POST /v1/ops`, `POST /v1/undo/{id}`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpResult {
    /// The wadspaces it changed.
    pub changed: Vec<String>,
    /// What it made (a wadspace, a tag, a key, a command…), by id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<String>,
    /// Its Undo, for the toast's button (`POST /v1/undo/{id}`), while wadd keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<String>,
    /// What to tell the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toast: Option<String>,
    /// What a changed wadspace's image is made of changed (it's out of date once built).
    pub needs_build: bool,
}

/// A line of wadd's log (`GET /v1/logs`), secrets taken out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    /// Milliseconds since the epoch.
    pub time: u64,
    pub level: String,
    pub target: String,
    pub message: String,
}

/// How a toast looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Info,
    Ok,
    Warn,
    Error,
}

/// What changed, on `GET /v1/events` (server-sent events, one JSON each). A
/// new watcher gets the present first: the machine, the library, every
/// wadspace's state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    Machine(MachineInfo),
    /// Everything the machine keeps: its wadspaces, tags, keys, web apps.
    Library(Box<Library>),
    /// One wadspace's document, as it is now.
    Wadspace(Box<Wadspace>),
    /// A wadspace deleted for good (out of the Trash).
    WadspaceGone {
        id: String,
    },
    /// Something to tell the person (a toast, and in the bell's
    /// Notifications), with an Undo when it took something out. The rest
    /// came in phase 8 ([`notice`]), each optional: a notice without them is
    /// a toast, as before (what [`Event::notice`] makes).
    Notice {
        level: Level,
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        undo: Option<String>,
        /// A line or two under the title.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        body: Option<String>,
        /// A Lucide icon's name (`rotate-ccw`, `bluetooth`…); none: the level's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
        /// A button beside the Undo (Restart, Open Settings…).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        action: Option<NoticeAction>,
        /// Shown as a toast too, not only in Notifications.
        #[serde(default = "notice::yes", skip_serializing_if = "notice::is_yes")]
        toast: bool,
    },
    /// A job (a wadspace's build) as it is now: its stages, progress and the last of its log.
    /// Nested under `job`: a job has a `kind` of its own (build…), which would clash with the tag.
    Job {
        job: Box<JobInfo>,
    },
    /// Lines a job printed, from line `from` on (`GET /v1/jobs/{id}?since=` has them all).
    JobLines {
        id: String,
        from: u64,
        lines: Vec<String>,
    },
    /// A finished job forgotten (only the last few are kept).
    JobGone {
        id: String,
    },
    /// A wadspace's image on this machine: built, out of date, or never.
    Build(Box<WadspaceBuild>),
    /// A wadspace's run on this machine: how far it is, and how it's shown.
    Run(Box<WadspaceRun>),
    /// The screen wadd puts wadspaces on (the compositor it found, or none).
    Screen(ScreenInfo),
    /// The tailnet as it is now: this machine on it, its devices, the ones asking.
    Tailnet(Tailnet),
    /// My machines on the tailnet, as `GET /v1/peers` has them (nested: a list can't sit beside the tag).
    Peers {
        peers: Vec<PeerInfo>,
    },
    /// The GitHub account wadd has a token for; none: signed out (nested, as `peers`).
    Github {
        account: Option<GithubAccount>,
    },
    /// The machine's link to its WadSpaces account, as `GET /v1/account` has it.
    Account(AccountLink),
    /// The secret files and what's asked about them, as `GET /v1/secret-files` has them.
    SecretFiles(SecretFiles),
    /// A sign-in waiting in the browser: the shell opens `url` in WadBrowser
    /// (`code`: the one to type there, GitHub's device code). The present until its `signInDone`.
    SignIn {
        provider: SignInProvider,
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
    /// That sign-in is over (signed in, failed or cancelled): its window closes.
    SignInDone {
        provider: SignInProvider,
    },
    /// The streams here and which modes can start, as `GET /v1/streams` has
    /// them ([`StreamList`]'s fields: nested, as `peers`). Never a key or password.
    Streams {
        streams: Vec<StreamInfo>,
        available: StreamsAvailability,
    },
    /// Wi-Fi, ethernet, airplane mode and the exit node, as `GET /v1/network` has them.
    Network(Box<Network>),
    /// Bluetooth and its devices, as `GET /v1/bluetooth` has them.
    Bluetooth(Box<Bluetooth>),
    /// What pairing asks now (the shell's dialog); none: nothing (answered,
    /// cancelled, timed out). Nested: a prompt has a `kind` of its own.
    BtPrompt {
        prompt: Option<BtPrompt>,
    },
    /// WadOS's own image: running, found, staged, as `GET /v1/update` has it.
    Updates(Box<Updates>),
    /// The disk, as `GET /v1/storage` has it.
    Storage(Box<Storage>),
    /// Every agent and sandbox, as `GET /v1/agents` has them.
    Agents(Box<Agents>),
    /// Server mode on or off.
    Server {
        on: bool,
    },
    /// The focus on now, as `GET /v1/focus` has it; none: none. Nested, as `peers`.
    Focus {
        focus: Option<wad_model::Focus>,
    },
}

impl Event {
    /// Events whose latest is the present (a new watcher gets it): by this key.
    pub fn latest_key(&self) -> Option<String> {
        match self {
            Event::Machine(_) => Some("machine".into()),
            Event::Job { job } => Some(format!("job:{}", job.job.id)),
            Event::Build(b) => Some(format!("build:{}", b.id)),
            Event::Run(r) => Some(format!("run:{}", r.id)),
            Event::Screen(_) => Some("screen".into()),
            Event::Tailnet(_) => Some("tailnet".into()),
            Event::Peers { .. } => Some("peers".into()),
            Event::Github { .. } => Some("github".into()),
            Event::Account(_) => Some("account".into()),
            Event::SecretFiles(_) => Some("secretFiles".into()),
            Event::SignIn { provider, .. } => Some(format!("signIn:{provider}")),
            Event::Streams { .. } => Some("streams".into()),
            Event::Network(_) => Some("network".into()),
            Event::Bluetooth(_) => Some("bluetooth".into()),
            Event::BtPrompt { .. } => Some("btPrompt".into()),
            Event::Updates(_) => Some("updates".into()),
            Event::Storage(_) => Some("storage".into()),
            Event::Focus { .. } => Some("focus".into()),
            Event::Server { .. } => Some("server".into()),
            Event::Agents(_) => Some("agents".into()),
            Event::Library(_)
            | Event::Wadspace(_)
            | Event::WadspaceGone { .. }
            | Event::Notice { .. }
            | Event::JobLines { .. }
            | Event::JobGone { .. }
            | Event::SignInDone { .. } => None,
        }
    }

    /// The present this event ends (a new watcher doesn't get it any more): a sign-in's, when it's done.
    pub fn ends_key(&self) -> Option<String> {
        match self {
            Event::SignInDone { provider } => Some(format!("signIn:{provider}")),
            _ => None,
        }
    }
}

// ------------------------------------------------------------ jobs

/// A job as it is now (`GET /v1/jobs`, the `job` event): wad_model's
/// [`Job`] with only the last of its log in `log`, and how many lines it
/// has printed in all.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobInfo {
    #[serde(flatten)]
    pub job: Job,
    pub line_count: u64,
}

/// `GET /v1/jobs/{id}?since=n`: a job, and its lines from line `from` on
/// (as many as wadd still keeps in memory; the rest are in its log file).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobLog {
    pub job: JobInfo,
    pub from: u64,
    pub lines: Vec<String>,
}

// ------------------------------------------------------------ builds

/// A wadspace's image on this machine (the `build` event, `GET /v1/builds`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WadspaceBuild {
    pub id: String,
    /// Built, update (it runs the image it built last meanwhile) or never; and that image's size.
    #[serde(flatten)]
    pub state: BuildState,
    /// What its image is made of now: `set:<key>`, or `base` (the base as it is).
    pub layer: String,
    /// The image it runs when it's opened (none: it can't be, yet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The build making its image, while one is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
    /// What it has that isn't packaged for Fedora yet: its image is built without these.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unpackaged: Vec<String>,
}

/// `POST /v1/wadspaces/{id}/build`: its image as it is now, and the build
/// started (or the one already making it); none when it's built already.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildAnswer {
    pub state: WadspaceBuild,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<JobInfo>,
}

// ------------------------------------------------------------ runs

/// `POST /v1/wadspaces/{id}/open`: how it's shown. `screen` (full screen),
/// `window` or `background` (started, its window minimized): the shell
/// places it. `stream` is a later phase's.
///
/// `file` (phase 8's Open with): a file or folder to open it with, for this
/// run only: a path on this machine (`~/…` or absolute, in the person's
/// home), or on `machine` (one of my other machines, over Taildrive). One
/// that isn't running opens with it mounted at `~/Desktop/<its name>` (a
/// copy, from another machine); one that's running has it copied there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenRequest {
    pub display: SessionDisplay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Whose `file` it is (a machine's id); none: this machine's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// How many windows its desktop draws in a window or the background
    /// (Add a display): none, as many as it has (one when it opens). One
    /// that's running with another number starts again with this one. Full
    /// screen it always draws one per display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<u32>,
}

impl OpenRequest {
    pub fn new(display: SessionDisplay) -> Self {
        Self { display, file: None, machine: None, windows: None }
    }
}

/// A wadspace's run on this machine (the `run` event, `GET /v1/runs`):
/// wad_model's [`RunState`] (idle, starting, waiting for its desktop,
/// ready, stopping, error; since when; what it's doing or what went wrong)
/// and how it's shown, which the shell follows to place its window (full
/// screen, a window, minimized). Wadd never places windows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WadspaceRun {
    pub id: String,
    #[serde(flatten)]
    pub state: RunState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<SessionDisplay>,
    /// How many windows its desktop draws (one per display full screen;
    /// one in a window, unless displays were added); none until it's started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub windows: Option<u32>,
}

// ------------------------------------------------------------ the screen

/// `PUT /v1/screen/session`: the shell, as it starts, tells wadd its
/// compositor: its Wayland socket (an absolute path), whose session it is,
/// and how many displays it has (a wadspace opened on the screen draws one
/// window per display; sent again when they change).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSession {
    pub wayland_socket: String,
    pub uid: u32,
    #[serde(default = "one_monitor")]
    pub monitors: u32,
}

fn one_monitor() -> u32 {
    1
}

/// Where wadd found the compositor it serves wadspaces on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenFrom {
    /// The shell said (`PUT /v1/screen/session`).
    Shell,
    /// `[display] socket` in wadd's configuration.
    Config,
    /// The newest `wayland-*` in `[display] runtime_dir`.
    RuntimeDir,
    /// Nowhere: no wadspace can be shown.
    None,
}

/// The screen (the `screen` event, `GET /v1/screen`): the compositor wadd
/// serves wadspaces on, and the wadspaces it serves now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socket: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<u32>,
    pub from: ScreenFrom,
    /// Wadspaces with a socket of their own on it now.
    pub served: Vec<String>,
    /// How many displays the shell said it has (1 until it does).
    #[serde(default = "one_monitor")]
    pub monitors: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use wad_model::{Built, Phase};

    #[test]
    fn builds_runs_and_the_screen_are_the_present_by_wadspace() {
        let run = WadspaceRun {
            id: "studio".into(),
            state: RunState { phase: Phase::Ready, since: 5, ..Default::default() },
            display: Some(SessionDisplay::Window),
            windows: Some(1),
        };
        let e = Event::Run(Box::new(run.clone()));
        let json = serde_json::to_value(&e).unwrap();
        // Flat: the shell reads phase and display side by side.
        assert_eq!(json["kind"], "run");
        assert_eq!(json["phase"], "ready");
        assert_eq!(json["display"], "window");
        assert_eq!(serde_json::from_value::<Event>(json).unwrap(), e);
        assert_eq!(e.latest_key().as_deref(), Some("run:studio"));

        let build = WadspaceBuild {
            id: "studio".into(),
            state: BuildState { built: Built::Update, size_mb: 1200 },
            layer: "set:0123456789ab".into(),
            image: Some("localhost/wados-set-00aa00aa00aa:latest".into()),
            job: None,
            unpackaged: vec![],
        };
        let json = serde_json::to_value(Event::Build(Box::new(build.clone()))).unwrap();
        assert_eq!((json["built"].as_str(), json["sizeMb"].as_u64()), (Some("update"), Some(1200)));
        assert_eq!(Event::Build(Box::new(build)).latest_key().as_deref(), Some("build:studio"));

        let screen =
            Event::Screen(ScreenInfo { socket: None, uid: None, from: ScreenFrom::None, served: vec![], monitors: 1 });
        assert_eq!(screen.latest_key().as_deref(), Some("screen"));
        // A job's lines aren't the present: its state is.
        assert_eq!(Event::JobLines { id: "j".into(), from: 0, lines: vec![] }.latest_key(), None);
        let open: OpenRequest = serde_json::from_str(r#"{"display": "background"}"#).unwrap();
        assert_eq!(open, OpenRequest::new(SessionDisplay::Background));
        let with: OpenRequest = serde_json::from_str(r#"{"display": "screen", "file": "~/notes.txt"}"#).unwrap();
        assert_eq!(with.file.as_deref(), Some("~/notes.txt"));
        let more: OpenRequest = serde_json::from_str(r#"{"display": "window", "windows": 2}"#).unwrap();
        assert_eq!(more.windows, Some(2));
        assert_eq!(
            serde_json::to_value(OpenRequest::new(SessionDisplay::Screen)).unwrap(),
            serde_json::json!({"display": "screen"})
        );
        let s: ScreenSession =
            serde_json::from_str(r#"{"waylandSocket": "/run/user/1000/wayland-0", "uid": 1000}"#).unwrap();
        assert_eq!(s.uid, 1000);
    }

    #[test]
    fn a_job_event_comes_back_as_one() {
        // A job has a `kind` of its own; the event's tag mustn't meet it.
        let job: Job = serde_json::from_value(serde_json::json!({
            "id": "j1", "kind": "build", "status": "running", "title": "Building Studio",
            "subject": "studio", "progress": 0.5, "startedAt": 10, "source": "machine", "visible": true,
        }))
        .unwrap();
        let e = Event::Job { job: Box::new(JobInfo { job, line_count: 3 }) };
        let json = serde_json::to_string(&e).unwrap();
        assert_eq!(serde_json::from_str::<Event>(&json).unwrap(), e);
        assert_eq!(e.latest_key().as_deref(), Some("job:j1"));
    }
}
