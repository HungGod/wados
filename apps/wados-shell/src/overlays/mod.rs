//! What shows over everything, full-screen wadspaces included (OVERLAY
//! layer): toasts, Super+Tab's switcher, Alt+Space's search, and the dialogs
//! (a device asking to be trusted, the shell's yes-or-no: [`confirm`]). And,
//! since they're per display too.
//!
//! A full-screen wadspace's ways out are the line at its top (bar::Hover)
//! and the keys: Super+Tab along the open wadspaces and the desktop,
//! Alt+Space for anything, Ctrl+Alt+↓ into a window.
//!
//! The interface main.rs uses: `Overlays::new(shell)`. Its `wadsctl`
//! commands, registered with the shell:
//!
//! - `switcher next|prev` (labwc's Super+Tab, Super+Shift+Tab): one along
//!   the desktop and the open wadspaces (stops.rs), or back; `switcher`
//!   says where that is;
//! - `own [ws]`: the window in front's wadspace gets the whole screen;
//!   `split <a> <b> [above|across]`: two share it; `split <a>`: no more;
//! - `search` (Alt+Space: open, or close), `search close|enter|state`,
//!   `search for <words>` (type them);
//! - `spaces`: a full-screen wadspace to the background, and the desktop
//!   ;
//! - `toast [info|ok|warn|error] <words>`, `toasts` (what's showing),
//!   `toasts press <label>` (the newest toast's own button: Show link, Retry);
//! - `dialog` (what's up), `dialog later|deny|trust|ok|cancel|close` (and a
//!   sheet's buttons, by the names it gives them);
//! - `displays`;
//! - `log`: what it was asked to show.

mod dialog;
pub mod focus;
mod search;
mod toasts;

pub use dialog::{Confirm, Frame, Sheet, Tone, confirm, device_icon, frame, hide_sheet, show_sheet};
pub use toasts::{expect_body, toast_doing, toast_with};

use std::cell::RefCell;
use std::rc::Rc;

use wad_model::SessionDisplay;
use wad_proto::Level;

use crate::bar::in_front;
use crate::shell::Shell;
use crate::store::Change;

const CSS: &str = r#"
window.wados-toasts, window.wados-dialog { background: transparent; }
window.wados-search { background-color: rgb(5 3 12 / 0.5); }

/* Toasts. */
.ov-toast {
  padding: 12px 10px 12px 12px;
  border-radius: 14px;
  border: 1px solid var(--line-strong);
  background-color: rgb(27 19 45 / 0.97);
  box-shadow: 0 10px 24px -14px var(--shadow);
  margin: 0 0 2px 0;
}
.ov-tic { min-width: 28px; min-height: 28px; border-radius: 9px; background-color: var(--surface-3); color: var(--muted); }
.ov-toast.wb-ok .ov-tic { background-color: var(--accent-soft); color: var(--accent); }
.ov-toast.wb-error .ov-tic { background-color: var(--danger-soft); color: var(--danger); }
.ov-toast.wb-warn .ov-tic { background-color: var(--warn-soft); color: var(--warn); }
.ov-toast-title { font-size: 13px; font-weight: 600; }
.ov-toast-body { font-size: 12.5px; color: var(--muted); }

/* A dialog (ui/Dialog.svelte): a card over the dimmed screen. */
.ov-scrim { background-color: var(--dim); }
.ov-dialog {
  border-radius: 24px;
  border: 1px solid var(--line-strong);
  background-color: rgb(20 13 34 / 0.97);
  box-shadow: 0 30px 80px -20px var(--shadow);
}
.ov-dialog-head { padding: 20px 20px 0; }
.ov-dialog-badge { border-radius: 12px; }
.ov-dialog-badge.warn { background-color: var(--warn-soft); color: var(--warn); }
.ov-dialog-badge.accent { background-color: var(--accent-soft); color: var(--accent); }
.ov-dialog-badge.magenta { background-color: var(--accent-2-soft); color: var(--accent-2); }
.ov-dialog-title { font-family: 'Space Grotesk', Inter, sans-serif; font-weight: 600; font-size: 18px; letter-spacing: -0.18px; }
button.ov-dialog-x { min-width: 30px; min-height: 30px; padding: 0; border: none; border-radius: 8px; background: none; box-shadow: none; color: var(--muted); }
button.ov-dialog-x:hover { background-color: var(--surface-2); color: var(--fg); }
.ov-dialog-body { padding: 16px 20px 20px; color: var(--muted); }
.ov-dialog-foot { padding: 0 20px 20px; }
button.ov-act, button.ov-x, button.ov-r {
  background: none; border: none; box-shadow: none; outline: none; text-shadow: none;
  color: var(--fg); min-height: 0; min-width: 0; padding: 0;
}
button.ov-act { border: 1px solid var(--line-strong); background-color: var(--surface-3); border-radius: 8px; min-height: 26px; padding: 0 10px; font-size: 12.5px; font-weight: 600; }
button.ov-act:hover { border-color: var(--accent); }
button.ov-x { min-width: 24px; min-height: 24px; border-radius: 6px; color: var(--faint); }
button.ov-x:hover { color: var(--fg); background-color: var(--surface-3); }

/* Alt+Space. */
.ov-search {
  border-radius: 18px;
  border: 1px solid var(--line-strong);
  background-color: rgb(14 9 25 / 0.97);
  box-shadow: 0 30px 80px -20px rgb(0 0 0 / 0.85);
}
.ov-field { padding: 16px 18px; border-bottom: 1px solid var(--line); color: var(--muted); }
text.ov-q, .ov-q { font-size: 18px; font-weight: 500; color: var(--fg); background: none; }
.ov-kbd { padding: 3px 7px; border-radius: 6px; border: 1px solid var(--line-strong); font-size: 11px; color: var(--faint); }
.ov-results { padding: 6px; }
button.ov-r { padding: 8px 10px; border-radius: 11px; }
button.ov-r.ov-on { background-color: rgb(127 211 255 / 0.16); }
.ov-r-name { font-size: 14px; font-weight: 600; }
.ov-r-kind { font-size: 12px; color: var(--muted); }
.ov-r-ws { font-size: 12px; color: var(--muted); }
.ov-dot { min-width: 7px; min-height: 7px; border-radius: 99px; background-color: var(--accent); }
.ov-none { padding: 18px; color: var(--muted); }
.ov-foot { padding: 9px 16px; border-top: 1px solid var(--line); font-size: 11.5px; color: var(--faint); }

/* Focus. */
.ov-focus-cover { background-color: #000; color: var(--muted); }
.ov-focus-left { font-family: 'Space Grotesk', Inter, sans-serif; font-size: 36px; font-weight: 600; color: var(--fg); }
.ov-focus-note { font-size: 14px; color: var(--muted); }
.ov-focus-until { margin-top: 8px; font-size: 13px; color: var(--muted); }
button.ov-step-b { min-height: 32px; padding: 0 10px; border-radius: 9px; font-size: 13px; }
button.ov-step-b:hover { background-color: var(--surface-3); }
button.ov-step-b:disabled { color: var(--faint); }
"#;

pub struct Overlays {
    toasts: Rc<toasts::Toasts>,
    dialogs: Rc<dialog::Dialogs>,
    search: Rc<search::Search>,
    /// What it was asked to show (tests read it back: `wadsctl log`).
    log: RefCell<Vec<String>>,
    pub focus: Rc<focus::FocusUi>,
}

impl Overlays {
    pub fn new(shell: &Rc<Shell>) -> Rc<Self> {
        if let Some(d) = gtk::gdk::Display::default() {
            wad_gtk::kit::install(&d);
            wad_gtk::theme::add_css(&d, CSS);
        }
        let me = Rc::new(Self {
            toasts: toasts::Toasts::new(shell),
            dialogs: dialog::Dialogs::new(shell),
            search: search::Search::new(shell),
            log: RefCell::default(),
            focus: focus::FocusUi::new(shell),
        });
        shell.set_focus_ui(&me.focus);
        let w = Rc::downgrade(&me);
        me.search.on_open(move |r| {
            if let Some(m) = w.upgrade() {
                m.note(&format!("search: {}/{}", r.ws, r.variant));
            }
        });

        let w = Rc::downgrade(&me);
        shell.store.watch(move |c| {
            let Some(m) = w.upgrade() else { return };
            if let Change::Notice { level, title, undo, body, icon, action, toast } = c {
                m.note(title);
                if *toast {
                    m.toasts.push_notice(*level, title, undo.clone(), body.clone(), icon.clone(), action.clone());
                }
            }
        });
        me.ctl(shell);
        me
    }

    fn note(&self, what: &str) {
        let mut log = self.log.borrow_mut();
        log.push(what.to_string());
        let n = log.len();
        if n > 200 {
            log.drain(..n - 200);
        }
    }

    fn ctl(self: &Rc<Self>, shell: &Rc<Shell>) {
        let w = Rc::downgrade(self);
        let s = shell.clone();
        shell.on_ctl("displays", move |args| match args {
            [] => {
                let all: Vec<String> =
                    s.displays().iter().map(|d| format!("{}={}({})", d.n, d.connector, d.name)).collect();
                format!("ok {}", all.join(" "))
            }
            ["open", ws, n] => match s.displays().iter().find(|d| d.n.to_string() == *n) {
                Some(d) => {
                    s.open_on(ws, &d.connector);
                    "ok".into()
                }
                None => format!("error no display {n}"),
            },
            ["on", ws] => format!("ok {}", s.placer.output_of(ws)),
            _ => "error displays [open <ws> <n> | on <ws>]".into(),
        });
        let f = Rc::downgrade(&self.focus);
        let s = shell.clone();
        shell.on_ctl("focus", move |args| match (args, f.upgrade()) {
            (["start", id, minutes], Some(f)) => {
                f.start(id, minutes.parse().unwrap_or(0));
                "ok".into()
            }
            ([], _) => match s.store.focus() {
                Some(x) => format!("ok on {} {}", x.ws, x.until),
                None => "ok off".into(),
            },
            _ => "error focus [start <ws> <minutes>]".into(),
        });
        let s = shell.clone();
        shell.on_ctl("switcher", move |args| {
            let Some(m) = w.upgrade() else { return "error gone".into() };
            // Noted as asked (Super+Tab's keybind; tests read it back).
            match args {
                [] => {}
                ["next" | "prev"] => {
                    m.note(&format!("switcher {}", args[0]));
                    s.step(args[0] == "prev");
                }
                _ => return "error switcher [next|prev]".into(),
            }
            let all: Vec<String> = s.stops.list().iter().map(|x| x.spaces.join("+")).collect();
            let at = s.stops.here().map(|x| x.spaces.join("+")).unwrap_or_else(|| "desktop".into());
            format!("ok at={at} of=desktop,{}", all.join(",").trim_end_matches(','))
        });
        let w = Rc::downgrade(self);
        shell.on_ctl("search", move |args| {
            let Some(m) = w.upgrade() else { return "error gone".into() };
            match args {
                [] => {
                    m.search.toggle();
                    if m.search.is_open() {
                        m.note("search");
                    }
                    "ok".into()
                }
                ["state"] => m.search.state(),
                ["close"] => {
                    m.search.close();
                    "ok".into()
                }
                ["enter"] => {
                    m.search.enter();
                    "ok".into()
                }
                ["for", words @ ..] => {
                    m.search.set_query(&words.join(" "));
                    m.search.state()
                }
                _ => "error search [state|close|enter|for <words>]".into(),
            }
        });
        let s = shell.clone();
        shell.on_ctl("spaces", move |_| {
            // Out of the wadspace you're in (it keeps running) to the desktop.
            let id = s.stops.here().map(|x| x.key);
            s.desktop();
            format!("ok {}", id.unwrap_or_default())
        });
        let s = shell.clone();
        shell.on_ctl("windowed", move |_| {
            // Ctrl+Alt+↓: the wadspace you're in into a window (none: nothing).
            match s.stops.here() {
                Some(x) => {
                    s.into_windows(&x.spaces);
                    format!("ok {}", x.key)
                }
                None => "ok".into(),
            }
        });
        let s = shell.clone();
        shell.on_ctl("own", move |args| {
            // A title bar's "Give it a space of its own": the window in front's.
            let id = match args {
                [id] => Some(id.to_string()),
                _ => {
                    let w = s.placer.windows();
                    w.iter().find(|t| in_front(t)).and_then(|t| t.wadspace()).map(str::to_string)
                }
            };
            match id.filter(|id| s.store.is_running(id)) {
                Some(id) => {
                    s.open(&id, SessionDisplay::Screen);
                    format!("ok {id}")
                }
                None => "error it isn't a wadspace".into(),
            }
        });
        let s = shell.clone();
        shell.on_ctl("split", move |args| match args {
            [a, b, rest @ ..] => {
                let mut l = crate::stops::Layout::pair(a, b, 0, rest.contains(&"above"));
                if rest.contains(&"across") {
                    let one = |display: usize, x: &str| crate::stops::Side {
                        display,
                        column: false,
                        ratio: 500,
                        spaces: vec![x.to_string()],
                    };
                    l.sides = vec![one(0, a), one(1, b)];
                }
                s.arrange(l);
                "ok".into()
            }
            [] => "error split <ws> [<ws> [above|across]]".into(),
            [id] => {
                s.separate(id);
                "ok".into()
            }
        });
        let (w, s) = (Rc::downgrade(self), shell.clone());
        shell.on_ctl("toast", move |args| {
            if w.upgrade().is_none() {
                return "error gone".into();
            }
            let (level, words) = match args.split_first() {
                Some((&"info", rest)) => (Level::Info, rest),
                Some((&"ok", rest)) => (Level::Ok, rest),
                Some((&"warn", rest)) => (Level::Warn, rest),
                Some((&"error", rest)) => (Level::Error, rest),
                _ => (Level::Info, args),
            };
            if words.is_empty() {
                return "error toast [info|ok|warn|error] <words>".into();
            }
            s.toast(level, &words.join(" "), None);
            "ok".into()
        });
        // A phase 8 notice as wadd sends one (JSON, `kind` left out): its body, icon, button, bell-only.
        let s2 = shell.clone();
        shell.on_ctl("notice", move |args| {
            let json = args.join(" ");
            let mut v: serde_json::Value = match serde_json::from_str(&json) {
                Ok(v) => v,
                Err(e) => return format!("error notice <json>: {e}"),
            };
            v["kind"] = "notice".into();
            match serde_json::from_value::<wad_proto::Event>(v) {
                Ok(e @ wad_proto::Event::Notice { .. }) => {
                    s2.store.apply(e);
                    "ok".into()
                }
                Ok(_) => "error not a notice".into(),
                Err(e) => format!("error notice <json>: {e}"),
            }
        });
        let w = Rc::downgrade(self);
        shell.on_ctl("dialog", move |args| {
            let Some(m) = w.upgrade() else { return "error gone".into() };
            match args {
                [] => m.dialogs.state(),
                [what] => {
                    if m.dialogs.press(what) {
                        m.note(&format!("dialog {what}"));
                        "ok".into()
                    } else {
                        format!("error no {what} here: {}", m.dialogs.state())
                    }
                }
                _ => "error dialog [later|deny|trust|ok|cancel|close|<a sheet's button>]".into(),
            }
        });
        let w = Rc::downgrade(self);
        shell.on_ctl("toasts", move |args| match w.upgrade() {
            Some(m) if !args.is_empty() => match args {
                ["press", label @ ..] if !label.is_empty() => {
                    if m.toasts.press(&label.join(" ")) {
                        "ok".into()
                    } else {
                        format!("error no toast has {:?}", label.join(" "))
                    }
                }
                _ => "error toasts [press <label>]".into(),
            },
            Some(m) => {
                let t: Vec<String> = m
                    .toasts
                    .shown()
                    .into_iter()
                    .map(|t| match t.body {
                        Some(b) => format!("{}: {b}", t.title),
                        None => t.title,
                    })
                    .collect();
                let size = m.toasts.size().map(|(w, h)| format!("{w}x{h}")).unwrap_or_else(|| "hidden".into());
                format!("ok {size} {}", t.join(" | "))
            }
            None => "error gone".into(),
        });
        let w = Rc::downgrade(self);
        shell.on_ctl("log", move |_| match w.upgrade() {
            Some(m) => format!("ok {}", m.log.borrow().join(" | ")),
            None => "error gone".into(),
        });
    }
}
