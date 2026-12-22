//! Under the card in focus, the ways to open it: round icons, each with its
//! name under it. The one the keys are on is lit.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;

use super::model::Action;

/// A button's side, and its icon's.
const SIDE: i32 = 54;
const ICON: i32 = 21;
/// The room each has, for its name.
const WIDE: i32 = 92;

pub struct Buttons {
    pub root: gtk::Box,
    rows: RefCell<Vec<(Action, gtk::Box)>>,
}

impl Buttons {
    pub fn new() -> Self {
        let root = gtk::Box::builder().spacing(2).css_classes(["home-acts"]).build();
        Self { root, rows: RefCell::default() }
    }

    /// Shows `actions` (made again only if they changed), the keys on `keyed`;
    /// a click on one calls `clicked` with its place.
    pub fn set(&self, actions: &[Action], keyed: Option<usize>, clicked: &Rc<dyn Fn(usize)>) {
        let same = {
            let rows = self.rows.borrow();
            rows.len() == actions.len() && rows.iter().zip(actions).all(|((a, _), b)| a == b)
        };
        if !same {
            while let Some(c) = self.root.first_child() {
                self.root.remove(&c);
            }
            let mut rows = Vec::with_capacity(actions.len());
            for (i, a) in actions.iter().enumerate() {
                let b = button(a);
                let click = gtk::GestureClick::new();
                let f = clicked.clone();
                click.connect_released(move |g, n, _, _| {
                    if n == 1 {
                        g.set_state(gtk::EventSequenceState::Claimed);
                        f(i);
                    }
                });
                b.add_controller(click);
                self.root.append(&b);
                rows.push((a.clone(), b));
            }
            *self.rows.borrow_mut() = rows;
        }
        for (i, (_, b)) in self.rows.borrow().iter().enumerate() {
            if keyed == Some(i) {
                b.add_css_class("keys");
            } else {
                b.remove_css_class("keys");
            }
        }
        self.root.set_visible(!actions.is_empty());
    }

    /// The buttons' widgets (for wadsctl's bounds).
    pub fn widgets(&self) -> Vec<gtk::Box> {
        self.rows.borrow().iter().map(|(_, b)| b.clone()).collect()
    }
}

fn button(a: &Action) -> gtk::Box {
    let b = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .css_classes(["home-act"])
        .halign(gtk::Align::Center)
        .build();
    b.set_size_request(WIDE, -1);
    b.set_tooltip_text(Some(&a.hint));
    if a.primary {
        b.add_css_class("primary");
    }
    let round = gtk::Box::builder().css_classes(["home-act-round"]).halign(gtk::Align::Center).build();
    round.set_size_request(SIDE, SIDE);
    let icon = wad_gtk::Icon::new(a.icon, ICON);
    icon.set_hexpand(true);
    icon.set_halign(gtk::Align::Center);
    icon.set_valign(gtk::Align::Center);
    round.append(&icon);
    b.append(&round);
    b.append(&gtk::Label::builder().label(a.label).css_classes(["home-act-name"]).build());
    b
}
