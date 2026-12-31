//! A phone plays one thing at a time: a tab that begins to be heard has the
//! others pause (sound.js, in every frame). The shell does the same between
//! wadspaces, from the players they announce (wadd's media.rs); it can't
//! here, as WebKit announces only the last of a page and the popups it opened.

use webkit6::prelude::*;
use webkit6::{UserContentInjectedFrames, UserScript, UserScriptInjectionTime, gio};

use crate::view::{SHIELD_WORLD, ViewState, live_views, state};

const HANDLER: &str = "wadbrowserSound";

pub(crate) fn setup(st: &ViewState) {
    st.ucm.add_script(&UserScript::for_world(
        include_str!("sound.js"),
        UserContentInjectedFrames::AllFrames,
        UserScriptInjectionTime::Start,
        SHIELD_WORLD,
        &[],
        &[],
    ));
    st.ucm.register_script_message_handler(HANDLER, Some(SHIELD_WORLD));
    st.ucm.connect_script_message_received(Some(HANDLER), move |_, who| {
        // It's only ever letters and digits (sound.js); in a string of its own all the same.
        let Ok(who) = serde_json::to_string(who.to_str().as_str()) else { return };
        let js = format!("window.wadbrowserQuiet && wadbrowserQuiet({who})");
        // Every page is told, not all but this view's: a popup's message
        // comes as its opener's, so the frame knows itself by its name.
        for v in live_views().iter().filter(|v| state(v).is_some_and(|s| !s.asleep.get())) {
            v.evaluate_javascript(&js, Some(SHIELD_WORLD), None, gio::Cancellable::NONE, |_| {});
        }
    });
}
