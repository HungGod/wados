//! The few things the Builder's pages are made of.

use gtk::pango;
use gtk::prelude::*;
use wad_gtk::Icon;
use wad_gtk::picture::Picture;
use wad_model::{AppId, Wadspace};

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .css_classes(class.split_whitespace().collect::<Vec<_>>())
        .ellipsize(pango::EllipsizeMode::End)
        .build()
}

pub fn row(gap: i32, class: &str) -> gtk::Box {
    gtk::Box::builder().spacing(gap).css_classes(class.split_whitespace().collect::<Vec<_>>()).build()
}

pub fn col(gap: i32, class: &str) -> gtk::Box {
    let b = row(gap, class);
    b.set_orientation(gtk::Orientation::Vertical);
    b
}

/// A button that's only what's in it.
pub fn plain(child: &impl IsA<gtk::Widget>, name: &str, class: &str, f: impl Fn() + 'static) -> gtk::Button {
    let mut classes = vec!["b"];
    classes.extend(class.split_whitespace());
    let b = gtk::Button::builder().child(child).css_classes(classes).focus_on_click(false).build();
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    b.connect_clicked(move |_| f());
    b
}

pub fn icon_button(icon: &'static str, name: &str, f: impl Fn() + 'static) -> gtk::Button {
    let b = plain(&Icon::new(icon, 24), name, "ib", f);
    b.set_valign(gtk::Align::Center);
    b
}

pub fn button(text: &str, class: &str, f: impl Fn() + 'static) -> gtk::Button {
    let mut classes = vec!["btn"];
    classes.extend(class.split_whitespace());
    let b = gtk::Button::builder().label(text).css_classes(classes).focus_on_click(false).build();
    b.connect_clicked(move |_| f());
    b
}

pub fn chip(text: &str, icon: Option<&'static str>, class: &str, f: impl Fn() + 'static) -> gtk::Button {
    let b = row(8, "");
    if let Some(i) = icon {
        b.append(&Icon::new(i, 17));
    }
    b.append(&label(text, ""));
    plain(&b, text, &format!("chip {class}"), f)
}

/// What's at a row's end.
#[derive(Clone, Copy, PartialEq)]
pub enum End {
    Nothing,
    Check,
    Switch(bool),
    More,
}

/// A line of a list: a picture, its name over a few words, and whether it's on.
pub fn item(
    pic: Option<gtk::Widget>,
    name: &str,
    under: &str,
    end: End,
    on: bool,
    f: impl Fn() + 'static,
) -> gtk::Button {
    let b = row(14, "");
    if let Some(p) = pic {
        p.set_valign(gtk::Align::Center);
        b.append(&p);
    }
    let w = col(0, "");
    w.set_hexpand(true);
    w.set_valign(gtk::Align::Center);
    w.append(&label(name, "strong"));
    if !under.is_empty() {
        let l = label(under, "sub");
        l.set_wrap(true);
        l.set_lines(2);
        w.append(&l);
    }
    b.append(&w);
    let last: Option<gtk::Widget> = match end {
        End::Nothing => None,
        End::Check => Some(
            gtk::CenterBox::builder().center_widget(&Icon::new("check", 16)).css_classes(["check"]).build().upcast(),
        ),
        End::Switch(to) => {
            let s = row(0, "sw");
            let k = row(0, "knob");
            k.set_hexpand(true);
            k.set_halign(if to { gtk::Align::End } else { gtk::Align::Start });
            s.append(&k);
            Some(s.upcast())
        }
        End::More => Some(Icon::new("chevron-right", 20).upcast()),
    };
    if let Some(l) = last {
        l.set_valign(gtk::Align::Center);
        b.append(&l);
    }
    plain(&b, name, if on { "item on" } else { "item" }, f)
}

/// A picture in a row's square.
pub fn ico(w: &impl IsA<gtk::Widget>) -> gtk::Widget {
    gtk::CenterBox::builder().center_widget(w).css_classes(["ico"]).build().upcast()
}

pub fn icon(name: &'static str) -> gtk::Widget {
    ico(&Icon::new(name, 21))
}

pub fn app(a: AppId) -> gtk::Widget {
    ico(&wad_gtk::app_icon::app(a, 26))
}

/// A wadspace's own picture, small.
pub fn tile(w: &Wadspace, side: i32) -> gtk::Widget {
    let p = Picture::new(&w.look.wallpaper, side as f32 * 0.31);
    p.set_size_request(side, side);
    p.upcast()
}

pub fn clear(b: &impl IsA<gtk::Widget>) {
    while let Some(c) = b.first_child() {
        c.unparent();
    }
}
