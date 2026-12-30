//! A new phone's first start: Settings' own pages for it (its `setup.rs`), in
//! place of the lock screen, and nowhere else to go until they're done.

use std::path::PathBuf;
use std::rc::Rc;

use crate::look;
use crate::phone::Phone;

fn dir() -> PathBuf {
    // For a test, in a build that isn't for a phone.
    #[cfg(debug_assertions)]
    if let Some(d) = std::env::var_os("WADOS_TEST_SETUP") {
        return d.into();
    }
    "/var/lib/wados-phone/setup".into()
}

/// Whether the phone has no PIN of its person's yet.
pub fn wanted() -> bool {
    let d = dir();
    d.join("key").exists() && !d.join("done").exists()
}

impl Phone {
    /// Its pages, now and again if they ended before they were done.
    pub fn set_up(self: &Rc<Self>) {
        if !self.setup.get() || self.home.apps.borrow().iter().any(|a| a.key == Some("settings")) {
            return;
        }
        if !wanted() {
            return self.is_set_up();
        }
        if let Some(p) = look::program("settings") {
            self.open_program(p, &["--setup"], None);
        }
    }

    /// The person is through: the phone is theirs.
    pub fn is_set_up(self: &Rc<Self>) {
        if self.setup.replace(false) {
            self.go_home();
            self.changed();
        }
    }
}
