//! Where you can be: the desktop, and each running wadspace that has the
//! whole screen (or a part of it, side by side with another: a [`Layout`]).
//! Super+Tab, and a scroll on the bar, go along them in the order they were
//! opened, the desktop first. Going back stops at the desktop; going on past
//! the last wadspace comes round to it.
//!
//! A wadspace in a window isn't one of them: it's on the desktop, with the
//! machine's own windows.
//!
//! The desktop minimizes the wadspaces on the screen (their display is the
//! background: they keep running), so it's really there; going to one brings
//! its windows up at once and then tells wadd, so nothing waits on wadd. How
//! it moves (`wm::Motion`) is labwc's (host/labwc's 0005).
//!
//! Layouts are the person's: they stay together until they're separated, and
//! are kept in `~/.local/state/wados/layouts.json`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::glib;
use serde::{Deserialize, Serialize};
use wad_model::SessionDisplay;

use crate::machine::Page;
use crate::shell::Shell;
use crate::store::Store;
use crate::wm::{Motion, Region, Top};

/// How long what was just asked for stands before the windows are believed
/// (they're still moving).
const SETTLE: Duration = Duration::from_millis(700);

/// What's on one display of a layout: one wadspace, or two side by side (or
/// one above the other).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Side {
    /// The display's place in the shell's order (0: the primary).
    pub display: usize,
    /// One above the other, rather than side by side.
    #[serde(default)]
    pub column: bool,
    /// The first one's share, in thousandths.
    #[serde(default = "half")]
    pub ratio: i32,
    pub spaces: Vec<String>,
}

fn half() -> i32 {
    500
}

/// The least of a display either side gets, in thousandths.
pub const LEAST: i32 = 200;

/// Wadspaces that share the screen.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layout {
    pub sides: Vec<Side>,
}

impl Layout {
    /// Two side by side on a display.
    pub fn pair(a: &str, b: &str, display: usize, column: bool) -> Self {
        Layout { sides: vec![Side { display, column, ratio: half(), spaces: vec![a.into(), b.into()] }] }
    }

    pub fn spaces(&self) -> Vec<String> {
        self.sides.iter().flat_map(|s| s.spaces.iter().cloned()).collect()
    }

    pub fn has(&self, ws: &str) -> bool {
        self.sides.iter().any(|s| s.spaces.iter().any(|x| x == ws))
    }

    /// Where `ws` goes: the display's place, and its part of it.
    pub fn region(&self, ws: &str) -> Option<(usize, Region)> {
        self.sides.iter().find_map(|s| {
            let at = s.spaces.iter().position(|x| x == ws)?;
            if s.spaces.len() < 2 {
                return Some((s.display, Region::FULL));
            }
            let first = s.ratio.clamp(LEAST, 1000 - LEAST);
            let (from, size) = if at == 0 { (0, first) } else { (first, 1000 - first) };
            Some((
                s.display,
                match s.column {
                    true => Region { x: 0, y: from, w: 1000, h: size },
                    false => Region { x: from, y: 0, w: size, h: 1000 },
                },
            ))
        })
    }

    /// Without `ws` (nothing left of a display: it's gone from it).
    fn without(&self, ws: &str) -> Layout {
        let mut l = self.clone();
        for s in &mut l.sides {
            s.spaces.retain(|x| x != ws);
        }
        l.sides.retain(|s| !s.spaces.is_empty());
        l
    }
}

/// One place to be that isn't the desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    /// Its name here: the wadspace's id, or the layout's first one's.
    pub key: String,
    pub spaces: Vec<String>,
    pub layout: Option<Layout>,
}

/// `running` (in the order they were opened) as stops: those in a layout
/// together, where the first of them is. A layout with one left running is
/// that one, on its own.
fn stops_of(running: &[String], layouts: &[Layout]) -> Vec<Stop> {
    let mut out: Vec<Stop> = vec![];
    for id in running {
        if out.iter().any(|s| s.spaces.contains(id)) {
            continue;
        }
        let layout = layouts.iter().find(|l| l.has(id)).filter(|l| l.spaces().iter().all(|x| running.contains(x)));
        out.push(match layout {
            Some(l) => Stop { key: id.clone(), spaces: l.spaces(), layout: Some(l.clone()) },
            None => Stop { key: id.clone(), spaces: vec![id.clone()], layout: None },
        });
    }
    out
}

/// One along from `at` (none: the desktop) among `n` stops: back stops at
/// the desktop, on past the last is the desktop again.
fn along(at: Option<usize>, n: usize, back: bool) -> Option<usize> {
    match (at, back) {
        (None, true) => None,
        (None, false) => (n > 0).then_some(0),
        (Some(i), true) => i.checked_sub(1),
        (Some(i), false) => (i + 1 < n).then_some(i + 1),
    }
}

/// The wadspace on the screen now: the full-screen one in front, else the
/// last one if it's still there, else any that is. `on_screen`: wadd shows
/// it on the screen.
fn showing(windows: &[Top], on_screen: impl Fn(&str) -> bool, was: Option<&str>) -> Option<String> {
    let there: Vec<&Top> =
        windows.iter().filter(|t| t.fullscreen && !t.minimized && t.wadspace().is_some_and(&on_screen)).collect();
    let of = |t: &&Top| t.wadspace().map(str::to_string);
    there
        .iter()
        .find(|t| t.activated)
        .and_then(of)
        .or_else(|| there.iter().find(|t| t.wadspace() == was && was.is_some()).and_then(of))
        .or_else(|| there.last().and_then(of))
}

type Sub = Rc<dyn Fn()>;

#[derive(Default)]
pub struct Stops {
    /// Every running wadspace that isn't in a window, as they were opened.
    order: RefCell<Vec<String>>,
    layouts: RefCell<Vec<Layout>>,
    /// The wadspace you're in (none: the desktop).
    here: RefCell<Option<String>>,
    asked: Cell<Option<Instant>>,
    subs: RefCell<Vec<Sub>>,
}

fn file() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    state.unwrap_or_else(|| glib::home_dir().join(".local/state")).join("wados/layouts.json")
}

impl Stops {
    /// With the layouts kept from before.
    pub fn load() -> Self {
        let layouts = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Stops { layouts: RefCell::new(layouts), ..Default::default() }
    }

    fn save(&self) {
        let p = file();
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(p.parent().unwrap_or(&p))?;
            let tmp = p.with_extension("json.new");
            std::fs::write(&tmp, serde_json::to_vec_pretty(&*self.layouts.borrow())?)?;
            std::fs::rename(&tmp, &p)
        };
        if let Err(e) = write() {
            tracing::warn!("{}: {e}", p.display());
        }
    }

    /// The wadspaces running now, in order: new ones at the end.
    fn follow(&self, store: &Store) {
        let now: Vec<String> = store
            .running()
            .into_iter()
            .map(|w| w.id)
            .filter(|id| matches!(store.display(id), Some(SessionDisplay::Screen | SessionDisplay::Background)))
            .collect();
        let mut order = self.order.borrow_mut();
        order.retain(|x| now.contains(x));
        let mut new: Vec<String> = now.into_iter().filter(|x| !order.contains(x)).collect();
        new.sort_by_key(|id| store.run(id).map(|r| r.state.since).unwrap_or(0));
        order.extend(new);
    }

    pub fn list(&self) -> Vec<Stop> {
        stops_of(&self.order.borrow(), &self.layouts.borrow())
    }

    /// The stop you're at (none: the desktop).
    pub fn here(&self) -> Option<Stop> {
        let here = self.here.borrow().clone()?;
        self.list().into_iter().find(|s| s.spaces.contains(&here))
    }

    /// The layout `ws` is kept in, whether or not all of it runs.
    pub fn layout_of(&self, ws: &str) -> Option<Layout> {
        self.layouts.borrow().iter().find(|l| l.has(ws)).cloned()
    }

    /// `f` each time where you are, or what there is, changes.
    pub fn on_change(&self, f: impl Fn() + 'static) {
        self.subs.borrow_mut().push(Rc::new(f));
    }

    fn changed(&self) {
        let subs = self.subs.borrow().clone();
        for f in subs {
            f();
        }
    }
}

impl Shell {
    /// Follows the runs and the windows (once, as the shell starts).
    pub(crate) fn follow_stops(self: &Rc<Self>) {
        let w = Rc::downgrade(self);
        self.store.watch(move |c| {
            use crate::store::Change;
            if matches!(c, Change::Notice { .. } | Change::Job(_)) {
                return;
            }
            if let Some(s) = w.upgrade() {
                s.stops_now();
            }
        });
        let w = Rc::downgrade(self);
        self.placer.on_windows(move |_| {
            if let Some(s) = w.upgrade() {
                s.stops_now();
            }
        });
    }

    fn stops_now(self: &Rc<Self>) {
        let before = (self.stops.list(), self.stops.here());
        self.stops.follow(&self.store);
        // Just asked for: that's where you are, until the windows are done.
        let asked = self.stops.asked.get().is_some_and(|t| t.elapsed() < SETTLE);
        if !asked {
            let was = self.stops.here.borrow().clone();
            let on = |id: &str| self.store.display(id) == Some(SessionDisplay::Screen);
            let now = showing(&self.placer.windows(), on, was.as_deref());
            *self.stops.here.borrow_mut() = now;
        }
        let list = self.stops.list();
        if before.0 != list {
            self.place_parts();
        }
        if before != (list, self.stops.here()) {
            self.stops.changed();
        }
    }

    /// Every stop's wadspaces in their parts of the screen (a layout come
    /// together, or down to one).
    fn place_parts(&self) {
        for stop in self.stops.list() {
            self.place_layout(&stop);
            for id in &stop.spaces {
                self.placer.reshape(id);
            }
        }
    }

    /// Those kept in a layout with `ws` that aren't running (it opens them too).
    pub(crate) fn others_to_open(&self, ws: &str) -> Vec<String> {
        let all = self.stops.layout_of(ws).map(|l| l.spaces()).unwrap_or_default();
        all.into_iter().filter(|x| x != ws && self.store.wadspace(x).is_some() && !self.store.is_running(x)).collect()
    }

    /// Where you are is `ws`'s (none: the desktop), whatever the windows say for a moment.
    fn set_here(self: &Rc<Self>, ws: Option<&str>) {
        *self.stops.here.borrow_mut() = ws.map(str::to_string);
        self.stops.asked.set(Some(Instant::now()));
        self.stops.changed();
        let w = Rc::downgrade(self);
        glib::timeout_add_local_once(SETTLE + Duration::from_millis(20), move || {
            if let Some(s) = w.upgrade() {
                s.stops_now();
            }
        });
    }

    /// Super+Tab, or a scroll on the bar: one along (or back).
    pub fn step(self: &Rc<Self>, back: bool) {
        if self.store.focus().is_some() {
            return;
        }
        let list = self.stops.list();
        let at = self.stops.here().and_then(|h| list.iter().position(|s| s.key == h.key));
        match along(at, list.len(), back) {
            Some(i) => self.visit(&list[i].key),
            None => self.desktop(),
        }
    }

    /// To the desktop: every wadspace on the screen goes to the background
    /// (it keeps running). The launcher goes too, if it was up.
    pub fn desktop(self: &Rc<Self>) {
        self.desktop_with(&[]);
    }

    /// The desktop, with `windows` (wadspaces going into windows) left on it.
    pub(crate) fn desktop_with(self: &Rc<Self>, windows: &[String]) {
        self.go(Page::Desktop);
        let front = self.stops.here().map(|s| s.spaces).unwrap_or_default();
        let mut on: Vec<String> =
            self.store.running().into_iter().map(|w| w.id).filter(|id| self.is_on_screen(id)).collect();
        on.retain(|id| !windows.contains(id));
        if on.is_empty() && windows.is_empty() {
            return;
        }
        // The one in front last, so nothing under it is seen coming up.
        on.sort_by_key(|id| front.contains(id));
        for id in &on {
            self.placer.put_away(id, front.contains(id));
        }
        self.set_here(None);
        for id in &on {
            let (me, again) = (self.clone(), id.clone());
            self.link.open(id, SessionDisplay::Background, move |_| me.placer.run_changed(&again));
        }
        self.keys_back();
    }

    fn is_on_screen(&self, id: &str) -> bool {
        self.store.display(id) == Some(SessionDisplay::Screen)
    }

    /// To the stop `ws` is in, all of it.
    pub fn visit(self: &Rc<Self>, ws: &str) {
        let list = self.stops.list();
        let Some(to) = list.iter().position(|s| s.spaces.iter().any(|x| x == ws)) else {
            return self.open(ws, SessionDisplay::Screen);
        };
        let stop = list[to].clone();
        let from = self.stops.here().and_then(|h| list.iter().position(|s| s.key == h.key));
        let motion = match from {
            Some(i) if i == to => None,
            Some(i) => Some(if to > i { Motion::FromRight } else { Motion::FromLeft }),
            None => Some(Motion::FromDesktop),
        };
        self.place_layout(&stop);
        // The one asked for last, so it has the keys.
        let mut spaces = stop.spaces.clone();
        spaces.sort_by_key(|x| x == ws);
        let mut there = false;
        for id in &spaces {
            there |= self.placer.bring(id, motion);
        }
        if there {
            self.set_here(Some(ws));
            self.go(Page::Desktop);
        }
        for id in &spaces {
            if !self.is_on_screen(id) {
                let (me, again) = (self.clone(), id.clone());
                self.link.open(id, SessionDisplay::Screen, move |_| me.placer.run_changed(&again));
            }
        }
    }

    /// Tells the placer which part of which display each of `stop`'s has.
    fn place_layout(&self, stop: &Stop) {
        let displays = self.displays();
        for id in &stop.spaces {
            let part = stop.layout.as_ref().and_then(|l| l.region(id)).map(|(d, r)| {
                // A display that isn't there now: the primary.
                (displays.get(d).unwrap_or(&displays[0]).connector.clone(), r)
            });
            self.placer.set_part(id, part);
        }
    }

    /// `l` from now on (its wadspaces in no other layout), all of it opened.
    pub fn arrange(self: &Rc<Self>, l: Layout) {
        let spaces = l.spaces();
        {
            let mut all = self.stops.layouts.borrow_mut();
            for ws in &spaces {
                for x in all.iter_mut() {
                    *x = x.without(ws);
                }
            }
            all.push(l);
            all.retain(|x| x.spaces().len() > 1);
        }
        self.stops.save();
        self.place_parts();
        self.stops.changed();
        // Those not running open; the rest come up in their places now.
        for id in spaces.iter().filter(|x| !self.store.is_running(x)) {
            self.open(id, SessionDisplay::Screen);
        }
        for id in &spaces {
            if self.store.display(id) == Some(SessionDisplay::Window) {
                self.open(id, SessionDisplay::Screen);
            }
        }
        if let Some(up) = spaces.iter().find(|x| self.stops.order.borrow().contains(x)) {
            self.visit(up);
        }
    }

    /// A share of a layout's display dragged (`done`: let go).
    pub fn share(self: &Rc<Self>, ws: &str, ratio: i32, done: bool) {
        let ratio = ratio.clamp(LEAST, 1000 - LEAST);
        {
            let mut all = self.stops.layouts.borrow_mut();
            let side = all.iter_mut().flat_map(|l| l.sides.iter_mut()).find(|s| s.spaces.iter().any(|x| x == ws));
            let Some(side) = side else { return };
            side.ratio = ratio;
        }
        if let Some(stop) = self.stops.list().into_iter().find(|s| s.spaces.iter().any(|x| x == ws)) {
            self.place_layout(&stop);
            for id in &stop.spaces {
                self.placer.reshape(id);
            }
        }
        if done {
            self.stops.save();
            self.stops.changed();
        }
    }

    /// `ws`'s layout is no more: each has the screen to itself, `ws` in front.
    pub fn separate(self: &Rc<Self>, ws: &str) {
        let Some(l) = self.stops.layout_of(ws) else { return };
        self.stops.layouts.borrow_mut().retain(|x| *x != l);
        self.stops.save();
        self.place_parts();
        self.stops.changed();
        if self.stops.order.borrow().iter().any(|x| x == ws) {
            self.visit(ws);
        }
    }

    /// Close: it stops. The one you're in, the desktop comes back first.
    pub fn close_space(self: &Rc<Self>, ws: &str) {
        if self.stops.here().is_some_and(|h| h.spaces.iter().any(|x| x == ws)) {
            self.desktop();
        }
        self.stop(ws);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn top(id: u32, ws: &str, activated: bool, minimized: bool) -> Top {
        Top { id, app_id: format!("io.wadspaces.{ws}"), activated, minimized, fullscreen: true, ..Top::default() }
    }

    #[test]
    fn back_stops_at_the_desktop_and_on_comes_round_to_it() {
        // Three open: desktop, 0, 1, 2.
        assert_eq!(along(None, 3, false), Some(0));
        assert_eq!(along(Some(1), 3, false), Some(2));
        assert_eq!(along(Some(2), 3, false), None);
        assert_eq!(along(Some(1), 3, true), Some(0));
        assert_eq!(along(Some(0), 3, true), None);
        // At the desktop, back goes nowhere; nor does on, with none open.
        assert_eq!(along(None, 3, true), None);
        assert_eq!(along(None, 0, false), None);
    }

    #[test]
    fn a_layout_is_one_stop_while_all_of_it_runs() {
        let l = vec![Layout::pair("c", "a", 0, false)];
        let s = stops_of(&ids(&["a", "b", "c"]), &l);
        assert_eq!(s.iter().map(|s| s.spaces.clone()).collect::<Vec<_>>(), [ids(&["c", "a"]), ids(&["b"])]);
        // One of it stopped: the other's on its own, full screen.
        let s = stops_of(&ids(&["a", "b"]), &l);
        assert_eq!(s.iter().map(|s| s.layout.is_some()).collect::<Vec<_>>(), [false, false]);
    }

    #[test]
    fn each_has_its_part_of_its_display() {
        let mut l = Layout::pair("a", "b", 1, false);
        l.sides[0].ratio = 600;
        assert_eq!(l.region("a"), Some((1, Region { x: 0, y: 0, w: 600, h: 1000 })));
        assert_eq!(l.region("b"), Some((1, Region { x: 600, y: 0, w: 400, h: 1000 })));
        l.sides[0].column = true;
        assert_eq!(l.region("b"), Some((1, Region { x: 0, y: 600, w: 1000, h: 400 })));
        // Never squeezed to nothing.
        l.sides[0].ratio = 10;
        assert_eq!(l.region("a").map(|(_, r)| r.h), Some(LEAST));
        // Across displays, each has the whole of its own.
        let one = |d, s: &str| Side { display: d, column: false, ratio: 500, spaces: ids(&[s]) };
        let l = Layout { sides: vec![one(0, "a"), one(1, "b")] };
        assert_eq!(l.region("b"), Some((1, Region::FULL)));
        assert_eq!(l.region("x"), None);
        assert_eq!(l.without("a").spaces(), ids(&["b"]));
    }

    #[test]
    fn where_you_are_is_the_one_on_the_screen() {
        let on = |_: &str| true;
        let w = [top(1, "a", false, false), top(2, "b", true, false)];
        assert_eq!(showing(&w, on, Some("a")).as_deref(), Some("b"));
        // A window over it has the keys: still there.
        let w = [top(1, "a", false, false), top(2, "b", false, false)];
        assert_eq!(showing(&w, on, Some("a")).as_deref(), Some("a"));
        // Put away, or shown some other way: the desktop.
        let w = [top(1, "a", false, true), top(2, "b", false, true)];
        assert_eq!(showing(&w, on, Some("a")), None);
        assert_eq!(showing(&[top(1, "a", true, false)], |_| false, Some("a")), None);
    }

    #[test]
    fn layouts_are_kept_as_they_were() {
        let l = vec![Layout::pair("a", "b", 0, true)];
        let back: Vec<Layout> = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(back, l);
        // A file from by hand, with only what matters.
        let l: Layout = serde_json::from_str(r#"{"sides":[{"display":0,"spaces":["a","b"]}]}"#).unwrap();
        assert_eq!((l.sides[0].ratio, l.sides[0].column), (500, false));
    }
}
