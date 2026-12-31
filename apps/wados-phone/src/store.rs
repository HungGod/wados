//! What the phone knows: wadd's wadspaces and runs as they are now, and what
//! the phone keeps of its own (its Home screens) in one file.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use serde::{Deserialize, Serialize};
use wad_model::{Focus, JobKind, JobStatus, Library, Phase, RunState, Wadspace, Wallpaper};
use wad_proto::{Event, NoticeAction, Player, WadspaceRun};

/// Something on a Home screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "camelCase")]
pub enum Item {
    Clock,
    App { key: String },
    Wadspace { id: String },
    Group { id: String, name: String, items: Vec<Item> },
}

impl Item {
    /// Its name among the others, never two the same.
    pub fn key(&self) -> String {
        match self {
            Item::Clock => "clock".into(),
            Item::App { key } => format!("app:{key}"),
            Item::Wadspace { id, .. } => format!("ws:{id}"),
            Item::Group { id, .. } => format!("group:{id}"),
        }
    }

    /// The columns and rows it takes on a page. A wadspace is its cover there,
    /// two by two, and a group with one in it is as large.
    pub fn cells(&self) -> (usize, usize) {
        match self {
            Item::Clock => (4, 1),
            Item::Wadspace { .. } => (2, 2),
            Item::Group { items, .. } if items.iter().any(|i| matches!(i, Item::Wadspace { .. })) => (2, 2),
            _ => (1, 1),
        }
    }
}

/// What's kept between starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Saved {
    pub pages: Vec<Vec<Item>>,
    pub dock: Vec<Item>,
    /// The switcher's bar is out of the way.
    pub bar_up: bool,
    pub wallpaper: Wallpaper,
    /// The wadspaces that have been put on Home: one taken off it stays off.
    pub met: Vec<String>,
    /// Notifications come in without a word over what's on the screen.
    pub quiet: bool,
    /// The screen goes dark sooner, and nothing glides.
    pub saver: bool,
    /// How many digits the PIN has; 0: it's a password; none: nobody
    /// has said yet (see [`crate::lock::first_length`]).
    pub pin: Option<u8>,
    /// The wrong PINs since the last right one, and until when the next waits (seconds).
    pub wrong: u32,
    pub wait_until: i64,
}

impl Default for Saved {
    fn default() -> Self {
        let app = |key: &str| Item::App { key: key.into() };
        Self {
            pages: vec![vec![Item::Clock]],
            dock: vec![app("files"), app("builder"), app("settings")],
            bar_up: false,
            wallpaper: Wallpaper::image("/wallpapers/art/silk.svg"),
            met: vec![],
            quiet: false,
            saver: false,
            pin: None,
            wrong: 0,
            wait_until: 0,
        }
    }
}

pub const COLUMNS: usize = 4;
/// How many the row at the bottom has room for.
pub const IN_DOCK: usize = 5;

/// Where each thing on a page is (column, row), placed as they come, in the first room there is.
pub fn place(items: &[Item]) -> Vec<(usize, usize)> {
    let mut taken: Vec<[bool; COLUMNS]> = Vec::new();
    items
        .iter()
        .map(|i| {
            let (w, h) = i.cells();
            let mut row = 0;
            loop {
                while taken.len() < row + h {
                    taken.push([false; COLUMNS]);
                }
                let free = |c: usize| taken[row..row + h].iter().all(|r| r[c..c + w].iter().all(|t| !t));
                if let Some(c) = (0..=COLUMNS - w).find(|c| free(*c)) {
                    taken[row..row + h].iter_mut().for_each(|r| r[c..c + w].fill(true));
                    return (c, row);
                }
                row += 1;
            }
        })
        .collect()
}

/// The rows a page needs.
pub fn rows(items: &[Item]) -> usize {
    place(items).iter().zip(items).map(|(p, i)| p.1 + i.cells().1).max().unwrap_or(0)
}

impl Saved {
    /// Takes out what's gone and what's there twice, and moves what a page has no room for to the next.
    pub fn tidy(&mut self, live: &[String], room: usize) {
        let mut seen: Vec<String> = Vec::new();
        let mut ok = |i: &Item| {
            let there = match i {
                Item::Wadspace { id, .. } => live.contains(id),
                Item::App { key } => crate::look::program(key).is_some(),
                _ => true,
            };
            let k = i.key();
            let new = there && !seen.contains(&k);
            if new {
                seen.push(k);
            }
            new
        };
        let mut clean = |list: &mut Vec<Item>| {
            *list = std::mem::take(list)
                .into_iter()
                .filter_map(|i| match i {
                    Item::Group { id, name, mut items } => {
                        items.retain(&mut ok);
                        // A group of one is only that one.
                        if items.len() < 2 { items.pop() } else { Some(Item::Group { id, name, items }) }
                    }
                    i => ok(&i).then_some(i),
                })
                .collect();
        };
        clean(&mut self.dock);
        self.pages.iter_mut().for_each(&mut clean);
        let mut p = 0;
        while p < self.pages.len() {
            while self.pages[p].len() > 1 && rows(&self.pages[p]) > room.max(2) {
                let Some(x) = self.pages[p].pop() else { break };
                if self.pages.len() == p + 1 {
                    self.pages.push(vec![]);
                }
                self.pages[p + 1].insert(0, x);
            }
            p += 1;
        }
        self.pages.retain(|p| !p.is_empty());
        if self.pages.is_empty() {
            self.pages.push(vec![]);
        }
    }

    /// A program that came with an update goes on Home once: in the row at the
    /// bottom while there's room. One taken off stays off.
    pub fn greet(&mut self) {
        for key in ["terminal"] {
            let item = Item::App { key: key.into() };
            let k = item.key();
            if self.met.contains(&k) {
                continue;
            }
            self.met.push(k.clone());
            let on = |i: &Item| match i {
                Item::Group { items, .. } => items.iter().any(|i| i.key() == k),
                i => i.key() == k,
            };
            if self.pages.iter().chain([&self.dock]).flatten().any(on) {
                continue;
            }
            if self.dock.len() < IN_DOCK {
                self.dock.push(item);
            } else if let Some(p) = self.pages.last_mut() {
                p.push(item);
            }
        }
    }

    /// Puts the wadspaces it hasn't met on Home, as covers.
    pub fn meet(&mut self, live: &[String]) -> bool {
        let new: Vec<_> = live.iter().filter(|id| !self.met.contains(id)).cloned().collect();
        for id in &new {
            let there = self.pages.iter().chain([&self.dock]).flatten().any(|i| i.key() == format!("ws:{id}"));
            if !there && let Some(p) = self.pages.last_mut() {
                p.push(Item::Wadspace { id: id.clone() });
            }
            self.met.push(id.clone());
        }
        !new.is_empty()
    }
}

/// It's running, or about to.
fn up(s: &RunState) -> bool {
    matches!(s.phase, Phase::Starting | Phase::Waiting | Phase::Ready)
}

/// The radios as wadd last said; none: it hasn't, or there isn't one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Radios {
    pub wifi: Option<bool>,
    pub network: Option<String>,
    pub bt: Option<bool>,
    /// The device that's connected.
    pub device: Option<String>,
    pub airplane: bool,
}

impl Radios {
    pub fn wifi_name(&self) -> String {
        match (self.wifi, &self.network) {
            (None, _) => "Not there".into(),
            (Some(false), _) => "Off".into(),
            (_, Some(n)) => n.clone(),
            _ => "On".into(),
        }
    }

    pub fn bt_name(&self) -> String {
        match (self.bt, &self.device) {
            (None, _) => "Not there".into(),
            (Some(false), _) => "Off".into(),
            (_, Some(d)) => d.clone(),
            _ => "On".into(),
        }
    }
}

/// What's another way now.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    /// The wadspaces, or how one looks.
    Library,
    /// A wadspace that was running isn't.
    Ended(String),
    /// One is starting, that wasn't running: something asked wadd for it.
    Started(String),
    /// What a wadspace that's starting is at.
    Step(String, String),
    Radios,
    /// A wadspace's build: how far it is, or how it ended.
    Building(String, f64),
    Built(String, Result<(), String>),
    /// Something to say, that the person's own doing brought.
    Toast(String),
    /// What wadd tells the person.
    Notice(Box<Notice>),
    /// A focus began, or is over.
    Focus,
    /// What plays in the wadspaces.
    Players,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub icon: String,
    pub title: String,
    pub body: String,
    pub undo: Option<String>,
    pub act: Option<NoticeAction>,
    /// It's said over what's on the screen, too.
    pub toast: bool,
}

type Watcher = Rc<dyn Fn(&Change)>;

pub struct Store {
    library: RefCell<Library>,
    runs: RefCell<HashMap<String, WadspaceRun>>,
    /// The wadspaces with an image to run.
    ready: RefCell<HashSet<String>>,
    radios: RefCell<Radios>,
    focus: RefCell<Option<Focus>>,
    players: RefCell<Vec<Player>>,
    saved: RefCell<Saved>,
    path: PathBuf,
    writing: Cell<bool>,
    watchers: RefCell<Vec<Watcher>>,
}

fn path() -> PathBuf {
    glib::user_config_dir().join("wados/phone.json")
}

impl Store {
    pub fn new() -> Rc<Self> {
        let path = path();
        let saved = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                // Kept beside, not written over.
                tracing::error!("{} can't be read: {e}", path.display());
                let _ = std::fs::rename(&path, path.with_extension("json.bad"));
                Saved::default()
            }),
            Err(_) => Saved::default(),
        };
        let mut saved = saved;
        saved.greet();
        Rc::new(Self {
            library: RefCell::default(),
            runs: RefCell::default(),
            ready: RefCell::default(),
            radios: RefCell::default(),
            focus: RefCell::default(),
            players: RefCell::default(),
            saved: RefCell::new(saved),
            path,
            writing: Cell::new(false),
            watchers: RefCell::default(),
        })
    }

    pub fn watch(&self, f: impl Fn(&Change) + 'static) {
        self.watchers.borrow_mut().push(Rc::new(f));
    }

    pub fn tell(&self, c: &Change) {
        let all: Vec<_> = self.watchers.borrow().clone();
        all.iter().for_each(|w| w(c));
    }

    pub fn saved<T>(&self, f: impl FnOnce(&Saved) -> T) -> T {
        f(&self.saved.borrow())
    }

    /// Changes what's kept, and writes it in a moment.
    pub fn save(self: &Rc<Self>, f: impl FnOnce(&mut Saved)) {
        let was = self.saved.borrow().clone();
        f(&mut self.saved.borrow_mut());
        if was == *self.saved.borrow() || self.writing.replace(true) {
            return;
        }
        let me = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(300), move || {
            me.writing.set(false);
            if let Err(e) = me.write() {
                tracing::error!("{}: {e}", me.path.display());
            }
        });
    }

    fn write(&self) -> std::io::Result<()> {
        if let Some(d) = self.path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let new = self.path.with_extension("json.new");
        std::fs::write(&new, serde_json::to_vec_pretty(&*self.saved.borrow())?)?;
        std::fs::rename(new, &self.path)
    }

    /// It has an image, so it can be opened as it is.
    pub fn is_ready(&self, id: &str) -> bool {
        self.ready.borrow().contains(id)
    }

    pub fn radios(&self) -> Radios {
        self.radios.borrow().clone()
    }

    /// The wadspace that isn't left until its time is up.
    pub fn focus(&self) -> Option<Focus> {
        self.focus.borrow().clone().filter(|f| f.until > glib::real_time() / 1000)
    }

    /// What plays in the wadspaces, or has paused: the last that began first.
    pub fn players(&self) -> Vec<Player> {
        self.players.borrow().clone()
    }

    pub fn home_wallpaper(&self) -> Wallpaper {
        self.saved.borrow().wallpaper.clone()
    }

    pub fn wadspace(&self, id: &str) -> Option<Wadspace> {
        self.library.borrow().wadspaces.iter().find(|w| w.id == id).cloned()
    }

    /// The wadspaces that aren't in the Trash, in their order.
    pub fn live(&self) -> Vec<Wadspace> {
        let mut l: Vec<_> = self.library.borrow().wadspaces.iter().filter(|w| !w.is_trashed()).cloned().collect();
        l.sort_by_key(|w| w.order);
        l
    }

    /// The tags those have, by name.
    pub fn tags(&self) -> Vec<(String, String)> {
        let live = self.live();
        let l = self.library.borrow();
        let used = l.tags.iter().filter(|t| live.iter().any(|w| w.tag.as_ref() == Some(&t.id)));
        used.map(|t| (t.id.clone(), t.name.clone())).collect()
    }

    /// Something wadd said.
    pub fn apply(&self, e: Event) {
        match e {
            Event::Library(l) => {
                tracing::debug!("{} wadspaces", l.wadspaces.len());
                self.library.replace(*l);
                self.tell(&Change::Library);
            }
            Event::Wadspace(w) => {
                {
                    let mut l = self.library.borrow_mut();
                    match l.wadspaces.iter_mut().find(|x| x.id == w.id) {
                        Some(x) => *x = *w,
                        None => l.wadspaces.push(*w),
                    }
                }
                self.tell(&Change::Library);
            }
            Event::WadspaceGone { id } => {
                self.library.borrow_mut().wadspaces.retain(|w| w.id != id);
                self.runs.borrow_mut().remove(&id);
                self.tell(&Change::Ended(id));
                self.tell(&Change::Library);
            }
            Event::Run(r) => {
                let (id, state) = (r.id.clone(), r.state.clone());
                let screen = r.display == Some(wad_model::SessionDisplay::Screen);
                let was = self.runs.borrow_mut().insert(id.clone(), *r).is_some_and(|r| up(&r.state));
                if !was && screen && state.phase == Phase::Starting {
                    self.tell(&Change::Started(id.clone()));
                }
                if was && !up(&state) {
                    self.tell(&Change::Ended(id));
                } else if let Some(m) = state.message.filter(|_| state.phase == Phase::Starting) {
                    self.tell(&Change::Step(id, m));
                }
            }
            // Its image is there, or gone. (Its build's job ends just before wadd has the image.)
            Event::Build(b) => {
                if b.image.is_some() {
                    self.ready.borrow_mut().insert(b.id.clone());
                    self.tell(&Change::Built(b.id, Ok(())));
                } else {
                    self.ready.borrow_mut().remove(&b.id);
                }
            }
            Event::Job { job } => {
                let j = job.job;
                let (Some(id), JobKind::Build) = (j.subject, j.kind) else { return };
                self.tell(&match j.status {
                    JobStatus::Queued | JobStatus::Running | JobStatus::Done => Change::Building(id, j.progress),
                    JobStatus::Error => Change::Built(id, Err(j.error.unwrap_or_default())),
                    JobStatus::Cancelled => Change::Built(id, Err(String::new())),
                });
            }
            Event::Network(n) => {
                {
                    let mut r = self.radios.borrow_mut();
                    (r.wifi, r.network, r.airplane) = (Some(n.wifi_on), n.connected.clone(), n.airplane);
                }
                self.tell(&Change::Radios);
            }
            Event::Bluetooth(b) => {
                {
                    let mut r = self.radios.borrow_mut();
                    r.bt = Some(b.on);
                    r.device = b.devices.iter().find(|d| d.connected).map(|d| d.name.clone());
                }
                self.tell(&Change::Radios);
            }
            Event::Focus { focus } => {
                if self.focus.replace(focus.clone()) != focus {
                    self.tell(&Change::Focus);
                }
            }
            Event::Media { players } => {
                if self.players.replace(players.clone()) != players {
                    self.tell(&Change::Players);
                }
            }
            Event::Notice { level, title, undo, body, icon, action, toast } => {
                let icon = icon.unwrap_or_else(|| {
                    match level {
                        wad_proto::Level::Error => "circle-alert",
                        _ => "bell",
                    }
                    .into()
                });
                let body = body.unwrap_or_default();
                self.tell(&Change::Notice(Box::new(Notice { icon, title, body, undo, act: action, toast })));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws(id: &str) -> Item {
        Item::Wadspace { id: id.into() }
    }

    fn app(key: &str) -> Item {
        Item::App { key: key.into() }
    }

    #[test]
    fn things_go_in_the_first_room_there_is() {
        let p = [Item::Clock, ws("a"), app("b"), ws("c"), app("d")];
        assert_eq!(place(&p), [(0, 0), (0, 1), (2, 1), (2, 2), (3, 1)]);
        assert_eq!(rows(&p), 4);
        // Six wadspaces under the clock, two by three.
        let p: Vec<_> = std::iter::once(Item::Clock).chain((0..6).map(|i| ws(&i.to_string()))).collect();
        assert_eq!(place(&p)[1..], [(0, 1), (2, 1), (0, 3), (2, 3), (0, 5), (2, 5)]);
        assert_eq!(rows(&p), 7);
        assert_eq!(rows(&[]), 0);
    }

    #[test]
    fn a_page_thats_full_goes_on_to_the_next() {
        let live: Vec<String> = ["a", "b", "c"].map(String::from).into();
        let mut s = Saved { pages: vec![vec![Item::Clock, ws("a"), ws("b"), ws("c")]], ..Saved::default() };
        s.tidy(&live, 3);
        assert_eq!(s.pages, [vec![Item::Clock, ws("a"), ws("b")], vec![ws("c")]]);
        // A wadspace that's gone goes, and an empty page with it.
        s.tidy(&live[..2], 3);
        assert_eq!(s.pages.len(), 1);
    }

    #[test]
    fn the_terminal_comes_to_home_once() {
        let k = || Item::App { key: "terminal".into() };
        let mut s = Saved::default();
        s.greet();
        assert_eq!(s.dock.last(), Some(&k()));
        s.dock.pop();
        s.greet();
        assert!(!s.dock.contains(&k()), "taken off, it stays off");
        // No room at the bottom: on the page.
        let mut s = Saved { dock: (0..IN_DOCK).map(|i| ws(&i.to_string())).collect(), ..Saved::default() };
        s.greet();
        assert_eq!(s.pages[0].last(), Some(&k()));
    }

    #[test]
    fn a_group_of_one_is_that_one() {
        let g = Item::Group { id: "g".into(), name: "Work".into(), items: vec![ws("a"), ws("gone")] };
        let mut s = Saved { pages: vec![vec![g, ws("a")]], ..Saved::default() };
        s.tidy(&["a".into()], 6);
        assert_eq!(s.pages, [[ws("a")]]);
    }

    #[test]
    fn a_group_with_a_wadspace_is_as_large_as_one() {
        let g = |items| Item::Group { id: "g".into(), name: "Work".into(), items };
        assert_eq!(g(vec![app("files"), ws("a")]).cells(), ws("a").cells());
        assert_eq!(g(vec![app("files"), app("settings")]).cells(), app("files").cells());
    }

    #[test]
    fn a_wadspace_taken_off_home_stays_off() {
        let mut s = Saved::default();
        assert!(s.meet(&["a".into()]));
        assert_eq!(s.pages[0].last(), Some(&ws("a")));
        s.pages[0].pop();
        assert!(!s.meet(&["a".into()]));
        assert_eq!(s.pages[0], [Item::Clock]);
    }

    #[test]
    fn its_file_reads_back() {
        let s = Saved { pages: vec![vec![Item::Clock, ws("a")]], ..Saved::default() };
        let t = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Saved>(&t).unwrap(), s);
        assert_eq!(serde_json::from_str::<Saved>("{}").unwrap(), Saved::default(), "one from before");
        let small = r#"{"t":"wadspace","id":"a","big":false}"#;
        assert_eq!(serde_json::from_str::<Item>(small).unwrap(), ws("a"), "one that was small");
    }
}
