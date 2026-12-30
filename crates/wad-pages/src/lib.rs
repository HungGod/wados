//! A program of the phone's own (the Builder, Settings): one window, in it a
//! page that scrolls under its head, a sheet that comes up over it, and a few
//! words at the bottom. Its back is the phone's.

pub mod link;
pub mod parts;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};

use parts::{clear, col, label, plain, row};

const CSS: &str = include_str!("pages.css");

type Act = Box<dyn FnOnce()>;

pub struct Frame {
    pub window: gtk::ApplicationWindow,
    /// Over what scrolls, and under it.
    pub head: gtk::Box,
    pub foot: gtk::Box,
    pub scroll: gtk::ScrolledWindow,
    pub body: gtk::Box,
    scrim: gtk::Box,
    sheet: gtk::Box,
    /// What the sheet that's up does if it's put away unanswered.
    shut: RefCell<Option<Act>>,
    toast: gtk::Revealer,
    going: RefCell<Option<glib::SourceId>>,
    touched: Cell<bool>,
    /// Waiting to be drawn again.
    due: Cell<bool>,
    /// When the page last scrolled (µs).
    scrolled: Cell<i64>,
    draw: RefCell<Option<Rc<dyn Fn()>>>,
    back: RefCell<Option<Rc<dyn Fn()>>>,
    me: Weak<Frame>,
}

impl Frame {
    pub fn new(app: &gtk::Application, title: &str) -> Rc<Self> {
        if let Some(d) = gdk::Display::default() {
            wad_gtk::theme::install(&d);
            wad_gtk::theme::add_css(&d, CSS);
        }
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title(title)
            .default_width(400)
            .default_height(800)
            .css_classes(["pages"])
            .decorated(!wad_gtk::phone::is())
            .build();
        let (page, head, foot, body) = (col(0, ""), col(0, ""), col(0, ""), col(0, ""));
        body.set_margin_start(14);
        body.set_margin_end(14);
        body.set_margin_bottom(20);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::External)
            .vexpand(true)
            .child(&body)
            .build();
        page.append(&head);
        page.append(&scroll);
        page.append(&foot);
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
        let f = Rc::new_cyclic(|me| Self {
            window,
            head,
            foot,
            scroll,
            body,
            scrim,
            sheet,
            shut: RefCell::default(),
            toast,
            going: RefCell::default(),
            touched: Cell::new(false),
            due: Cell::new(false),
            scrolled: Cell::new(0),
            draw: RefCell::default(),
            back: RefCell::default(),
            me: me.clone(),
        });
        let g = gtk::GestureClick::new();
        let me = f.me.clone();
        g.connect_released(move |_, _, _, _| {
            if let Some(me) = me.upgrade() {
                me.close_sheet();
            }
        });
        f.scrim.add_controller(g);
        f.keys();
        f.fingers();
        f.scrolling();
        f
    }

    /// The phone's back, as every program of its has it: Alt+Left (and Escape).
    fn keys(&self) {
        let k = gtk::EventControllerKey::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let me = self.me.clone();
        k.connect_key_pressed(move |_, key, _, mods| {
            let back = key == gdk::Key::Escape || (key == gdk::Key::Left && mods.contains(gdk::ModifierType::ALT_MASK));
            match me.upgrade().filter(|_| back) {
                Some(me) => {
                    me.go_back();
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        self.window.add_controller(k);
    }

    /// Whether a finger is down: what it's on isn't drawn anew under it.
    fn fingers(&self) {
        let e = gtk::EventControllerLegacy::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
        let me = self.me.clone();
        e.connect_event(move |_, e| {
            use gdk::EventType::{ButtonPress, ButtonRelease, TouchBegin, TouchCancel, TouchEnd};
            if let Some(me) = me.upgrade() {
                match e.event_type() {
                    ButtonPress | TouchBegin => me.touched.set(true),
                    ButtonRelease | TouchEnd | TouchCancel => {
                        me.touched.set(false);
                        if me.due.take() {
                            me.redraw();
                        }
                    }
                    _ => {}
                }
            }
            glib::Propagation::Proceed
        });
        self.window.add_controller(e);
    }

    /// The page moves for a finger, and for a field that's typed in: not for
    /// whatever else gets the focus (a line that's tapped, or the first one
    /// once the page is drawn again).
    fn scrolling(&self) {
        let adj = self.scroll.vadjustment();
        let me = self.me.clone();
        adj.connect_value_changed(move |_| {
            if let Some(me) = me.upgrade() {
                me.scrolled.set(glib::monotonic_time());
            }
        });
        let Some(v) = self.scroll.child().and_downcast::<gtk::Viewport>() else { return };
        v.set_scroll_to_focus(false);
        let me = self.me.clone();
        let to_field = move || {
            let Some(me) = me.upgrade() else { return };
            let Some(t) = GtkWindowExt::focus(&me.window).filter(|w| w.is::<gtk::Text>() || w.is::<gtk::TextView>())
            else {
                return;
            };
            if let Some(v) = me.scroll.child().and_downcast::<gtk::Viewport>().filter(|v| t.is_ancestor(v)) {
                v.scroll_to(&t, None);
            }
        };
        let f = to_field.clone();
        self.window.connect_focus_widget_notify(move |_| f());
        // The keyboard came: there's less room.
        adj.connect_page_size_notify(move |_| {
            let f = to_field.clone();
            glib::idle_add_local_once(f);
        });
    }

    /// What draws the page, and what the phone's back does when no sheet is up.
    pub fn run(&self, draw: impl Fn() + 'static, back: impl Fn() + 'static) {
        self.draw.replace(Some(Rc::new(draw)));
        self.back.replace(Some(Rc::new(back)));
    }

    /// Draws the page again: once for all that asked, and with no finger on it.
    pub fn redraw(&self) {
        if self.due.replace(true) || self.touched.get() {
            return;
        }
        let me = self.me.clone();
        // After what a tap that just ended does, before the next frame.
        glib::idle_add_local_full(glib::Priority::DEFAULT, move || {
            let Some(me) = me.upgrade().filter(|me| !me.touched.get()) else { return glib::ControlFlow::Break };
            if glib::monotonic_time() - me.scrolled.get() < 200_000 {
                // It's still rolling: what's under it stays till it rests.
                let again = me.me.clone();
                glib::timeout_add_local_once(Duration::from_millis(120), move || {
                    if let Some(me) = again.upgrade().filter(|me| me.due.take()) {
                        me.redraw();
                    }
                });
            } else if me.due.take() {
                let draw = me.draw.borrow().clone();
                draw.inspect(|d| d());
            }
            glib::ControlFlow::Break
        });
    }

    /// How far down the page is.
    pub fn place(&self) -> f64 {
        self.scroll.vadjustment().value()
    }

    /// An empty page, where it was scrolled to, or `at` another place of it.
    pub fn fresh(&self, at: Option<f64>) {
        let to = at.unwrap_or_else(|| self.place());
        // What had the keys goes with the page, and nothing's outlined in its place.
        gtk::prelude::GtkWindowExt::set_focus(&self.window, gtk::Widget::NONE);
        self.window.set_focus_visible(false);
        clear(&self.head);
        clear(&self.body);
        clear(&self.foot);
        // As long as it has to be for that: how long it really is comes with its layout.
        let adj = self.scroll.vadjustment();
        adj.set_upper(adj.upper().max(to + adj.page_size()));
        adj.set_value(to);
        self.scrolled.set(0);
    }

    pub fn go_back(&self) {
        if self.sheet.is_visible() {
            return self.close_sheet();
        }
        let back = self.back.borrow().clone();
        back.inspect(|b| b());
        // (The key that went back would have it outlined.)
        self.window.set_focus_visible(false);
    }

    pub fn keyboard_away(&self) {
        wad_gtk::phone::put_keyboard_away(&self.window, &self.scroll);
    }

    // ------------------------------------------------------------ what comes over the page

    pub fn sheet_up(&self) -> bool {
        self.sheet.is_visible()
    }

    pub fn close_sheet(&self) {
        if self.sheet.is_visible() {
            self.keyboard_away();
        }
        self.sheet.set_visible(false);
        self.scrim.set_visible(false);
        let shut = self.shut.take();
        if let Some(f) = shut {
            f();
        }
    }

    pub fn show_sheet(&self, title: &str, body: &impl IsA<gtk::Widget>) {
        // The one that's up is put away.
        if let Some(f) = self.shut.take() {
            f();
        }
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

    /// What the sheet that's up does if it's put away unanswered.
    pub fn when_shut(&self, f: impl FnOnce() + 'static) {
        self.shut.replace(Some(Box::new(f)));
    }

    /// It's answered: there's nothing more to do when it goes.
    pub fn answered(&self) {
        self.shut.take();
        self.close_sheet();
    }

    /// One of several: each an icon, a name, a few words and what it does.
    pub fn choose(&self, title: &str, all: Vec<gtk::Button>) {
        let b = col(0, "");
        all.iter().for_each(|i| b.append(i));
        self.show_sheet(title, &b);
    }

    /// A few words at the bottom for a moment, with a way to undo what they say.
    pub fn say(&self, text: &str, undo: Option<Box<dyn Fn()>>) {
        let b = row(10, "toast");
        let l = label(text, "");
        l.set_wrap(true);
        l.set_lines(3);
        l.set_hexpand(true);
        l.set_margin_top(8);
        l.set_margin_bottom(8);
        b.append(&l);
        self.toast.set_can_target(undo.is_some());
        if let Some(f) = undo {
            let t = self.toast.clone();
            let u = plain(&label("Undo", ""), "Undo", "", move || {
                t.set_reveal_child(false);
                f();
            });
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
}
