//! A blocker group's popup, the same in the Builder (a wadspace's add-ons)
//! and in Settings (Browser): New group and Edit group are this one popup.
//! Its name, its sites (a tap takes one out; one typed goes in), and at the
//! bottom Delete (red, an existing group's only) opposite Save. What's
//! changed is a draft until Save, which gives the group to [`BlockEditor::on_save`]
//! ([`check`]: a name, and at least one site); put away without Save, it's
//! dropped.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Once;

use gtk::prelude::*;
use wad_model::browser::BlockGroup;

use crate::{Icon, Wrap};

/// The group Save keeps: `draft` named `name`, and the site still typed
/// (`typed`) in it too. Or why not: no name, a site that isn't one, or no
/// sites at all (an empty group blocks nothing).
pub fn check(draft: &BlockGroup, name: &str, typed: &str) -> Result<BlockGroup, String> {
    let mut g = draft.clone();
    g.name = name.trim().to_string();
    if g.name.is_empty() {
        return Err("Give the group a name".into());
    }
    if !typed.trim().is_empty() {
        g.add(typed)?;
    }
    if g.sites.is_empty() {
        return Err("Add at least one site: an empty group blocks nothing".into());
    }
    Ok(g)
}

const CSS: &str = r#"
popover.blk-pop { background: none; box-shadow: none; padding: 0; }
popover.blk-pop > contents {
  padding: 14px;
  border-radius: 14px;
  border: 1px solid var(--line-strong);
  background-color: var(--surface-2);
  box-shadow: 0 18px 48px -12px var(--shadow);
  color: var(--fg);
}
.blk-title { font-family: 'Space Grotesk', Inter, sans-serif; font-weight: 650; font-size: 14px; }
.blk-label { font-size: 11.5px; color: var(--muted); }
.blk-none { font-size: 12px; color: var(--faint); }
.blk-err { font-size: 12px; color: var(--danger); }
entry.blk-name {
  min-height: 34px;
  padding: 0 10px;
  border: 1px solid var(--line-strong);
  border-radius: 10px;
  background: rgb(0 0 0 / 0.2);
  color: var(--fg);
  box-shadow: none;
  outline: none;
}
entry.blk-name:focus-within { border-color: var(--accent); }
button.blk-site {
  min-height: 26px;
  padding: 0 8px 0 10px;
  border-radius: 99px;
  border: 1px solid color-mix(in srgb, var(--c-ext) 70%, transparent);
  background: color-mix(in srgb, var(--c-ext) 14%, transparent);
  color: var(--fg);
  font-weight: 500;
  font-size: 12px;
  box-shadow: none;
  outline: none;
}
button.blk-site:hover { background: color-mix(in srgb, var(--danger) 18%, transparent); }
.blk-type {
  min-height: 34px;
  padding: 0 4px;
  border-radius: 10px;
  border: 1px solid color-mix(in srgb, var(--c-ext) 35%, transparent);
  background: rgb(0 0 0 / 0.2);
}
.blk-type:focus-within { border-color: var(--c-ext); }
entry.blk-entry {
  min-height: 24px;
  padding: 0 6px;
  border: 0;
  border-radius: 0;
  background: transparent;
  box-shadow: none;
  outline: none;
  color: var(--fg);
  font-family: monospace;
  font-size: 12px;
}
button.blk-add {
  min-width: 26px;
  min-height: 26px;
  padding: 0;
  border: 0;
  border-radius: 7px;
  background: transparent;
  color: var(--muted);
  box-shadow: none;
}
button.blk-add:hover:not(:disabled) { background: var(--surface-3); color: var(--fg); }
button.blk-add:disabled { opacity: 0.4; }
button.blk-delete {
  min-height: 30px;
  padding: 0 14px;
  border: 1px solid color-mix(in srgb, var(--danger) 55%, transparent);
  border-radius: 99px;
  background: color-mix(in srgb, var(--danger) 14%, transparent);
  box-shadow: none;
  color: var(--danger);
  font-weight: 600;
}
button.blk-delete:hover { background: color-mix(in srgb, var(--danger) 26%, transparent); }
button.blk-save {
  min-height: 32px;
  padding: 0 16px;
  border: 0;
  border-radius: 99px;
  background: var(--accent);
  color: var(--accent-fg);
  font-weight: 650;
  font-size: 12.5px;
  box-shadow: none;
}
button.blk-save:hover { background: #d4ff52; }
"#;

fn install_css() {
    static ONCE: Once = Once::new();
    if let Some(d) = gtk::gdk::Display::default() {
        ONCE.call_once(|| crate::theme::add_css(&d, CSS));
    }
}

type OnSave = Box<dyn Fn(BlockGroup)>;
type OnDelete = Box<dyn Fn(String)>;
type OnClosed = Box<dyn Fn()>;

/// The popup. Its widgets are public for `wadsctl` (the Builder's rows).
pub struct BlockEditor {
    me: std::rc::Weak<BlockEditor>,
    pub popover: gtk::Popover,
    /// Its name and sites, scrolling.
    scroll: gtk::ScrolledWindow,
    pub title: gtk::Label,
    pub name: gtk::Entry,
    pub sites: Wrap,
    pub none: gtk::Label,
    pub entry: gtk::Entry,
    pub add: gtk::Button,
    pub err: gtk::Label,
    pub delete: gtk::Button,
    pub save: gtk::Button,
    /// The group as it's being changed (its id "": a new one).
    draft: RefCell<BlockGroup>,
    on_save: RefCell<Option<OnSave>>,
    on_delete: RefCell<Option<OnDelete>>,
    on_closed: RefCell<Option<OnClosed>>,
}

impl BlockEditor {
    pub fn new() -> Rc<Self> {
        install_css();
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
        col.set_size_request(320, -1);
        let title = gtk::Label::builder().xalign(0.0).css_classes(["blk-title"]).build();
        col.append(&title);
        let label = |t: &str| gtk::Label::builder().label(t).xalign(0.0).css_classes(["blk-label"]).build();
        col.append(&label("Name"));
        let name = gtk::Entry::builder().placeholder_text("Distractions").css_classes(["blk-name"]).build();
        name.set_widget_name("block-group-name");
        col.append(&name);
        col.append(&label("Sites it blocks: tap one to take it out"));
        let sites = Wrap::new(6, 6);
        // As wide as the popup, the sites wrapping under each other.
        sites.set_max_width(320);
        col.append(&sites);
        let none =
            gtk::Label::builder().label("None yet: type one below").xalign(0.0).css_classes(["blk-none"]).build();
        col.append(&none);
        let form = gtk::Box::builder().spacing(6).css_classes(["blk-type"]).build();
        let entry = gtk::Entry::builder()
            .placeholder_text("Add a site: example.com")
            .hexpand(true)
            .valign(gtk::Align::Center)
            .css_classes(["blk-entry"])
            .tooltip_text("A website the group blocks (and its subdomains)")
            .input_purpose(gtk::InputPurpose::Url)
            .build();
        entry.set_input_hints(gtk::InputHints::NO_SPELLCHECK);
        entry.set_widget_name("block-group-site");
        let add = gtk::Button::builder()
            .css_classes(["blk-add"])
            .valign(gtk::Align::Center)
            .tooltip_text("Add the site to the group")
            .sensitive(false)
            .build();
        add.set_child(Some(&Icon::new("plus", 14)));
        add.set_widget_name("block-group-add");
        form.append(&entry);
        form.append(&add);
        // Under what scrolls: the site's entry, why not, Delete and Save, always in sight.
        let foot = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
        foot.append(&form);
        let err = gtk::Label::builder().xalign(0.0).wrap(true).visible(false).css_classes(["blk-err"]).build();
        foot.append(&err);
        // Delete (red: the group goes from the machine) at the left, Save at the right.
        let buttons = gtk::Box::builder().spacing(8).margin_top(2).build();
        let delete = gtk::Button::builder()
            .label("Delete")
            .css_classes(["blk-delete"])
            .tooltip_text("Delete the group: from this machine and every wadspace with it on")
            .build();
        delete.set_widget_name("block-group-delete");
        let gap = gtk::Box::builder().hexpand(true).build();
        let save = gtk::Button::builder().label("Save").css_classes(["blk-save"]).build();
        save.set_widget_name("block-group-save");
        buttons.append(&delete);
        buttons.append(&gap);
        buttons.append(&save);
        foot.append(&buttons);
        // Its name and sites scroll (a long group's), so it fits whatever room
        // the screen has by its button: one that can't shrink is dropped by
        // GTK when the compositor gives it less.
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(380)
            .propagate_natural_width(true)
            .propagate_natural_height(true)
            .vexpand(true)
            .child(&col)
            .build();
        let whole = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(10).build();
        whole.append(&scroll);
        whole.append(&foot);
        let popover = gtk::Popover::builder()
            .has_arrow(false)
            .position(gtk::PositionType::Bottom)
            .halign(gtk::Align::Start)
            .css_classes(["blk-pop"])
            .child(&whole)
            .build();

        let me = Rc::new_cyclic(|me| Self {
            me: me.clone(),
            popover,
            scroll,
            title,
            name,
            sites,
            none,
            entry,
            add,
            err,
            delete,
            save,
            draft: RefCell::default(),
            on_save: RefCell::default(),
            on_delete: RefCell::default(),
            on_closed: RefCell::default(),
        });
        let w = Rc::downgrade(&me);
        me.entry.connect_activate(move |_| {
            if let Some(m) = w.upgrade() {
                m.add_typed();
            }
        });
        let w = Rc::downgrade(&me);
        me.add.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.add_typed();
            }
        });
        let w = Rc::downgrade(&me);
        me.entry.connect_changed(move |e| {
            if let Some(m) = w.upgrade() {
                m.add.set_sensitive(!e.text().trim().is_empty());
                m.err.set_visible(false);
            }
        });
        let w = Rc::downgrade(&me);
        me.name.connect_changed(move |_| {
            if let Some(m) = w.upgrade() {
                m.err.set_visible(false);
            }
        });
        let w = Rc::downgrade(&me);
        me.name.connect_activate(move |_| {
            if let Some(m) = w.upgrade() {
                m.entry.grab_focus();
            }
        });
        let w = Rc::downgrade(&me);
        me.save.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                m.save_clicked();
            }
        });
        let w = Rc::downgrade(&me);
        me.delete.connect_clicked(move |_| {
            if let Some(m) = w.upgrade() {
                let id = m.draft.borrow().id.clone();
                if let (false, Some(f)) = (id.is_empty(), &*m.on_delete.borrow()) {
                    f(id);
                }
            }
        });
        let w = Rc::downgrade(&me);
        me.popover.connect_closed(move |p| {
            let Some(m) = w.upgrade() else { return };
            if let Some(f) = &*m.on_closed.borrow() {
                f();
            }
            // Let go of where it was shown (that may go: its group removed).
            let pw = p.downgrade();
            gtk::glib::idle_add_local_once(move || {
                if let Some(p) = pw.upgrade()
                    && !p.is_visible()
                    && p.parent().is_some()
                {
                    p.unparent();
                }
            });
        });
        me
    }

    /// Save, with the group to keep ([`check`]ed). The caller puts the
    /// popup away once it's kept ([`Self::close`]), or says why not ([`Self::say`]).
    pub fn on_save(&self, f: impl Fn(BlockGroup) + 'static) {
        *self.on_save.borrow_mut() = Some(Box::new(f));
    }

    /// Delete, with the group's id (an existing group's only).
    pub fn on_delete(&self, f: impl Fn(String) + 'static) {
        *self.on_delete.borrow_mut() = Some(Box::new(f));
    }

    /// Put away (saved or not).
    pub fn on_closed(&self, f: impl Fn() + 'static) {
        *self.on_closed.borrow_mut() = Some(Box::new(f));
    }

    /// Opens by `anchor` for `g` (None: a new group), as it is now.
    pub fn open(&self, anchor: &impl IsA<gtk::Widget>, g: Option<&BlockGroup>) {
        let draft = g.cloned().unwrap_or_default();
        self.title.set_label(if g.is_some() { "Edit blocker group" } else { "New blocker group" });
        self.name.set_text(&draft.name);
        self.delete.set_visible(g.is_some());
        *self.draft.borrow_mut() = draft;
        self.entry.set_text("");
        self.err.set_visible(false);
        self.paint_sites();
        if self.popover.parent().is_some() {
            self.popover.unparent();
        }
        self.popover.set_parent(anchor);
        self.popover.popup();
        // Once it's up (GTK focuses its first entry as it maps, selecting all
        // of it): a group's sites typed into, a new one's name; the name not
        // left looking selected.
        let (me, editing) = (self.me.clone(), g.is_some());
        gtk::glib::idle_add_local_once(move || {
            let Some(m) = me.upgrade() else { return };
            if editing {
                m.entry.grab_focus();
            } else {
                m.name.grab_focus();
            }
            m.name.select_region(0, 0);
            // From its title, however far the last one was scrolled.
            let v = m.scroll.vadjustment();
            v.set_value(v.lower());
        });
    }

    pub fn is_open(&self) -> bool {
        self.popover.is_visible()
    }

    /// The group being changed ("": a new one), while it's open.
    pub fn editing(&self) -> Option<String> {
        self.is_open().then(|| self.draft.borrow().id.clone())
    }

    pub fn close(&self) {
        self.popover.popdown();
    }

    /// Why Save didn't keep it, under its sites.
    pub fn say(&self, why: &str) {
        self.err.set_label(why);
        self.err.set_visible(true);
    }

    fn paint_sites(&self) {
        let sites = self.draft.borrow().sites.clone();
        while let Some(c) = self.sites.first_child() {
            c.unparent();
        }
        for s in &sites {
            let b = gtk::Button::builder().css_classes(["blk-site"]).build();
            let h = gtk::Box::builder().spacing(6).build();
            h.append(&gtk::Label::new(Some(s)));
            h.append(&Icon::new("x", 12));
            b.set_child(Some(&h));
            b.set_widget_name(&format!("block-group-site:{s}"));
            b.set_tooltip_text(Some(&format!("{s} and its subdomains: tap to take it out")));
            let (me, site) = (self.me.clone(), s.clone());
            b.connect_clicked(move |_| {
                if let Some(m) = me.upgrade() {
                    m.draft.borrow_mut().remove(&site);
                    m.paint_sites();
                }
            });
            self.sites.append(&b);
        }
        self.sites.set_visible(!sites.is_empty());
        self.none.set_visible(sites.is_empty());
    }

    /// The site typed, into the draft (or why not, under it).
    fn add_typed(&self) {
        let text = self.entry.text().to_string();
        if text.trim().is_empty() {
            return;
        }
        let added = self.draft.borrow_mut().add(&text);
        match added {
            Ok(()) => {
                self.entry.set_text("");
                self.paint_sites();
            }
            Err(why) => self.say(&why),
        }
    }

    fn save_clicked(&self) {
        let checked = check(&self.draft.borrow(), &self.name.text(), &self.entry.text());
        match checked {
            Ok(g) => {
                self.entry.set_text("");
                *self.draft.borrow_mut() = g.clone();
                self.paint_sites();
                if let Some(f) = &*self.on_save.borrow() {
                    f(g);
                }
            }
            Err(why) => self.say(&why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group(sites: &[&str]) -> BlockGroup {
        BlockGroup { id: "g".into(), name: "Old".into(), sites: sites.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn save_needs_a_name_and_a_site() {
        let g = check(&group(&["x.com"]), " News ", "").unwrap();
        assert_eq!((g.name.as_str(), g.sites.clone()), ("News", vec!["x.com".to_string()]));
        assert_eq!(check(&group(&["x.com"]), "  ", ""), Err("Give the group a name".into()));
        // An empty group blocks nothing: refused.
        assert!(check(&group(&[]), "News", "").unwrap_err().contains("at least one site"));
        assert!(check(&BlockGroup::default(), "News", " ").unwrap_err().contains("at least one site"));
    }

    #[test]
    fn the_site_still_typed_goes_in_with_save() {
        let g = check(&BlockGroup::default(), "News", "https://www.bbc.co.uk/news").unwrap();
        assert_eq!(g.sites, ["bbc.co.uk"]);
        assert!(check(&BlockGroup::default(), "News", "nope").is_err(), "not a website");
    }
}
