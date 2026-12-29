//! `zwp_text_input_v3`, for the shell's keyboard: which field is being
//! written in, and the words put into it. The shell is the input method
//! itself, so this answers the programs directly.

use smithay::reexports::wayland_protocols::wp::text_input::zv3::server::{
    zwp_text_input_manager_v3::{self as manager, ZwpTextInputManagerV3},
    zwp_text_input_v3::{self as input, ContentHint, ContentPurpose, ZwpTextInputV3},
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

use super::{Event, Server};

/// What a field is for: the keys the keyboard shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Text,
    Number,
    Email,
    Url,
    /// Nothing typed here is learned or suggested.
    Secret,
    /// As that, in digits first.
    Pin,
    Terminal,
}

/// The field being written in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Field {
    pub kind: Kind,
    /// Return makes a new line in it.
    pub lines: bool,
    /// The words before the cursor.
    pub before: String,
    /// The shell may suggest and correct words.
    pub words: bool,
    /// The program asked for the keyboard just now (a tap in the field).
    pub asked: bool,
}

struct Input {
    it: ZwpTextInputV3,
    on: bool,
    /// It's for the window that has the keys.
    here: bool,
    /// How many commits it has made: what `done` answers.
    serial: u32,
    next: Pending,
    now: Field,
}

#[derive(Default)]
struct Pending {
    on: Option<bool>,
    before: Option<String>,
    content: Option<(ContentHint, ContentPurpose)>,
}

#[derive(Default)]
pub(super) struct Text(Vec<Input>);

fn field(hint: ContentHint, purpose: ContentPurpose) -> Field {
    use ContentPurpose as P;
    let kind = match purpose {
        P::Digits | P::Number | P::Phone | P::Date | P::Time | P::Datetime => Kind::Number,
        P::Email => Kind::Email,
        P::Url => Kind::Url,
        P::Password => Kind::Secret,
        P::Pin => Kind::Pin,
        P::Terminal => Kind::Terminal,
        _ if hint.intersects(ContentHint::HiddenText | ContentHint::SensitiveData) => Kind::Secret,
        _ => Kind::Text,
    };
    Field { kind, lines: hint.contains(ContentHint::Multiline), words: kind == Kind::Text, ..Default::default() }
}

/// The text before the cursor; a cursor the program got wrong is none.
fn before(text: &str, cursor: i32) -> String {
    usize::try_from(cursor).ok().and_then(|c| text.get(..c)).unwrap_or_default().to_owned()
}

impl Text {
    pub(super) fn global(dh: &DisplayHandle) {
        dh.create_global::<Server, ZwpTextInputManagerV3, _>(1, ());
    }

    /// Another window has the keys. Whether a field was being written in.
    pub(super) fn focus(&mut self, s: Option<&WlSurface>) -> bool {
        let was = self.0.iter().any(|i| i.here && i.on);
        for i in &mut self.0 {
            let here = s.filter(|s| s.client() == i.it.client());
            if i.here {
                // The surface it was for may be gone; then the program knows.
                if let Some(old) = i.it.data::<Last>().and_then(|l| l.lock().ok()?.take()).filter(Resource::is_alive) {
                    i.it.leave(&old);
                }
                (i.here, i.on) = (false, false);
            }
            if let Some(s) = here {
                i.it.enter(s);
                i.here = true;
                if let Some(mut l) = i.it.data::<Last>().and_then(|l| l.lock().ok()) {
                    *l = Some(s.clone());
                }
            }
        }
        was
    }

    pub(super) fn tidy(&mut self) {
        self.0.retain(|i| i.it.is_alive());
    }

    fn active(&self) -> Option<&Input> {
        self.0.iter().find(|i| i.on && i.here)
    }
}

/// The surface a text input was last told it's in.
type Last = std::sync::Mutex<Option<WlSurface>>;

impl Server {
    /// Puts words in the field being written in, after taking `delete` bytes
    /// away before the cursor. False: no field takes them, and keys are for that.
    pub fn write(&mut self, text: &str, delete: usize) -> bool {
        let Some(i) = self.text.active() else { return false };
        if delete > 0 {
            i.it.delete_surrounding_text(u32::try_from(delete).unwrap_or(0), 0);
        }
        if !text.is_empty() {
            i.it.commit_string(Some(text.to_owned()));
        }
        i.it.done(i.serial);
        true
    }
}

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for Server {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        new: New<ZwpTextInputManagerV3>,
        (): &(),
        data: &mut DataInit<'_, Self>,
    ) {
        data.init(new, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for Server {
    fn request(
        s: &mut Self,
        _: &Client,
        _: &ZwpTextInputManagerV3,
        r: manager::Request,
        (): &(),
        _: &DisplayHandle,
        data: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::GetTextInput { id, .. } = r {
            let it = data.init(id, Last::default());
            let mut i =
                Input { it, on: false, here: false, serial: 0, next: Pending::default(), now: Field::default() };
            // Made while its window already has the keys.
            let focus = s.seat.get_keyboard().and_then(|k| k.current_focus());
            if let Some(f) = focus.filter(|f| f.client() == i.it.client()) {
                i.it.enter(&f);
                i.here = true;
                if let Some(mut l) = i.it.data::<Last>().and_then(|l| l.lock().ok()) {
                    *l = Some(f);
                }
            }
            s.text.0.push(i);
        }
    }
}

impl Dispatch<ZwpTextInputV3, Last> for Server {
    fn request(
        s: &mut Self,
        _: &Client,
        it: &ZwpTextInputV3,
        r: input::Request,
        _: &Last,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let Some(i) = s.text.0.iter_mut().find(|i| i.it == *it) else { return };
        match r {
            input::Request::Enable => i.next = Pending { on: Some(true), ..Default::default() },
            input::Request::Disable => i.next = Pending { on: Some(false), ..Default::default() },
            input::Request::SetSurroundingText { text, cursor, .. } => i.next.before = Some(before(&text, cursor)),
            input::Request::SetContentType { hint, purpose } => {
                let hint = if let WEnum::Value(h) = hint { h } else { ContentHint::empty() };
                let purpose = if let WEnum::Value(p) = purpose { p } else { ContentPurpose::Normal };
                i.next.content = Some((hint, purpose));
            }
            input::Request::Commit => {
                i.serial = i.serial.wrapping_add(1);
                let n = std::mem::take(&mut i.next);
                let was = i.on;
                if let Some(on) = n.on {
                    (i.on, i.now) = (on, Field::default());
                }
                if let Some((h, p)) = n.content {
                    i.now = Field { before: std::mem::take(&mut i.now.before), ..field(h, p) };
                }
                if let Some(b) = n.before {
                    i.now.before = b;
                }
                i.now.asked = n.on == Some(true);
                if i.here && (i.on || was) {
                    s.events.push(Event::Field(i.on.then(|| i.now.clone())));
                }
            }
            input::Request::Destroy => {
                let was = i.on && i.here;
                s.text.0.retain(|i| i.it != *it);
                if was {
                    s.events.push(Event::Field(None));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fields_keys() {
        assert_eq!(field(ContentHint::empty(), ContentPurpose::Pin).kind, Kind::Pin);
        assert_eq!(field(ContentHint::HiddenText, ContentPurpose::Normal).kind, Kind::Secret);
        let f = field(ContentHint::Multiline, ContentPurpose::Normal);
        assert!(f.lines && f.words && f.kind == Kind::Text);
        assert!(!field(ContentHint::empty(), ContentPurpose::Url).words);
    }

    #[test]
    fn the_words_before_the_cursor() {
        assert_eq!(before("héllo there", 6), "héllo");
        assert_eq!(before("héllo", 2), "", "inside a letter");
        assert_eq!(before("a", 9), "");
        assert_eq!(before("a", -1), "");
    }
}
