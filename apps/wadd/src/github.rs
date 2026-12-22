//! GitHub on this machine ([`Accounts`] for api_phase6's routes): wadd's
//! sign-in, its token, whose it is, and the repositories it can use.
//!
//! - **The token** is the podman secret `github_token`. Runs give it to the
//!   wadspaces (git's credential helper reads it there) and packages sign in
//!   to ghcr.io with it; it never leaves wadd and podman otherwise, and is
//!   never in a log, a job or an event.
//! - **Signing in** (`POST /v1/github/signin`) is a Github job in three
//!   stages:
//!   1. "Opening GitHub's sign-in in the browser": the WadSpaces account
//!      (Firebase, which has the app's client secret) gives GitHub's
//!      Authorize page for the app's scopes (and the asked ones, and the
//!      ones the token has already), and the job's params get its `url`;
//!   2. "Signing in to WadSpaces in the browser" (held): `signIn` with the
//!      page (the shell opens it in WadBrowser). When GitHub sends the
//!      person back, the window stops there and gives wadd the address
//!      (`POST /v1/github/signin/finish`), which the account trades for the
//!      token; `signInDone` when that's over, however it ends (cancelling
//!      the job closes it);
//!   3. "Saving the sign-in": the token replaces the secret, GitHub says
//!      whose it is (`GET /user` and its `X-OAuth-Scopes`), and the
//!      `github` event tells everyone.
//!
//!   A WadOS with no account (no firebase.toml), or whose account doesn't
//!   answer, signs in by the OAuth device flow instead (wad_github::device):
//!   `signIn` has a `code` to type on GitHub's page while wadd polls for
//!   the token.
//!
//!   One at a time: the same ask while one runs is that job (its window
//!   asked for again); another ask replaces it.
//! - **Whose** (`GET /v1/github`): asked of GitHub once per token every
//!   [`WHO_FOR`], and kept in `<state>/github.json` (the token's hash and
//!   the account, never the token), so it's known offline and after a
//!   restart. A token GitHub rejects is no account (null).
//! - **Repos** (`GET /v1/github/repos`): every page, kept for [`REPOS_FOR`]
//!   under a hash of the token, so a new token sees fresh ones (v1's).
//! - **Signing out** (`DELETE /v1/github`) deletes the secret. The token
//!   stays valid on GitHub until it's revoked there (Settings ▸
//!   Applications): revoking needs the app's client secret, which WadOS
//!   doesn't have.
//!
//! The OAuth app (its client ID and the first sign-in's scopes) is
//! `/usr/lib/wados/github.toml`; wad-config's `[github]` says where it is,
//! and GitHub's addresses (tests point them at a mock).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use wad_firebase::{AuthPage, Identity};
use wad_github::{AppConfig, Clock, Github, RealClock, Token};
use wad_model::{JobKind, PartState};
use wad_proto::{ApiError, ErrorCode, Event, GithubAccount, JobInfo, Repo, SignInProvider, SignInRequest};

use crate::account::FirebaseApp;
use crate::api_phase6::Accounts;
use crate::backend::Backend;
use crate::events::Bus;
use crate::jobs::{Jobs, finished};
use crate::packages::GITHUB_SECRET;

/// The repo list is asked for again after this.
pub const REPOS_FOR: Duration = Duration::from_secs(60);
/// Whose the token is, asked again after this.
pub const WHO_FOR: Duration = Duration::from_secs(300);
/// Each call to GitHub, at most.
const CALL_TIMEOUT: Duration = Duration::from_secs(20);
const WHO_FILE: &str = "github.json";
/// How long GitHub's page is waited on.
const PAGE_FOR: Duration = Duration::from_secs(15 * 60);
pub(crate) const NO_SIGN_IN: &str = "No sign-in to WadSpaces is waiting for this";
const SIGNED_OUT: &str = "Sign in to WadSpaces first";

/// The job's stages: (id, label).
pub const STAGES: [(&str, &str); 3] =
    [("open", "Opening GitHub's sign-in in the browser"), ("signin", ""), ("save", "Saving the sign-in")];

/// Where the app and GitHub are, and wadd's state.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The OAuth app's file (`/usr/lib/wados/github.toml`).
    pub app: PathBuf,
    pub web: String,
    pub api: String,
    pub state_dir: PathBuf,
    /// The WadSpaces account's Firebase app (none: the device flow).
    pub account: Option<FirebaseApp>,
    /// Firebase Auth's API (empty: Google's).
    pub identity: String,
}

impl Settings {
    pub fn new(config: &wad_config::Config) -> Self {
        let g = &config.github;
        Self {
            app: g.app.clone(),
            web: g.web.clone(),
            api: g.api.clone(),
            state_dir: config.daemon.state_dir.clone(),
            account: FirebaseApp::read(&config.account.firebase),
            identity: config.account.identity.clone(),
        }
    }
}

/// A token's hash: what the caches and github.json know it by.
fn key(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Whose a token is, as GitHub last said (github.json, without `at`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Who {
    /// The token's hash.
    token: String,
    account: GithubAccount,
    /// When GitHub was last asked (none: read from the file).
    #[serde(skip)]
    at: Option<Instant>,
}

/// The sign-in going on.
struct SigningIn {
    job: String,
    scopes: Vec<String>,
    /// Its window (url, and the device flow's code), once there's a page.
    window: Option<(String, Option<String>)>,
    /// Where GitHub's page returned to, for the job.
    returned: mpsc::Sender<String>,
    task: Option<JoinHandle<()>>,
}

/// GitHub as the API has it. Cheap to clone.
#[derive(Clone)]
pub struct GithubService(Arc<Inner>);

/// The sign-in through the WadSpaces account: its app and Firebase Auth.
struct Page {
    identity: Identity,
    app: FirebaseApp,
}

impl Page {
    /// Where GitHub sends people back to: the account's own handler, the
    /// address WadOS's GitHub app allows. The sign-in window never loads it.
    fn handler(&self) -> String {
        let host = match self.app.auth_domain.as_str() {
            "" => format!("{}.firebaseapp.com", self.app.project_id),
            d => d.to_string(),
        };
        format!("https://{host}/__/auth/handler")
    }

    /// `url` is GitHub's page returning (and not some other page's address).
    fn is_return(&self, url: &str) -> bool {
        url.strip_prefix(&self.handler()).is_some_and(|rest| rest.starts_with('?'))
    }
}

struct Inner {
    gh: Github,
    page: Option<Page>,
    settings: Settings,
    backend: Arc<dyn Backend>,
    jobs: Arc<Jobs>,
    bus: Bus,
    clock: Arc<dyn Clock>,
    who: Mutex<Option<Who>>,
    /// (the token's hash, when, its repos)
    repos: Mutex<Option<(String, Instant, Vec<Repo>)>>,
    signing_in: Mutex<Option<SigningIn>>,
}

impl GithubService {
    /// The machine's GitHub; its present (whose the token is, or none) is
    /// told to the watchers once it's known.
    pub fn new(backend: Arc<dyn Backend>, jobs: Arc<Jobs>, bus: Bus, settings: Settings) -> Self {
        Self::with_clock(backend, jobs, bus, settings, Arc::new(RealClock::default()))
    }

    /// With the device flow's waits on `clock`.
    pub fn with_clock(
        backend: Arc<dyn Backend>,
        jobs: Arc<Jobs>,
        bus: Bus,
        settings: Settings,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let http = reqwest::Client::builder()
            .timeout(CALL_TIMEOUT)
            .connect_timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_default();
        let gh = Github::with_bases(http.clone(), &settings.web, &settings.api);
        let page = settings.account.clone().map(|app| Page {
            identity: match settings.identity.as_str() {
                "" => Identity::new(http.clone()),
                base => Identity::with_base(http.clone(), base),
            },
            app,
        });
        let me = Arc::new(Inner {
            gh,
            page,
            settings,
            backend,
            jobs,
            bus,
            clock,
            who: Mutex::default(),
            repos: Mutex::default(),
            signing_in: Mutex::default(),
        });
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            let m = me.clone();
            rt.spawn(async move {
                if let Err(e) = m.account().await {
                    tracing::info!("whose GitHub token this is isn't known yet: {}", e.message);
                }
            });
        }
        Self(me)
    }
}

impl Inner {
    /// The token, if there's one.
    async fn token(&self) -> Result<Option<String>, ApiError> {
        match self.backend.secret_value(GITHUB_SECRET).await {
            Ok(t) => Ok(t.map(|t| t.trim().to_string()).filter(|t| !t.is_empty())),
            Err(e) => {
                Err(ApiError::new(ErrorCode::Upstream, format!("Podman didn't say whether there's a token: {e}")))
            }
        }
    }

    fn who_file(&self) -> PathBuf {
        self.settings.state_dir.join(WHO_FILE)
    }

    /// What's known of token `k`'s account: in memory, else github.json's.
    fn known(&self, k: &str) -> Option<Who> {
        let mut who = self.who.lock().unwrap();
        if let Some(w) = who.as_ref().filter(|w| w.token == k) {
            return Some(w.clone());
        }
        let text = std::fs::read(self.who_file()).ok()?;
        let w: Who = serde_json::from_slice(&text).ok().filter(|w: &Who| w.token == k)?;
        *who = Some(w.clone());
        Some(w)
    }

    /// GitHub said token `k` is `account`'s: kept, here and in github.json.
    fn remember(&self, k: &str, account: &GithubAccount) {
        let w = Who { token: k.to_string(), account: account.clone(), at: Some(Instant::now()) };
        match serde_json::to_vec_pretty(&w) {
            Ok(bytes) => {
                if let Err(e) = crate::store::write_atomic_mkdir(&self.who_file(), &bytes) {
                    tracing::warn!("{}: {e}", self.who_file().display());
                }
            }
            Err(e) => tracing::warn!("{WHO_FILE}: {e}"),
        }
        *self.who.lock().unwrap() = Some(w);
    }

    /// No account any more: nothing kept of the old one.
    fn forget(&self) {
        *self.who.lock().unwrap() = None;
        *self.repos.lock().unwrap() = None;
        match std::fs::remove_file(self.who_file()) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => tracing::warn!("{}: {e}", self.who_file().display()),
        }
    }

    /// The `github` event, if it isn't what watchers have already.
    fn tell(&self, account: Option<GithubAccount>) {
        let now = Event::Github { account };
        if self.bus.latest("github").as_ref() != Some(&now) {
            self.bus.publish(now);
        }
    }

    /// Whose the token is: known (asked within WHO_FOR), else GitHub's
    /// answer; what was known when GitHub can't be reached.
    async fn account(&self) -> Result<Option<GithubAccount>, ApiError> {
        let Some(token) = self.token().await? else {
            if self.who.lock().unwrap().is_some() || self.who_file().exists() {
                self.forget();
            }
            self.tell(None);
            return Ok(None);
        };
        let k = key(&token);
        let known = self.known(&k);
        if let Some(w) = &known
            && w.at.is_some_and(|at| at.elapsed() < WHO_FOR)
        {
            return Ok(Some(w.account.clone()));
        }
        match self.gh.user(&Token::new(token)).await {
            Ok(a) => {
                self.remember(&k, &a);
                self.tell(Some(a.clone()));
                Ok(Some(a))
            }
            Err(wad_github::Error::BadToken) => {
                tracing::info!("GitHub rejected the machine's token: signed out");
                self.forget();
                self.tell(None);
                Ok(None)
            }
            Err(e) => match known {
                Some(mut w) => {
                    tracing::info!("GitHub didn't say whose the token is ({e}): {} as last known", w.account.login);
                    // Not asked again for a while.
                    w.at = Some(Instant::now());
                    *self.who.lock().unwrap() = Some(w.clone());
                    self.tell(Some(w.account.clone()));
                    Ok(Some(w.account))
                }
                None => Err(e.into()),
            },
        }
    }

    /// One stage held (waiting on the person) or not.
    fn hold(&self, job: &str, stage: &str, held: bool) {
        self.jobs.update(job, true, |j| j.stages.iter_mut().filter(|s| s.id == stage).for_each(|s| s.held = held));
    }

    /// GitHub's page in the browser until it returns: the token.
    async fn by_page(
        &self,
        job: &str,
        page: &Page,
        at: &AuthPage,
        returned: &mut mpsc::Receiver<String>,
    ) -> Result<Token, String> {
        let jobs = &self.jobs;
        self.opened(job, &at.uri, None);
        jobs.stage(job, "open", PartState::Done, None);
        jobs.stage(job, "signin", PartState::Working, None);
        self.hold(job, "signin", true);
        let url = {
            let _window = self.bus.sign_in(SignInProvider::Github, &at.uri, None);
            tokio::time::timeout(PAGE_FOR, returned.recv()).await
        };
        self.hold(job, "signin", false);
        let url = url.ok().flatten().ok_or("The sign-in wasn't finished on GitHub: sign in again")?;
        let query = |k: &str| {
            let (_, q) = url.split_once('?')?;
            url::form_urlencoded::parse(q.as_bytes()).find(|(n, _)| n == k).map(|(_, v)| v.into_owned())
        };
        match query("error").as_deref() {
            None => {}
            Some("access_denied") => return Err(wad_github::Error::Denied.to_string()),
            Some(e) => {
                let description = query("error_description").unwrap_or_default();
                return Err(wad_github::Error::OAuth { error: e.into(), description }.to_string());
            }
        }
        let got = page.identity.finish_page(&page.app.api_key, &url, &at.session).await.map_err(|e| match e {
            wad_firebase::Error::Auth { message, .. } if message.contains("ADMIN_ONLY_OPERATION") => {
                "The WadSpaces account doesn't take new people: sign in to the app first with this GitHub account"
                    .to_string()
            }
            e => format!("The WadSpaces account didn't finish the sign-in: {e}"),
        })?;
        if let Some(s) = got.expires_in {
            let says = format!(
                "GitHub ends this sign-in in {} hours: its app has expiring tokens on (Settings ▸ Developer \
                 settings ▸ OAuth Apps ▸ Optional features, on GitHub)",
                s.div_ceil(3600)
            );
            tracing::warn!("{says}");
            jobs.line(job, &says);
        }
        jobs.stage(job, "signin", PartState::Done, None);
        Ok(Token::new(got.access_token))
    }

    /// The device flow, where there's no account to sign in through.
    async fn by_code(&self, job: &str, app: &AppConfig, scopes: &[String]) -> Result<wad_github::Granted, String> {
        let jobs = &self.jobs;
        jobs.line(job, &format!("Asking GitHub for a code that may do: {}", scopes.join(", ")));
        let code = self.gh.device_code(&app.client_id, scopes).await.map_err(|e| e.to_string())?;
        jobs.line(
            job,
            &format!(
                "Your code is {}: type it at {} if it isn't filled in there (it lasts {} minutes)",
                code.user_code,
                code.verification_uri,
                code.expires_in / 60
            ),
        );
        self.opened(job, &code.verification_uri, Some(&code.user_code));
        jobs.stage(job, "open", PartState::Done, None);

        jobs.stage(job, "signin", PartState::Working, None);
        self.hold(job, "signin", true);
        let granted = {
            let _window = self.bus.sign_in(SignInProvider::Github, &code.verification_uri, Some(&code.user_code));
            self.gh.poll(&app.client_id, &code, &*self.clock).await
        };
        self.hold(job, "signin", false);
        let granted = granted.map_err(|e| e.to_string())?;
        jobs.stage(job, "signin", PartState::Done, None);
        Ok(granted)
    }

    /// The sign-in's work (its job's): GitHub's page, the token, the secret.
    async fn sign_in(
        &self,
        job: &str,
        app: &AppConfig,
        scopes: &[String],
        mut returned: mpsc::Receiver<String>,
    ) -> Result<(), String> {
        let jobs = &self.jobs;
        jobs.stage(job, "open", PartState::Working, None);
        let page = match &self.page {
            Some(p) => match p.identity.auth_page(&p.app.api_key, "github.com", &p.handler(), scopes).await {
                Ok(at) => Some((p, at)),
                Err(e) => {
                    tracing::warn!("the account gave no sign-in page ({e}): signing in with a code");
                    None
                }
            },
            None => None,
        };
        let (token, scopes) = match page {
            Some((p, at)) => (self.by_page(job, p, &at, &mut returned).await?, vec![]),
            None => {
                let g = self.by_code(job, app, scopes).await?;
                (g.token, g.scopes)
            }
        };

        jobs.stage(job, "save", PartState::Working, None);
        self.backend
            .create_secret(GITHUB_SECRET, token.expose().as_bytes())
            .await
            .map_err(|e| format!("GitHub gave a token, but it wasn't kept: {e}"))?;
        *self.repos.lock().unwrap() = None;
        jobs.line(job, &format!("The token is kept (the podman secret {GITHUB_SECRET})"));
        // Whose it is: asked again on a bad connection (the token's kept
        // already, so giving up here would show signed out while it isn't).
        let mut tries = 0;
        let mut account = loop {
            match self.gh.user(&token).await {
                Ok(a) => break a,
                Err(e) if tries < 3 => {
                    tries += 1;
                    tracing::warn!("GitHub's user, try {tries}: {e}");
                    tokio::time::sleep(Duration::from_secs(2 * tries)).await;
                }
                Err(e) => return Err(format!("The token is kept, but GitHub didn't say whose it is: {e}")),
            }
        };
        if account.scopes.is_empty() {
            account.scopes = scopes;
        }
        self.remember(&key(token.expose()), &account);
        self.tell(Some(account.clone()));
        jobs.line(job, &format!("Signed in to GitHub as {} ({})", account.login, account.scopes.join(", ")));
        jobs.update(job, true, |j| {
            j.params.insert("login".into(), Value::String(account.login.clone()));
        });
        Ok(())
    }

    /// There's a page to open: the job says where, and the same ask again shows it.
    fn opened(&self, job: &str, url: &str, code: Option<&str>) {
        self.jobs.update(job, true, |j| {
            j.params.insert("url".into(), Value::String(url.into()));
            if let Some(c) = code {
                j.params.insert("code".into(), Value::String(c.into()));
            }
        });
        if let Some(s) = self.signing_in.lock().unwrap().as_mut().filter(|s| s.job == job) {
            s.window = Some((url.into(), code.map(String::from)));
        }
    }
}

/// `more` added to `scopes`, each once, in order.
fn add_scopes(scopes: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for s in more {
        let s = s.trim().to_string();
        if !s.is_empty() && !scopes.contains(&s) {
            scopes.push(s);
        }
    }
}

#[async_trait]
impl Accounts for GithubService {
    async fn github(&self) -> Result<Option<GithubAccount>, ApiError> {
        self.0.account().await
    }

    async fn github_signin(&self, req: SignInRequest) -> Result<JobInfo, ApiError> {
        let me = &self.0;
        let app =
            AppConfig::load(&me.settings.app).map_err(|e| ApiError::internal(format!("WadOS's GitHub app: {e}")))?;
        let mut scopes = app.scopes.clone();
        add_scopes(&mut scopes, req.scopes);
        // What the token may do already, it keeps.
        if let Some(w) = me.who.lock().unwrap().as_ref() {
            add_scopes(&mut scopes, w.account.scopes.clone());
        }
        let mut current = me.signing_in.lock().unwrap();
        let mut old = None;
        if let Some(s) = current.as_mut()
            && me.jobs.info(&s.job).is_some_and(|j| !finished(j.job.status))
        {
            if s.scopes == scopes {
                // The same ask again: that sign-in, its window shown again.
                if let Some((url, code)) = &s.window {
                    me.bus.publish(Event::SignIn {
                        provider: SignInProvider::Github,
                        url: url.clone(),
                        code: code.clone(),
                    });
                }
                return me.jobs.info(&s.job).ok_or_else(|| ApiError::internal("the job went"));
            }
            tracing::info!("a sign-in to GitHub for other scopes: {} is cancelled", s.job);
            let _ = me.jobs.cancel(&s.job);
            old = s.task.take();
        }
        let signin = SignInProvider::Github.held_label();
        let stages: Vec<(String, String)> = STAGES
            .iter()
            .map(|(id, label)| (id.to_string(), if *id == "signin" { signin.clone() } else { label.to_string() }))
            .collect();
        let id = me.jobs.create(JobKind::Github, "Signing in to WadSpaces", "github", &stages);
        me.jobs.update(&id, true, |j| {
            j.params.insert("scopes".into(), Value::from(scopes.clone()));
        });
        let (tx, rx) = mpsc::channel(1);
        *current = Some(SigningIn { job: id.clone(), scopes: scopes.clone(), window: None, returned: tx, task: None });
        let (inner, job) = (me.clone(), id.clone());
        let task = tokio::spawn(async move {
            // The one it replaces is gone first, its window with it.
            if let Some(t) = old {
                t.abort();
                let _ = t.await;
            }
            inner.jobs.running(&job);
            let r = inner.sign_in(&job, &app, &scopes, rx).await;
            if let Err(e) = &r {
                tracing::info!("the sign-in to GitHub didn't finish: {e}");
            }
            inner.jobs.finish(&job, r);
        });
        me.jobs.attach(&id, task.abort_handle());
        if let Some(s) = current.as_mut() {
            s.task = Some(task);
        }
        drop(current);
        me.jobs.info(&id).ok_or_else(|| ApiError::internal("the job went"))
    }

    async fn github_signin_finish(&self, url: String) -> Result<(), ApiError> {
        let me = &self.0;
        if !me.page.as_ref().is_some_and(|p| p.is_return(&url)) {
            return Err(ApiError::new(ErrorCode::BadRequest, "That isn't where GitHub's sign-in returns to"));
        }
        let current = me.signing_in.lock().unwrap();
        // The same return twice (a reload) is one.
        match current.as_ref().filter(|s| me.jobs.info(&s.job).is_some_and(|j| !finished(j.job.status))) {
            Some(s) if !matches!(s.returned.try_send(url), Err(mpsc::error::TrySendError::Closed(_))) => Ok(()),
            _ => Err(ApiError::conflict(NO_SIGN_IN)),
        }
    }

    async fn github_signout(&self) -> Result<(), ApiError> {
        let me = &self.0;
        me.backend
            .delete_secret(GITHUB_SECRET)
            .await
            .map_err(|e| ApiError::new(ErrorCode::Upstream, format!("The token wasn't deleted: {e}")))?;
        me.forget();
        tracing::info!("signed out of GitHub");
        me.bus.publish(Event::Github { account: None });
        Ok(())
    }

    async fn github_repos(&self) -> Result<Vec<Repo>, ApiError> {
        let me = &self.0;
        let token = me.token().await?.ok_or_else(|| ApiError::new(ErrorCode::Unauthorized, SIGNED_OUT))?;
        let k = key(&token);
        if let Some((_, _, repos)) =
            me.repos.lock().unwrap().as_ref().filter(|(h, at, _)| *h == k && at.elapsed() < REPOS_FOR)
        {
            return Ok(repos.clone());
        }
        let repos = me.gh.repos(&Token::new(token)).await?;
        *me.repos.lock().unwrap() = Some((k, Instant::now(), repos.clone()));
        Ok(repos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_are_each_asked_for_once() {
        let mut s = vec!["repo".to_string(), "workflow".to_string()];
        add_scopes(&mut s, ["write:packages", "repo", " ", "workflow"].map(String::from));
        assert_eq!(s, ["repo", "workflow", "write:packages"]);
        assert_eq!(key("gho_x").len(), 64);
        assert_ne!(key("gho_x"), key("gho_y"));
    }
}
