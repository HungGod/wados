//! Where each wadspace's window goes, from how wadd says it's shown (its
//! run's display): **screen** is full screen on the primary display (the
//! launcher and desktop are under it), **window** an ordinary window,
//! **background** minimized (it keeps running). wadd starts the container;
//! the shell places its window. Open on 2 and To 2 say
//! another display ([`Placer::set_output`]). A window is a
//! wadspace's when its app id is `io.wadspaces.<id>` (0001's labwc patch).
//!
//! **Every display.** A wadspace opened on the screen draws one window per
//! display (svc-de's `screens`, wadd's `WLR_WL_OUTPUTS`), so its desktop
//! spans them all: each of its windows goes full screen on a display of its
//! own, in the shell's order (the primary first). One window (a stream, an
//! older image) is full screen on [`Placer::output_of`]'s, as before.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use wad_model::SessionDisplay;

use crate::store::Store;
use crate::wm::{Cmd, Motion, Region, Top, Which, Wm};

pub struct Placer {
    wm: Option<Rc<Wm>>,
    store: Rc<Store>,
    /// The primary display's connector ("eDP-1", "HEADLESS-1").
    primary: RefCell<String>,
    /// Where a full-screen wadspace goes when that isn't the primary (Open on 2, To 2).
    outputs: RefCell<HashMap<String, String>>,
    /// The displays, primary first (their connectors), as the shell has them.
    displays: RefCell<Vec<String>>,
    windows: RefCell<Vec<Top>>,
    /// What each window was last told (by its toplevel id), so it's told once:
    /// how it's shown, and the display it was put on.
    applied: RefCell<HashMap<u32, Told>>,
    /// The part of a display a wadspace has, side by side with another
    /// (stops.rs): the display, and how much of it.
    parts: RefCell<HashMap<String, (String, Region)>>,
    /// The windows that have been given a part (they're given the whole again).
    parted: RefCell<HashSet<u32>>,
    /// Wadspaces just brought up or put away, and as what: wadd hears it
    /// after, and its answer moves nothing again.
    ahead: RefCell<HashMap<String, Ahead>>,
    /// Told each time the windows change (`on_windows`).
    on_windows: RefCell<Vec<OnWindows>>,
}

type OnWindows = Box<dyn Fn(&[Top])>;

/// How a window was last told to show: as what, on which display, and which part.
type Told = (SessionDisplay, Option<(String, Region)>);

/// What was done before wadd was told: how it's shown now, how wadd still has
/// it (none: it has answered), and when.
struct Ahead {
    now: SessionDisplay,
    was: Option<SessionDisplay>,
    at: Instant,
}

/// How long wadd has to answer something already done here.
const AHEAD: Duration = Duration::from_millis(3000);

fn id(t: &Top) -> Which {
    Which(format!("#{}", t.id))
}

/// `first` and then the rest of `displays`, each once: the order a
/// wadspace's windows go in, its own display first.
fn order_displays(displays: &[String], first: &str) -> Vec<String> {
    let mut all = displays.to_vec();
    all.retain(|c| c != first);
    all.insert(0, first.to_string());
    all
}

impl Placer {
    pub fn new(wm: Option<Rc<Wm>>, store: Rc<Store>, primary: &str) -> Rc<Self> {
        Rc::new(Self {
            wm,
            store,
            primary: RefCell::new(primary.to_string()),
            outputs: RefCell::default(),
            displays: RefCell::default(),
            windows: RefCell::default(),
            applied: RefCell::default(),
            parts: RefCell::default(),
            parted: RefCell::default(),
            ahead: RefCell::default(),
            on_windows: RefCell::default(),
        })
    }

    /// Calls `f` with every window each time they change (after they're placed).
    /// The primary display is another now (monitors.rs).
    pub fn set_primary(&self, connector: &str) {
        *self.primary.borrow_mut() = connector.to_string();
    }

    /// The displays, primary first (their connectors), as the shell has them:
    /// a wadspace on the screen draws one window per display.
    pub fn set_displays(&self, connectors: Vec<String>) {
        let was = self.displays.borrow().clone();
        if was == connectors {
            return;
        }
        *self.displays.borrow_mut() = connectors;
        // Everything goes where it's meant to be again (their order changed).
        self.applied.borrow_mut().clear();
        self.place_all();
    }

    /// The displays, primary first: the one `ws` goes to, then the others.
    fn displays_from(&self, ws: &str) -> Vec<String> {
        order_displays(&self.displays.borrow(), &self.output_of(ws))
    }

    /// `ws` full screen on this display from now on (none: the primary).
    pub fn set_output(&self, ws: &str, connector: Option<&str>) {
        let mut o = self.outputs.borrow_mut();
        match connector {
            Some(c) => o.insert(ws.to_string(), c.to_string()),
            None => o.remove(ws),
        };
    }

    /// The display `ws` is full screen on.
    pub fn output_of(&self, ws: &str) -> String {
        self.outputs.borrow().get(ws).cloned().unwrap_or_else(|| self.primary.borrow().clone())
    }

    /// The wadspaces sent to `connector`: they're forgotten, for it's gone.
    pub fn take_output(&self, connector: &str) -> Vec<String> {
        let mut o = self.outputs.borrow_mut();
        let on: Vec<String> = o.iter().filter(|(_, c)| *c == connector).map(|(w, _)| w.clone()).collect();
        o.retain(|_, c| c != connector);
        on
    }

    pub fn on_windows(&self, f: impl Fn(&[Top]) + 'static) {
        self.on_windows.borrow_mut().push(Box::new(f));
    }

    /// Every window on the machine, as foreign-toplevel last said.
    pub fn windows(&self) -> Vec<Top> {
        self.windows.borrow().clone()
    }

    /// A wadspace's windows (one per display its labwc draws on).
    pub fn windows_of(&self, ws: &str) -> Vec<Top> {
        self.windows.borrow().iter().filter(|t| t.wadspace() == Some(ws)).cloned().collect()
    }

    pub fn wm(&self) -> Option<&Rc<Wm>> {
        self.wm.as_ref()
    }

    /// foreign-toplevel's list changed.
    pub fn windows_changed(&self, list: Vec<Top>) {
        let ids: Vec<u32> = list.iter().map(|t| t.id).collect();
        self.applied.borrow_mut().retain(|id, _| ids.contains(id));
        self.parted.borrow_mut().retain(|id| ids.contains(id));
        *self.windows.borrow_mut() = list;
        self.place_all();
        let list = self.windows();
        for f in self.on_windows.borrow().iter() {
            f(&list);
        }
    }

    /// `ws` has this part of this display (none: all of its own).
    pub fn set_part(&self, ws: &str, part: Option<(String, Region)>) {
        let mut p = self.parts.borrow_mut();
        match part {
            Some(x) => p.insert(ws.to_string(), x),
            None => p.remove(ws),
        };
    }

    /// Its windows on the screen take the part they have now.
    pub fn reshape(&self, ws: &str) {
        if self.store.display(ws) == Some(SessionDisplay::Screen) {
            self.on_screen(ws, None, false);
        }
    }

    /// Brings `ws` up full screen now, moving so: wadd's told after. False:
    /// it has no windows yet.
    pub fn bring(&self, ws: &str, motion: Option<Motion>) -> bool {
        let there = self.on_screen(ws, motion, true);
        if there {
            self.go_ahead(ws, SessionDisplay::Screen);
        }
        there
    }

    /// Every window of `ws`'s on its display (and its part of it).
    fn on_screen(&self, ws: &str, motion: Option<Motion>, front: bool) -> bool {
        let Some(wm) = &self.wm else { return false };
        let mut mine = self.windows_of(ws);
        mine.sort_unstable_by_key(|t| t.id);
        for (at, t) in mine.iter().enumerate() {
            let told = self.told(ws, at);
            match &told.1 {
                Some((output, region)) => {
                    let mut parted = self.parted.borrow_mut();
                    if *region != Region::FULL || parted.contains(&t.id) {
                        wm.send(Cmd::Region(id(t), *region));
                        parted.insert(t.id);
                    }
                    if let Some(m) = motion {
                        wm.send(Cmd::Motion(id(t), m));
                    }
                    if !t.fullscreen || !t.outputs.contains(output) {
                        wm.send(Cmd::Fullscreen(id(t), Some(output.clone())));
                    }
                    if front {
                        wm.send(Cmd::Activate(id(t)));
                    }
                }
                // More windows than its part has room for.
                None => wm.send(Cmd::Minimize(id(t))),
            }
            self.applied.borrow_mut().insert(t.id, told);
        }
        !mine.is_empty()
    }

    /// Puts `ws` in the background now (`seen`: it's the one on the screen,
    /// so it's seen to go).
    pub fn put_away(&self, ws: &str, seen: bool) {
        let Some(wm) = &self.wm else { return };
        for t in self.windows_of(ws) {
            if seen && !t.minimized {
                wm.send(Cmd::Motion(id(&t), Motion::ToDesktop));
            }
            wm.send(Cmd::Minimize(id(&t)));
            self.applied.borrow_mut().insert(t.id, (SessionDisplay::Background, None));
        }
        self.go_ahead(ws, SessionDisplay::Background);
    }

    fn go_ahead(&self, ws: &str, now: SessionDisplay) {
        let was = self.store.display(ws).filter(|d| *d != now);
        self.ahead.borrow_mut().insert(ws.to_string(), Ahead { now, was, at: Instant::now() });
    }

    /// Where its window `at` goes on the screen: its part's display, or one
    /// display each (none: it has a part, and this is a second window).
    fn told(&self, ws: &str, at: usize) -> Told {
        let place = match self.parts.borrow().get(ws) {
            Some(p) => (at == 0).then(|| p.clone()),
            None => {
                let outs = self.displays_from(ws);
                Some((outs[at % outs.len()].clone(), Region::FULL))
            }
        };
        (SessionDisplay::Screen, place)
    }

    /// Done here first: as wadd now says, or it hasn't heard yet (the run may
    /// change in other ways meanwhile, and what the windows were told stands).
    fn is_ahead(&self, ws: &str) -> bool {
        let mut all = self.ahead.borrow_mut();
        let Some(a) = all.get_mut(ws).filter(|a| a.at.elapsed() < AHEAD) else { return false };
        let says = self.store.display(ws);
        if says == Some(a.now) {
            a.was = None;
            return true;
        }
        says.is_some() && says == a.was
    }

    /// A wadspace's run changed (it may be shown another way now).
    pub fn run_changed(&self, ws: &str) {
        if self.is_ahead(ws) {
            return;
        }
        {
            let mut applied = self.applied.borrow_mut();
            for t in self.windows_of(ws) {
                applied.remove(&t.id);
            }
        }
        // What it is now, which may be more or fewer windows than before.
        self.place_all();
    }

    /// Puts `ws` in front again (as it's shown: full screen or its window).
    pub fn raise(&self, ws: &str) {
        let Some(wm) = &self.wm else { return };
        for t in self.windows_of(ws) {
            wm.send(Cmd::Activate(Which(format!("#{}", t.id))));
        }
    }

    fn place_all(&self) {
        // A wadspace's windows: one per display, in a stable order (their ids),
        // so each display gets one of them.
        let mut by_ws: HashMap<String, Vec<u32>> = HashMap::new();
        for t in self.windows() {
            if let Some(ws) = t.wadspace().map(str::to_string) {
                by_ws.entry(ws).or_default().push(t.id);
            }
        }
        for ids in by_ws.values_mut() {
            ids.sort_unstable();
        }
        for t in self.windows() {
            let want = self.store.display(t.wadspace().unwrap_or_default());
            // Its place among its wadspace's windows (0: the first).
            let at = t
                .wadspace()
                .and_then(|ws| by_ws.get(ws))
                .and_then(|ids| ids.iter().position(|id| *id == t.id))
                .unwrap_or(0);
            let one = t.wadspace().map(|ws| by_ws.get(ws).map_or(1, Vec::len)).unwrap_or(1);
            self.place(&t, want, at, one);
        }
    }

    fn place(&self, t: &Top, want: Option<SessionDisplay>, at: usize, of: usize) {
        let (Some(wm), Some(ws)) = (&self.wm, t.wadspace()) else { return };
        let Some(want) = want else { return };
        // Something else was just asked for, and wadd hasn't heard yet.
        if self.ahead.borrow().get(ws).is_some_and(|a| a.was == Some(want) && a.at.elapsed() < AHEAD) {
            return;
        }
        let told = if want == SessionDisplay::Screen { self.told(ws, at) } else { (want, None) };
        let was = self.applied.borrow().get(&t.id).cloned();
        if was.as_ref() == Some(&told) {
            return;
        }
        let which = || id(t);
        match want {
            SessionDisplay::Screen => match &told.1 {
                Some((output, region)) => {
                    if *region != Region::FULL {
                        wm.send(Cmd::Region(which(), *region));
                        self.parted.borrow_mut().insert(t.id);
                    }
                    // Its first time on the screen: it settles onto the desktop.
                    if was.is_none() && !t.fullscreen {
                        wm.send(Cmd::Motion(which(), Motion::FromDesktop));
                    }
                    wm.send(Cmd::Fullscreen(which(), Some(output.clone())));
                    wm.send(Cmd::Activate(which()));
                }
                None => wm.send(Cmd::Minimize(which())),
            },
            SessionDisplay::Window => {
                wm.send(Cmd::Unfullscreen(which()));
                wm.send(Cmd::Activate(which()));
            }
            SessionDisplay::Background => wm.send(Cmd::Minimize(which())),
            // A stream's desktop isn't on this screen.
            SessionDisplay::Stream => {}
        }
        tracing::debug!("{ws}: its window #{} is {want:?} ({}/{of} at {:?})", t.id, at + 1, told.1);
        self.applied.borrow_mut().insert(t.id, told);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outs(names: &[&str]) -> Vec<String> {
        names.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_wadspaces_windows_go_one_per_display_its_own_first() {
        let displays = outs(&["eDP-1", "DP-1", "HDMI-1"]);
        // On the primary: the primary, then the others in the shell's order.
        assert_eq!(order_displays(&displays, "eDP-1"), outs(&["eDP-1", "DP-1", "HDMI-1"]));
        // On another (Open on 2): that one first, then the rest.
        assert_eq!(order_displays(&displays, "DP-1"), outs(&["DP-1", "eDP-1", "HDMI-1"]));
        // Its display isn't known to the shell (a connector that went): the rest, each once.
        assert_eq!(order_displays(&displays, "DP-9"), outs(&["DP-9", "eDP-1", "DP-1", "HDMI-1"]));
        // One display: every window on it.
        assert_eq!(order_displays(&outs(&["eDP-1"]), "eDP-1"), outs(&["eDP-1"]));
    }

    #[test]
    fn more_windows_than_displays_go_round_again() {
        let ordered = order_displays(&outs(&["eDP-1", "DP-1"]), "eDP-1");
        let at = |i: usize| ordered[i % ordered.len()].clone();
        assert_eq!((at(0).as_str(), at(1).as_str(), at(2).as_str()), ("eDP-1", "DP-1", "eDP-1"));
    }
}
