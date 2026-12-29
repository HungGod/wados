//! Browsing, on a machine whose own WadBrowser only signs in
//! (`wad_wadd_client::signins_only`): WadBrowser is a wadspace. One that
//! starts straight into it is WadBrowser's; the first time it's asked for,
//! it's made. It opens full screen, or in a window on the desktop from its
//! menu in the bar, as any wadspace does.
//!
//! A page asked for on the machine (a link in one of its own apps) comes
//! here too, from its WadBrowser (`wadsctl browse <page>`), and opens there.

use std::cell::RefCell;
use std::rc::Rc;

use wad_model::browser::{self, BrowserPrefs, ConfText};
use wad_model::types::StartHow;
use wad_model::{AppId, SessionDisplay, Wadspace, catalog, start};
use wad_proto::Level;

use crate::shell::Shell;

/// How it's asked for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum How {
    /// As it's set to (the Builder's "How it opens": full screen at first).
    #[default]
    AsSet,
    Screen,
    Window,
}

thread_local! {
    /// One's being made: how it's to open, and its pages.
    static MAKING: RefCell<Option<(How, Vec<String>)>> = const { RefCell::new(None) };
}

/// Whether `x` is WadBrowser's: it starts straight into it, alone or (and
/// nothing else with it) on every screen.
fn is_browser(x: &Wadspace) -> bool {
    let all = start::actions_of(x);
    all.iter().any(|a| {
        a.what == "app:wadbrowser" && (a.how == StartHow::Alone || a.how == StartHow::AllScreens && all.len() == 1)
    })
}

/// WadBrowser's wadspace: one that's running, else the first one made.
fn pick(live: &[Wadspace], running: impl Fn(&str) -> bool) -> Option<String> {
    let all = live.iter().filter(|x| is_browser(x));
    all.min_by_key(|x| (!running(&x.id), x.created_at)).map(|x| x.id.clone())
}

/// What a new one is called: "WadBrowser", then "WadBrowser 2"…
fn name(live: &[Wadspace]) -> String {
    let base = catalog::app_name(AppId::Wadbrowser);
    let taken = |n: &str| live.iter().any(|x| x.name == n);
    let more = (2..).map(|n| format!("{base} {n}"));
    std::iter::once(base.to_string()).chain(more).find(|n| !taken(n)).expect("there's always another number")
}

/// Settings ▸ Browser's, which a new one starts with.
fn machine_prefs() -> BrowserPrefs {
    let mut p = BrowserPrefs::default();
    let path = gtk::glib::user_config_dir().join("wadbrowser/wadbrowser.conf");
    if let Ok(text) = std::fs::read_to_string(path) {
        ConfText::parse(&text).over(&mut p);
    }
    p
}

/// WadBrowser, in its wadspace (made, if there's none), at `pages`.
pub fn open(shell: &Rc<Shell>, how: How, pages: &[String]) {
    match pick(&shell.store.live(), |id| shell.store.is_running(id)) {
        Some(id) => show(shell, &id, how, pages),
        None => fresh(shell, how, pages),
    }
}

/// Another WadBrowser wadspace, with its own home: nothing the others are
/// signed in to.
pub fn fresh(shell: &Rc<Shell>, how: How, pages: &[String]) {
    let busy = MAKING.with_borrow_mut(|m| match m {
        Some((_, waiting)) => {
            waiting.extend_from_slice(pages);
            true
        }
        None => {
            *m = Some((how, pages.to_vec()));
            false
        }
    });
    if busy {
        return;
    }
    let (name, prefs, me) = (name(&shell.store.live()), machine_prefs(), shell.clone());
    tracing::info!("making {name}, WadBrowser's wadspace");
    shell.link.call(
        move |w| async move { w.new_browser(&name, prefs).await },
        move |r| {
            let (how, pages) = MAKING.take().unwrap_or_default();
            match r {
                Ok(id) => show(&me, &id, how, &pages),
                Err(e) => me.toast(Level::Warn, &format!("WadBrowser didn't open: {}", e.message), None),
            }
        },
    );
}

fn show(shell: &Rc<Shell>, id: &str, how: How, pages: &[String]) {
    match how {
        How::AsSet => shell.launch(id),
        How::Screen => shell.open(id, SessionDisplay::Screen),
        How::Window => shell.into_windows(&[id.to_string()]),
    }
    for url in pages {
        let (me, id, url) = (shell.clone(), id.to_string(), url.clone());
        shell.link.call(
            move |w| async move { w.browse(&id, &url).await },
            move |r| {
                if let Err(e) = r {
                    me.toast(Level::Warn, &format!("The page didn't open: {}", e.message), None);
                }
            },
        );
    }
}

/// `wadsctl browse [<page>…]`.
pub fn start(shell: &Rc<Shell>) {
    let s = Rc::downgrade(shell);
    shell.on_ctl("browse", move |pages| {
        let Some(shell) = s.upgrade() else { return "error the shell is stopping".into() };
        if !pages.iter().all(|p| browser::web_page(p)) {
            // A file here isn't in the wadspace: Open with puts it in one.
            let how = "Right-click it in Files, then Open with, to open it in a wadspace";
            shell.toast(Level::Warn, how, None);
            return "error only web addresses open in WadBrowser's wadspace".into();
        }
        let pages: Vec<String> = pages.iter().map(|p| p.to_string()).collect();
        open(&shell, How::AsSet, &pages);
        "ok".into()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use wad_model::edit::{Ctx, Library, Op, apply};

    fn made(lib: &mut Library, now: i64, launch: bool) -> String {
        let ctx = Ctx::new(now, "m");
        let ws = apply(lib, Op::ForApp { app: AppId::Wadbrowser }, &ctx).unwrap().created.unwrap();
        if launch {
            apply(lib, Op::SetLaunch { ws: ws.clone(), launch: Some("app:wadbrowser".into()) }, &ctx).unwrap();
        }
        ws
    }

    #[test]
    fn its_wadspace_is_one_that_starts_straight_into_it() {
        let mut lib = Library::default();
        assert_eq!(pick(&lib.wadspaces, |_| false), None);
        // Having WadBrowser among its apps isn't enough.
        made(&mut lib, 1, false);
        assert_eq!(pick(&lib.wadspaces, |_| true), None);
        let (a, b) = (made(&mut lib, 2, true), made(&mut lib, 3, true));
        assert_eq!(pick(&lib.wadspaces, |_| false).as_ref(), Some(&a), "the first one made");
        assert_eq!(pick(&lib.wadspaces, |id| id == b).as_ref(), Some(&b), "the one that's running");
        // On every screen instead of alone: WadBrowser's still, unless something else starts too.
        use wad_model::StartAction;
        let what =
            |what: &str| StartAction { id: "s1".into(), what: what.into(), with: None, how: StartHow::AllScreens };
        let x = lib.wadspaces.iter_mut().find(|x| x.id == a).unwrap();
        (x.look.launch, x.look.start) = (None, vec![what("app:wadbrowser")]);
        assert!(is_browser(x));
        x.apps.push(wad_model::types::AppIn::new(AppId::Terminal));
        x.look.start.push(StartAction { id: "s2".into(), ..what("app:terminal") });
        assert!(!is_browser(x));
    }

    #[test]
    fn a_new_ones_name_is_its_own() {
        let mut lib = Library::default();
        assert_eq!(name(&lib.wadspaces), "WadBrowser");
        made(&mut lib, 1, true);
        assert_eq!(name(&lib.wadspaces), "WadBrowser 2");
    }
}
