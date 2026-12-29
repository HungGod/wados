//! What the phone's own programs may ask of the shell, on the session's bus:
//! to open a wadspace, or to stay in one. (A wadspace's programs have a bus of
//! their own, and don't reach this one.)

use std::rc::{Rc, Weak};

use gtk::{gio, glib};

use crate::phone::Phone;

const NAME: &str = "io.wados.Shell";
const PATH: &str = "/io/wados/Shell";
const XML: &str = r#"<node><interface name="io.wados.Shell">
<method name="Open"><arg direction="in" type="s" name="wadspace"/></method>
<method name="Focus"><arg direction="in" type="s" name="wadspace"/></method>
</interface></node>"#;

fn answer(me: &Rc<Phone>, method: &str, args: &glib::Variant) -> Result<Option<glib::Variant>, glib::Error> {
    let bad = |e: &str| glib::Error::new(gio::DBusError::InvalidArgs, e);
    let (id,) = args.get::<(String,)>().ok_or_else(|| bad(method))?;
    if me.store.wadspace(&id).is_none() {
        return Err(bad("there's no such wadspace"));
    }
    // Nothing opens under the lock screen.
    if me.lock.is_on() {
        return Err(glib::Error::new(gio::DBusError::AccessDenied, "the phone is locked"));
    }
    match method {
        "Open" => me.open_space(&id, None),
        "Focus" => me.focus_sheet(&id),
        _ => return Err(bad(method)),
    }
    Ok(None)
}

pub fn listen(me: Weak<Phone>) {
    gio::bus_own_name(
        gio::BusType::Session,
        NAME,
        gio::BusNameOwnerFlags::NONE,
        move |bus, _| {
            let info = gio::DBusNodeInfo::for_xml(XML).ok().and_then(|n| n.lookup_interface(NAME));
            let Some(info) = info else { return tracing::error!("the shell's own bus name has no methods") };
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
