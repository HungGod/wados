//! What the phone's shell has and does (its `bus.rs`): the light, the sound,
//! the wallpaper, quiet, battery saver, which wadspaces are open.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;

const NAME: &str = "io.wados.Shell";
const PATH: &str = "/io/wados/Shell";
type All = HashMap<String, glib::Variant>;

#[derive(Default)]
pub struct Shell {
    bus: RefCell<Option<gio::DBusConnection>>,
    all: RefCell<All>,
    /// Its signal, heard for as long as this is here.
    ear: RefCell<Option<gio::SignalSubscription>>,
}

async fn ask(bus: &gio::DBusConnection, what: &str, args: Option<glib::Variant>) -> Result<glib::Variant, glib::Error> {
    bus.call_future(Some(NAME), PATH, NAME, what, args.as_ref(), None, gio::DBusCallFlags::NO_AUTO_START, 5000).await
}

impl Shell {
    /// Follows it: `on` each time something of it is another way.
    pub fn follow(self: &Rc<Self>, on: impl Fn() + 'static) {
        let on: Rc<dyn Fn()> = Rc::new(on);
        let me = self.clone();
        glib::spawn_future_local(async move {
            let bus = match gio::bus_get_future(gio::BusType::Session).await {
                Ok(b) => b,
                Err(e) => return tracing::warn!("no session bus: {e}"),
            };
            let (weak, f) = (Rc::downgrade(&me), on.clone());
            let ear = bus.subscribe_to_signal(
                Some(NAME),
                Some(NAME),
                Some("Changed"),
                Some(PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |_| {
                    if let Some(me) = weak.upgrade() {
                        me.read(f.clone());
                    }
                },
            );
            me.ear.replace(Some(ear));
            me.bus.replace(Some(bus));
            me.read(on);
        });
    }

    fn read(self: &Rc<Self>, on: Rc<dyn Fn()>) {
        let Some(bus) = self.bus.borrow().clone() else { return };
        let me = self.clone();
        glib::spawn_future_local(async move {
            match ask(&bus, "Get", None).await {
                Ok(v) => {
                    if let Some((all,)) = v.get::<(All,)>() {
                        me.all.replace(all);
                        on();
                    }
                }
                Err(e) => tracing::warn!("the shell: {e}"),
            }
        });
    }

    fn get<T: glib::variant::FromVariant>(&self, what: &str) -> Option<T> {
        self.all.borrow().get(what)?.get::<T>()
    }

    pub fn on(&self, what: &str) -> bool {
        self.get(what).unwrap_or_default()
    }

    /// The light or the sound, 0 to 1; none: there's none to set.
    pub fn level(&self, what: &str) -> Option<f64> {
        self.get(what)
    }

    /// How many digits the PIN has; none: it isn't known.
    pub fn pin(&self) -> Option<usize> {
        self.get::<u8>("pin").filter(|n| *n > 0).map(usize::from)
    }

    pub fn wallpaper(&self) -> String {
        self.get("wallpaper").unwrap_or_default()
    }

    pub fn open(&self) -> Vec<String> {
        self.get("open").unwrap_or_default()
    }

    /// Asks it something; what goes wrong is said by `bad`.
    pub fn call(&self, what: &'static str, args: Option<glib::Variant>, bad: impl Fn(String) + 'static) {
        let Some(bus) = self.bus.borrow().clone() else {
            return bad("The phone\u{2019}s shell isn\u{2019}t there".into());
        };
        glib::spawn_future_local(async move {
            if let Err(mut e) = ask(&bus, what, args).await {
                gio::DBusError::strip_remote_error(&mut e);
                bad(e.message().to_owned());
            }
        });
    }

    pub fn set(&self, what: &str, to: impl ToVariant, bad: impl Fn(String) + 'static) {
        let to = to.to_variant();
        // Shown so at once; its signal brings what it is.
        self.all.borrow_mut().insert(what.to_owned(), to.clone());
        self.call("Set", Some((what, to).to_variant()), bad);
    }
}
