//! WadOS on a phone: the machine's apps draw themselves for a hand there
//! (the phone's image sets `WADOS_PHONE=1`: mobile/os).

use gtk::prelude::*;
use gtk::{gdk, glib};

/// Whether this is a phone.
pub fn is() -> bool {
    std::env::var_os("WADOS_PHONE").is_some_and(|v| v == "1")
}

/// Whether a finger did this click.
pub fn touched(g: &gtk::GestureClick) -> bool {
    g.current_event_device().is_some_and(|d| d.source() == gdk::InputSource::Touchscreen)
}

/// A finger held on `w`: what a mouse's right button does. `f` gets where.
pub fn held(w: &impl IsA<gtk::Widget>, f: impl Fn(&gtk::Widget, f64, f64) + 'static) {
    let g = gtk::GestureLongPress::builder().touch_only(true).build();
    g.connect_pressed(move |g, x, y| {
        g.set_state(gtk::EventSequenceState::Claimed);
        if let Some(w) = g.widget() {
            f(&w, x, y);
        }
    });
    w.add_controller(g);
}

/// Turns the on-screen keyboard away from a page that went: the text field it
/// was for is gone, but its input context isn't told.
pub fn put_keyboard_away(window: &impl IsA<gtk::Window>, then: &impl IsA<gtk::Widget>) {
    gtk::prelude::GtkWindowExt::set_focus(window, gtk::Widget::NONE);
    let w = then.as_ref().downgrade();
    glib::idle_add_local_once(move || {
        if let Some(w) = w.upgrade() {
            w.grab_focus();
        }
    });
}
