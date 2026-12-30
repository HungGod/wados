//! A new PIN, a question at a time, on the lock screen's own keys: the one you
//! have, the new one, and that once more.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::glib;
use gtk::prelude::*;
use wad_desk::pam::{self, Refused};
use wad_gtk::Icon;
use wad_pages::parts::{button, clear, col, label, plain, row, words as say};

use crate::ui::{Page, Ui};
use crate::{setup, words};

const SERVICE: &str = "wados-lock";
/// The most dots there are.
const DOTS: usize = 12;
const LONGEST: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Now,
    New,
    Again,
}

pub struct Pin {
    ui: Weak<Ui>,
    pub widget: gtk::Box,
    ask: gtk::Label,
    under: gtk::Label,
    dots: gtk::Box,
    digits: gtk::Grid,
    side: gtk::Stack,
    step: Cell<Step>,
    typed: RefCell<String>,
    /// The PIN there is, once it was right, and the new one.
    now: RefCell<String>,
    new: RefCell<String>,
    busy: Cell<bool>,
}

fn check(typed: &str) -> bool {
    // For a test, in a build that isn't for a phone.
    #[cfg(debug_assertions)]
    if let Ok(pin) = std::env::var("WADOS_TEST_PIN") {
        return typed == pin;
    }
    let who = glib::user_name().to_string_lossy().into_owned();
    pam::check(SERVICE, &who, typed).map_err(|e| tracing::info!("not this person's PIN: {e}")).is_ok()
}

fn change(now: &str, new: &str) -> Result<(), Refused> {
    #[cfg(debug_assertions)]
    if std::env::var_os("WADOS_TEST_PIN").is_some() {
        return Ok(());
    }
    pam::change(SERVICE, &glib::user_name().to_string_lossy(), now, new)
}

impl Pin {
    pub fn new(ui: &Weak<Ui>) -> Rc<Self> {
        Rc::new_cyclic(|me: &Weak<Self>| {
            let widget = col(0, "");
            widget.set_vexpand(true);
            let (ask, under) = (label("", "title"), say(""));
            under.set_xalign(0.5);
            under.set_justify(gtk::Justification::Center);
            // Two lines' room, so nothing under it moves.
            under.set_size_request(-1, 46);
            under.set_valign(gtk::Align::Start);
            under.set_yalign(0.0);
            under.set_margin_top(6);
            ask.set_xalign(0.5);
            ask.set_margin_top(18);
            let dots = row(16, "");
            dots.set_halign(gtk::Align::Center);
            dots.set_margin_top(14);
            dots.set_margin_bottom(34);
            for _ in 0..DOTS {
                dots.append(&row(0, "pd"));
            }
            let digits = gtk::Grid::builder()
                .column_homogeneous(true)
                .row_spacing(12)
                .column_spacing(20)
                .halign(gtk::Align::Center)
                .build();
            // It's typed as the finger comes down, as on the lock screen.
            let key = |face: &gtk::Widget, name: &str, class: &str, f: fn(&Rc<Self>, char)| {
                let c = gtk::CenterBox::builder().center_widget(face).css_classes(["pinkey"]).build();
                class.split_whitespace().for_each(|k| c.add_css_class(k));
                let b = plain(&c, name, "round", || {});
                let g = gtk::GestureClick::builder().propagation_phase(gtk::PropagationPhase::Capture).build();
                let (me, d) = (me.clone(), name.chars().next().unwrap_or('0'));
                g.connect_pressed(move |_, _, _, _| {
                    if let Some(me) = me.upgrade().filter(|me| !me.busy.get()) {
                        f(&me, d);
                    }
                });
                b.add_controller(g);
                b
            };
            for d in 1..=10i32 {
                let c = (d % 10).to_string();
                let (x, y) = if d == 10 { (1, 3) } else { ((d - 1) % 3, (d - 1) / 3) };
                digits.attach(&key(label(&c, "").upcast_ref(), &c, "", Self::digit), x, y, 1, 1);
            }
            // Beside 0: the letters of a password, or a tick once it may be all.
            let side = gtk::Stack::new();
            side.add_named(&row(0, ""), Some("nothing"));
            side.add_named(&label("ABC", ""), Some("letters"));
            side.add_named(&Icon::new("check", 26), Some("done"));
            digits.attach(&key(side.upcast_ref(), "Letters, or done", "side", |me, _| me.pressed()), 0, 3, 1, 1);
            let del = Icon::new("delete", 24);
            let rub = |me: &Rc<Self>, _| {
                me.typed.borrow_mut().pop();
                me.draw();
            };
            digits.attach(&key(del.upcast_ref(), "Delete", "side", rub), 2, 3, 1, 1);
            for w in [ask.upcast_ref::<gtk::Widget>(), under.upcast_ref(), dots.upcast_ref(), digits.upcast_ref()] {
                widget.append(w);
            }
            Self {
                ui: ui.clone(),
                widget,
                ask,
                under,
                dots,
                digits,
                side,
                step: Cell::new(Step::Now),
                typed: RefCell::default(),
                now: RefCell::default(),
                new: RefCell::default(),
                busy: Cell::new(false),
            }
        })
    }

    /// From its first question, and with nothing kept of what was typed.
    pub fn start(&self) {
        self.now.borrow_mut().clear();
        self.new.borrow_mut().clear();
        // A new phone's lock has a key of its own until there's a PIN.
        match self.ui.upgrade().filter(|ui| ui.setup.get()).and_then(|_| setup::key()) {
            Some(key) => {
                self.now.replace(key);
                self.choose("");
            }
            None => self.to(Step::Now, ""),
        }
    }

    /// The question before, if there is one to go back to.
    pub fn back(&self) -> bool {
        let again = self.step.get() == Step::Again && !self.busy.get();
        if again {
            self.choose("");
        }
        again
    }

    fn choose(&self, why: &str) {
        let most = format!("{} digits or more", words::PIN_LEN);
        self.to(Step::New, if why.is_empty() { &most } else { why });
    }

    fn to(&self, s: Step, under: &str) {
        self.step.set(s);
        self.typed.borrow_mut().clear();
        let first = self.ui.upgrade().is_some_and(|ui| ui.setup.get());
        self.ask.set_label(match s {
            Step::Now => "Enter your PIN",
            Step::New if first => "Choose a PIN",
            Step::Again if first => "Enter it again",
            Step::New => "Choose a new PIN",
            Step::Again => "Enter the new PIN again",
        });
        self.under.set_label(under);
        self.draw();
    }

    /// How many digits this one has; none: it isn't known.
    fn length(&self) -> Option<usize> {
        match self.step.get() {
            Step::Now => self.ui.upgrade().and_then(|ui| ui.shell.pin()),
            Step::New => None,
            Step::Again => Some(self.new.borrow().len()),
        }
    }

    fn draw(&self) {
        let (typed, all) = (self.typed.borrow().len(), self.length());
        let least = if self.step.get() == Step::New { words::PIN_LEN } else { 1 };
        let shown = all.unwrap_or(0).max(typed).max(if least > 1 { least } else { 0 }).min(DOTS);
        let mut d = self.dots.first_child();
        let mut i = 0;
        while let Some(w) = d {
            w.set_visible(i < shown);
            if i < typed {
                w.add_css_class("on")
            } else {
                w.remove_css_class("on")
            }
            (d, i) = (w.next_sibling(), i + 1);
        }
        self.side.set_visible_child_name(match self.step.get() {
            Step::Now if typed == 0 => "letters",
            _ if all.is_none() && typed >= least => "done",
            _ => "nothing",
        });
    }

    fn digit(self: &Rc<Self>, c: char) {
        if self.typed.borrow().len() >= LONGEST {
            return;
        }
        self.typed.borrow_mut().push(c);
        self.draw();
        if self.length() == Some(self.typed.borrow().len()) {
            self.entered();
        }
    }

    fn pressed(self: &Rc<Self>) {
        match self.side.visible_child_name().as_deref() {
            Some("letters") => self.ask_password(),
            Some("done") => self.entered(),
            _ => {}
        }
    }

    fn entered(self: &Rc<Self>) {
        let typed = self.typed.borrow().clone();
        match self.step.get() {
            Step::Now => self.is_it(typed),
            Step::New if typed == *self.now.borrow() => self.choose("That\u{2019}s the PIN you have. Choose another"),
            Step::New => {
                self.new.replace(typed);
                self.to(Step::Again, "");
            }
            Step::Again if typed != *self.new.borrow() => {
                self.choose("Those two weren\u{2019}t the same. Choose it again");
            }
            Step::Again => self.make(),
        }
    }

    /// A lock that's a password has letters: those are typed.
    fn ask_password(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let b = col(12, "");
        let e = gtk::Entry::builder().css_classes(["field"]).visibility(false).placeholder_text("Password").build();
        e.set_input_purpose(gtk::InputPurpose::Password);
        b.append(&e);
        let (me, field) = (Rc::downgrade(self), e.clone());
        let go = button("Next", "go", move || {
            let typed = field.text().to_string();
            if let Some(me) = me.upgrade().filter(|_| !typed.is_empty()) {
                if let Some(ui) = me.ui.upgrade() {
                    ui.f.close_sheet();
                }
                me.is_it(typed);
            }
        });
        let g = go.clone();
        e.connect_activate(move |_| g.emit_clicked());
        b.append(&go);
        ui.f.show_sheet("Your password", &b);
        e.grab_focus();
    }

    /// Off the page's own thread: PAM takes its time.
    fn aside<T: Send + 'static>(
        self: &Rc<Self>,
        work: impl FnOnce() -> T + Send + 'static,
        then: impl FnOnce(&Rc<Self>, Option<T>) + 'static,
    ) {
        self.busy.set(true);
        self.digits.set_sensitive(false);
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let r = gio::spawn_blocking(work).await.ok();
            if let Some(me) = me.upgrade() {
                me.busy.set(false);
                me.digits.set_sensitive(true);
                then(&me, r);
            }
        });
    }

    fn is_it(self: &Rc<Self>, typed: String) {
        self.under.set_label("Checking");
        let t = typed.clone();
        self.aside(
            move || check(&t),
            move |me, ok| {
                if ok == Some(true) {
                    me.now.replace(typed);
                    me.choose("");
                } else {
                    me.to(Step::Now, "That isn\u{2019}t it. Try again");
                }
            },
        );
    }

    fn make(self: &Rc<Self>) {
        self.under.set_label("Changing it");
        let (now, new) = (self.now.borrow().clone(), self.new.borrow().clone());
        let digits = u8::try_from(new.len()).unwrap_or(0);
        self.aside(
            move || change(&now, &new),
            move |me, r| match r {
                Some(Ok(())) => {
                    let Some(ui) = me.ui.upgrade() else { return };
                    // The lock screen shows as many dots from now on.
                    ui.shell.set("pin", digits, ui.bad());
                    if ui.setup.get() {
                        return ui.finish();
                    }
                    me.start();
                    if ui.at() == Page::Pin {
                        ui.go_up();
                    }
                    ui.f.say("Your PIN is changed", None);
                }
                Some(Err(Refused::Wrong)) => me.to(Step::Now, &words::refused(&Refused::Wrong)),
                Some(Err(e)) => me.choose(&words::refused(&e)),
                None => me.choose("It wasn\u{2019}t changed"),
            },
        );
    }
}

impl Ui {
    pub fn draw_pin(self: &Rc<Self>) {
        let p = self.pin.get_or_init(|| Pin::new(&Rc::downgrade(self)));
        if p.widget.parent().is_some() {
            p.widget.unparent();
        }
        clear(&self.f.body);
        p.draw();
        self.f.body.append(&p.widget);
    }
}
