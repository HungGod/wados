//! The bell's flyout, Activity: one list of what's going on and what
//! happened. What's building or downloading comes first (its progress, a
//! sign-in it waits for, Cancel), then this session's notices and the jobs
//! that ended, newest first. Everything it says can be selected, and each
//! has a Copy (a failed job's with the end of its log).
//!
//! While it's open a job's progress moves in place: it's drawn again only
//! when what's in it changes, and not while some of its text is selected.

use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};
use wad_gtk::Icon;
use wad_model::{Job, JobStatus};
use wad_proto::{JobInfo, Level};

use super::super::notices::{Notice, ago, level_class, level_icon};
use super::super::shared::{Topic, now};
use super::super::ui::{self, label};
use super::{Tray, bytes, waiting_sign_in};

/// The most of what's over that it lists.
const SHOWN: usize = 16;
/// How much of a failed job's log a Copy takes.
const LOG_LINES: usize = 60;

pub(super) const CSS: &str = r#"
.wb-activity { padding-right: 4px; }
.wb-ev label selection, .wb-job label selection { background-color: var(--accent); color: var(--accent-fg); }
"#;

/// One line of what happened.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Past {
    Notice(Notice),
    Job(JobInfo),
}

/// A running job's parts that move: its bar, and how much has come.
pub(super) struct Moving {
    id: String,
    bar: gtk::ProgressBar,
    bytes: Option<gtk::Label>,
}

fn going(j: &Job) -> bool {
    matches!(j.status, JobStatus::Running | JobStatus::Queued)
}

/// When a job ended, in seconds.
fn ended(j: &Job) -> i64 {
    j.ended_at.unwrap_or(j.started_at) / 1000
}

/// What's going on, newest first.
pub(super) fn current(jobs: &[JobInfo]) -> Vec<JobInfo> {
    let mut l: Vec<JobInfo> = jobs.iter().filter(|j| j.job.visible && going(&j.job)).cloned().collect();
    l.sort_by_key(|j| std::cmp::Reverse(j.job.started_at));
    l
}

/// What happened, newest first: the notices, and the jobs that ended since
/// `cleared` (ms). A failure that's a job and a notice is listed once, as
/// the job.
pub(super) fn past(jobs: &[JobInfo], notices: Vec<Notice>, cleared: i64, n: usize) -> Vec<Past> {
    let over: Vec<&JobInfo> = jobs
        .iter()
        .filter(|j| j.job.visible && !going(&j.job) && j.job.ended_at.unwrap_or(j.job.started_at) > cleared)
        .collect();
    let said = |n: &Notice| {
        over.iter()
            .filter_map(|j| j.job.error.as_deref())
            .filter(|e| !e.is_empty())
            .any(|e| n.title.contains(e) || n.body.as_deref().is_some_and(|b| b.contains(e)))
    };
    let mut l: Vec<(i64, Past)> = notices.into_iter().filter(|n| !said(n)).map(|n| (n.at, Past::Notice(n))).collect();
    l.extend(over.iter().map(|j| (ended(&j.job), Past::Job((*j).clone()))));
    l.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    l.truncate(n);
    l.into_iter().map(|(_, p)| p).collect()
}

/// How many jobs failed since `seen` (ms): news, as an unread notice is.
pub(super) fn failed_since(jobs: &[JobInfo], seen: i64) -> usize {
    jobs.iter()
        .filter(|j| j.job.visible && j.job.status == JobStatus::Error && j.job.ended_at.is_some_and(|t| t > seen))
        .count()
}

/// What the list is made of, but for how far each job is: the same, and
/// only the bars move.
pub(super) fn shape(jobs: &[JobInfo]) -> String {
    let mut s = String::new();
    for j in jobs.iter().filter(|j| j.job.visible) {
        let j = &j.job;
        let at = j.stages.get(j.cursor).map(|s| (s.label.as_str(), s.held));
        s.push_str(&format!(
            "{} {:?} {at:?} {} {}\n",
            j.id,
            j.status,
            j.total_bytes > 0,
            j.params.contains_key("code")
        ));
    }
    s
}

fn come(j: &Job) -> String {
    format!("{} of {}", bytes(j.done_bytes), bytes(j.total_bytes))
}

/// What a Copy of a failed job has: what it was, why, and the end of its log.
pub(super) fn copied(title: &str, error: Option<&str>, log: &[String]) -> String {
    let mut s = title.to_string();
    if let Some(e) = error {
        s.push_str(&format!("\n{e}"));
    }
    if !log.is_empty() {
        let from = log.len().saturating_sub(LOG_LINES);
        s.push_str(&format!("\n\n{}", log[from..].join("\n")));
    }
    s
}

/// Text that can be selected (and wraps anywhere: an error may be one long word).
fn text(s: &str, classes: &[&str]) -> gtk::Label {
    let l = label(s, classes);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    l.set_selectable(true);
    l
}

/// Whether some text in `w` is selected.
pub(super) fn selected(w: &gtk::Widget) -> bool {
    if w.downcast_ref::<gtk::Label>().is_some_and(|l| l.selection_bounds().is_some()) {
        return true;
    }
    let mut c = w.first_child();
    while let Some(x) = c {
        if selected(&x) {
            return true;
        }
        c = x.next_sibling();
    }
    false
}

/// A Copy, that shows it did.
fn copy_button(tip: &str, f: impl Fn(&gdk::Clipboard) + 'static) -> gtk::Button {
    let icon = Icon::new("copy", 14);
    let b = gtk::Button::builder()
        .child(&icon)
        .css_classes(["wb-x"])
        .tooltip_text(tip)
        .halign(gtk::Align::End)
        .valign(gtk::Align::Start)
        .build();
    b.connect_clicked(move |b| {
        f(&b.clipboard());
        icon.set("check");
        let icon = icon.clone();
        glib::timeout_add_seconds_local_once(2, move || icon.set("copy"));
    });
    b
}

/// A row: its icon, its text, and what's at its right (when, and buttons).
fn row(level: Level, icon: &'static str, title: &str, body: Option<&str>, at: i64) -> (gtk::Box, gtk::Box) {
    let ev = gtk::Box::builder().spacing(10).css_classes(["wb-ev", level_class(level)]).build();
    let ic = gtk::Box::builder().css_classes(["wb-eic"]).homogeneous(true).valign(gtk::Align::Start).build();
    ic.append(&Icon::new(icon, 14));
    ev.append(&ic);
    let words = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .build();
    words.append(&text(title, &["wb-ev-title"]));
    if let Some(b) = body {
        words.append(&text(b, &["wb-ev-body"]));
    }
    ev.append(&words);
    let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).halign(gtk::Align::End).build();
    let when = label(&ago(now(), at), &["wb-ev-time"]);
    when.set_xalign(1.0);
    side.append(&when);
    ev.append(&side);
    (ev, side)
}

impl Tray {
    fn all_jobs(&self) -> Vec<JobInfo> {
        self.shared.jobs.borrow().values().cloned().collect()
    }

    /// The bell's dot: notices not read, and jobs that failed since it was last opened.
    pub(super) fn news(&self) -> usize {
        self.shared.notices.borrow().unread() + failed_since(&self.all_jobs(), self.seen.get())
    }

    /// The jobs changed: the bell's ring, and the flyouts showing them.
    pub(super) fn jobs_changed(self: &Rc<Self>) {
        let running = self.shared.running_jobs();
        self.jobs_ring.area.set_visible(!running.is_empty());
        if !running.is_empty() {
            self.jobs_ring.set(running.iter().map(|j| j.job.progress).sum::<f64>() / running.len() as f64);
        }
        if let Some(b) = self.button("activity") {
            b.set_tooltip_text(Some(&match running.len() {
                0 => "Activity: what’s happened, and what’s building or downloading".to_string(),
                n => format!("Activity: {n} running"),
            }));
        }
        self.bell_badge.set_visible(self.news() > 0);
        let jobs = self.all_jobs();
        let shape = shape(&jobs);
        if *self.jobs_shape.borrow() != shape {
            *self.jobs_shape.borrow_mut() = shape;
            self.refill_open("activity");
            self.refill_open("hidden");
            return;
        }
        for m in self.moving.borrow().iter() {
            if let Some(j) = jobs.iter().find(|j| j.job.id == m.id) {
                m.bar.set_fraction(j.job.progress.clamp(0.0, 1.0));
                if let Some(l) = &m.bytes {
                    l.set_label(&come(&j.job));
                }
            }
        }
    }

    pub(super) fn activity_content(self: &Rc<Self>, col: &gtk::Box) {
        let jobs = self.all_jobs();
        let current = current(&jobs);
        let notices = self.shared.notices.borrow().newest(SHOWN);
        let past = past(&jobs, notices, self.cleared.get(), SHOWN);

        let header = gtk::Box::builder().spacing(10).css_classes(["wb-fly-head"]).build();
        let h = gtk::Box::builder().spacing(8).hexpand(true).build();
        h.append(&Icon::new("bell", 16));
        h.append(&label("Activity", &["wb-h3"]));
        header.append(&h);
        // Focusing: how long is left, and what it is (the bar a full-screen
        // wadspace used to have is gone; this and the covers say it now).
        if let Some(f) = self.shell.store.focus() {
            let left = f.until - glib::real_time() / 1000;
            let timer = gtk::Button::builder()
                .label(format!("Focus · {} left", crate::overlays::focus::left_words(left)))
                .css_classes(["wb-ghost"])
                .build();
            let s = self.shell.clone();
            timer.connect_clicked(move |_| s.focus_ui(|f| f.held()));
            header.append(&timer);
        }
        if !past.is_empty() {
            let clear = gtk::Button::builder().label("Clear").css_classes(["wb-ghost"]).build();
            let w = Rc::downgrade(self);
            clear.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    m.cleared.set(glib::real_time() / 1000);
                    m.shared.notices.borrow_mut().clear();
                    m.shared.emit(Topic::Notices);
                    m.refill("activity", true);
                }
            });
            header.append(&clear);
        }
        col.append(&header);
        self.moving.borrow_mut().clear();
        if current.is_empty() && past.is_empty() {
            col.append(&ui::label("Nothing yet.", &["wb-p"]));
            return;
        }
        let list =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).css_classes(["wb-activity"]).build();
        for j in &current {
            list.append(&self.running_row(j));
        }
        for p in past {
            list.append(&match p {
                Past::Notice(n) => self.notice_row(&n),
                Past::Job(j) => self.ended_row(&j),
            });
        }
        // Long errors make it tall: it scrolls, rather than leaving the screen.
        let tall = self.root.native().and_then(|n| n.surface()).and_then(|s| s.display().monitor_at_surface(&s));
        let tall = tall.map_or(900, |m| m.geometry().height());
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height((tall * 7 / 10).max(200))
            .child(&list)
            .build();
        col.append(&scroll);
    }

    /// A job going on: what it's doing, how far it is, Cancel.
    fn running_row(self: &Rc<Self>, j: &JobInfo) -> gtk::Box {
        let job = &j.job;
        let b = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["wb-job"]).build();
        let t = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        t.append(&text(&crate::peers::job_title(&self.shell.store, j), &["wb-job-t"]));
        let queued = job.status == JobStatus::Queued;
        let stage = job.stages.get(job.cursor).map(|s| s.label.clone()).unwrap_or_default();
        t.append(&text(if queued { "Waiting its turn" } else { &stage }, &["wb-small-t"]));
        b.append(&t);
        // Waiting for a sign-in in the browser: a way back to its window.
        if let Some(p) = waiting_sign_in(job) {
            let s = self.shell.clone();
            let w = Rc::downgrade(self);
            let code = job.params.get("code").and_then(|c| c.as_str()).map(String::from);
            let code = code.or_else(|| self.shell.store.sign_in(p).and_then(|s| s.code));
            b.append(&wad_gtk::kit::in_browser(p.name(), code.as_deref(), move || {
                if let Some(m) = w.upgrade() {
                    m.close_all();
                }
                crate::signin::show(&s, p);
            }));
        }
        let bar =
            gtk::ProgressBar::builder().fraction(job.progress.clamp(0.0, 1.0)).css_classes(["wb-progress"]).build();
        bar.set_visible(!queued);
        b.append(&bar);
        let foot = gtk::Box::builder().spacing(8).build();
        let bytes = (job.total_bytes > 0).then(|| label(&come(job), &["wb-small-t"]));
        if let Some(l) = &bytes {
            foot.append(l);
        }
        let cancel = gtk::Button::builder()
            .label("Cancel")
            .css_classes(["wb-ghost"])
            .hexpand(true)
            .halign(gtk::Align::End)
            .build();
        let (s, id) = (self.shell.clone(), job.id.clone());
        cancel.connect_clicked(move |c| {
            c.set_sensitive(false);
            let id = id.clone();
            let sh = s.clone();
            s.link.call(
                move |w| async move { w.cancel_job(&id).await },
                move |r| {
                    if let Err(e) = r {
                        sh.toast(Level::Error, &format!("Couldn't cancel it: {}", e.message), None);
                    }
                },
            );
        });
        foot.append(&cancel);
        b.append(&foot);
        self.moving.borrow_mut().push(Moving { id: job.id.clone(), bar, bytes });
        b
    }

    /// A job that ended: how, and (when it failed) why.
    fn ended_row(self: &Rc<Self>, j: &JobInfo) -> gtk::Box {
        let job = &j.job;
        let title = crate::peers::job_title(&self.shell.store, j);
        let (level, icon, body) = match job.status {
            JobStatus::Error => (
                Level::Error,
                level_icon(Level::Error),
                job.error.clone().unwrap_or_else(|| "It didn't work, and didn't say why".into()),
            ),
            JobStatus::Cancelled => (Level::Info, "x", "Cancelled".to_string()),
            _ => (Level::Ok, level_icon(Level::Ok), "Done".to_string()),
        };
        let (ev, side) = row(level, icon, &title, Some(&body), ended(job));
        let failed = level == Level::Error;
        let (s, id) = (self.shell.clone(), job.id.clone());
        side.append(&copy_button(if failed { "Copy it, with its log" } else { "Copy" }, move |clip| {
            clip.set_text(&copied(&title, Some(&body), &[]));
            if !failed {
                return;
            }
            let (id, clip, title, body) = (id.clone(), clip.clone(), title.clone(), body.clone());
            s.link.call(
                move |w| async move { w.job(&id, 0).await },
                move |r| {
                    if let Ok(l) = r {
                        clip.set_text(&copied(&title, Some(&body), &l.lines));
                    }
                },
            );
        }));
        ev
    }

    fn notice_row(self: &Rc<Self>, n: &Notice) -> gtk::Box {
        let (ev, side) = row(n.level, n.icon(), &n.title, n.body.as_deref(), n.at);
        if let Some(a) = n.action.clone().filter(|a| crate::verbs::known(&a.verb)) {
            let b = gtk::Button::builder().label(&a.label).css_classes(["wb-ghost"]).build();
            let (w, s) = (Rc::downgrade(self), self.shell.clone());
            b.connect_clicked(move |_| {
                if let Some(m) = w.upgrade() {
                    m.close_all();
                }
                crate::verbs::run(&s, &a.verb, &a.args);
            });
            side.append(&b);
        }
        if let Some(undo) = n.undo.clone() {
            let b = gtk::Button::builder().label("Undo").css_classes(["wb-ghost"]).build();
            let (w, s) = (Rc::downgrade(self), self.shell.clone());
            b.connect_clicked(move |_| {
                s.undo(&undo);
                if let Some(m) = w.upgrade() {
                    m.shared.notices.borrow_mut().undone(&undo);
                    m.close_all();
                }
            });
            side.append(&b);
        }
        let all = copied(&n.title, n.body.as_deref(), &[]);
        side.append(&copy_button("Copy", move |clip| clip.set_text(&all)));
        ev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(id: &str, status: &str, at: i64, error: Option<&str>) -> JobInfo {
        let over = !matches!(status, "running" | "queued");
        serde_json::from_value(serde_json::json!({
            "id": id, "kind": "build", "status": status, "title": format!("Building {id}"), "error": error,
            "startedAt": at * 1000, "endedAt": over.then_some(at * 1000), "source": "machine", "visible": true, "lineCount": 0,
        }))
        .unwrap()
    }

    fn notice(title: &str, at: i64) -> Notice {
        Notice {
            id: at as u64,
            level: Level::Info,
            title: title.into(),
            undo: None,
            at,
            read: false,
            body: None,
            icon: None,
            action: None,
        }
    }

    fn names(l: &[Past]) -> Vec<String> {
        l.iter()
            .map(|p| match p {
                Past::Notice(n) => n.title.clone(),
                Past::Job(j) => j.job.id.clone(),
            })
            .collect()
    }

    #[test]
    fn one_list_newest_first_with_a_failure_once() {
        let jobs = [job("a", "done", 10, None), job("b", "error", 30, Some("no space")), job("c", "running", 40, None)];
        let notices = vec![notice("b didn't build: no space", 31), notice("Moved to the Trash", 20)];
        let l = past(&jobs, notices.clone(), 0, 9);
        assert_eq!(names(&l), ["b", "Moved to the Trash", "a"]);
        assert_eq!(names(&past(&jobs, notices, 0, 2)), ["b", "Moved to the Trash"]);
        assert_eq!(current(&jobs).iter().map(|j| j.job.id.as_str()).collect::<Vec<_>>(), ["c"]);
        // Cleared: the jobs that ended before it are gone; the running one isn't.
        assert!(past(&jobs, vec![], 30_000, 9).is_empty());
    }

    #[test]
    fn a_failure_is_news_until_its_seen() {
        let jobs = [job("a", "done", 10, None), job("b", "error", 30, Some("no"))];
        assert_eq!((failed_since(&jobs, 0), failed_since(&jobs, 30_000)), (1, 0));
    }

    #[test]
    fn only_progress_leaves_its_shape() {
        let a = job("a", "running", 1, None);
        let mut b = a.clone();
        b.job.progress = 0.6;
        assert_eq!(shape(std::slice::from_ref(&a)), shape(std::slice::from_ref(&b)));
        b.job.status = JobStatus::Done;
        assert_ne!(shape(&[a]), shape(&[b]));
    }

    #[test]
    fn a_copy_has_the_error_and_the_end_of_the_log() {
        let log: Vec<String> = (0..100).map(|i| format!("l{i}")).collect();
        let c = copied("Building WadOS", Some("exit status 1"), &log);
        assert!(c.starts_with("Building WadOS\nexit status 1\n\nl40\n") && c.ends_with("l99"));
        assert_eq!(copied("Moved", None, &[]), "Moved");
    }
}
