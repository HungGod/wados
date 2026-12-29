//! The wadspaces that are open, the disk, updates, and what this phone is.

use std::fs::read_to_string;
use std::rc::Rc;

use gtk::prelude::*;
use wad_pages::parts::{End, button, col, icon, item, label, tile, words as say};

use crate::ui::Ui;
use crate::words::{self, Phase};

impl Ui {
    pub fn draw_wadspaces(self: &Rc<Self>) {
        let s = self.state.borrow();
        let open = self.shell.open();
        let line = |w: &wad_model::Wadspace, under: &str, end, what: &'static str| -> gtk::Widget {
            let id = w.id.clone();
            let f = self.act(move |me| me.shell.call(what, Some((id.as_str(),).to_variant()), me.bad()));
            item(Some(tile(w, 44)), &w.name, under, end, false, f).upcast()
        };
        self.section("Open now");
        let all = s.live();
        let now: Vec<_> =
            all.iter().filter(|w| open.contains(&w.id)).map(|w| line(w, "", End::Nothing, "About")).collect();
        if now.is_empty() {
            self.note("None are open");
        } else {
            self.lines(now);
        }
        self.section("All of them");
        if all.is_empty() {
            self.note("There are none yet: hold a finger on Home to make one.");
        } else {
            self.lines(all.iter().map(|w| line(w, "", End::More, "Edit")).collect());
        }
    }

    // ------------------------------------------------------------ the disk

    pub fn draw_storage(self: &Rc<Self>) {
        let s = self.state.borrow();
        let Some(d) = &s.storage else {
            return self
                .nothing("hard-drive", if self.is_busy("storage") { "Adding it up" } else { "Nothing to show" });
        };
        let b = col(10, "box lone");
        b.append(&label(&format!("{} free", words::size(d.free)), "title"));
        let part = if d.total > 0 { d.used() as f64 / d.total as f64 } else { 0.0 };
        b.append(&gtk::ProgressBar::builder().fraction(part).css_classes(["bar"]).build());
        let all = format!(
            "{} of {} used: wadspaces {}, what they\u{2019}re built on {}, the system and your files {}",
            words::size(d.used()),
            words::size(d.total),
            words::size(d.wadspaces),
            words::size(d.bases),
            words::size(d.other),
        );
        b.append(&say(&all));
        self.f.body.append(&b);
        let going = self.is_busy("clean");
        let under = if going { "Asking" } else { "Images and caches that nothing uses" };
        self.lines(vec![
            item(Some(icon("sparkles")), "Free up space", under, End::More, false, self.act(Self::clean)).upcast(),
        ]);
        let rows: Vec<gtk::Widget> = d
            .per_wadspace
            .iter()
            .filter_map(|x| {
                let w = s.library.wadspaces.iter().find(|w| w.id == x.id)?;
                let id = w.id.clone();
                let f = self.act(move |me| me.shell.call("About", Some((id.as_str(),).to_variant()), me.bad()));
                let under = format!("{}. {}", words::size(x.bytes), words::built(x.built));
                Some(item(Some(tile(w, 44)), &w.name, &under, End::Nothing, false, f).upcast())
            })
            .collect();
        if !rows.is_empty() {
            self.section("Wadspaces");
            self.lines(rows);
        }
    }

    fn clean(self: &Rc<Self>) {
        let b = col(12, "");
        b.append(&say("Your wadspaces and files stay. The next build of a wadspace may take longer."));
        b.append(&button(
            "Free it up",
            "go",
            self.act(|me| {
                me.f.close_sheet();
                me.ask(
                    "clean",
                    |w| async move { w.storage_cleanup().await },
                    |me, r| me.f.say(&r.map_or_else(|e| e.message, |_| "Freeing up space".into()), None),
                );
            }),
        ));
        self.f.show_sheet("Free up space?", &b);
    }

    // ------------------------------------------------------------ updates

    fn check(self: &Rc<Self>) {
        self.ask("update", |w| async move { w.update_check().await }, |me, r| me.keep(r, |s, j| s.job = Some(j.job)));
    }

    pub fn draw_updates(self: &Rc<Self>) {
        let s = self.state.borrow();
        let (Some(u), Some(phase)) = (&s.updates, s.phase()) else {
            return self.nothing("download", "Waiting for WadOS");
        };
        let b = col(10, "box lone");
        let title = |t: &str| {
            let l = label(t, "title");
            l.set_wrap(true);
            l.set_lines(3);
            b.append(&l);
        };
        let act = |name: &str, class: &str, f: fn(&Rc<Self>)| {
            let x = button(name, class, self.act(f));
            x.set_sensitive(!self.is_busy("update"));
            x.set_margin_top(4);
            b.append(&x);
        };
        match &phase {
            Phase::Fixed => {
                title("This WadOS doesn\u{2019}t update itself");
                b.append(&say("It was started from the phone\u{2019}s memory. One that\u{2019}s installed does."));
            }
            Phase::Current => {
                title("WadOS is up to date");
                b.append(&say(&u.booted.version));
                act("Look for an update", "", Self::check);
            }
            Phase::Offline => {
                title("There\u{2019}s no connection");
                b.append(&say("Updates come over Wi-Fi."));
                act("Try again", "", Self::check);
            }
            Phase::Failed(e) => {
                title("That didn\u{2019}t work");
                b.append(&say(e));
                act("Try again", "", Self::check);
            }
            Phase::Available(v) => {
                title("There\u{2019}s a newer WadOS");
                b.append(&say(&format!("{}. You can use the phone while it downloads.", v.version)));
                act("Download it", "go", |me| {
                    me.ask(
                        "update",
                        |w| async move { w.update_apply().await },
                        |me, r| me.keep(r, |s, j| s.job = Some(j.job)),
                    );
                });
            }
            Phase::Going(what, p) => {
                title(what);
                b.append(&gtk::ProgressBar::builder().fraction(*p).css_classes(["bar"]).build());
            }
            Phase::Ready { to, back } => {
                title("Restart to finish");
                let what = if *back { "It goes back to" } else { "It starts" };
                b.append(&say(&format!("{what} {}. Open wadspaces are stopped first.", to.version)));
                act("Restart now", "go", |me| me.shell.call("Restart", None, me.bad()));
                act("Stay on this one", "", move |me| {
                    me.ask(
                        "update",
                        |w| async move { w.update_cancel().await },
                        |me, r| {
                            me.keep(r, |s, u| s.updates = Some(u));
                        },
                    );
                });
            }
        }
        self.f.body.append(&b);
        if let (Some(r), false) = (&u.rollback, matches!(phase, Phase::Ready { .. } | Phase::Going(..))) {
            let v = r.version.clone();
            let f = self.act(move |me| {
                let b = col(12, "");
                b.append(&say(&format!("{v} is kept. It starts the next time the phone does, and your things stay.")));
                b.append(&button(
                    "Go back to it",
                    "go",
                    me.act(|me| {
                        me.f.close_sheet();
                        me.ask(
                            "update",
                            |w| async move { w.update_rollback().await },
                            |me, r| {
                                me.keep(r, |s, u| s.updates = Some(u));
                            },
                        );
                    }),
                ));
                me.f.show_sheet("Go back to the one before?", &b);
            });
            self.lines(vec![
                item(Some(icon("rotate-ccw")), "Go back to the one before", &r.version, End::More, false, f).upcast(),
            ]);
        }
    }

    // ------------------------------------------------------------ this phone

    pub fn draw_about(self: &Rc<Self>) {
        let read = |p: &str| read_to_string(p).unwrap_or_default();
        let model = ["/sys/firmware/devicetree/base/model", "/sys/class/dmi/id/product_name"]
            .iter()
            .map(|p| read(p).trim_matches(['\0', '\n', ' ']).to_owned())
            .find(|m| !m.is_empty());
        let os = read("/etc/os-release");
        let s = self.state.borrow();
        let version = s.updates.as_ref().map(|u| u.booted.version.clone()).filter(|v| !v.is_empty());
        let name = words::os_release(&os, "PRETTY_NAME");
        let facts = [
            ("Model", model),
            ("System", name.map(|n| version.map_or(n.clone(), |v| format!("{n}, {v}")))),
            ("Linux", Some(read("/proc/sys/kernel/osrelease").trim().to_owned())),
            ("Memory", words::memory(&read("/proc/meminfo"))),
            ("Storage", s.storage.as_ref().filter(|d| d.total > 0).map(|d| words::sold(d.total))),
        ];
        let rows = facts.into_iter().filter_map(|(k, v)| {
            let v = v.filter(|v| !v.is_empty())?;
            let b = col(0, "fact");
            b.append(&label(k, "sub"));
            let l = label(&v, "strong");
            l.set_wrap(true);
            l.set_lines(2);
            b.append(&l);
            Some(b.upcast())
        });
        self.lines(rows.collect());
    }
}
