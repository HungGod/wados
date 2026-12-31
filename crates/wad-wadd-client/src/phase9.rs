//! The installer stick and first boot (`/v1/install`, `/v1/setup`).

use serde_json::json;
use wad_proto::{Install, InstallRequest, JobInfo, Setup, SetupDesign, SetupStep};

use crate::{Failure, Wadd};

impl Wadd {
    /// The disks and the install under way (`GET /v1/install`); 404 off a stick.
    pub async fn install(&self) -> Result<Install, Failure> {
        self.get("/v1/install").await
    }

    /// Erases the disk and installs (`POST /v1/install`): an Install job.
    pub async fn install_start(&self, req: &InstallRequest) -> Result<JobInfo, Failure> {
        self.post("/v1/install", req).await
    }

    /// Where Set up WadSpaces is (`GET /v1/setup`).
    pub async fn setup(&self) -> Result<Setup, Failure> {
        self.get("/v1/setup").await
    }

    /// Set up goes to a step (`PUT /v1/setup`).
    pub async fn setup_step(&self, step: SetupStep) -> Result<Setup, Failure> {
        self.put("/v1/setup", &json!({ "step": step })).await
    }

    /// Set up's last step, Install or Skip (`POST /v1/setup/design`).
    pub async fn setup_design(&self, starter: bool, nvidia: bool) -> Result<Setup, Failure> {
        self.post("/v1/setup/design", &SetupDesign { starter, nvidia }).await
    }

    /// Starts a focus (`POST /v1/focus`).
    pub async fn focus_start(&self, ws: &str, minutes: u32) -> Result<wad_model::Focus, Failure> {
        self.post("/v1/focus", &wad_proto::FocusRequest { ws: ws.into(), minutes }).await
    }

    /// Has something that plays in a wadspace pause, go on, or go to the next (`POST /v1/media`).
    pub async fn player(&self, req: &wad_proto::PlayerRequest) -> Result<(), Failure> {
        self.act(reqwest::Method::POST, "/v1/media", Some(req)).await
    }

    /// Keeps a disc on this machine (`POST /v1/discs`): a job.
    pub async fn disc_add(&self, path: &str, push: bool) -> Result<JobInfo, Failure> {
        self.post("/v1/discs", &wad_proto::DiscAdd { path: path.into(), push }).await
    }

    /// A disc off this machine (`DELETE /v1/discs/{id}`): its file, and the
    /// gamespaces' variants of it. One pushed stays in the account's packages.
    pub async fn disc_remove(&self, id: &str) -> Result<(), Failure> {
        self.act(reqwest::Method::DELETE, &format!("/v1/discs/{id}"), None::<&()>).await
    }

    /// The Steam accounts signed in here (`GET /v1/steam`).
    pub async fn steam(&self) -> Result<Vec<wad_proto::SteamAccount>, Failure> {
        self.get("/v1/steam").await
    }

    /// Signs in to a Steam account (`POST /v1/steam/signin`): a job.
    pub async fn steam_signin(&self, name: &str) -> Result<JobInfo, Failure> {
        self.post("/v1/steam/signin", &wad_proto::SteamSignIn { name: name.into() }).await
    }

    /// Pushes games to the account's packages (`POST /v1/steam/push`): a job.
    pub async fn steam_push(&self, account: &str, games: Vec<String>) -> Result<JobInfo, Failure> {
        self.post("/v1/steam/push", &wad_proto::SteamPush { account: account.into(), games }).await
    }

    /// What's plugged in by USB (`GET /v1/usb`).
    pub async fn usb(&self) -> Result<wad_proto::Usb, Failure> {
        self.get("/v1/usb").await
    }

    /// Gives a device to a wadspace, or (none) takes it back (`POST /v1/usb/use`).
    pub async fn usb_use(&self, key: &str, ws: Option<String>) -> Result<wad_proto::Usb, Failure> {
        self.post("/v1/usb/use", &wad_proto::UsbUse { key: key.into(), ws }).await
    }

    /// Server mode (`GET /v1/server`).
    pub async fn server(&self) -> Result<wad_proto::Server, Failure> {
        self.get("/v1/server").await
    }

    /// Server mode on or off (`POST /v1/server`).
    pub async fn server_set(&self, on: bool) -> Result<wad_proto::Server, Failure> {
        self.post("/v1/server", &wad_proto::Server { on }).await
    }
}
