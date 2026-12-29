//! What's this person's own: the wallpaper, the screen, the sound, the lock
//! screen and its PIN.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use wad_desk::settings::{Settings, minute_options, minutes_label};
use wad_gtk::picture::Picture;
use wad_model::wallpapers::PICTURES;
use wad_pages::parts::{End, button, col, icon, item, label, plain, slider};

use crate::radio::show_it;
use crate::ui::Ui;
use crate::words;

impl Ui {
    /// Changes this person's settings file; the shell reads it as it needs it.
    fn save(self: &Rc<Self>, f: impl FnOnce(&mut Settings)) {
        if let Err(e) = Settings::update(f) {
            self.f.say(&e, None);
        }
        self.f.redraw();
    }

    pub fn draw_wallpaper(self: &Rc<Self>) {
        let now = self.shell.wallpaper();
        let g = gtk::Grid::builder().column_homogeneous(true).row_spacing(12).column_spacing(12).build();
        g.set_margin_top(6);
        g.set_margin_start(4);
        g.set_margin_end(4);
        for (i, p) in (0..).zip(&PICTURES) {
            let pic = Picture::new(&p.wallpaper(), 16.0);
            pic.set_size_request(-1, 176);
            let f = self.act(move |me| {
                me.shell.set("wallpaper", p.id, me.bad());
                me.f.redraw();
            });
            g.attach(&plain(&pic, p.name, if now == p.id { "pic on" } else { "pic" }, f), i % 3, i / 3, 1, 1);
        }
        self.f.body.append(&g);
    }

    /// The light or the sound.
    fn level(self: &Rc<Self>, what: &'static str, pic: &'static str, name: &str) {
        if let Some(v) = self.shell.level(what) {
            let bad = self.with(|me, e: String| me.f.say(&e, None));
            let (shell, bad) = (self.shell.clone(), Rc::new(bad));
            let s = slider(pic, name, v, move |v| {
                let bad = bad.clone();
                shell.set(what, v, move |e| bad(e));
            });
            self.section(name);
            self.f.body.append(&s);
        }
    }

    pub fn draw_display(self: &Rc<Self>) {
        let s = Settings::load();
        self.level("light", "sun", "Brightness");
        self.section("Screen");
        let under = match s.power.blank_min {
            0 => "Never".to_owned(),
            n => format!("After {}", minutes_label(n)),
        };
        let now = s.power.blank_min;
        let f = self.act(move |me| {
            let all = minute_options(&[1, 2, 5, 10, 30]).into_iter().map(|(name, n)| {
                let f = me.act(move |me| {
                    me.f.close_sheet();
                    me.save(|s| s.power.blank_min = n);
                });
                item(None, &name, "", End::Check, n == now, f)
            });
            me.f.choose("Turn the screen off after", all.collect());
        });
        self.lines(vec![item(Some(icon("moon")), "Turns off by itself", &under, End::More, false, f).upcast()]);
        if self.shell.on("saver") {
            self.note("Battery saver is on: it turns off after 30 seconds.");
        }
    }

    pub fn draw_sound(self: &Rc<Self>) {
        if self.shell.level("sound").is_none() {
            return self
                .nothing("volume-2", "There\u{2019}s nothing to hear with yet: no speaker or headphones were found.");
        }
        self.level("sound", "volume-2", "Volume");
        let quiet = self.shell.on("quiet");
        let f = move |me: &Rc<Self>| me.shell.set("quiet", !quiet, me.bad());
        self.section("Notifications");
        self.lines(vec![self.turn(
            Some("ban"),
            "Do not disturb",
            "They wait in the list, and don\u{2019}t pop up",
            quiet,
            f,
        )]);
    }

    // ------------------------------------------------------------ the lock screen

    pub fn draw_lock(self: &Rc<Self>) {
        let s = Settings::load();
        let (auto, notes) = (s.lock.auto_lock_min > 0, s.lock.notifications);
        self.lines(vec![
            item(Some(icon("key-round")), "Change your PIN", "", End::More, false, self.act(Self::pin)).upcast(),
        ]);
        self.lines(vec![
            self.turn(Some("lock"), "Lock with the screen", "When it turns off by itself", auto, move |me| {
                me.save(|s| s.lock.auto_lock_min = if auto { 0 } else { 5 })
            }),
            self.turn(Some("bell"), "Notifications", "Show what they say while it\u{2019}s locked", notes, move |me| {
                me.save(|s| s.lock.notifications = !notes);
            }),
        ]);
    }

    fn pin(self: &Rc<Self>) {
        let b = col(10, "");
        let field = |name: &str| {
            let e = gtk::Entry::builder().css_classes(["field"]).visibility(false).placeholder_text(name).build();
            e.set_input_purpose(gtk::InputPurpose::Pin);
            e.update_property(&[gtk::accessible::Property::Label(name)]);
            b.append(&e);
            e
        };
        let (now, new, again) = (field("Your PIN now"), field("The new one"), field("The new one again"));
        let wrong = label("", "wrong");
        wrong.set_wrap(true);
        wrong.set_lines(3);
        wrong.set_visible(false);
        b.append(&wrong);
        b.append(&show_it(&[&now, &new, &again]));
        let (a, c, d) = (now.clone(), new.clone(), again.clone());
        let me = Rc::downgrade(self);
        let go = button("Change", "go", || {});
        go.connect_clicked(move |go| {
            let (now, new, again) = (a.text().to_string(), c.text().to_string(), d.text().to_string());
            let say = {
                let wrong = wrong.clone();
                move |t: &str| {
                    wrong.set_label(t);
                    wrong.set_visible(true);
                }
            };
            if let Some(p) = words::pin(&now, &new, &again) {
                return say(&p);
            }
            say("Changing it");
            go.set_sensitive(false);
            let (me, go) = (me.clone(), go.clone());
            glib::spawn_future_local(async move {
                let login = glib::user_name().to_string_lossy().into_owned();
                let done = gio::spawn_blocking(move || wad_desk::pam::change("wados-lock", &login, &now, &new)).await;
                go.set_sensitive(true);
                match done {
                    Ok(Ok(())) => {
                        if let Some(me) = me.upgrade() {
                            // The lock screen learns the new one's length as it's used.
                            me.shell.set("pin", true, me.bad());
                            me.f.close_sheet();
                            me.f.say("Your PIN is changed", None);
                        }
                    }
                    Ok(Err(e)) => say(&words::refused(&e)),
                    Err(_) => say("It wasn\u{2019}t changed"),
                }
            });
        });
        for (e, next) in [(&now, &new), (&new, &again)] {
            let next = next.clone();
            e.connect_activate(move |_| {
                next.grab_focus();
            });
        }
        let g = go.clone();
        again.connect_activate(move |_| g.emit_clicked());
        b.append(&go);
        self.f.show_sheet("Change your PIN", &b);
        now.grab_focus();
    }
}
