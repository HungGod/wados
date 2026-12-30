//! What the phone's own programs may ask of the shell, on the session's bus:
//! to open a wadspace, to stay in one, and what Settings shows and changes.
//! (A wadspace's programs have a bus of their own, and don't reach this one.)

use std::collections::HashMap;
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gio, glib};
use wad_model::Wallpaper;
use wad_model::wallpapers::PICTURES;

use crate::phone::Phone;
use crate::store::Change;

const NAME: &str = "io.wados.Shell";
const PATH: &str = "/io/wados/Shell";
const XML: &str = r#"<node><interface name="io.wados.Shell">
<method name="Open"><arg direction="in" type="s" name="wadspace"/></method>
<method name="Focus"><arg direction="in" type="s" name="wadspace"/></method>
<method name="About"><arg direction="in" type="s" name="wadspace"/></method>
<method name="Edit"><arg direction="in" type="s" name="wadspace"/></method>
<method name="Restart"/>
<method name="SetUp"/>
<method name="Get"><arg direction="out" type="a{sv}" name="all"/></method>
<method name="Set"><arg direction="in" type="s" name="what"/><arg direction="in" type="v" name="to"/></method>
<signal name="Changed"/>
</interface></node>"#;

thread_local! {
    static BUS: std::cell::RefCell<Option<gio::DBusConnection>> = const { std::cell::RefCell::new(None) };
}

fn bad(e: &str) -> glib::Error {
    glib::Error::new(gio::DBusError::InvalidArgs, e)
}

/// What Settings shows of the shell's: quiet, saver, pin (how many digits it has; 0: not known), wallpaper (a picture's id), light and sound (0 to 1, or not
/// there), and the open wadspaces.
fn all(me: &Phone) -> HashMap<String, glib::Variant> {
    let (quiet, saver) = me.store.saved(|s| (s.quiet, s.saver));
    let now = me.store.home_wallpaper();
    let wall = PICTURES.iter().find(|p| p.wallpaper() == now).map_or("", |p| p.id);
    let open: Vec<String> = me.spaces().iter().filter_map(|s| s.id().map(str::to_owned)).collect();
    let mut m = HashMap::from([
        ("quiet".to_owned(), quiet.to_variant()),
        ("saver".to_owned(), saver.to_variant()),
        ("pin".to_owned(), me.store.saved(|s| s.pin.unwrap_or(0)).to_variant()),
        ("wallpaper".to_owned(), wall.to_variant()),
        ("open".to_owned(), open.to_variant()),
    ]);
    if let Some(l) = me.sys.screen() {
        m.insert("light".into(), l.level().to_variant());
    }
    if let Some((v, muted)) = me.sys.volume() {
        m.insert("sound".into(), if muted { 0.0 } else { v }.to_variant());
    }
    m
}

fn set(me: &Rc<Phone>, what: &str, to: &glib::Variant) -> Result<(), glib::Error> {
    let on = || to.get::<bool>().ok_or_else(|| bad("the shell doesn\u{2019}t know that one"));
    let level = || {
        to.get::<f64>().filter(|v| (0.0..=1.0).contains(v)).ok_or_else(|| bad("the shell doesn\u{2019}t know that one"))
    };
    match what {
        "quiet" => me.set_quiet(on()?),
        "saver" => me.set_saver(on()?),
        "light" => me.sys.set_screen(level()?),
        "sound" => me.sys.set_volume(level()?),
        "wallpaper" => {
            let id = to.get::<String>().unwrap_or_default();
            let p: Wallpaper = PICTURES
                .iter()
                .find(|p| p.id == id)
                .ok_or_else(|| bad("the shell doesn\u{2019}t know that one"))?
                .wallpaper();
            me.store.save(|s| s.wallpaper = p);
            me.store.tell(&Change::Library);
        }
        // Another PIN, of so many digits: the lock screen shows as many dots.
        "pin" => {
            let n = to.get::<u8>().ok_or_else(|| bad("the shell doesn\u{2019}t know that one"))?;
            me.store.save(|s| s.pin = Some(n));
        }
        // The clock's hours, or its zone (which is read each time).
        "clock" => {
            me.h24.set(on()?);
            me.say_time();
        }
        _ => return Err(bad("the shell doesn\u{2019}t know that one")),
    }
    Ok(())
}

fn answer(me: &Rc<Phone>, method: &str, args: &glib::Variant) -> Result<Option<glib::Variant>, glib::Error> {
    if method == "Get" {
        return Ok(Some((all(me),).to_variant()));
    }
    // Nothing opens, and nothing changes, under the lock screen.
    if me.lock.is_on() {
        return Err(glib::Error::new(gio::DBusError::AccessDenied, "the phone is locked"));
    }
    if method == "Set" {
        let what = args.child_value(0).get::<String>().ok_or_else(|| bad(method))?;
        let to = args.child_value(1).as_variant().ok_or_else(|| bad(method))?;
        return set(me, &what, &to).map(|()| None);
    }
    if method == "SetUp" {
        me.is_set_up();
        return Ok(None);
    }
    if method == "Restart" {
        me.turn_off(true);
        return Ok(None);
    }
    let (id,) = args.get::<(String,)>().ok_or_else(|| bad(method))?;
    if me.store.wadspace(&id).is_none() {
        return Err(bad("there's no such wadspace"));
    }
    match method {
        "Open" => me.open_space(&id, None),
        "Focus" => me.focus_sheet(&id),
        "About" => me.access_sheet(&id),
        "Edit" => me.edit_space(&id),
        _ => return Err(bad(method)),
    }
    Ok(None)
}

/// Tells Settings that something of what it shows is another way now.
pub fn changed(_: &Phone) {
    BUS.with_borrow(|b| {
        if let Some(b) = b
            && let Err(e) = b.emit_signal(None, PATH, NAME, "Changed", None)
        {
            tracing::warn!("{NAME}: {e}");
        }
    });
}

pub fn listen(me: Weak<Phone>) {
    gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        move |bus, _| {
            let info = gio::DBusNodeInfo::for_xml(XML).ok().and_then(|n| n.lookup_interface(NAME));
            let Some(info) = info else { return tracing::error!("the shell's own bus name has no methods") };
            BUS.set(Some(bus.clone()));
            let me = me.clone();
            let r = bus
                .register_object(PATH, &info)
                .method_call(move |_, _, _, _, method, args, call| {
                    if let Some(me) = me.upgrade() {
                        call.return_result(answer(&me, method, &args));
                    }
                })
                .build();
            if let Err(e) = r {
                tracing::error!("{NAME}: {e}");
            }
        },
        |_, _| {},
        |_, _| tracing::warn!("something else is this session's shell"),
    );
}
