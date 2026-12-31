//! The shell's stylesheet and the small things it's made of.

use gtk::prelude::*;
use gtk::{gdk, pango};
use wad_gtk::Icon;
use wad_gtk::picture::Picture;
use wad_model::{Wadspace, Wallpaper};

/// One of the phone's own programs, an open app of Home's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Program {
    pub key: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub colour: &'static str,
    /// What its window calls itself.
    pub app_id: &'static str,
    pub run: &'static [&'static str],
}

pub const PROGRAMS: &[Program] = &[
    Program {
        key: "files",
        name: "Files",
        icon: "folder",
        colour: "files",
        app_id: "io.wados.Files",
        run: &["wados-files"],
    },
    Program {
        key: "builder",
        name: "Builder",
        icon: "hammer",
        colour: "builder",
        app_id: "io.wados.Builder",
        run: &["wados-builder"],
    },
    Program {
        key: "settings",
        name: "Settings",
        icon: "settings",
        colour: "settings",
        app_id: "io.wados.Settings",
        run: &["wados-phone-settings"],
    },
    Program {
        key: "terminal",
        name: "Terminal",
        icon: "square-terminal",
        colour: "terminal",
        app_id: "io.wados.Terminal",
        run: &["foot", "--app-id=io.wados.Terminal", "--font=monospace:size=12", "--title=Terminal"],
    },
];

pub fn program(key: &str) -> Option<&'static Program> {
    PROGRAMS.iter().find(|p| p.key == key)
}

pub const CSS: &str = include_str!("phone.css");

pub fn install(display: &gdk::Display) {
    wad_gtk::theme::install(display);
    wad_gtk::theme::add_css(display, CSS);
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes(class.split_whitespace().collect::<Vec<_>>())
        .ellipsize(pango::EllipsizeMode::End)
        .build()
}

pub fn row(gap: i32, class: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, gap);
    class.split_whitespace().for_each(|c| b.add_css_class(c));
    b
}

pub fn col(gap: i32, class: &str) -> gtk::Box {
    let b = row(gap, class);
    b.set_orientation(gtk::Orientation::Vertical);
    b
}

/// A button that's only what's in it.
pub fn plain(child: &impl IsA<gtk::Widget>, name: &str, f: impl Fn(&gtk::Button) + 'static) -> gtk::Button {
    let b = gtk::Button::builder().child(child).css_classes(["bare"]).focus_on_click(false).build();
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    b.connect_clicked(f);
    b
}

/// A finger that stays on `w` calls `f`, and isn't a tap.
pub fn held<W: IsA<gtk::Widget>>(w: &W, f: impl Fn(&W) + 'static) {
    let g =
        gtk::GestureLongPress::builder().propagation_phase(gtk::PropagationPhase::Capture).delay_factor(0.8).build();
    let me = w.downgrade();
    g.connect_pressed(move |g, _, _| {
        g.set_state(gtk::EventSequenceState::Claimed);
        if let Some(w) = me.upgrade() {
            f(&w);
        }
    });
    w.add_controller(g);
}

/// Something to do: a round picture and its name.
pub fn act(icon: &'static str, name: &str, size: i32) -> gtk::Box {
    let b = col(5, "act");
    b.append(
        &gtk::CenterBox::builder()
            .center_widget(&Icon::new(icon, size))
            .css_classes(["round"])
            .halign(gtk::Align::Center)
            .build(),
    );
    b.append(&label(name, ""));
    b
}

pub fn clear(b: &impl IsA<gtk::Widget>) {
    while let Some(c) = b.first_child() {
        c.unparent();
    }
}

/// An icon in a row's square.
pub fn square(icon: &'static str) -> gtk::Widget {
    gtk::CenterBox::builder()
        .center_widget(&Icon::new(icon, 22))
        .css_classes(["ico"])
        .valign(gtk::Align::Center)
        .build()
        .upcast()
}

/// A question's two buttons: Cancel, and what it's for.
pub fn two(cancel: impl Fn() + 'static, go: &gtk::Button) -> gtk::Box {
    let b = row(10, "");
    b.set_homogeneous(true);
    b.set_margin_top(18);
    let no = gtk::Button::builder().label("Cancel").css_classes(["pill", "wide"]).build();
    no.connect_clicked(move |_| cancel());
    go.add_css_class("wide");
    b.append(&no);
    b.append(go);
    b
}

/// A square of the home screen, `side` wide, with one thing in its middle.
pub fn tile(child: &impl IsA<gtk::Widget>, class: &str, side: i32) -> gtk::Widget {
    child.set_halign(gtk::Align::Center);
    child.set_valign(gtk::Align::Center);
    let b = gtk::CenterBox::builder().center_widget(child).css_classes(["tile"]).build();
    class.split_whitespace().for_each(|c| b.add_css_class(c));
    b.set_size_request(side, side);
    b.set_halign(gtk::Align::Center);
    b.set_valign(gtk::Align::Center);
    b.upcast()
}

/// A program's tile.
pub fn program_tile(p: &Program, side: i32) -> gtk::Widget {
    tile(&Icon::new(p.icon, side * 28 / 58), &format!("c-{}", p.colour), side)
}

/// A wadspace's tile: its picture, with its first app in the corner.
pub fn space_tile(w: &Wadspace, side: i32) -> gtk::Widget {
    let o = gtk::Overlay::builder()
        .child(&Picture::new(&w.look.wallpaper, side as f32 * 0.31))
        .css_classes(["tile", "ws"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .overflow(gtk::Overflow::Hidden)
        .build();
    o.set_size_request(side, side);
    let app = w.chosen_apps().next().unwrap_or(wad_model::AppId::Terminal);
    let i = wad_gtk::app_icon::app(app, side * 25 / 58);
    i.set_halign(gtk::Align::End);
    i.set_valign(gtk::Align::End);
    i.set_margin_end(side * 5 / 58);
    i.set_margin_bottom(side * 5 / 58);
    o.add_overlay(&i);
    o.upcast()
}

/// Home's own tile: its picture and a house.
pub fn home_tile(wallpaper: &Wallpaper, side: i32) -> gtk::Widget {
    let o = gtk::Overlay::builder()
        .child(&Picture::new(wallpaper, side as f32 * 0.31))
        .css_classes(["tile", "ws"])
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .overflow(gtk::Overflow::Hidden)
        .build();
    o.set_size_request(side, side);
    let i = Icon::new("house", side / 2);
    i.set_halign(gtk::Align::Center);
    i.set_valign(gtk::Align::Center);
    o.add_overlay(&i);
    o.upcast()
}

/// A wadspace's cover: its picture, its apps and its name.
pub fn cover(w: &Wadspace, open: bool, big: bool) -> gtk::Widget {
    let apps = row(if big { 9 } else { 6 }, "");
    let size = if big { 30 } else { 22 };
    let mut any = false;
    for a in w.chosen_apps().take(4) {
        apps.append(&wad_gtk::app_icon::app(a, size));
        any = true;
    }
    if !any {
        apps.append(&wad_gtk::app_icon::app(wad_model::AppId::Terminal, size));
    }
    face(&w.look.wallpaper, &apps, &w.name, open, big)
}

pub fn face(wallpaper: &Wallpaper, over: &impl IsA<gtk::Widget>, name: &str, open: bool, big: bool) -> gtk::Widget {
    let o = gtk::Overlay::builder()
        .child(&Picture::new(wallpaper, if big { 30.0 } else { 26.0 }))
        .css_classes(if big { vec!["cover", "big"] } else { vec!["cover"] })
        .overflow(gtk::Overflow::Hidden)
        .build();
    let b = col(if big { 12 } else { 8 }, "words");
    b.set_valign(gtk::Align::End);
    let n = label(name, if big { "display name big" } else { "display name" });
    n.set_xalign(0.0);
    b.append(over);
    b.append(&n);
    o.add_overlay(&b);
    if open {
        let dot = row(0, "run");
        dot.set_halign(gtk::Align::End);
        dot.set_valign(gtk::Align::Start);
        dot.set_margin_top(14);
        dot.set_margin_end(14);
        dot.update_property(&[gtk::accessible::Property::Label("Open")]);
        o.add_overlay(&dot);
    }
    o.upcast()
}
