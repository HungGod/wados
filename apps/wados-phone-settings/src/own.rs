//! What's this person's own: the wallpaper, the screen, the sound, the lock
//! screen. (Its PIN: `pin.rs`.)

use std::rc::Rc;

use gtk::prelude::*;
use wad_desk::settings::{Settings, minute_options, minutes_label};
use wad_gtk::picture::Picture;
use wad_model::wallpapers::PICTURES;
use wad_pages::parts::{End, icon, item, plain, slider};

use crate::ui::{Page, Ui};

impl Ui {
    /// Changes this person's settings file; the shell reads it as it needs it.
    pub fn save(self: &Rc<Self>, f: impl FnOnce(&mut Settings)) {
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
        self.lines(vec![self.to(Page::Pin, "key-round", "")]);
        self.lines(vec![
            self.turn(Some("lock"), "Lock with the screen", "When it turns off by itself", auto, move |me| {
                me.save(|s| s.lock.auto_lock_min = if auto { 0 } else { 5 })
            }),
            self.turn(Some("bell"), "Notifications", "Show what they say while it\u{2019}s locked", notes, move |me| {
                me.save(|s| s.lock.notifications = !notes);
            }),
        ]);
    }
}
