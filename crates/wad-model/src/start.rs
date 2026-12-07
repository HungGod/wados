//! Start actions (the Customize tab's): what a wadspace does as it starts.
//! Each opens one thing, an app, a web app or a game, with what it says
//! (nothing; its Projects folder, a project, or a file or folder in one;
//! or one of the app's games), the way it says ([`StartHow`]: on its
//! desktop, full screen, full screen on a second screen, or alone, with no
//! desktop at all).
//!
//! What an app can open with is what it opens: folders ([`opens_folders`]),
//! the files [`crate::catalog::OPENS`] lists for it, and its games (Steam's,
//! Dolphin's discs). A wadspace's older `autostart` and `launch` are start
//! actions too ([`actions_of`]): changing one makes it one of its own.

use crate::catalog::extensions_of;
use crate::look::{can_launch, in_projects_folder, resolves};
use crate::types::{AppId, Ext, Project, StartAction, StartHow, Wadspace};
use crate::vdf;

/// The id of an action `autostart` says ('autostart:app:vscode').
pub const AUTOSTART_PREFIX: &str = "autostart:";
/// The id of the action `launch` says.
pub const LAUNCH_ID: &str = "launch";

/// Does `app` open a folder? VS Code (as its workspace), Obsidian (as its
/// vault), WadBrowser (its index.html, or its listing) and the command line (there).
pub fn opens_folders(app: AppId) -> bool {
    matches!(app, AppId::Vscode | AppId::Obsidian | AppId::Wadbrowser | AppId::Terminal)
}

/// The files `app` opens ('.kra'). Obsidian opens a folder, its vault, not a file.
pub fn file_types(app: AppId) -> Vec<&'static str> {
    if app == AppId::Obsidian { vec![] } else { extensions_of(app) }
}

/// Does `app` open `name` (a file's name)?
pub fn opens_file(app: AppId, name: &str) -> bool {
    let Some(i) = name.rfind('.') else { return false };
    let ext = name[i..].to_lowercase();
    file_types(app).contains(&ext.as_str())
}

/// `app`'s games in `x`: Steam's (those with an appid), Dolphin's discs.
pub fn games_of(x: &Wadspace, app: AppId) -> Vec<&Ext> {
    match app {
        AppId::Steam => x.exts.iter().filter(|e| e.app == app && vdf::appid_of(&e.id).is_some()).collect(),
        AppId::Dolphin => x.exts.iter().filter(|e| e.app == app).collect(),
        _ => vec![],
    }
}

/// A game's name.
pub fn game_name(e: &Ext) -> String {
    e.name.clone().unwrap_or_else(|| e.id.clone())
}

/// Does `app` of `x` open with anything (a folder, a file, a game)?
pub fn takes_anything(x: &Wadspace, app: AppId) -> bool {
    opens_folders(app) || !file_types(app).is_empty() || !games_of(x, app).is_empty()
}

/// Something an action can open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Startable {
    /// 'app:krita', 'web:gmail', 'variant:hades'.
    pub key: String,
    pub name: String,
    /// Its app (a web app's: WadBrowser; a game's: Steam or Dolphin).
    pub app: AppId,
}

/// What `x`'s actions can open: its apps (those WadOS can install) and the
/// command line, then its web apps, then its games.
pub fn startables(x: &Wadspace) -> Vec<Startable> {
    let mut out: Vec<Startable> = x
        .chosen_apps()
        .filter(|a| crate::catalog::packaged(*a))
        .chain([AppId::Terminal])
        .map(|app| Startable { key: format!("app:{app}"), name: crate::catalog::app_name(app).to_string(), app })
        .collect();
    for e in x.exts.iter().filter(|e| e.app == AppId::Wadbrowser && e.url.is_some()) {
        out.push(Startable { key: format!("web:{}", e.id), name: crate::catalog::ext_name(e), app: AppId::Wadbrowser });
    }
    for app in [AppId::Steam, AppId::Dolphin] {
        if x.has_app(app) {
            for e in games_of(x, app) {
                out.push(Startable { key: format!("variant:{}", e.id), name: game_name(e), app });
            }
        }
    }
    out
}

/// What `what` ('app:krita', 'web:gmail', 'variant:hades') is, in `x`.
pub fn startable(x: &Wadspace, what: &str) -> Option<Startable> {
    startables(x).into_iter().find(|s| s.key == what)
}

/// A path in a project ('art/cat.kra'): names, no '..', nothing hidden.
fn good_path(rest: &str) -> bool {
    !rest.is_empty()
        && rest.len() <= 1024
        && rest.split('/').all(|n| !n.is_empty() && !n.starts_with('.') && !n.contains('\\'))
        && !rest.chars().any(char::is_control)
}

/// `with`'s project, and the path in it ('' for the project itself).
pub fn project_of<'a, 'w>(x: &'a Wadspace, with: &'w str) -> Option<(&'a Project, &'w str)> {
    let rest = with.strip_prefix("project:")?;
    let (id, path) = rest.split_once('/').unwrap_or((rest, ""));
    let p = x.look.projects.iter().find(|p| p.id == id && in_projects_folder(p))?;
    (path.is_empty() || good_path(path)).then_some((p, path))
}

/// Can `what` of `x` open with `with`? Only an app opens with anything;
/// a project itself may be a folder or a file, so it fits an app that
/// opens either; in one, a name with an extension is a file.
pub fn fits(x: &Wadspace, what: &str, with: &str) -> bool {
    let Some(app) = what.strip_prefix("app:").and_then(AppId::parse).filter(|a| x.has_app(*a)) else { return false };
    if with == "projects" {
        return opens_folders(app);
    }
    if let Some(id) = with.strip_prefix("variant:") {
        return games_of(x, app).iter().any(|e| e.id == id);
    }
    match project_of(x, with) {
        Some((_, "")) => opens_folders(app) || !file_types(app).is_empty(),
        // A name with an extension is a file's; one without, a folder's.
        Some((_, path)) => {
            let name = path.rsplit('/').next().unwrap_or(path);
            opens_file(app, name) || (opens_folders(app) && !name.contains('.'))
        }
        None => false,
    }
}

/// Its start actions, in order: its own, then one for each thing its
/// `autostart` opens, then its `launch` (alone).
pub fn actions_of(x: &Wadspace) -> Vec<StartAction> {
    let mut out = x.look.start.clone();
    for k in &x.look.autostart {
        if resolves(x, k) && !k.starts_with("project:") {
            out.push(StartAction {
                id: format!("{AUTOSTART_PREFIX}{k}"),
                what: k.clone(),
                with: None,
                how: StartHow::Desktop,
            });
        }
    }
    if let Some(k) = x.look.launch.as_deref().filter(|k| can_launch(x, k)) {
        out.push(StartAction { id: LAUNCH_ID.into(), what: k.to_string(), with: None, how: StartHow::Alone });
    }
    out
}

/// Action `id` made one of its own (an `autostart` or `launch` one moved
/// into its list), and where it is in the list.
pub fn own(x: &mut Wadspace, id: &str) -> Option<usize> {
    if let Some(i) = x.look.start.iter().position(|a| a.id == id) {
        return Some(i);
    }
    let a = actions_of(x).into_iter().find(|a| a.id == id)?;
    if id == LAUNCH_ID {
        x.look.launch = None;
    } else {
        x.look.autostart.retain(|k| *k != a.what);
    }
    let fresh = new_id(x);
    x.look.start.push(StartAction { id: fresh, ..a });
    Some(x.look.start.len() - 1)
}

/// A new action's id ('s1', 's2', …).
pub fn new_id(x: &Wadspace) -> String {
    let n = x.look.start.iter().filter_map(|a| a.id.strip_prefix('s')?.parse::<u32>().ok()).max().unwrap_or(0);
    format!("s{}", n + 1)
}

/// Only one thing can start alone: any other alone one is full screen now (and `launch` goes).
pub fn one_alone(x: &mut Wadspace, keep: &str) {
    for a in x.look.start.iter_mut().filter(|a| a.id != keep && a.how == StartHow::Alone) {
        a.how = StartHow::Fullscreen;
    }
    if x.look.launch.is_some()
        && keep != LAUNCH_ID
        && let Some(i) = own(x, LAUNCH_ID)
    {
        x.look.start[i].how = StartHow::Fullscreen;
    }
}

/// What's gone from `x` gone from its actions: one whose thing it hasn't
/// now goes; one whose file, folder or game it hasn't opens with nothing.
pub fn prune(x: &mut Wadspace) {
    let keep: Vec<StartAction> = x
        .look
        .start
        .iter()
        .filter(|a| resolves(x, &a.what))
        .map(|a| {
            let with = a.with.clone().filter(|w| fits(x, &a.what, w));
            StartAction { with, ..a.clone() }
        })
        .collect();
    x.look.start = keep;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_app_opens() {
        assert!(opens_file(AppId::Krita, "cat.KRA") && opens_file(AppId::Krita, "a.png"));
        assert!(!opens_file(AppId::Krita, "song.mp3") && !opens_file(AppId::Krita, "README"));
        assert!(opens_file(AppId::Dolphin, "Mario Kart.rvz") && !opens_file(AppId::Dolphin, "film.mkv"));
        assert!(opens_file(AppId::Tiled, "level.tmx") && opens_file(AppId::Lmms, "beat.mmpz"));
        assert!(!opens_file(AppId::Lmms, "loop.wav"), "a sample isn't a song");
        // Obsidian opens its vault, a folder.
        assert!(!opens_file(AppId::Obsidian, "notes.md") && opens_folders(AppId::Obsidian));
        assert!(file_types(AppId::Obs).is_empty() && !opens_folders(AppId::Steam));
    }

    #[test]
    fn a_path_in_a_project_stays_in_it() {
        assert!(good_path("art/cat.kra"));
        for bad in ["", "../x", "a/../b", "a//b", ".git/config", "/etc/passwd"] {
            assert!(!good_path(bad), "{bad}");
        }
    }
}
