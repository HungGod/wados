//! The Customize tab's **Start actions**: what a wadspace does as it
//! starts (wad-model's `start`). Empty to begin with, and a **Create
//! action** button: a popup of what it can start (its apps, its web apps,
//! its games: Steam's and Dolphin's). Each action is a card: its thing, an
//! x to take it out, and two dropdowns: what it **opens** (nothing; its
//! Projects folder or a project, for an app that opens folders; a file in
//! its projects of a kind the app opens, found on this machine; one of its
//! games, for Steam and Dolphin) and how it **shows** (on its desktop, full
//! screen, full screen on a second screen, or alone, with no desktop).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use wad_model::chips::project_glyph;
use wad_model::edit::Op;
use wad_model::look::{PROJECTS_FOLDER, in_projects_folder};
use wad_model::start::{
    self as model, Startable, actions_of, file_types, game_name, games_of, opens_file, opens_folders, project_of,
    startable, startables,
};
use wad_model::variants::{AppVariant, find_variant};
use wad_model::{AppId, ProjectKind, StartAction, StartHow, Wadspace, catalog};

use crate::builder::Builder;
use crate::builder::board::preview::thing_icon;
use crate::builder::side::keys::{Act, Choice, Pick};
use crate::builder::side::kit;

/// Files a dropdown lists, at most; and how deep and how much of a project it looks through.
const MOST_FILES: usize = 60;
/// The Create action popup: tiles a line, a tile's width (custom.css's
/// button.cz-tile, with its padding and border), and how tall its list gets before it scrolls.
const TILES_WIDE: i32 = 3;
const TILE_W: i32 = 80;
const ASK_MAX_H: i32 = 300;
const DEEPEST: usize = 4;
const MOST_LOOKED_AT: usize = 4000;
/// Folders not looked in: what tools keep, not files you'd open.
const SKIPPED: [&str; 5] = ["node_modules", "target", "build", "dist", "__pycache__"];

// ------------------------------------------------------------ what it says

/// How it shows, as its dropdown says it, and its glyph.
pub fn how_label(h: StartHow) -> (&'static str, &'static str) {
    match h {
        StartHow::Desktop => ("On its desktop", "monitor"),
        StartHow::Fullscreen => ("Full screen", "fullscreen"),
        StartHow::SecondScreen => ("Full screen, second screen", "monitor-up"),
        StartHow::AllScreens => ("Full screen, every screen", "columns-2"),
        StartHow::Alone => ("Alone: full screen, no desktop", "monitor-play"),
    }
}

/// How it can show, on a machine with this many `displays`: on every screen
/// only where there's more than one (or it's what it's set to already).
pub fn hows(displays: usize, now: StartHow) -> impl Iterator<Item = StartHow> {
    StartHow::ALL.into_iter().filter(move |h| *h != StartHow::AllScreens || displays > 1 || now == StartHow::AllScreens)
}

/// The thing an action opens, as the Builder draws things ('app:krita' → its app; a game, its cover).
pub fn variant_of(x: &Wadspace, what: &str) -> Option<AppVariant> {
    let s = startable(x, what)?;
    let vid = match what.split_once(':')? {
        ("app", _) => what.to_string(),
        ("web", id) => format!("ext:wadbrowser:{id}"),
        ("variant", id) => format!("ext:{}:{id}", s.app),
        _ => return None,
    };
    find_variant(x, &vid)
}

/// The app an action's thing is (a web app's: WadBrowser; a game's: Steam or Dolphin).
fn app_of(x: &Wadspace, what: &str) -> Option<AppId> {
    startable(x, what).map(|s| s.app)
}

/// Does it open with anything (only an app does: a web app or a game is what it opens)?
pub fn takes(x: &Wadspace, what: &str) -> bool {
    what.starts_with("app:") && app_of(x, what).is_some_and(|a| model::takes_anything(x, a))
}

/// What it opens with, as its dropdown says it, and its glyph.
pub fn with_label(x: &Wadspace, a: &StartAction) -> (String, &'static str) {
    let Some(w) = a.with.as_deref() else {
        let name = startable(x, &a.what).map_or_else(|| a.what.clone(), |s| s.name);
        return (if takes(x, &a.what) { format!("Nothing: {name} as it is") } else { "Itself".into() }, "app-window");
    };
    if w == "projects" {
        return (format!("{PROJECTS_FOLDER}, all of them"), "folder-open");
    }
    if let Some(id) = w.strip_prefix("variant:") {
        let name = x.exts.iter().find(|e| e.id == id).map_or_else(|| id.to_string(), game_name);
        return (name, "gamepad-2");
    }
    match project_of(x, w) {
        Some((p, "")) => (p.as_name.clone(), project_glyph(p)),
        Some((p, path)) => {
            let glyph = if path.rsplit('/').next().is_some_and(|n| n.contains('.')) { "file" } else { "folder" };
            (format!("{}/{path}", p.as_name), glyph)
        }
        None => (w.to_string(), "file"),
    }
}

/// One line under its name: what it opens, and how.
pub fn summary(x: &Wadspace, a: &StartAction) -> String {
    let how = match a.how {
        StartHow::Desktop => "on its desktop",
        StartHow::Fullscreen => "full screen",
        StartHow::SecondScreen => "full screen on its second screen",
        StartHow::AllScreens => "full screen on every screen",
        StartHow::Alone => "alone, with no desktop",
    };
    match a.with.as_deref() {
        Some(_) => format!("Opens {}, {how}", with_label(x, a).0),
        None => format!("Opens {how}"),
    }
}

// ------------------------------------------------------------ its files

/// Where `p` is on this machine (`here`), when it's a folder or file of its own (`~` is `home`).
fn local_path(p: &wad_model::Project, here: &str, home: &Path) -> Option<PathBuf> {
    let (ProjectKind::Mount { source, .. } | ProjectKind::Copy { source }) = &p.kind else { return None };
    if source.machine_id != here {
        return None;
    }
    let path = source.paths.first()?;
    Some(match path.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if path == "~" => home.to_path_buf(),
        None => PathBuf::from(path),
    })
}

/// The files in `dir` that `app` opens, as paths in it ('art/cat.kra'), the shallowest first.
fn files_in(dir: &Path, app: AppId) -> Vec<String> {
    let mut out = vec![];
    let mut looked = 0;
    let mut level: Vec<(PathBuf, String)> = vec![(dir.to_path_buf(), String::new())];
    for _ in 0..DEEPEST {
        let mut next = vec![];
        for (d, rel) in level {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            let mut entries: Vec<_> = rd.flatten().collect();
            entries.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
            for e in entries {
                looked += 1;
                if looked > MOST_LOOKED_AT || out.len() >= MOST_FILES {
                    return out;
                }
                let name = e.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                match e.file_type() {
                    Ok(t) if t.is_dir() && !SKIPPED.contains(&name.as_str()) => next.push((e.path(), r)),
                    Ok(t) if t.is_file() && opens_file(app, &name) => out.push(r),
                    _ => {}
                }
            }
        }
        level = next;
    }
    out
}

/// What action `a`'s dropdown offers, as (its `with`, label, glyph): nothing;
/// its Projects folder and each project (an app that opens folders); its
/// games; and the files in its projects on this machine that it opens.
pub fn with_choices(x: &Wadspace, what: &str, here: &str, home: &Path) -> Vec<(Option<String>, String, &'static str)> {
    let Some(app) = what.strip_prefix("app:").and_then(AppId::parse).filter(|a| x.has_app(*a)) else { return vec![] };
    let mut out: Vec<(Option<String>, String, &'static str)> =
        vec![(None, format!("Nothing: {} as it is", catalog::app_name(app)), "app-window")];
    let projects: Vec<_> = x.look.projects.iter().filter(|p| in_projects_folder(p)).collect();
    if opens_folders(app) {
        out.push((Some("projects".into()), format!("{PROJECTS_FOLDER}, all of them"), "folder-open"));
        for p in &projects {
            out.push((Some(format!("project:{}", p.id)), p.as_name.clone(), project_glyph(p)));
        }
    }
    for e in games_of(x, app) {
        out.push((Some(format!("variant:{}", e.id)), game_name(e), "gamepad-2"));
    }
    if !file_types(app).is_empty() {
        for p in &projects {
            let Some(path) = local_path(p, here, home) else { continue };
            if path.is_file() {
                if opens_file(app, &p.as_name) && !opens_folders(app) {
                    out.push((Some(format!("project:{}", p.id)), p.as_name.clone(), "file"));
                }
                continue;
            }
            for f in files_in(&path, app) {
                if out.len() >= MOST_FILES {
                    break;
                }
                out.push((Some(format!("project:{}/{f}", p.id)), format!("{}/{f}", p.as_name), "file"));
            }
        }
    }
    out
}

/// What the dropdown says about what it didn't list: the kinds of file it opens.
fn types_hint(app: AppId) -> Option<String> {
    let t = file_types(app);
    if t.is_empty() {
        return None;
    }
    let shown: Vec<&str> = t.iter().take(8).copied().collect();
    let more = if t.len() > shown.len() { format!(" and {} more", t.len() - shown.len()) } else { String::new() };
    Some(format!("{} opens {}{more}, found in its projects on this machine", catalog::app_name(app), shown.join(" ")))
}

// ------------------------------------------------------------ the section

struct Card {
    id: String,
    action: StartAction,
    root: gtk::Box,
    with: gtk::Button,
    how: gtk::Button,
    x: gtk::Button,
}

pub struct Start {
    builder: Weak<Builder>,
    me: Weak<Start>,
    root: gtk::Box,
    list: gtk::Box,
    none: gtk::Label,
    add: gtk::Button,
    ask: gtk::Popover,
    tiles: RefCell<Vec<(String, gtk::Button)>>,
    cards: RefCell<Vec<Card>>,
    ws: RefCell<Option<Wadspace>>,
    editable: Cell<bool>,
}

impl Start {
    pub fn new(b: &Rc<Builder>) -> Rc<Self> {
        let root = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        let list = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        let none = gtk::Label::builder()
            .label("Nothing starts with it yet: its desktop opens on its own.")
            .xalign(0.0)
            .wrap(true)
            .css_classes(["cz-note", "cz-start-none"])
            .build();
        root.append(&none);
        root.append(&list);
        let add = gtk::Button::builder()
            .css_classes(["cz-add"])
            .tooltip_text("Something to open as it starts: an app, with a file or folder, or a game")
            .build();
        let row = gtk::Box::builder().spacing(6).halign(gtk::Align::Center).build();
        row.append(&wad_gtk::Icon::new("plus", 14));
        row.append(&gtk::Label::new(Some("Create action")));
        add.set_child(Some(&row));
        add.set_widget_name("start-new");
        root.append(&add);
        let ask =
            gtk::Popover::builder().css_classes(["cz-ask", "cz-start-ask"]).position(gtk::PositionType::Top).build();
        ask.set_parent(&add);
        let me = Rc::new_cyclic(|me| Self {
            builder: Rc::downgrade(b),
            me: me.clone(),
            root,
            list,
            none,
            add,
            ask,
            tiles: RefCell::default(),
            cards: RefCell::default(),
            ws: RefCell::default(),
            editable: Cell::new(false),
        });
        let w = me.me.clone();
        me.add.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                s.open_ask(false);
            }
        });
        me
    }

    pub fn widget(&self) -> gtk::Widget {
        self.root.clone().upcast()
    }

    pub fn show(&self, x: &Wadspace, editable: bool) {
        *self.ws.borrow_mut() = Some(x.clone());
        self.editable.set(editable);
        let want = actions_of(x);
        let same = {
            let cards = self.cards.borrow();
            cards.len() == want.len() && cards.iter().zip(&want).all(|(c, a)| c.action == *a)
        };
        if !same {
            for c in self.cards.borrow_mut().drain(..) {
                self.list.remove(&c.root);
            }
            let cards: Vec<Card> = want.iter().map(|a| self.card(x, a)).collect();
            for c in &cards {
                self.list.append(&c.root);
            }
            *self.cards.borrow_mut() = cards;
        }
        self.none.set_visible(want.is_empty());
        self.list.set_visible(!want.is_empty());
        for c in self.cards.borrow().iter() {
            c.x.set_visible(editable);
            c.how.set_sensitive(editable);
            c.with.set_sensitive(editable && takes(x, &c.action.what));
        }
        self.add.set_sensitive(editable && !startables(x).is_empty());
        if !editable {
            self.ask.popdown();
        }
    }

    fn card(&self, x: &Wadspace, a: &StartAction) -> Card {
        let root =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).css_classes(["cz-start"]).build();
        root.set_widget_name(&format!("start:{}", a.id));
        let top = gtk::Box::builder().spacing(10).build();
        let icon = gtk::Box::builder().css_classes(["cz-start-icon"]).valign(gtk::Align::Center).build();
        match variant_of(x, &a.what) {
            Some(v) => icon.append(&thing_icon(&v, 30)),
            None => icon.append(&wad_gtk::Icon::new("play", 18)),
        }
        top.append(&icon);
        let names = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .hexpand(true)
            .valign(gtk::Align::Center)
            .build();
        let name = startable(x, &a.what).map_or_else(|| a.what.clone(), |s: Startable| s.name);
        names.append(
            &gtk::Label::builder()
                .label(&name)
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["cz-pn"])
                .build(),
        );
        names.append(
            &gtk::Label::builder()
                .label(summary(x, a))
                .xalign(0.0)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["cz-pk"])
                .build(),
        );
        top.append(&names);
        let xb = gtk::Button::builder()
            .child(&wad_gtk::Icon::new("x", 13))
            .css_classes(["cz-project-x"])
            .valign(gtk::Align::Start)
            .tooltip_text(format!("Take {name} out of what it starts"))
            .build();
        top.append(&xb);
        root.append(&top);

        let (wl, wg) = with_label(x, a);
        let with = field("Opens", &wl, wg);
        // A web app or a game is what it opens; an app that opens nothing (OBS) opens as it is.
        with.set_visible(takes(x, &a.what));
        root.append(&with);
        let (hl, hg) = how_label(a.how);
        let how = field("Shows", hl, hg);
        root.append(&how);

        let (w, id) = (self.me.clone(), a.id.clone());
        xb.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                let id = id.clone();
                s.edit(|ws| Op::RemoveStart { ws, id });
            }
        });
        let (w, id) = (self.me.clone(), a.id.clone());
        with.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                let _ = s.with_menu(&id, false);
            }
        });
        let (w, id) = (self.me.clone(), a.id.clone());
        how.connect_clicked(move |_| {
            if let Some(s) = w.upgrade() {
                let _ = s.how_menu(&id, false);
            }
        });
        Card { id: a.id.clone(), action: a.clone(), root, with, how, x: xb }
    }

    fn edit(&self, op: impl FnOnce(String) -> Op) {
        let Some(id) = self.ws.borrow().as_ref().map(|x| x.id.clone()) else { return };
        if !self.editable.get() {
            return;
        }
        if let Some(b) = self.builder.upgrade() {
            b.shell.op(op(id), |_| {});
        }
    }

    // ------------------------------------------------------------ Create action

    /// The popup of what it can start, made afresh. `by_ctl`: wadsctl's (it stays up).
    fn open_ask(&self, by_ctl: bool) {
        let Some(x) = self.ws.borrow().clone() else { return };
        if !self.editable.get() {
            return;
        }
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        col.append(
            &gtk::Label::builder().label("Create a start action").xalign(0.0).css_classes(["cz-ask-title"]).build(),
        );
        col.append(
            &gtk::Label::builder()
                .label(format!("What opens when {} starts", x.name))
                .xalign(0.0)
                .css_classes(["cz-pk"])
                .build(),
        );
        // The sections scroll (past three or so rows of tiles); the title and Cancel stay.
        let sections = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).build();
        let all = startables(&x);
        let mut tiles = vec![];
        for (title, of) in [
            ("Apps", Box::new(|s: &Startable| s.key.starts_with("app:")) as Box<dyn Fn(&Startable) -> bool>),
            ("Web apps", Box::new(|s: &Startable| s.key.starts_with("web:"))),
            ("Games", Box::new(|s: &Startable| s.key.starts_with("variant:"))),
        ] {
            let these: Vec<&Startable> = all.iter().filter(|s| of(s)).collect();
            if these.is_empty() {
                continue;
            }
            sections.append(
                &gtk::Label::builder()
                    .label(title.to_uppercase())
                    .xalign(0.0)
                    .css_classes(["cz-h", "cz-ask-h"])
                    .build(),
            );
            let grid = wad_gtk::Wrap::new(6, 6);
            // A few tiles a line, not all of them in one.
            grid.set_max_width(TILES_WIDE * TILE_W + (TILES_WIDE - 1) * 6);
            for s in these {
                let tile = gtk::Button::builder().css_classes(["cz-tile"]).tooltip_text(&s.name).build();
                tile.set_widget_name(&format!("start-pick:{}", s.key));
                let v = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(5).build();
                match variant_of(&x, &s.key) {
                    Some(t) => v.append(&thing_icon(&t, 34)),
                    None => v.append(&wad_gtk::Icon::new("play", 24)),
                }
                v.append(
                    &gtk::Label::builder()
                        .label(&s.name)
                        .ellipsize(gtk::pango::EllipsizeMode::End)
                        .max_width_chars(9)
                        .css_classes(["cz-tile-name"])
                        .build(),
                );
                tile.set_child(Some(&v));
                let (w, key) = (self.me.clone(), s.key.clone());
                tile.connect_clicked(move |_| {
                    if let Some(st) = w.upgrade() {
                        st.ask.popdown();
                        let what = key.clone();
                        st.edit(|ws| Op::AddStart { ws, what });
                    }
                });
                grid.append(&tile);
                tiles.push((s.key.clone(), tile));
            }
            sections.append(&grid);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            // Its scrollbar always there: what's past the bottom shows it's there.
            .overlay_scrolling(false)
            .propagate_natural_width(true)
            .propagate_natural_height(true)
            .max_content_height(ASK_MAX_H)
            .css_classes(["cz-ask-scroll"])
            .child(&sections)
            .build();
        col.append(&scroll);
        let cancel = gtk::Button::builder().label("Cancel").css_classes(["cz-ask-b"]).halign(gtk::Align::End).build();
        cancel.set_widget_name("start-cancel");
        let w = self.me.clone();
        cancel.connect_clicked(move |_| {
            if let Some(st) = w.upgrade() {
                st.ask.popdown();
            }
        });
        col.append(&cancel);
        self.ask.set_child(Some(&col));
        self.ask.set_autohide(!by_ctl);
        *self.tiles.borrow_mut() = tiles;
        self.ask.popup();
    }

    // ------------------------------------------------------------ dropdowns

    fn card_of(&self, id: &str) -> Option<(StartAction, gtk::Button, gtk::Button)> {
        let cards = self.cards.borrow();
        let c = cards.iter().find(|c| c.id == id)?;
        Some((c.action.clone(), c.with.clone(), c.how.clone()))
    }

    fn with_menu(&self, id: &str, by_ctl: bool) -> Result<(), String> {
        let b = self.builder.upgrade().ok_or("gone")?;
        let x = self.ws.borrow().clone().ok_or("nothing shown")?;
        let (a, anchor, _) = self.card_of(id).ok_or_else(|| format!("no start action {id}"))?;
        if !anchor.is_sensitive() {
            return Err("it opens as it is, or it can't change here".into());
        }
        let here = b.shell.store.machine_id();
        let set = |with: Option<String>| {
            Act::Ops(vec![Op::SetStart { ws: x.id.clone(), id: id.to_string(), with: Some(with), how: None }])
        };
        let mut choices = vec![Choice::Heading("It opens".into())];
        let app = AppId::parse(a.what.trim_start_matches("app:"));
        let mut files = false;
        for (with, label, glyph) in with_choices(&x, &a.what, &here, &gtk::glib::home_dir()) {
            let is_file = glyph == "file";
            if is_file && !files {
                files = true;
                choices.push(Choice::Heading("Files in its projects".into()));
            }
            let id = match &with {
                Some(w) => format!("start-with:{w}"),
                None => "start-with:nothing".into(),
            };
            choices.push(Choice::Item(Pick {
                id,
                label,
                icon: glyph,
                checked: with == a.with,
                off: None,
                act: set(with),
            }));
        }
        if let Some(hint) = app.and_then(types_hint) {
            if !files {
                choices.push(Choice::Heading("Files in its projects".into()));
            }
            choices.push(Choice::Item(Pick {
                id: "start-with:types".into(),
                label: if files { "And no others".into() } else { "None here yet".into() },
                icon: "file-search",
                checked: false,
                off: Some(hint),
                act: Act::Ops(vec![]),
            }));
        }
        self.pop(&b, anchor, &format!("start-with:{id}"), choices, by_ctl);
        Ok(())
    }

    fn how_menu(&self, id: &str, by_ctl: bool) -> Result<(), String> {
        let b = self.builder.upgrade().ok_or("gone")?;
        let x = self.ws.borrow().clone().ok_or("nothing shown")?;
        let (a, _, anchor) = self.card_of(id).ok_or_else(|| format!("no start action {id}"))?;
        if !anchor.is_sensitive() {
            return Err("it can't change here".into());
        }
        let mut choices = vec![Choice::Heading("It shows".into())];
        for h in hows(b.shell.displays().len(), a.how) {
            let (label, icon) = how_label(h);
            choices.push(Choice::Item(Pick {
                id: format!("start-how:{}", h.as_str()),
                label: label.into(),
                icon,
                checked: a.how == h,
                off: None,
                act: Act::Ops(vec![Op::SetStart { ws: x.id.clone(), id: id.to_string(), with: None, how: Some(h) }]),
            }));
        }
        self.pop(&b, anchor, &format!("start-how:{id}"), choices, by_ctl);
        Ok(())
    }

    fn pop(&self, b: &Rc<Builder>, anchor: gtk::Button, of: &str, choices: Vec<Choice>, by_ctl: bool) {
        let open = || {
            let bw = Rc::downgrade(b);
            let a: gtk::Widget = anchor.clone().upcast();
            let at = a.clone();
            kit::menu(&a, None, of, choices, move |p| {
                if let Some(b) = bw.upgrade() {
                    kit::act(&b, &at, &p.act);
                }
            });
        };
        if by_ctl { kit::by_ctl(open) } else { open() }
    }

    // ------------------------------------------------------------ wadsctl

    /// `custom start …`: `new` (the popup), `pick <key>` (a tile in it),
    /// `with <id>` / `how <id>` (its dropdowns, then `wadsctl side choose`),
    /// `remove <id>`.
    pub fn answer(&self, args: &[&str]) -> Result<(), String> {
        match args {
            ["new"] => {
                if !self.add.is_sensitive() {
                    return Err("it can't change here".into());
                }
                self.open_ask(true);
                Ok(())
            }
            ["pick", key] => {
                let tile = self.tiles.borrow().iter().find(|(k, _)| k == key).map(|(_, t)| t.clone());
                match tile {
                    Some(t) if self.ask.is_visible() => {
                        t.emit_clicked();
                        Ok(())
                    }
                    Some(_) => Err("the popup isn't open (custom start new)".into()),
                    None => Err(format!("no {key} to start")),
                }
            }
            ["cancel"] if self.ask.is_visible() => {
                self.ask.popdown();
                Ok(())
            }
            ["cancel"] => Err("the popup isn't open".into()),
            ["with", id] => self.with_menu(id, true),
            ["how", id] => self.how_menu(id, true),
            ["remove", id] => {
                let x = self.cards.borrow().iter().find(|c| c.id == *id).map(|c| c.x.clone());
                match x {
                    Some(x) if x.is_visible() => {
                        x.emit_clicked();
                        Ok(())
                    }
                    Some(_) => Err("it can't change here".into()),
                    None => Err(format!("no start action {id}")),
                }
            }
            _ => Err("custom start new|pick <key>|cancel|with <id>|how <id>|remove <id>".into()),
        }
    }

    /// 's1=app:krita>project:art/cat.kra>fullscreen,…' ('-': none).
    pub fn describe(&self) -> String {
        let out: Vec<String> = self
            .cards
            .borrow()
            .iter()
            .map(|c| {
                let a = &c.action;
                format!("{}={}>{}>{}", a.id, a.what, a.with.as_deref().unwrap_or("-"), a.how.as_str())
            })
            .collect();
        if out.is_empty() { "-".into() } else { out.join(",") }
    }

    /// `start-new`, `start:<id>`, `start-with:<id>`, `start-how:<id>`, `start-pick:<key>` (in the popup).
    pub fn spot(&self, id: &str) -> Option<gtk::Widget> {
        if id == "start-cancel" {
            return find_named(&self.ask, "start-cancel");
        }
        if id == "start-new" {
            return Some(self.add.clone().upcast());
        }
        if let Some(k) = id.strip_prefix("start-pick:") {
            return self.tiles.borrow().iter().find(|(key, _)| key == k).map(|(_, t)| t.clone().upcast());
        }
        let (what, aid) = id.split_once(':')?;
        let cards = self.cards.borrow();
        let c = cards.iter().find(|c| c.id == aid)?;
        match what {
            "start" => Some(c.root.clone().upcast()),
            "start-with" => Some(c.with.clone().upcast()),
            "start-how" => Some(c.how.clone().upcast()),
            _ => None,
        }
    }

    /// The popup, when a thing in it is asked for.
    pub fn popup(&self) -> &gtk::Popover {
        &self.ask
    }
}

/// The widget in `root` named `name`.
fn find_named(root: &impl IsA<gtk::Widget>, name: &str) -> Option<gtk::Widget> {
    let root = root.as_ref();
    if root.widget_name() == name {
        return Some(root.clone());
    }
    let mut c = root.first_child();
    while let Some(k) = c {
        if let Some(f) = find_named(&k, name) {
            return Some(f);
        }
        c = k.next_sibling();
    }
    None
}

/// A dropdown with its name before it ('Opens', 'Shows').
fn field(name: &str, value: &str, glyph: &'static str) -> gtk::Button {
    let b = gtk::Button::builder().css_classes(["cz-open-pick"]).build();
    let row = gtk::Box::builder().spacing(8).build();
    row.append(&gtk::Label::builder().label(name).xalign(0.0).width_chars(6).css_classes(["cz-field"]).build());
    row.append(&wad_gtk::Icon::new(glyph, 14));
    row.append(
        &gtk::Label::builder()
            .label(value)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .css_classes(["cz-open-at"])
            .build(),
    );
    row.append(&wad_gtk::Icon::new("chevron-down", 14));
    b.set_child(Some(&row));
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    use wad_model::{AppIn, Ext, Project, ProjectSource};

    fn ws(home: &Path) -> Wadspace {
        let mut x = wad_model::ops::blank("w", "W", "m-here", 0, 0);
        x.apps =
            vec![AppIn::new(AppId::Krita), AppIn::new(AppId::Vscode), AppIn::new(AppId::Steam), AppIn::new(AppId::Obs)];
        x.exts.push(Ext::new(AppId::Steam, "stardew-valley").named("Stardew Valley"));
        let p = |id: &str, path: &str, machine: &str| Project {
            id: id.into(),
            as_name: Path::new(path).file_name().unwrap().to_string_lossy().into(),
            kind: ProjectKind::Mount {
                source: ProjectSource { machine_id: machine.into(), paths: vec![path.into()] },
                make: false,
            },
        };
        let _ = home;
        x.look.projects = vec![p("art", "~/Art", "m-here"), p("far", "~/Far", "m-desk")];
        x
    }

    #[test]
    fn a_dropdown_offers_what_its_app_opens() {
        let home = tempfile_dir();
        std::fs::create_dir_all(home.join("Art/cats/.hidden")).unwrap();
        std::fs::create_dir_all(home.join("Art/node_modules")).unwrap();
        for f in
            ["Art/cover.png", "Art/cats/tabby.kra", "Art/song.mp3", "Art/cats/.hidden/x.png", "Art/node_modules/y.png"]
        {
            std::fs::write(home.join(f), "x").unwrap();
        }
        let x = ws(&home);
        let ids = |what: &str| -> Vec<Option<String>> {
            with_choices(&x, what, "m-here", &home).into_iter().map(|(w, _, _)| w).collect()
        };
        // Krita: its files on this machine, shallowest first; not hidden ones, a tool's, or another machine's.
        assert_eq!(
            ids("app:krita"),
            [None, Some("project:art/cover.png".into()), Some("project:art/cats/tabby.kra".into())]
        );
        // VS Code: folders (its Projects folder and each project) first.
        assert_eq!(
            ids("app:vscode")[..4],
            [None, Some("projects".into()), Some("project:art".into()), Some("project:far".into())]
        );
        // Steam: its games. OBS: nothing to open it with.
        assert_eq!(ids("app:steam"), [None, Some("variant:stardew-valley".into())]);
        assert!(!takes(&x, "app:obs") && takes(&x, "app:steam"));
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn what_a_card_says() {
        let x = ws(Path::new("/nonexistent"));
        let a = StartAction {
            id: "s1".into(),
            what: "app:krita".into(),
            with: Some("project:art/cats/tabby.kra".into()),
            how: StartHow::SecondScreen,
        };
        assert_eq!(with_label(&x, &a), ("Art/cats/tabby.kra".into(), "file"));
        assert_eq!(summary(&x, &a), "Opens Art/cats/tabby.kra, full screen on its second screen");
        let none = StartAction { with: None, how: StartHow::Desktop, ..a };
        assert_eq!(summary(&x, &none), "Opens on its desktop");
        let all = StartAction { how: StartHow::AllScreens, ..none };
        assert_eq!(summary(&x, &all), "Opens full screen on every screen");
        assert!(types_hint(AppId::Krita).unwrap().starts_with("Krita opens .kra .krz"));
    }

    #[test]
    fn every_screen_is_offered_where_theres_more_than_one() {
        let offered = |n, now| hows(n, now).any(|h| h == StartHow::AllScreens);
        assert!(!offered(1, StartHow::Alone) && offered(2, StartHow::Alone) && offered(3, StartHow::Desktop));
        // Set on a machine with two, then one unplugged: still what it says.
        assert!(offered(1, StartHow::AllScreens));
        assert_eq!(hows(1, StartHow::Desktop).count(), StartHow::ALL.len() - 1);
    }

    fn tempfile_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("wados-start-{}-{}", std::process::id(), line!()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
}
