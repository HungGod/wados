//! The bar's look: its pods, what's in them, the tray's flyouts, menus.
//! GTK has no backdrop blur, so the glass is a little less see-through.

use std::cell::Cell;

pub const CSS: &str = r#"
/* ---- the pods */
.wb-pod {
  background-color: rgb(14 9 25 / 0.94);
  border: 1px solid var(--line-strong);
  border-radius: 17px;
  min-height: 50px;
  padding: 0 6px;
}
.wb-pod.wb-spaces, .wb-pod.wb-windows { padding: 0 4px; }

/* Every button of ours starts bare. */
button.wb-tb, button.wb-space, button.wb-window, button.wb-shut, button.wb-map-name, button.wb-map-free, button.wb-row, button.wb-menu-item,
button.wb-x, button.wb-tile, button.wb-act, button.wb-quiet, button.wb-res,
button.wb-fs, button.wb-ghost, button.wb-day {
  background: none;
  border: none;
  box-shadow: none;
  outline: none;
  text-shadow: none;
  color: var(--fg);
  min-height: 0;
  min-width: 0;
  padding: 0;
  font-weight: inherit;
}
button.wb-tb { min-height: 36px; min-width: 18px; padding: 0 8px; border-radius: 10px; }
button.wb-tb.wb-main { min-height: 40px; min-width: 40px; padding: 0; border-radius: 11px; }
button.wb-tb:hover, button.wb-tb.wb-on { background-color: var(--surface-3); }
button.wb-tb:disabled { color: var(--faint); }
.wb-badge { min-width: 7px; min-height: 7px; border-radius: 99px; background-color: var(--accent); margin: 5px 3px 0 0; }

/* ---- an open wadspace: its artwork; the one you're in is wider, edged in the accent */
button.wb-space { min-width: 36px; min-height: 36px; border-radius: 10px; margin: 4px; opacity: 0.85; transition: min-width 260ms cubic-bezier(0.2, 0.85, 0.25, 1), box-shadow 200ms, opacity 200ms; }
button.wb-space:hover { opacity: 1; }
.wb-art { min-width: 36px; min-height: 36px; border-radius: 10px; background-color: var(--surface-3); }
.wb-letter { font-family: 'Space Grotesk', Inter, sans-serif; font-weight: 700; font-size: 16px; color: var(--fg); }
button.wb-space.wb-here { min-width: 60px; opacity: 1; box-shadow: 0 0 0 2px rgb(14 9 25), 0 0 0 4px var(--accent); }
button.wb-space.wb-dim { opacity: 0.45; }
button.wb-space.wb-home { background-color: var(--surface-3); opacity: 1; }
button.wb-space.wb-home:hover { background-color: #33264f; }
/* Something held over it that it would take. */
button.wb-space.wb-hot { opacity: 1; box-shadow: 0 0 0 2px var(--c-app); }

/* ---- a window: a little window */
.wb-window-at { padding: 8px 3px; }
button.wb-window { border-radius: 7px; }
.wb-win { min-width: 41px; min-height: 31px; border-radius: 7px; border: 1.5px solid #8d879b; background-color: var(--surface-2); color: #e6e1ee; }
.wb-win-bar { min-height: 7px; padding: 0 4px; background-color: #8d879b; }
.wb-win-dot { min-width: 3px; min-height: 3px; border-radius: 3px; background-color: #2a2140; }
button.wb-window:hover .wb-win { border-color: #cfc9da; }
button.wb-window.wb-front .wb-win { border-color: var(--accent); }
button.wb-window.wb-front .wb-win-bar { background-color: var(--accent); }
button.wb-window.wb-away .wb-win { opacity: 0.5; border-style: dashed; }
button.wb-shut { min-width: 18px; min-height: 18px; border-radius: 99px; background-color: var(--fg); color: var(--bg); opacity: 0; margin: 1px 0 0 0; }
.wb-window-at:hover button.wb-shut, button.wb-shut:focus-visible { opacity: 1; }
button.wb-shut:hover { background-color: var(--danger); }

/* ---- over a wadspace */
window.wados-hover, window.wados-divider { background: transparent; }
.wb-hover { padding: 10px 14px 0; }
.wb-line { min-width: 120px; min-height: 4px; border-radius: 4px; background-color: rgb(255 255 255 / 0.55); box-shadow: 0 0 3px rgb(0 0 0 / 0.6); transition: opacity 160ms; }
.wb-tip { padding: 4px 12px; border-radius: 99px; background-color: rgb(14 9 25 / 0.94); border: 1px solid var(--line-strong); font-size: 13px; font-weight: 600; color: var(--fg); }
/* It lies over both edges (the grab), so only a line of it shows. */
.wb-divider { background: linear-gradient(#000, #000) center / 2px 100% no-repeat; }
.wb-divider.column { background-size: 100% 2px; }
.wb-divider:hover { background-color: #15101f; }
.wb-grip { border-radius: 4px; background-color: rgb(255 255 255 / 0.75); box-shadow: 0 0 0 2px rgb(0 0 0 / 0.6); }
.wb-divider:hover .wb-grip { background-color: var(--accent); }

/* ---- sharing the screen */
.wb-map { padding: 4px; border-radius: 12px; background-color: #000; border: 1px solid var(--line-strong); }
.wb-map-part { border-radius: 8px; background-color: var(--surface-3); }
button.wb-map-name { font-size: 13px; font-weight: 600; color: #fff; text-shadow: 0 1px 4px #000; border-radius: 8px; }
button.wb-map-name:hover { background-color: rgb(0 0 0 / 0.35); }
button.wb-map-name.wb-picked { box-shadow: inset 0 0 0 2px var(--accent); }
button.wb-x.wb-map-x { margin: 4px; background-color: rgb(10 6 20 / 0.8); color: #fff; }
button.wb-map-free { border-radius: 8px; border: 1px dashed #6d667c; color: var(--muted); font-size: 13px; font-weight: 600; }
button.wb-map-free:hover, button.wb-map-free.wb-picked { border-color: var(--accent); color: var(--fg); }
/* On another display: its number. */
.wb-on-n { min-width: 16px; min-height: 16px; border-radius: 5px; background-color: var(--surface-3); border: 1px solid var(--line-strong); font-size: 10px; font-weight: 700; color: var(--muted); }

/* ---- the tray */
.wb-clock { padding: 0 10px; border-radius: 10px; min-height: 38px; }
.wb-clock:hover, .wb-clock.wb-on { background-color: var(--surface-3); }
.wb-battery-n { font-size: 12px; font-weight: 600; }
.wb-clock-t { font-size: 13px; font-weight: 600; }
.wb-clock-d { font-size: 11px; color: var(--muted); }
.wb-count { min-width: 16px; min-height: 16px; padding: 0 4px; border-radius: 8px; background-color: var(--accent-2); color: #fff; font-size: 10.5px; font-weight: 700; margin: 1px -1px 0 0; }

/* ---- flyouts, menus: popovers of our own glass */
popover.wb-pop { background: none; padding: 0; box-shadow: none; }
popover.wb-pop > contents {
  font-family: Inter, system-ui, sans-serif;
  background-color: rgb(20 13 34); /* opaque: no blur behind it here */
  border: 1px solid var(--line-strong);
  border-radius: 18px;
  padding: 14px;
  box-shadow: 0 24px 60px -16px var(--shadow);
  color: var(--fg);
}
popover.wb-menu > contents { border-radius: 14px; padding: 6px; background-color: rgb(27 19 45); }
popover.wb-start-pop > contents { border-radius: 20px; padding: 12px; background-color: rgb(14 9 25); }

.wb-fly-head { padding: 2px 4px 8px; }
.wb-h3 { font-family: 'Space Grotesk', Inter, sans-serif; font-size: 16px; font-weight: 600; }
.wb-h4 { margin: 10px 4px 4px; font-size: 11.5px; letter-spacing: 0.06em; font-weight: 600; color: var(--faint); }
.wb-foot { padding-top: 8px; margin-top: 4px; border-top: 1px solid var(--line); }
.wb-p { margin: 4px 6px 8px; font-size: 13px; color: var(--muted); }
.wb-small-t { font-size: 11.5px; color: var(--muted); }
.wb-row { min-height: 32px; padding: 6px 10px; border-radius: 11px; }
button.wb-row { min-height: 32px; padding: 6px 10px; }
button.wb-row:hover { background-color: var(--surface-3); }
.wb-row.wb-on-row { background-color: var(--accent-soft); }
.wb-row.wb-on-row wad-icon { color: var(--accent); }
.wb-later { padding: 10px 12px; border-radius: 12px; background-color: var(--surface-2); border: 1px dashed var(--line-strong); font-size: 12.5px; color: var(--muted); }
button.wb-quiet { min-height: 30px; padding: 0 10px; border-radius: 9px; font-size: 12.5px; color: var(--muted); }
button.wb-quiet:hover { background-color: var(--surface-3); color: var(--fg); }
button.wb-quiet:disabled { color: var(--faint); }
button.wb-ghost { min-height: 26px; padding: 0 10px; border-radius: 8px; font-size: 12.5px; font-weight: 600; border: 1px solid var(--line-strong); }
button.wb-ghost:hover { background-color: var(--surface-3); }
button.wb-ghost.wb-danger { color: var(--danger); }
button.wb-x { min-width: 24px; min-height: 24px; border-radius: 6px; color: var(--faint); }
button.wb-x:hover { color: var(--fg); background-color: var(--surface-3); }

/* The jobs. */
.wb-job { padding: 10px; border-radius: 12px; background-color: var(--surface-2); }
.wb-job-t { font-weight: 600; font-size: 13px; }
.wb-err { color: var(--danger); }
progressbar.wb-progress > trough { min-height: 4px; border-radius: 2px; background-color: var(--surface-3); border: none; }
progressbar.wb-progress > trough > progress { min-height: 4px; min-width: 0; margin: 0; border-radius: 2px; background-image: none; background-color: var(--accent); border: none; box-shadow: none; }
/* The strips scroll sideways with no bar showing. */
scrolledwindow.wb-scroll > scrollbar, scrolledwindow.wb-scroll > scrollbar slider { min-width: 0; min-height: 0; margin: 0; padding: 0; border: none; }

/* The hidden icons. */
button.wb-tile { padding: 10px; border-radius: 12px; border: 1px solid var(--line); background-color: var(--surface-2); font-size: 13px; font-weight: 500; }
button.wb-tile:hover { border-color: var(--line-strong); background-color: var(--surface-3); }
button.wb-tile wad-icon { color: var(--accent); }
.wb-tile small, .wb-tile .wb-small-t { font-size: 11.5px; font-weight: 400; color: var(--muted); }

/* The notifications. */
.wb-ev { padding: 8px; border-radius: 12px; }
.wb-ev:hover { background-color: var(--surface-2); }
.wb-eic { min-width: 28px; min-height: 28px; border-radius: 9px; background-color: var(--surface-3); color: var(--muted); }
.wb-ok .wb-eic { color: var(--accent); }
.wb-warn .wb-eic { color: var(--warn); }
.wb-error .wb-eic { color: var(--danger); }
.wb-ev-title { font-size: 13px; font-weight: 600; }
.wb-ev-body { font-size: 12.5px; color: var(--muted); }
.wb-ev-time { font-size: 11px; color: var(--faint); }

/* The calendar. */
.wb-cal { padding: 6px; border-radius: 14px; background-color: var(--surface-2); }
.wb-cal-name { font-weight: 600; padding: 4px 0 8px; }
.wb-dow { font-size: 11px; color: var(--faint); }
.wb-day { min-height: 30px; min-width: 40px; border-radius: 8px; font-size: 13px; }
.wb-today { background-color: var(--accent); color: var(--accent-fg); font-weight: 700; }

/* A menu (right-click). */
button.wb-menu-item { min-height: 22px; min-width: 200px; padding: 6px 10px; border-radius: 9px; }
button.wb-menu-item:hover { background-color: var(--surface-3); }
button.wb-menu-item:disabled { color: var(--faint); }
button.wb-menu-item wad-icon { color: var(--muted); }
button.wb-menu-item.wb-danger, button.wb-menu-item.wb-danger wad-icon { color: var(--danger); }
.wb-menu-sep { min-height: 1px; margin: 5px 8px; background-color: var(--line); }

/* The logo's menu. */
entry.wb-search, .wb-search {
  min-height: 36px;
  padding: 0 12px;
  border-radius: 11px;
  background-color: var(--bg-2);
  border: 1px solid var(--line-strong);
  box-shadow: none;
  outline: none;
  color: var(--fg);
}
button.wb-res { padding: 8px 2px 6px; border-radius: 12px; min-width: 0; }
button.wb-res:hover { background-color: var(--surface-3); }
.wb-res-name { font-size: 12px; color: var(--fg); }
.wb-ai { min-width: 40px; min-height: 40px; border-radius: 12px; background-color: var(--surface-3); }
.wb-avatar { min-width: 28px; min-height: 28px; border-radius: 99px; background-color: var(--accent-2-soft); color: var(--accent-2); font-weight: 700; font-size: 13px; }
.wb-me { font-size: 13px; font-weight: 500; }
button.wb-tb.wb-pw { min-height: 32px; min-width: 32px; padding: 0; border-radius: 9px; }
"#;

thread_local! {
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Adds the bar's CSS to the display, once.
pub fn install() {
    if INSTALLED.with(|i| i.replace(true)) {
        return;
    }
    if let Some(d) = gtk::gdk::Display::default() {
        wad_gtk::theme::add_css(&d, CSS);
    }
}
