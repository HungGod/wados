//! What the window's v2 widgets do: the ⋮ menu, the page menu
//! (right-click), the shield, and the dialogs they open (Create app, Saved
//! sign-ins, a permission), and a GitHub
//! sign-in's code and its Copy. And what they show that isn't the window's:
//! the machine's web apps and saved sign-ins (the machine's keys, which the
//! engine uses too).
//!
//! On the machine those are wadd's (wadbrowser_webkit::wadd, off the main
//! thread). In a wadspace there's no wadd: its web apps are
//! `/run/wadspaces-extra/webapps.json` and its keys signins.json's, and
//! both change in the Builder, on the machine.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use serde::Deserialize;
use wadbrowser_core::internal;
use wadbrowser_core::modes::{AppSpec, Mode, WindowSpec};
use wadbrowser_core::signin::Provider;
use wadbrowser_core::{APP_ID, NEW_TAB_URI, site};
use wadbrowser_webkit::wadd::{self, Failure};
use wadbrowser_webkit::{Ask, shield, testlog};
use webkit6::WebView;
use webkit6::prelude::*;

use super::{WindowCtx, all_windows, build_window_as, current_webview, devtools, open_page, show_mode, show_toast};
use crate::data::WebKey;
use crate::dialogs::create_app::{CreateAppActions, CreateAppInfo, create_app};
use crate::dialogs::permission::{PermissionInfo, permission};
use crate::dialogs::signins::{add_signin, edit_signins};
use crate::menu_popover::{MenuPopover, Place};
use crate::menus::{Entry, MainActions, PageActions, PageMenu};
use crate::shield::ShieldInfo;

/// Where a wadspace's web apps are (wad-gen's extras).
const WEBAPPS_FILE: &str = "/run/wadspaces-extra/webapps.json";
const WEBAPP_ICONS: &str = "/run/wadspaces-extra/icons";

/// A web app the browser knows of besides the catalog's.
#[derive(Debug, Clone, PartialEq, Eq)]
struct App {
    id: String,
    name: String,
    url: String,
    /// Its icon for a page (`wadbrowser://res/…`, a data URI, a favicon).
    icon: Option<String>,
    /// The machine's own, made from a page (it can go); a wadspace's can't.
    mine: bool,
}

thread_local! {
    /// wadd's here: the machine (none: a wadspace).
    static MACHINE: OnceCell<bool> = const { OnceCell::new() };
    /// The web apps and saved sign-ins, once they've come.
    static APPS: RefCell<Vec<App>> = const { RefCell::new(Vec::new()) };
    static KEYS: RefCell<Vec<WebKey>> = const { RefCell::new(Vec::new()) };
    static FETCHED: OnceCell<()> = const { OnceCell::new() };
}

/// On the machine (wadd's there), not in a wadspace.
fn machine() -> bool {
    MACHINE.with(|m| *m.get_or_init(|| wadbrowser_core::wadd::Wadd::here().is_some()))
}

const IN_A_WADSPACE_APPS: &str = "Add web apps in the Builder";
const IN_A_WADSPACE_KEYS: &str = "Saved sign-ins change on the machine";

/// A window's widgets wired: the shield kept up with the engine, and the
/// web apps and keys fetched (once).
pub(super) fn setup(ctx: &Rc<WindowCtx>) {
    let w = Rc::downgrade(ctx);
    shield::connect_changed(move |view| {
        let Some(ctx) = w.upgrade() else { return };
        if view.is_none() || view == current_webview(&ctx).as_ref() {
            sync_shield(&ctx);
        }
    });
    sync_shield(ctx);
    let w = Rc::downgrade(ctx);
    ctx.header.code.copy.connect_clicked(move |_| {
        if let Some(ctx) = w.upgrade() {
            copy_code(&ctx);
        }
    });
    sync_code(ctx);
    if FETCHED.with(|f| f.set(()).is_ok()) {
        refresh_apps();
        refresh_keys();
    }
}

// ------------------------------------------------------------ a sign-in's code

/// A GitHub sign-in window's code, under its header bar (`--signin github
/// --code`; again when a later `--signin` brings a new one). No other
/// window shows one.
pub(super) fn sync_code(ctx: &WindowCtx) {
    let code =
        ctx.spec.borrow().signin.as_ref().filter(|s| s.provider == Provider::Github).and_then(|s| s.code.clone());
    ctx.header.code.show(code.as_deref());
    if let Some(c) = &code {
        testlog::line("signin-code", &[c]);
    }
}

/// Copy: the code on the clipboard, to paste on GitHub's page.
fn copy_code(ctx: &WindowCtx) {
    let code = ctx.header.code.code();
    if code.is_empty() {
        return;
    }
    ctx.window.clipboard().set_text(&code);
    show_toast(ctx, "The code is copied");
    testlog::line("signin-code-copied", &[&code]);
}

// ------------------------------------------------------------ the shield

/// The shield for the page shown.
pub(super) fn sync_shield(ctx: &WindowCtx) {
    let Some(view) = current_webview(ctx) else { return };
    let st = shield::shield(&view);
    ctx.header.shield.update(&ShieldInfo {
        site: st.site,
        here: st.page.min(u32::MAX as u64) as u32,
        total: st.total,
        allowed: st.allowed,
        enabled: st.enabled,
    });
}

/// The shield's per-site toggle: the blockers on (or off) for this page's site.
pub(super) fn set_blockers(ctx: &WindowCtx, on: bool) {
    let Some(uri) = current_webview(ctx).and_then(|v| v.uri()) else { return };
    shield::set_site_allowed(&uri, !on);
}

/// A window of the browser's, shown.
fn open_window(ctx: &WindowCtx, spec: WindowSpec) {
    build_window_as(&ctx.app, ctx.state.clone(), spec, vec![NEW_TAB_URI.into()], 0).present();
}

// ------------------------------------------------------------ the ⋮ menu

/// What a menu item does to its window.
type OnWindow = Rc<dyn Fn(&Rc<WindowCtx>)>;

pub(super) fn main_menu(ctx: &Rc<WindowCtx>, button: &gtk::Button, autohide: bool) -> Rc<MenuPopover> {
    let w = Rc::downgrade(ctx);
    let with = |f: OnWindow| {
        let w = w.clone();
        Rc::new(move || {
            if let Some(ctx) = w.upgrade() {
                f(&ctx);
            }
        }) as crate::menus::Run
    };
    let a = MainActions {
        new_tab: with(Rc::new(|ctx| super::new_tab(ctx, NEW_TAB_URI))),
        new_window: with(Rc::new(|ctx| open_window(ctx, super::new_browser_spec(ctx, false)))),
        new_private_window: with(Rc::new(|ctx| open_window(ctx, super::new_browser_spec(ctx, true)))),
        open: Rc::new(move |uri: &str| {
            if let Some(ctx) = w.upgrade() {
                open_page(&ctx, uri);
            }
        }),
    };
    let mut entries = crate::menus::main_menu(&a);
    if ctx.hand.is_none() {
        return MenuPopover::show(button, Place::Below, entries, autohide);
    }
    // A phone has no keys to press for them.
    for e in &mut entries {
        if let Entry::Item(it) = e {
            it.shortcut = None;
        }
    }
    let m = MenuPopover::show(button, Place::Below, entries, autohide);
    if let Some(list) = m.popover().child().and_downcast::<gtk::Box>() {
        list.prepend(&page_buttons(ctx, &m));
    }
    m
}

/// Over a phone's menu: what a computer's header bar has for the page.
fn page_buttons(ctx: &Rc<WindowCtx>, menu: &Rc<MenuPopover>) -> gtk::Box {
    let row = gtk::Box::builder().homogeneous(true).css_classes(["wb-menu-page"]).build();
    let view = current_webview(ctx);
    let (forward, loading) = view.as_ref().map_or((false, false), |v| (v.can_go_forward(), v.is_loading()));
    let web = view.and_then(|v| v.uri()).is_some_and(|u| !super::is_newtab(&u));
    let add = |icon, name, on, f: fn(&WindowCtx, &WebView)| {
        let b = super::chrome::icon_button(icon, 20, name);
        b.set_sensitive(on);
        let (w, m) = (Rc::downgrade(ctx), Rc::downgrade(menu));
        b.connect_clicked(move |_| {
            if let Some(m) = m.upgrade() {
                m.close();
            }
            if let Some(ctx) = w.upgrade()
                && let Some(v) = current_webview(&ctx)
            {
                f(&ctx, &v);
            }
        });
        row.append(&b);
    };
    add("arrow-right", "Forward", forward, |_, v| v.go_forward());
    if loading {
        add("x", "Stop", true, |_, v| v.stop_loading());
    } else {
        add("refresh-cw", "Reload", web, |_, v| v.reload());
    }
    add("search", "Find in page", web, |ctx, _| super::find_in_page(ctx));
    row
}

/// This window as another kind (the spike's `setMode`; wadbrowser.conf's
/// Full or Focus changing): App takes the page's site as its home and its
/// name; leaving App, the window's the browser's.
pub(super) fn set_mode(ctx: &Rc<WindowCtx>, mode: Mode) {
    {
        let mut spec = ctx.spec.borrow_mut();
        if spec.mode == mode || spec.signin.is_some() {
            return;
        }
        if mode == Mode::App {
            let view = current_webview(ctx);
            let uri = view.as_ref().and_then(|v| v.uri()).map(String::from).unwrap_or_default();
            let home = if site::is_own_page(&uri) || site::host_of(&uri).is_empty() {
                spec.app.as_ref().map_or(NEW_TAB_URI.to_string(), |a| a.start.clone())
            } else {
                let scheme = uri.split_once("://").map_or("https", |(s, _)| s);
                format!("{scheme}://{}", site::authority_of(&uri))
            };
            let name = app_for(&home)
                .map(|a| a.name)
                .or_else(|| view.as_ref().and_then(|v| v.title()).map(String::from).filter(|t| !t.trim().is_empty()))
                .unwrap_or_else(|| site::bare_host(&site::host_of(&home)));
            spec.app = Some(AppSpec { app_id: APP_ID.into(), name, start: home, icon: None });
        } else {
            spec.app = None;
        }
        spec.mode = mode;
    }
    show_mode(ctx);
}

// ------------------------------------------------------------ the page menu

/// Right-click on a page: its menu at `at` (the view's pixels).
pub(super) fn page_menu(ctx: &Rc<WindowCtx>, view: &WebView, at: (f64, f64), autohide: bool) -> Rc<MenuPopover> {
    let uri = view.uri().map(String::from).unwrap_or_default();
    let host = site::bare_host(&site::host_of(&uri));
    let on_machine = machine();
    let m = PageMenu {
        url: uri.clone(),
        can_back: view.can_go_back(),
        can_forward: view.can_go_forward(),
        web_keys: KEYS.with_borrow(|k| k.clone()),
        can_inspect: devtools(),
        create_app_off: (!on_machine).then(|| IN_A_WADSPACE_APPS.to_string()),
        keys_off: (!on_machine).then(|| IN_A_WADSPACE_KEYS.to_string()),
    };
    let (w, v) = (Rc::downgrade(ctx), view.downgrade());
    let on_view = |f: fn(&WebView)| {
        let v = v.clone();
        Rc::new(move || {
            if let Some(v) = v.upgrade() {
                f(&v);
            }
        }) as crate::menus::Run
    };
    let a = PageActions {
        back: on_view(|v| v.go_back()),
        forward: on_view(|v| v.go_forward()),
        reload: on_view(|v| v.reload()),
        inspect: on_view(|v| {
            if let Some(i) = v.inspector() {
                i.show();
            }
        }),
        create_app: Rc::new({
            let (w, v) = (w.clone(), v.clone());
            move || {
                if let (Some(ctx), Some(v)) = (w.upgrade(), v.upgrade()) {
                    create_app_dialog(&ctx, &v);
                }
            }
        }),
        use_key: Rc::new({
            let (w, host) = (w.clone(), host.clone());
            move |k: &WebKey| {
                let (w, host, id, name) = (w.clone(), host.clone(), k.id.clone(), k.name.clone());
                wadd::call(
                    move |d| d.save_web_key("", &host, Some(&id)),
                    move |r| {
                        let Some(ctx) = w.upgrade() else { return };
                        match r {
                            Ok(_) => show_toast(&ctx, &format!("This site signs in with {name}")),
                            Err(e) => said(&ctx, &e),
                        }
                        refresh_keys();
                    },
                );
            }
        }),
        add_key: Rc::new({
            let (w, host) = (w.clone(), host.clone());
            move || {
                let Some(ctx) = w.upgrade() else { return };
                let (w, h) = (w.clone(), host.clone());
                add_signin(
                    &ctx.window,
                    &host,
                    Rc::new(move |name: &str| {
                        let (w, h, name) = (w.clone(), h.clone(), name.to_string());
                        wadd::call(
                            move |d| d.save_web_key(&name, &h, None),
                            move |r| {
                                if let (Some(ctx), Err(e)) = (w.upgrade(), &r) {
                                    said(&ctx, e);
                                }
                                refresh_keys();
                            },
                        );
                    }),
                );
            }
        }),
        edit_keys: Rc::new({
            let (w, host) = (w.clone(), host.clone());
            move || {
                let Some(ctx) = w.upgrade() else { return };
                let keys = KEYS.with_borrow(|k| k.clone());
                let w = w.clone();
                edit_signins(
                    &ctx.window,
                    &keys,
                    &host,
                    Rc::new(move |key: &str, site: &str| {
                        let (w, key, site) = (w.clone(), key.to_string(), site.to_string());
                        wadd::call(
                            move |d| d.remove_site(&key, &site),
                            move |r| {
                                if let (Some(ctx), Err(e)) = (w.upgrade(), &r) {
                                    said(&ctx, e);
                                }
                                refresh_keys();
                            },
                        );
                    }),
                );
            }
        }),
    };
    let _ = w;
    MenuPopover::show(view, Place::Point(at.0, at.1), crate::menus::page_menu(&m, &a), autohide)
}

/// wadd's answer that something didn't work, in a toast.
fn said(ctx: &WindowCtx, e: &Failure) {
    show_toast(ctx, &e.message);
}

// ------------------------------------------------------------ the dialogs

/// "Create app from this page": made by wadd (`assets.webApp`); Open it
/// opens its window (an `--app` one).
fn create_app_dialog(ctx: &Rc<WindowCtx>, view: &WebView) -> crate::dialogs::create_app::CreateAppDialog {
    let uri = view.uri().map(String::from).unwrap_or_default();
    let title = view.title().map(String::from).filter(|t| !t.trim().is_empty());
    let host = site::bare_host(&site::host_of(&uri));
    let info = CreateAppInfo { title: title.unwrap_or(host), url: uri };
    let made: Rc<RefCell<Option<String>>> = Rc::default();
    let w = Rc::downgrade(ctx);
    let m = made.clone();
    let actions = CreateAppActions {
        create: Rc::new(move |app, done| {
            let m = m.clone();
            wadd::call(
                move |d| d.create_web_app(&app.name, &app.url),
                move |r| match r {
                    Ok(id) => {
                        *m.borrow_mut() = Some(id);
                        refresh_apps();
                        done(Ok(()));
                    }
                    Err(e) => done(Err(e.message)),
                },
            );
        }),
        open: Rc::new(move |app| {
            let Some(ctx) = w.upgrade() else { return };
            let id = made.borrow().clone().unwrap_or_else(|| site::bare_host(&site::host_of(&app.url)));
            open_app(&ctx, &id, &app.name, &app.url);
        }),
    };
    create_app(&ctx.window, &info, actions)
}

/// A web app's window (an `--app` one): `id` its id, at `url`.
fn open_app(ctx: &WindowCtx, id: &str, name: &str, url: &str) {
    let app = AppSpec {
        app_id: format!("{}{id}", wadbrowser_core::cli::WEBAPP_PREFIX),
        name: name.to_string(),
        start: url.to_string(),
        icon: None,
    };
    build_window_as(&ctx.app, ctx.state.clone(), WindowSpec::web_app(app, false, None), vec![], 0).present();
}

/// A site asking for the camera, a location…: the dialog, answered once.
pub(super) fn ask_permission(parent: Option<&adw::ApplicationWindow>, ask: Ask) {
    let info = PermissionInfo { site: ask.host.clone(), kinds: ask.kinds.clone(), can_remember: ask.can_remember };
    let ask = Rc::new(RefCell::new(Some(ask)));
    let on: gtk::Widget = match parent {
        Some(p) => p.clone().upcast(),
        None => return,
    };
    permission(
        &on,
        &info,
        Rc::new(move |allow, remember| {
            if let Some(ask) = ask.borrow_mut().take() {
                ask.answer(allow, remember);
            }
        }),
    );
}

// ------------------------------------------------------------ web apps and keys

/// The web app (yours, the wadspace's, the catalog's) a URL's site is.
fn app_for(url: &str) -> Option<App> {
    let host = site::bare_host(&site::host_of(url));
    let mut all = APPS.with_borrow(|a| a.clone());
    all.extend(wad_model::catalog::WEB_APPS.iter().map(|s| App {
        id: s.id.into(),
        name: s.name.into(),
        url: s.url.into(),
        icon: wad_model::catalog::site_icon(s.id, Some(s.url)).map(|p| internal::res_url(&p)),
        mine: false,
    }));
    all.into_iter().find(|a| site::bare_host(&site::host_of(&a.url)) == host)
}

/// A web app's icon for a page: the catalog's for its site, else its site's favicon.
fn icon_for(id: &str, url: &str) -> Option<String> {
    wad_model::catalog::site_icon(id, Some(url)).map(|p| if p.starts_with('/') { internal::res_url(&p) } else { p })
}

#[derive(Deserialize)]
struct WadspaceApp {
    id: String,
    name: String,
    url: String,
}

/// A wadspace's web apps (webapps.json), their icons as data URIs.
fn read_wadspace_apps() -> Vec<App> {
    let path = std::env::var("WADBROWSER_WEBAPPS").unwrap_or_else(|_| WEBAPPS_FILE.to_string());
    let Ok(text) = std::fs::read_to_string(&path) else { return vec![] };
    let list: Vec<WadspaceApp> = match serde_json::from_str(&text) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("{path}: {e}");
            return vec![];
        }
    };
    let icons = std::path::Path::new(&path).parent().map(|d| d.join("icons")).unwrap_or(WEBAPP_ICONS.into());
    list.into_iter()
        .map(|a| {
            let png = std::fs::read(icons.join(format!("{}.png", a.id))).ok();
            let icon = png
                .map(|b| format!("data:image/png;base64,{}", glib::base64_encode(&b)))
                .or_else(|| icon_for(&a.id, &a.url));
            App { id: a.id, name: a.name, url: a.url, icon, mine: false }
        })
        .collect()
}

/// The web apps again: wadd's (the machine's), or the wadspace's file's;
/// open new tabs and settings pages show them when they've come.
fn refresh_apps() {
    let done = |apps: Vec<App>| {
        let changed = APPS.with_borrow_mut(|a| {
            let changed = *a != apps;
            *a = apps;
            changed
        });
        if changed {
            reload_pages(&["wadbrowser://newtab", "wadbrowser://home", "wadbrowser://settings"]);
        }
    };
    if machine() {
        wadd::call(
            |d| d.web_apps(),
            move |r| match r {
                Ok(list) => done(
                    list.into_iter()
                        .map(|a| App { icon: icon_for(&a.id, &a.url), id: a.id, name: a.name, url: a.url, mine: true })
                        .collect(),
                ),
                Err(e) if e.is_unreachable() => {}
                Err(e) => tracing::warn!("wadd's web apps: {e}"),
            },
        );
    } else {
        let (tx, rx) = async_channel::bounded(1);
        let spawned = std::thread::Builder::new().name("wadbrowser-webapps".into()).spawn(move || {
            let _ = tx.send_blocking(read_wadspace_apps());
        });
        if spawned.is_ok() {
            glib::spawn_future_local(async move {
                if let Ok(apps) = rx.recv().await {
                    done(apps);
                }
            });
        }
    }
}

/// The saved sign-ins again: wadd's web keys, or this wadspace's
/// (signins.json). On the machine they're the engine's keys too
/// (`HOOK(keys-on-machine)`): a page on a key's site goes into the key's
/// profile, its cookies in the key's folder, as in a wadspace.
fn refresh_keys() {
    if machine() {
        wadd::call(
            |d| d.web_keys(),
            |r| match r {
                Ok(keys) => {
                    if wadbrowser_webkit::set_machine_keys(wadbrowser_core::profiles::SignIns::from_machine(&keys)) {
                        wadbrowser_webkit::rehome();
                    }
                    KEYS.with_borrow_mut(|k| {
                        *k = keys
                            .into_iter()
                            .map(|s| WebKey { id: s.id, name: s.name, sites: s.sites, used_by: s.used_by.len() as u32 })
                            .collect();
                    });
                }
                Err(e) if e.is_unreachable() => {}
                Err(e) => tracing::warn!("wadd's keys: {e}"),
            },
        );
    } else {
        let keys = wadbrowser_webkit::signins()
            .signins
            .iter()
            .filter(|s| s.web)
            .map(|s| WebKey {
                id: s.id.clone(),
                name: if s.name.is_empty() { s.id.clone() } else { s.name.clone() },
                sites: s.sites.clone(),
                used_by: 0,
            })
            .collect();
        KEYS.with_borrow_mut(|k| *k = keys);
    }
}

/// Pages at these addresses, in every window, drawn again.
fn reload_pages(prefixes: &[&str]) {
    for ctx in all_windows() {
        for v in super::views(&ctx) {
            let uri = v.uri().map(String::from).unwrap_or_default();
            if prefixes.iter().any(|p| uri.starts_with(p)) {
                v.reload();
            }
        }
    }
}

// ------------------------------------------------------------ screenshots

/// Screenshots' hook (`WADBROWSER_SHOT`): once a window's first page has
/// loaded, what it names opened as if clicked, and kept open (there's no
/// click to close it on): `main-menu`, `page-menu`, `page-menu-signins`,
/// `shield`, `create-app`, `add-signin`, `edit-signins`.
pub(super) fn shot(ctx: &Rc<WindowCtx>) {
    let Ok(what) = std::env::var("WADBROWSER_SHOT") else { return };
    let Some(view) = current_webview(ctx) else { return };
    let host = site::bare_host(&site::host_of(&view.uri().unwrap_or_default()));
    match what.as_str() {
        "main-menu" => drop(main_menu(ctx, &ctx.header.menu, false)),
        "page-menu" => drop(page_menu(ctx, &view, (640.0, 250.0), false)),
        "page-menu-signins" => {
            let m = page_menu(ctx, &view, (640.0, 250.0), false);
            glib::timeout_add_local_once(std::time::Duration::from_millis(250), move || {
                let _ = m.open("page-signins");
            });
        }
        "shield" => {
            ctx.header.shield.popover().set_autohide(false);
            ctx.header.shield.popup();
        }
        "create-app" => drop(create_app_dialog(ctx, &view)),
        "add-signin" => drop(add_signin(&ctx.window, &host, Rc::new(|_: &str| {}))),
        "edit-signins" => {
            drop(edit_signins(&ctx.window, &KEYS.with_borrow(|k| k.clone()), &host, Rc::new(|_: &str, _: &str| {})))
        }
        other => tracing::warn!("WADBROWSER_SHOT={other}: nothing by that name"),
    }
}
