//! The Builder's window: every wadspace, and one of them opened up (its apps,
//! add-ons, sign-ins and look), with its build at the bottom.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use wad_gtk::Icon;
use wad_gtk::picture::Picture;
use wad_model::types::ProjectKind;
use wad_model::variants::key_kind_of;
use wad_model::wallpapers::PICTURES;
use wad_model::{AppId, FileRef, Op, Opens, Section, SessionDisplay, Wadspace, catalog};
use wad_proto::OpResult;
use wad_wadd_client::Incoming;

use crate::link::Link;
use crate::parts::{End, app, button, chip, clear, col, ico, icon, icon_button, item, label, plain, row, tile};
use crate::state::{self, How, News, State};

const CSS: &str = include_str!("builder.css");
/// How long it's focused in, when it opens so.
const FOCUS: u32 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Apps,
    Addons,
    SignIns,
    Look,
}

impl Tab {
    const ALL: [(Self, &'static str); 4] =
        [(Self::Apps, "Apps"), (Self::Addons, "Add-ons"), (Self::SignIns, "Sign-ins"), (Self::Look, "Customize")];
}

pub struct Ui {
    pub window: gtk::ApplicationWindow,
    link: Link,
    state: RefCell<State>,
    /// The wadspace that's open; none: the list.
    at: RefCell<Option<String>>,
    tab: Cell<Tab>,
    page: gtk::Box,
    scroll: gtk::ScrolledWindow,
    body: gtk::Box,
    /// How far its build is.
    bar: RefCell<Option<(gtk::ProgressBar, gtk::Label)>>,
    /// Its name, being written.
    name: RefCell<Option<gtk::Entry>>,
    scrim: gtk::Box,
    sheet: gtk::Box,
    toast: gtk::Revealer,
    going: RefCell<Option<glib::SourceId>>,
    home: PathBuf,
    me: Weak<Ui>,
}

impl Ui {
    pub fn new(gtk_app: &gtk::Application) -> Rc<Self> {
        if let Some(d) = gdk::Display::default() {
            wad_gtk::theme::install(&d);
            wad_gtk::theme::add_css(&d, CSS);
        }
        let window = gtk::ApplicationWindow::builder()
            .application(gtk_app)
            .title("Builder")
            .default_width(400)
            .default_height(800)
            .css_classes(["builder"])
            .decorated(!wad_gtk::phone::is())
            .build();
        let page = col(0, "");
        let body = col(0, "");
        body.set_margin_start(14);
        body.set_margin_end(14);
        body.set_margin_bottom(20);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .vexpand(true)
            .child(&body)
            .build();
        let (scrim, sheet) = (row(0, "scrim"), col(12, "sheet"));
        scrim.set_visible(false);
        sheet.set_visible(false);
        sheet.set_valign(gtk::Align::End);
        let toast = gtk::Revealer::builder().valign(gtk::Align::End).build();
        toast.set_transition_type(gtk::RevealerTransitionType::Crossfade);
        toast.set_can_target(false);
        let over = gtk::Overlay::builder().child(&page).build();
        over.add_overlay(&scrim);
        over.add_overlay(&sheet);
        over.add_overlay(&toast);
        window.set_child(Some(&over));
        let cell: Rc<OnceCell<Weak<Ui>>> = Rc::default();
        let c = cell.clone();
        let link = Link::start(move |i| {
            if let (Some(me), Incoming::Event(e)) = (c.get().and_then(Weak::upgrade), i) {
                let news = me.state.borrow_mut().apply(e);
                me.heard(news);
            }
        });
        let ui = Rc::new_cyclic(|me| Self {
            window,
            link,
            state: RefCell::default(),
            at: RefCell::default(),
            tab: Cell::new(Tab::Apps),
            page,
            scroll,
            body,
            bar: RefCell::default(),
            name: RefCell::default(),
            scrim,
            sheet,
            toast,
            going: RefCell::default(),
            home: glib::home_dir(),
            me: me.clone(),
        });
        let _ = cell.set(ui.me.clone());
        let g = gtk::GestureClick::new();
        let shut = ui.act(Self::close_sheet);
        g.connect_released(move |_, _, _, _| shut());
        ui.scrim.add_controller(g);
        // The phone's back, as every program of its has it.
        let k = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let me = ui.me.clone();
        k.connect_key_pressed(move |_, key, _, mods| {
            let back = key == gdk::Key::Escape || (key == gdk::Key::Left && mods.contains(gdk::ModifierType::ALT_MASK));
            match me.upgrade().filter(|_| back) {
                Some(me) => {
                    me.back();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        ui.window.add_controller(k);
        ui.draw();
        ui
    }

    /// A handler that has the window, for as long as there is one.
    fn with<A>(&self, f: impl Fn(&Rc<Self>, A) + 'static) -> impl Fn(A) + 'static {
        let me = self.me.clone();
        move |a| {
            if let Some(me) = me.upgrade() {
                f(&me, a);
            }
        }
    }

    fn act(&self, f: impl Fn(&Rc<Self>) + 'static) -> impl Fn() + 'static {
        let f = self.with(move |me, ()| f(me));
        move || f(())
    }

    fn heard(self: &Rc<Self>, n: News) {
        match n {
            News::Nothing => {}
            News::Progress(id) => {
                if let (Some((bar, words)), How::Going(p)) = (&*self.bar.borrow(), self.state.borrow().how(&id))
                    && self.at.borrow().as_ref() == Some(&id)
                {
                    bar.set_fraction(p);
                    words.set_label(&building(p));
                }
            }
            News::Say(s) => {
                self.say(&s, None);
                self.draw();
            }
            // Not while a name is being written: it would go.
            News::Redraw if self.writes() => {}
            News::Redraw => self.draw(),
        }
    }

    fn writes(&self) -> bool {
        self.name.borrow().as_ref().is_some_and(|e| e.delegate().is_some_and(|t| t.has_focus()))
    }

    fn here(&self) -> Option<Wadspace> {
        let at = self.at.borrow();
        self.state.borrow().get(at.as_deref()?).cloned()
    }

    /// Opens one up.
    pub fn edit(self: &Rc<Self>, id: &str) {
        self.close_sheet();
        self.at.replace(Some(id.to_owned()));
        self.go(Tab::Apps);
    }

    fn go(self: &Rc<Self>, t: Tab) {
        self.name.take();
        self.tab.set(t);
        self.draw();
        self.scroll.vadjustment().set_value(0.0);
    }

    fn back(self: &Rc<Self>) {
        if self.sheet.is_visible() {
            return self.close_sheet();
        }
        if self.at.take().is_some() {
            wad_gtk::phone::put_keyboard_away(&self.window, &self.page);
            self.go(Tab::Apps);
        }
    }

    // ------------------------------------------------------------ edits

    fn op(self: &Rc<Self>, op: Op) {
        self.make(op, |_, _| {});
    }

    /// An edit, and what's next with what it made. What went wrong is said.
    fn make(self: &Rc<Self>, op: Op, then: impl FnOnce(&Rc<Self>, OpResult) + 'static) {
        let me = self.me.clone();
        self.link.call(
            move |w| async move { w.op(op).await },
            move |r| {
                let Some(me) = me.upgrade() else { return };
                match r {
                    Ok(r) => {
                        if let (Some(t), Some(u)) = (&r.toast, &r.undo) {
                            me.say(t, Some(u.clone()));
                        }
                        then(&me, r);
                    }
                    Err(e) => me.say(&e.message, None),
                }
            },
        );
    }

    fn undo(self: &Rc<Self>, id: String) {
        let me = self.me.clone();
        self.link.call(
            move |w| async move { w.undo(&id).await },
            move |r| {
                if let (Some(me), Err(e)) = (me.upgrade(), r) {
                    me.say(&e.message, None);
                }
            },
        );
    }

    fn build(self: &Rc<Self>, id: String) {
        self.state.borrow_mut().started(&id);
        self.draw();
        let (me, ws) = (self.me.clone(), id.clone());
        self.link.call(
            move |w| async move { w.build(&id).await },
            move |r| {
                let Some(me) = me.upgrade() else { return };
                let going = matches!(&r, Ok(a) if a.job.is_some());
                if let Err(e) = r {
                    me.say(&e.message, None);
                }
                if !going {
                    me.state.borrow_mut().stopped(&ws);
                    me.draw();
                }
            },
        );
    }

    /// Asks the phone's shell to open it (or to stay in it); where there's none, wadd.
    fn open(self: &Rc<Self>, id: &str, how: &'static str) {
        let (me, id) = (self.me.clone(), id.to_owned());
        glib::spawn_future_local(async move {
            let asked = match gio::bus_get_future(gio::BusType::Session).await {
                Ok(bus) => bus
                    .call_future(
                        Some("io.wados.Shell"),
                        "/io/wados/Shell",
                        "io.wados.Shell",
                        how,
                        Some(&(id.as_str(),).to_variant()),
                        None,
                        gio::DBusCallFlags::NO_AUTO_START,
                        5000,
                    )
                    .await
                    .is_ok(),
                Err(_) => false,
            };
            let Some(me) = me.upgrade().filter(|_| !asked) else { return };
            let m = me.me.clone();
            me.link.call(
                move |w| async move { w.open(&id, SessionDisplay::Screen).await },
                move |r| {
                    if let (Some(me), Err(e)) = (m.upgrade(), r) {
                        me.say(&e.message, None);
                    }
                },
            );
        });
    }

    // ------------------------------------------------------------ what comes over the page

    fn say(self: &Rc<Self>, text: &str, undo: Option<String>) {
        let b = row(10, "toast");
        let l = label(text, "");
        l.set_wrap(true);
        l.set_lines(3);
        l.set_hexpand(true);
        l.set_margin_top(8);
        l.set_margin_bottom(8);
        b.append(&l);
        self.toast.set_can_target(undo.is_some());
        if let Some(id) = undo {
            let u = plain(
                &label("Undo", ""),
                "Undo",
                "",
                self.act(move |me| {
                    me.toast.set_reveal_child(false);
                    me.undo(id.clone());
                }),
            );
            u.set_valign(gtk::Align::Center);
            b.append(&u);
        }
        self.toast.set_child(Some(&b));
        self.toast.set_reveal_child(true);
        if let Some(id) = self.going.borrow_mut().take() {
            id.remove();
        }
        let me = self.me.clone();
        let id = glib::timeout_add_local_once(Duration::from_secs(5), move || {
            if let Some(me) = me.upgrade() {
                me.going.borrow_mut().take();
                me.toast.set_reveal_child(false);
                me.toast.set_can_target(false);
            }
        });
        self.going.replace(Some(id));
    }

    fn close_sheet(self: &Rc<Self>) {
        if self.sheet.is_visible() {
            wad_gtk::phone::put_keyboard_away(&self.window, &self.page);
        }
        self.sheet.set_visible(false);
        self.scrim.set_visible(false);
    }

    fn show_sheet(&self, title: &str, body: &impl IsA<gtk::Widget>) {
        clear(&self.sheet);
        let l = label(title, "title");
        l.set_wrap(true);
        self.sheet.append(&l);
        let s = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .propagate_natural_height(true)
            .max_content_height(460)
            .child(body)
            .build();
        self.sheet.append(&s);
        self.scrim.set_visible(true);
        self.sheet.set_visible(true);
    }

    fn ask(self: &Rc<Self>, title: &str, ok: &str, done: impl Fn(&Rc<Self>, String) + 'static) {
        let b = col(12, "");
        let e = gtk::Entry::builder().css_classes(["field"]).max_length(60).build();
        e.update_property(&[gtk::accessible::Property::Label("Name")]);
        let f = e.clone();
        let go = button(
            ok,
            "go",
            self.act(move |me| {
                let name = f.text().trim().to_owned();
                if !name.is_empty() {
                    me.close_sheet();
                    done(me, name);
                }
            }),
        );
        let g = go.clone();
        e.connect_activate(move |_| g.emit_clicked());
        b.append(&e);
        b.append(&go);
        self.show_sheet(title, &b);
        e.grab_focus();
    }

    /// One of several: each an icon, a name, a few words and what it does.
    fn choose(&self, title: &str, all: Vec<gtk::Button>) {
        let b = col(0, "");
        all.iter().for_each(|i| b.append(i));
        self.show_sheet(title, &b);
    }

    // ------------------------------------------------------------ the pages

    fn draw(self: &Rc<Self>) {
        let v = self.scroll.vadjustment().value();
        clear(&self.page);
        clear(&self.body);
        self.bar.take();
        self.name.take();
        match self.here() {
            Some(w) => self.draw_one(&w),
            None => {
                // One that's asked for before wadd has said what there is, is waited for.
                if self.state.borrow().there {
                    self.at.take();
                }
                self.draw_all();
            }
        }
        // Where it was, once it has a size again.
        let a = self.scroll.vadjustment();
        glib::idle_add_local_once(move || a.set_value(v));
    }

    fn draw_all(self: &Rc<Self>) {
        let head = row(0, "head top");
        let t = label("Builder", "title");
        t.set_hexpand(true);
        head.append(&t);
        head.append(&icon_button("plus", "New wadspace", self.act(Self::new_one)));
        self.page.append(&head);
        self.page.append(&self.scroll);
        let state = self.state.borrow();
        let all = state.live();
        if all.is_empty() {
            let l = label(if state.there { "No wadspaces yet" } else { "Waiting for WadOS" }, "sub");
            l.set_xalign(0.5);
            l.set_margin_top(80);
            return self.body.append(&l);
        }
        let b = col(0, "box");
        for w in all {
            let under = match state.how(&w.id) {
                How::Going(p) => building(p),
                How::Built => state::inside(w),
                How::Not { .. } => format!("Not built yet. {}", state::inside(w)),
            };
            let id = w.id.clone();
            let f = self.act(move |me| me.edit(&id));
            b.append(&item(Some(tile(w, 46)), &w.name, &under, End::More, false, f));
        }
        self.body.append(&b);
    }

    fn new_one(self: &Rc<Self>) {
        self.ask("New wadspace", "Make it", |me, name| {
            me.make(Op::Create { name: Some(name), category: None, machine: None }, |me, r| {
                if let Some(id) = r.created {
                    me.edit(&id);
                }
            });
        });
    }

    fn draw_one(self: &Rc<Self>, w: &Wadspace) {
        let head = row(4, "head");
        head.append(&icon_button("chevron-left", "Back", self.act(Self::back)));
        let p = tile(w, 34);
        p.set_valign(gtk::Align::Center);
        p.set_margin_end(8);
        head.append(&p);
        let t = label(&w.name, "title");
        t.set_hexpand(true);
        head.append(&t);
        head.append(&icon_button("ellipsis-vertical", "More", self.act(Self::more)));
        self.page.append(&head);
        let seg = row(0, "seg");
        seg.set_homogeneous(true);
        for (tab, name) in Tab::ALL {
            let l = label(name, "");
            l.set_xalign(0.5);
            let on = if tab == self.tab.get() { "on" } else { "" };
            seg.append(&plain(&l, name, on, self.act(move |me| me.go(tab))));
        }
        self.page.append(&seg);
        self.page.append(&self.scroll);
        match self.tab.get() {
            Tab::Apps => self.draw_apps(w),
            Tab::Addons => self.draw_addons(w),
            Tab::SignIns => self.draw_sign_ins(w),
            Tab::Look => self.draw_look(w),
        }
        self.page.append(&self.foot(w));
    }

    /// Its build: how it is, and what's next.
    fn foot(self: &Rc<Self>, w: &Wadspace) -> gtk::Box {
        let how = self.state.borrow().how(&w.id);
        let foot = row(12, "foot");
        let words = col(6, "");
        words.set_hexpand(true);
        words.set_valign(gtk::Align::Center);
        let l = label(
            &match how {
                How::Built => "Built and ready".to_owned(),
                How::Not { changed: true } => "Changes not built yet".to_owned(),
                How::Not { changed: false } => "Not built yet".to_owned(),
                How::Going(p) => building(p),
            },
            "sub",
        );
        words.append(&l);
        foot.append(&words);
        let id = w.id.clone();
        match how {
            How::Going(p) => {
                let bar = gtk::ProgressBar::builder().fraction(p).css_classes(["bar"]).build();
                words.append(&bar);
                self.bar.replace(Some((bar, l)));
            }
            How::Built => {
                let focus = matches!(w.opens, Opens::Focus { .. });
                foot.append(&button(
                    "Open",
                    "go",
                    self.act(move |me| me.open(&id, if focus { "Focus" } else { "Open" })),
                ));
            }
            How::Not { .. } => foot.append(&button("Build", "go", self.act(move |me| me.build(id.clone())))),
        }
        foot
    }

    fn more(self: &Rc<Self>) {
        let Some(w) = self.here() else { return };
        let line = |icon_name, name: &str, f: fn(&Rc<Self>, String)| {
            let id = w.id.clone();
            let act = self.act(move |me| {
                me.close_sheet();
                f(me, id.clone());
            });
            item(Some(icon(icon_name)), name, "", End::Nothing, false, act)
        };
        self.choose(
            &w.name,
            vec![
                line("copy", "Duplicate", |me, ws| {
                    me.make(Op::Duplicate { ws, machine: None }, |me, r| {
                        if let Some(id) = r.created {
                            me.edit(&id);
                            me.go(Tab::Look);
                        }
                    });
                }),
                line("timer", "Focus in it", |me, id| me.open(&id, "Focus")),
                line("trash", "Move to Trash", |me, ws| {
                    let id = ws.clone();
                    me.make(Op::Trash { ws }, move |me, _| {
                        if me.at.borrow().as_ref() == Some(&id) {
                            me.at.take();
                            me.go(Tab::Apps);
                        }
                    });
                }),
            ],
        );
    }

    fn section(&self, name: &str) {
        let first = self.body.first_child().is_none();
        self.body.append(&label(name, if first { "sect first" } else { "sect" }));
    }

    fn draw_apps(self: &Rc<Self>, w: &Wadspace) {
        self.section("Always there");
        let b = col(0, "box");
        let say = self.act(|me| me.say("Every wadspace has the Terminal", None));
        b.append(&item(Some(app(AppId::Terminal)), "Terminal", "", End::Check, true, say));
        self.body.append(&b);
        for (kind, all) in state::apps(w) {
            self.section(kind);
            let b = col(0, "box");
            for a in all {
                let (on, id, ws) = (w.has_app(a.id), a.id, w.id.clone());
                let f = self.act(move |me| {
                    let ws = ws.clone();
                    me.op(if on { Op::RemoveApp { ws, app: id } } else { Op::AddApp { ws, app: id } });
                });
                b.append(&item(Some(app(a.id)), &a.name, state::short(&a.summary), End::Check, on, f));
            }
            self.body.append(&b);
        }
    }

    /// One add-on: in it or not.
    fn addon(
        self: &Rc<Self>,
        w: &Wadspace,
        of: AppId,
        id: &str,
        pic: gtk::Widget,
        name: &str,
        what: &str,
    ) -> gtk::Button {
        let on = w.ext(of, id).is_some();
        let (ws, it) = (w.id.clone(), format!("{of}:{id}"));
        let f = self.act(move |me| {
            let (ws, item, section) = (ws.clone(), it.clone(), Section::Addons);
            me.op(if on { Op::RemoveItem { ws, section, item } } else { Op::Add { ws, section, item, from: None } });
        });
        item(Some(pic), name, what, End::Check, on, f)
    }

    fn draw_addons(self: &Rc<Self>, w: &Wadspace) {
        if w.has_app(AppId::Wadbrowser) {
            self.section("Web apps");
            let b = col(0, "box");
            for s in &catalog::WEB_APPS {
                let pic = ico(&wad_gtk::app_icon::site(s.id, Some(s.name), Some(s.url), 28));
                b.append(&self.addon(w, AppId::Wadbrowser, s.id, pic, s.name, ""));
            }
            self.body.append(&b);
            self.section("WadBrowser");
            let b = col(0, "box");
            type Turn = fn(&mut wad_model::browser::BrowserPrefs);
            let all: [(&'static str, &str, bool, Turn); 2] = [
                ("link", "Address bar", w.browser.address_bar, |p| p.address_bar = !p.address_bar),
                ("shield-check", "Ad blocker", w.browser.ad_blocker, |p| p.ad_blocker = !p.ad_blocker),
            ];
            for (i, name, on, turn) in all {
                let (ws, was) = (w.id.clone(), w.browser.clone());
                let f = self.act(move |me| {
                    let mut prefs = was.clone();
                    turn(&mut prefs);
                    me.op(Op::SetBrowser { ws: ws.clone(), prefs });
                });
                b.append(&item(Some(icon(i)), name, "", End::Switch(on), on, f));
            }
            self.body.append(&b);
        }
        if w.has_app(AppId::Vscode) {
            self.section("VS Code");
            let b = col(0, "box");
            for x in catalog::extensions() {
                b.append(&self.addon(w, AppId::Vscode, &x.id, icon("blocks"), &x.name, &x.description));
            }
            self.body.append(&b);
        }
        self.section("Command line");
        let b = col(0, "box");
        for t in catalog::tools() {
            if catalog::tool_packaged(&t.id) || w.ext(AppId::Terminal, &t.id).is_some() {
                b.append(&self.addon(w, AppId::Terminal, &t.id, icon("square-terminal"), &t.name, &t.description));
            }
        }
        self.body.append(&b);
    }

    fn draw_sign_ins(self: &Rc<Self>, w: &Wadspace) {
        let all = state::sign_ins(w);
        if all.is_empty() {
            let b = col(12, "");
            b.set_margin_top(70);
            let i = Icon::new("key-round", 40);
            i.set_halign(gtk::Align::Center);
            b.append(&i);
            let l = label("Nothing in it signs in", "sub");
            l.set_xalign(0.5);
            b.append(&l);
            return self.body.append(&b);
        }
        self.section("Signs in with");
        let b = col(0, "box");
        for (v, key) in all {
            let pic = match (&v.ext, v.app) {
                (Some(e), AppId::Wadbrowser) => {
                    ico(&wad_gtk::app_icon::site(&e.id, e.name.as_deref(), e.url.as_deref(), 28))
                }
                _ => app(v.app),
            };
            let under = key.as_ref().map_or("You sign in by hand", |k| k.1.as_str()).to_owned();
            let (name, id, kind) = (v.name.clone(), v.id.clone(), key_kind_of(&v));
            let (ws, now) = (w.id.clone(), key.map(|k| k.0));
            let f = self.act(move |me| {
                let Some(kind) = kind else { return };
                let sign = |key: Option<String>| Op::SignIn { ws: ws.clone(), variant: id.clone(), key };
                let pick = |key: Option<String>| {
                    let op = sign(key);
                    me.act(move |me| {
                        me.close_sheet();
                        me.op(op.clone());
                    })
                };
                let mut lines: Vec<_> = me
                    .state
                    .borrow()
                    .library
                    .keys
                    .iter()
                    .filter(|k| k.kind == kind)
                    .map(|k| {
                        let on = now.as_ref() == Some(&k.id);
                        item(Some(icon("key-round")), &k.name, "", End::Check, on, pick(Some(k.id.clone())))
                    })
                    .collect();
                lines.push(item(
                    Some(icon("ban")),
                    "None",
                    "You sign in by hand",
                    End::Check,
                    now.is_none(),
                    pick(None),
                ));
                let (ws, id) = (ws.clone(), id.clone());
                let new = me.act(move |me| {
                    let (ws, id) = (ws.clone(), id.clone());
                    me.ask("New sign-in", "Add", move |me, name| {
                        let (ws, variant) = (ws.clone(), id.clone());
                        me.make(Op::NewKey { name, kind }, move |me, r| {
                            if r.created.is_some() {
                                me.op(Op::SignIn { ws, variant, key: r.created });
                            }
                        });
                    });
                });
                lines.push(item(
                    Some(icon("plus")),
                    "New sign-in",
                    "Kept, and used by others too",
                    End::Nothing,
                    false,
                    new,
                ));
                me.choose(&format!("{name} signs in with"), lines);
            });
            b.append(&item(Some(pic), &v.name, &under, End::More, false, f));
        }
        self.body.append(&b);
    }

    fn chips(&self, all: Vec<gtk::Button>) {
        let f = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(4)
            .row_spacing(4)
            .max_children_per_line(4)
            .halign(gtk::Align::Start)
            .build();
        for c in all {
            f.append(&c);
        }
        self.body.append(&f);
    }

    fn draw_look(self: &Rc<Self>, w: &Wadspace) {
        self.section("Name");
        let e = gtk::Entry::builder().text(&w.name).css_classes(["field"]).max_length(60).build();
        e.update_property(&[gtk::accessible::Property::Label("Name")]);
        let (ws, was) = (w.id.clone(), w.name.clone());
        let done = Rc::new(self.with(move |me, name: String| {
            let name = name.trim().to_owned();
            if !name.is_empty() && name != was {
                me.op(Op::Rename { ws: ws.clone(), name });
            }
        }));
        let d = done.clone();
        let window = self.window.clone();
        let page = self.page.clone();
        e.connect_activate(move |e| {
            d(e.text().into());
            wad_gtk::phone::put_keyboard_away(&window, &page);
        });
        let f = gtk::EventControllerFocus::new();
        let it = e.downgrade();
        f.connect_leave(move |_| {
            if let Some(e) = it.upgrade() {
                done(e.text().into());
            }
        });
        e.add_controller(f);
        self.name.replace(Some(e.clone()));
        self.body.append(&e);

        self.section("Background");
        let g = gtk::Grid::builder().column_homogeneous(true).row_spacing(10).column_spacing(10).build();
        for (i, p) in (0..).zip(&PICTURES) {
            let to = p.wallpaper();
            let pic = Picture::new(&to, 14.0);
            pic.set_size_request(-1, 96);
            let on = if to == w.look.wallpaper { "pic on" } else { "pic" };
            let ws = w.id.clone();
            let b = plain(
                &pic,
                p.name,
                on,
                self.act(move |me| me.op(Op::SetWallpaper { ws: ws.clone(), wallpaper: to.clone() })),
            );
            g.attach(&b, i % 4, i / 4, 1, 1);
        }
        self.body.append(&g);

        self.section("Tag");
        let mut tags = vec![];
        for t in &self.state.borrow().library.tags {
            let on = w.tag.as_ref() == Some(&t.id);
            let (ws, tag) = (w.id.clone(), (!on).then(|| t.id.clone()));
            let f = self.act(move |me| me.op(Op::SetTag { ws: ws.clone(), tag: tag.clone() }));
            tags.push(chip(&t.name, None, if on { "on" } else { "" }, f));
        }
        let ws = w.id.clone();
        let new = self.act(move |me| {
            let ws = ws.clone();
            me.ask("New tag", "Add", move |me, name| me.op(Op::CreateTag { name, ws: Some(ws.clone()) }));
        });
        tags.push(chip("New tag", Some("plus"), "dash", new));
        self.chips(tags);

        self.section("The phone\u{2019}s folders it can open");
        let mut all = vec![];
        for p in w.look.projects.iter().filter(|p| matches!(p.kind, ProjectKind::Mount { .. })) {
            let (ws, project) = (w.id.clone(), p.id.clone());
            let f = self.act(move |me| me.op(Op::RemoveProject { ws: ws.clone(), project: project.clone() }));
            let c = chip(&p.as_name, Some("x"), "", f);
            c.set_tooltip_text(Some("Take it out"));
            all.push(c);
        }
        all.push(chip("Add a folder", Some("plus"), "dash", self.act(Self::pick_folder)));
        self.chips(all);

        self.section("Opens");
        let focus = matches!(w.opens, Opens::Focus { .. });
        let how = |name: &str, on: bool, opens: Opens| {
            let ws = w.id.clone();
            let f = self.act(move |me| me.op(Op::SetOpens { ws: ws.clone(), opens }));
            chip(name, None, if on { "on" } else { "" }, f)
        };
        let minutes = if let Opens::Focus { minutes } = w.opens { minutes } else { FOCUS };
        self.chips(vec![
            how("As usual", !focus, Opens::Screen),
            how(&format!("In focus, {minutes} min"), focus, Opens::Focus { minutes }),
        ]);
    }

    fn pick_folder(self: &Rc<Self>) {
        let Some(w) = self.here() else { return };
        let has = |n: &str| w.look.projects.iter().any(|p| p.as_name == n);
        let lines: Vec<_> = state::folders(&self.home)
            .into_iter()
            .filter(|n| !has(n))
            .map(|name| {
                let (ws, machine, n) = (w.id.clone(), w.machine.clone(), name.clone());
                let f = self.act(move |me| {
                    me.close_sheet();
                    let file =
                        FileRef { machine: machine.clone(), path: format!("~/{n}"), name: n.clone(), folder: true };
                    me.op(Op::KeepFiles { ws: ws.clone(), files: vec![file], wallpaper: None });
                });
                item(Some(icon("folder")), &name, "", End::Nothing, false, f)
            })
            .collect();
        if lines.is_empty() {
            return self.say("There are no more folders on the phone", None);
        }
        self.choose("Which folder?", lines);
    }
}

fn building(p: f64) -> String {
    format!("Building, {:.0}%", p.clamp(0.0, 1.0) * 100.0)
}
