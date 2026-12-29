//! The Wayland server the apps' windows come to. It speaks the protocols
//! (smithay) and draws nothing: a window's pictures become GTK textures
//! (draw.rs) that the shell shows as it shows anything of its own, so a
//! window follows the finger with everything around it.
//!
//! It runs on GTK's main loop. What happened is told in [`Event`]s, after the
//! dispatch, when the server is free to be asked again.
//!
//! wadd makes each wadspace a socket of its own through
//! `wp_security_context_v1`; a window knows its wadspace by that
//! ([`Window::space`]), never by what the program says of itself.

mod draw;
mod input;
mod text;

use std::cell::RefCell;
use std::os::fd::{AsFd, AsRawFd};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gtk::glib;
use smithay::input::{Seat, SeatHandler, SeatState, keyboard::XkbConfig, pointer::CursorImageStatus};
use smithay::output::{Mode, Output, PhysicalProperties, Scale, Subpixel};
use smithay::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode as Poll, PostAction, generic::Generic};
use smithay::reexports::wayland_protocols::xdg::{
    decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as Decoration,
    shell::server::xdg_toplevel::{State, WmCapabilities},
};
use smithay::reexports::wayland_server::backend::{ClientData, ClientId, DisconnectReason};
use smithay::reexports::wayland_server::protocol::{
    wl_buffer::WlBuffer, wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface,
};
use smithay::reexports::wayland_server::{Client, Display, DisplayHandle, Resource};
use smithay::utils::{Logical, SERIAL_COUNTER, Serial, Size, Transform};
use smithay::wayland::buffer::BufferHandler;
use smithay::wayland::compositor::{
    CompositorClientState, CompositorHandler, CompositorState, get_parent, is_sync_subsurface, with_states,
};
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier};
use smithay::wayland::fractional_scale::{FractionalScaleHandler, FractionalScaleManagerState, with_fractional_scale};
use smithay::wayland::idle_inhibit::{IdleInhibitHandler, IdleInhibitManagerState};
use smithay::wayland::output::{OutputHandler, OutputManagerState};
use smithay::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource, SecurityContextState,
};
use smithay::wayland::selection::data_device::{
    ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler, set_data_device_focus,
};
use smithay::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState, set_primary_focus,
};
use smithay::wayland::selection::{SelectionHandler, ext_data_control, wlr_data_control};
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler, XdgDecorationState};
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellHandler, XdgShellState,
    XdgToplevelSurfaceData,
};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::tablet_manager::TabletSeatHandler;
use smithay::wayland::viewporter::ViewporterState;
use smithay::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};

pub use input::Touch;
pub use text::{Field, Kind};

/// A window's number, never used twice.
pub type Id = u64;

/// What happened, for the shell.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A window has its first picture.
    Opened(Id),
    /// Its title or its app's name is another one.
    Named(Id),
    /// It has a new picture.
    Drawn(Id),
    Closed(Id),
    /// It asks to come to the front.
    Wants(Id),
    /// The text field being written in, or none.
    Field(Option<Field>),
}

/// An app's window. One with a parent (a question, a file chooser) is shown
/// on its parent's, and isn't an open app of its own.
pub struct Window {
    pub id: Id,
    /// The wadspace it's from; none: one of the phone's own programs.
    pub space: Option<String>,
    pub app_id: String,
    pub title: String,
    pub pid: Option<i32>,
    /// It has had a picture.
    pub shown: bool,
    /// The room it has on the screen.
    room: Size<i32, Logical>,
    top: ToplevelSurface,
}

impl Window {
    pub fn is_child(&self) -> bool {
        self.top.parent().is_some()
    }
}

struct Popup {
    surface: PopupSurface,
    /// It goes away with a tap beside it.
    grab: bool,
}

pub struct Server {
    dh: DisplayHandle,
    lh: LoopHandle<'static, Server>,
    compositor: CompositorState,
    xdg: XdgShellState,
    shm: ShmState,
    dmabuf: DmabufState,
    seats: SeatState<Server>,
    seat: Seat<Server>,
    data: DataDeviceState,
    primary: PrimarySelectionState,
    wlr_control: wlr_data_control::DataControlState,
    ext_control: ext_data_control::DataControlState,
    activation: XdgActivationState,
    output: Output,
    windows: Vec<Window>,
    popups: Vec<Popup>,
    text: text::Text,
    touches: input::Touches,
    events: Vec<Event>,
    /// What asks for the screen to stay on (a film).
    awake: Vec<WlSurface>,
    next: Id,
    size: Size<i32, Logical>,
    scale: f64,
    started: std::time::Instant,
}

/// What the server knows of a program that's connected.
#[derive(Default)]
struct Who {
    compositor: CompositorClientState,
    /// The wadspace its socket was made for.
    space: Option<String>,
    /// It came through a socket made for a sandbox.
    boxed: bool,
}

impl ClientData for Who {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

/// The phone's own programs, not a wadspace's.
fn trusted(c: &Client) -> bool {
    c.get_data::<Who>().is_some_and(|w| !w.boxed)
}

/// The wadspace a sandbox's name is for.
fn space_of(app_id: &str) -> Option<String> {
    app_id.strip_prefix(wad_gen::units::SANDBOX_ENGINE)?.strip_prefix('.').filter(|s| !s.is_empty()).map(String::from)
}

/// The server on GTK's main loop, and the name of its socket.
#[derive(Clone)]
pub struct Handle {
    pub server: Rc<RefCell<Server>>,
    pub socket: String,
}

impl Handle {
    /// Starts it. `tell` gets each event when the server is free.
    pub fn start(formats: Vec<(u32, u64)>, tell: impl Fn(Event) + 'static) -> Result<Self, String> {
        let err = |e: &dyn std::fmt::Display| format!("the apps' display: {e}");
        let el: EventLoop<'static, Server> = EventLoop::try_new().map_err(|e| err(&e))?;
        let display: Display<Server> = Display::new().map_err(|e| err(&e))?;
        let listening = ListeningSocketSource::new_auto().map_err(|e| err(&e))?;
        let socket = listening.socket_name().to_string_lossy().into_owned();
        let server = Rc::new(RefCell::new(Server::new(&display, el.handle(), &formats).map_err(|e| err(&e))?));
        el.handle()
            .insert_source(listening, |stream, _, s| {
                if let Err(e) = s.dh.insert_client(stream, Arc::new(Who::default())) {
                    tracing::warn!("a program couldn't connect: {e}");
                }
            })
            .map_err(|e| err(&e))?;
        el.handle()
            .insert_source(Generic::new(display, Interest::READ, Poll::Level), |_, display, s| {
                // Safety: the display lives as long as its source; it isn't dropped here.
                unsafe { display.get_mut() }.dispatch_clients(s)?;
                Ok(PostAction::Continue)
            })
            .map_err(|e| err(&e))?;
        let fd = el.as_fd().as_raw_fd();
        let (el, s) = (RefCell::new(el), server.clone());
        glib_unix::unix_fd_add_local_full(fd, glib::Priority::DEFAULT, glib::IOCondition::IN, move |_, _| {
            let events = {
                let mut s = s.borrow_mut();
                if let Err(e) = el.borrow_mut().dispatch(Some(Duration::ZERO), &mut s) {
                    tracing::error!("the apps' display: {e}");
                }
                s.tidy();
                std::mem::take(&mut s.events)
            };
            events.into_iter().for_each(&tell);
            s.borrow_mut().flush();
            glib::ControlFlow::Continue
        });
        Ok(Self { server, socket })
    }

    /// Asks or tells the server something; what that made happen comes with its next dispatch.
    pub fn with<T>(&self, f: impl FnOnce(&mut Server) -> T) -> T {
        let mut s = self.server.borrow_mut();
        let r = f(&mut s);
        s.flush();
        r
    }
}

impl Server {
    fn new(
        display: &Display<Self>,
        lh: LoopHandle<'static, Self>,
        formats: &[(u32, u64)],
    ) -> Result<Self, smithay::input::keyboard::Error> {
        let dh = display.handle();
        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(&dh, "phone");
        seat.add_keyboard(XkbConfig::default(), 400, 30)?;
        seat.add_pointer();
        seat.add_touch();
        let output = Output::new(
            "phone".into(),
            PhysicalProperties {
                size: (68, 151).into(),
                subpixel: Subpixel::Unknown,
                make: "WadOS".into(),
                model: "Phone".into(),
            },
        );
        output.create_global::<Self>(&dh);
        let primary = PrimarySelectionState::new::<Self>(&dh);
        CursorShapeManagerState::new::<Self>(&dh);
        FractionalScaleManagerState::new::<Self>(&dh);
        IdleInhibitManagerState::new::<Self>(&dh);
        OutputManagerState::new_with_xdg_output::<Self>(&dh);
        SecurityContextState::new::<Self, _>(&dh, trusted);
        SinglePixelBufferState::new::<Self>(&dh);
        ViewporterState::new::<Self>(&dh);
        XdgDecorationState::new::<Self>(&dh);
        text::Text::global(&dh);
        let mut dmabuf = DmabufState::new();
        draw::offer(&mut dmabuf, &dh, formats);
        Ok(Self {
            compositor: CompositorState::new_v6::<Self>(&dh),
            // Nothing on a phone is minimised or has a window menu.
            xdg: XdgShellState::new_with_capabilities::<Self>(
                &dh,
                [WmCapabilities::Fullscreen, WmCapabilities::Maximize],
            ),
            shm: ShmState::new::<Self>(&dh, []),
            data: DataDeviceState::new::<Self>(&dh),
            // wadd's clipboard bridge is one of the phone's own programs; no wadspace reads the clipboard unasked.
            wlr_control: wlr_data_control::DataControlState::new::<Self, _>(&dh, Some(&primary), trusted),
            ext_control: ext_data_control::DataControlState::new::<Self, _>(&dh, Some(&primary), trusted),
            activation: XdgActivationState::new::<Self>(&dh),
            primary,
            dmabuf,
            seats,
            seat,
            output,
            windows: Vec::new(),
            popups: Vec::new(),
            text: text::Text::default(),
            touches: input::Touches::default(),
            events: Vec::new(),
            awake: Vec::new(),
            next: 1,
            size: (360, 800).into(),
            scale: 1.0,
            started: std::time::Instant::now(),
            lh,
            dh,
        })
    }

    fn flush(&mut self) {
        if let Err(e) = self.dh.flush_clients() {
            tracing::warn!("the apps' display: {e}");
        }
    }

    fn now(&self) -> u32 {
        // The protocol's clock: milliseconds, and it goes round.
        self.started.elapsed().as_millis() as u32
    }

    /// The room an app has, and how many pixels a point is.
    pub fn set_size(&mut self, w: i32, h: i32, scale: f64) {
        if (self.size.w, self.size.h) == (w, h) && self.scale == scale {
            return;
        }
        (self.size, self.scale) = ((w, h).into(), scale);
        let px = |v: i32| (f64::from(v) * scale).round() as i32;
        let mode = Mode { size: (px(w), px(h)).into(), refresh: 60_000 };
        self.output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            Some(Scale::Fractional(scale)),
            Some((0, 0).into()),
        );
        self.output.set_preferred(mode);
        for w in &self.windows {
            with_states(w.top.wl_surface(), |st| with_fractional_scale(st, |f| f.set_preferred_scale(scale)));
        }
    }

    /// The room one window has (less, with the keyboard up).
    pub fn set_room(&mut self, id: Id, w: i32, h: i32) {
        let room = Size::from((w.max(1), h.max(1)));
        let Some(i) = self.windows.iter().position(|w| w.id == id) else { return };
        if self.windows[i].room == room {
            return;
        }
        self.windows[i].room = room;
        self.fit(&self.windows[i]);
        // What's on top of it has the same room.
        for c in self.children(id).map(|c| c.id).filter(|c| *c != id).collect::<Vec<_>>() {
            self.set_room(c, w, h);
        }
    }

    /// The size a window should be: all the room, except one that belongs to another.
    fn fit(&self, w: &Window) {
        let (child, size) = (w.is_child(), w.room);
        w.top.with_pending_state(|s| {
            s.bounds = Some(size);
            if child {
                s.size = None;
                s.states.unset(State::Maximized);
            } else {
                s.size = Some(size);
                s.states.set(State::Maximized);
            }
        });
        if w.top.is_initial_configure_sent() {
            w.top.send_pending_configure();
        }
    }

    /// A window asks for the screen to stay on.
    pub fn keeps_on(&self, id: Id) -> bool {
        self.awake.iter().any(|s| self.window_of(s).is_some_and(|w| self.app_of(w) == id))
    }

    pub fn window(&self, id: Id) -> Option<&Window> {
        self.windows.iter().find(|w| w.id == id)
    }

    /// The windows shown on this one, the newest last.
    fn children(&self, id: Id) -> impl Iterator<Item = &Window> {
        let top = self.window(id).map(|w| w.top.wl_surface().clone());
        self.windows.iter().filter(move |w| w.shown && w.top.parent().is_some() && w.top.parent() == top)
    }

    /// Asks a window to close, as its own close button would.
    pub fn close(&self, id: Id) {
        if let Some(w) = self.window(id) {
            w.top.send_close();
        }
    }

    /// The window that's used now; what's typed goes to it (or to the one on top of it).
    pub fn focus(&mut self, id: Option<Id>) {
        for w in &self.windows {
            let on = Some(w.id) == id || (w.is_child() && id.is_some_and(|i| self.children(i).any(|c| c.id == w.id)));
            w.top.with_pending_state(|s| {
                if on {
                    s.states.set(State::Activated)
                } else {
                    s.states.unset(State::Activated)
                };
            });
            if w.top.is_initial_configure_sent() {
                w.top.send_pending_configure();
            }
        }
        let top = id.and_then(|i| self.children(i).last().or_else(|| self.window(i))).map(|w| w.top.clone());
        let surface = top.map(|t| {
            // A menu that's open has the keys.
            self.popups
                .iter()
                .rev()
                .find(|p| p.grab && p.surface.alive() && self.root(p.surface.wl_surface()) == *t.wl_surface())
                .map_or_else(|| t.wl_surface().clone(), |p| p.surface.wl_surface().clone())
        });
        let Some(k) = self.seat.get_keyboard() else { return };
        if k.current_focus() != surface {
            k.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
    }

    /// The window a popup hangs from, through the popups between.
    fn root(&self, s: &WlSurface) -> WlSurface {
        let mut at = s.clone();
        while let Some(up) =
            self.popups.iter().find(|p| *p.surface.wl_surface() == at).and_then(|p| p.surface.get_parent_surface())
        {
            at = up;
        }
        at
    }

    /// The window a surface is a part of.
    fn window_of(&self, s: &WlSurface) -> Option<Id> {
        let mut at = s.clone();
        while let Some(up) = get_parent(&at) {
            at = up;
        }
        let root = self.root(&at);
        self.windows.iter().find(|w| *w.top.wl_surface() == root).map(|w| w.id)
    }

    /// The open app a window is shown in: itself, or the one it's on top of.
    fn app_of(&self, id: Id) -> Id {
        let up = self.window(id).and_then(|w| w.top.parent()).and_then(|p| self.window_of(&p));
        up.map_or(id, |u| if u == id { id } else { self.app_of(u) })
    }

    fn drawn(&mut self, id: Id) {
        let e = Event::Drawn(self.app_of(id));
        if !self.events.contains(&e) {
            self.events.push(e);
        }
    }

    fn tidy(&mut self) {
        self.popups.retain(|p| p.surface.alive());
        self.awake.retain(Resource::is_alive);
        self.text.tidy();
    }

    fn named(&mut self, t: &ToplevelSurface) {
        let (app_id, title) = with_states(t.wl_surface(), |st| {
            let d = st.data_map.get::<XdgToplevelSurfaceData>().and_then(|d| d.lock().ok());
            d.map_or_else(Default::default, |d| {
                (d.app_id.clone().unwrap_or_default(), d.title.clone().unwrap_or_default())
            })
        });
        if let Some(w) = self.windows.iter_mut().find(|w| w.top == *t) {
            (w.app_id, w.title) = (app_id, title);
            self.events.push(Event::Named(w.id));
        }
    }
}

impl IdleInhibitHandler for Server {
    fn inhibit(&mut self, surface: WlSurface) {
        self.awake.push(surface);
    }

    fn uninhibit(&mut self, surface: WlSurface) {
        if let Some(i) = self.awake.iter().position(|s| *s == surface) {
            self.awake.swap_remove(i);
        }
    }
}

impl CompositorHandler for Server {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }

    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        // Every client is put in with a `Who`.
        &client.get_data::<Who>().expect("a client without its data").compositor
    }

    fn commit(&mut self, surface: &WlSurface) {
        if is_sync_subsurface(surface) {
            return;
        }
        let pictured = draw::take(surface);
        if let Some(p) = self.popups.iter().find(|p| p.surface.wl_surface() == surface)
            && !p.surface.is_initial_configure_sent()
            && let Err(e) = p.surface.send_configure()
        {
            tracing::debug!("a popup: {e}");
        }
        if let Some(i) = self.windows.iter().position(|w| w.top.wl_surface() == surface) {
            if !self.windows[i].top.is_initial_configure_sent() {
                self.fit(&self.windows[i]);
                self.windows[i].top.send_configure();
            }
            if pictured && !self.windows[i].shown {
                self.windows[i].shown = true;
                self.output.enter(surface);
                self.events.push(Event::Opened(self.windows[i].id));
            }
        }
        if let Some(id) = self.window_of(surface) {
            self.drawn(id);
        }
    }
}

impl XdgShellHandler for Server {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg
    }

    fn new_toplevel(&mut self, top: ToplevelSurface) {
        let client = top.wl_surface().client();
        let space = client.as_ref().and_then(|c| c.get_data::<Who>()).and_then(|w| w.space.clone());
        let pid = client.and_then(|c| c.get_credentials(&self.dh).ok()).map(|c| c.pid);
        let id = self.next;
        self.next += 1;
        self.windows.push(Window {
            id,
            space,
            app_id: String::new(),
            title: String::new(),
            pid,
            shown: false,
            room: self.size,
            top,
        });
    }

    fn toplevel_destroyed(&mut self, top: ToplevelSurface) {
        let Some(i) = self.windows.iter().position(|w| w.top == top) else { return };
        let up = self.app_of(self.windows[i].id);
        let w = self.windows.remove(i);
        self.events.push(Event::Closed(w.id));
        if up != w.id {
            self.drawn(up);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, positioner: PositionerState) {
        self.position(&surface, positioner);
        self.popups.push(Popup { surface, grab: false });
    }

    fn popup_destroyed(&mut self, surface: PopupSurface) {
        let id = self.window_of(surface.wl_surface());
        self.popups.retain(|p| p.surface != surface);
        let Some(id) = id else { return };
        self.drawn(id);
        // The keys go back to what's under it.
        let had = self.seat.get_keyboard().and_then(|k| k.current_focus());
        if had.as_ref() == Some(surface.wl_surface()) {
            self.focus(Some(self.app_of(id)));
        }
    }

    fn grab(&mut self, surface: PopupSurface, _: WlSeat, _: Serial) {
        if let Some(p) = self.popups.iter_mut().find(|p| p.surface == surface) {
            p.grab = true;
        }
        let focus = Some(surface.wl_surface().clone());
        if let Some(k) = self.seat.get_keyboard() {
            k.set_focus(self, focus, SERIAL_COUNTER.next_serial());
        }
    }

    fn reposition_request(&mut self, surface: PopupSurface, positioner: PositionerState, token: u32) {
        self.position(&surface, positioner);
        surface.send_repositioned(token);
    }

    fn app_id_changed(&mut self, t: ToplevelSurface) {
        self.named(&t);
    }

    fn title_changed(&mut self, t: ToplevelSurface) {
        self.named(&t);
    }

    // An app has all the room there is whatever it asks for; it's only answered.
    // Before its first picture there's nothing to answer: `commit` sends its size.
    fn maximize_request(&mut self, t: ToplevelSurface) {
        answer(&t);
    }
    fn unmaximize_request(&mut self, t: ToplevelSurface) {
        answer(&t);
    }
    fn fullscreen_request(&mut self, t: ToplevelSurface, _: Option<WlOutput>) {
        answer(&t);
    }
    fn unfullscreen_request(&mut self, t: ToplevelSurface) {
        answer(&t);
    }

    fn parent_changed(&mut self, t: ToplevelSurface) {
        let Some(i) = self.windows.iter().position(|w| w.top == t) else { return };
        let up = t.parent().and_then(|p| self.window_of(&p)).and_then(|p| self.window(p)).map(|w| w.room);
        if let Some(room) = up {
            self.windows[i].room = room;
        }
        self.fit(&self.windows[i]);
    }
}

fn answer(t: &ToplevelSurface) {
    if t.is_initial_configure_sent() {
        t.send_configure();
    }
}

impl XdgDecorationHandler for Server {
    // No window on a phone has a title bar of the system's; asked for one, a program at least draws none.
    fn new_decoration(&mut self, t: ToplevelSurface) {
        t.with_pending_state(|s| s.decoration_mode = Some(Decoration::ServerSide));
    }
    fn request_mode(&mut self, t: ToplevelSurface, _: Decoration) {
        self.unset_mode(t);
    }
    fn unset_mode(&mut self, t: ToplevelSurface) {
        t.with_pending_state(|s| s.decoration_mode = Some(Decoration::ServerSide));
        if t.is_initial_configure_sent() {
            t.send_pending_configure();
        }
    }
}

impl SeatHandler for Server {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.seats
    }

    fn focus_changed(&mut self, seat: &Seat<Self>, focused: Option<&WlSurface>) {
        let client = focused.and_then(Resource::client);
        set_data_device_focus(&self.dh, seat, client.clone());
        set_primary_focus(&self.dh, seat, client);
        if self.text.focus(focused) {
            self.events.push(Event::Field(None));
        }
    }

    fn cursor_image(&mut self, _: &Seat<Self>, _: CursorImageStatus) {}
}

impl SecurityContextHandler for Server {
    fn context_created(&mut self, source: SecurityContextListenerSource, context: SecurityContext) {
        let space = context
            .app_id
            .as_deref()
            .filter(|_| context.sandbox_engine.as_deref() == Some(wad_gen::units::SANDBOX_ENGINE))
            .and_then(space_of);
        let r = self.lh.insert_source(source, move |stream, _, s| {
            let who = Who { space: space.clone(), boxed: true, ..Default::default() };
            if let Err(e) = s.dh.insert_client(stream, Arc::new(who)) {
                tracing::warn!("a wadspace's program couldn't connect: {e}");
            }
        });
        if let Err(e) = r {
            tracing::error!("a wadspace's display: {e}");
        }
    }
}

impl XdgActivationHandler for Server {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activation
    }

    fn request_activation(&mut self, _: XdgActivationToken, _: XdgActivationTokenData, surface: WlSurface) {
        if let Some(id) = self.window_of(&surface) {
            self.events.push(Event::Wants(self.app_of(id)));
        }
    }
}

impl FractionalScaleHandler for Server {
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        with_states(&surface, |st| with_fractional_scale(st, |f| f.set_preferred_scale(self.scale)));
    }
}

impl DmabufHandler for Server {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_imported(
        &mut self,
        _: &DmabufGlobal,
        _: smithay::backend::allocator::dmabuf::Dmabuf,
        notifier: ImportNotifier,
    ) {
        // Only formats GTK said it takes are offered; the picture is made when it's shown.
        if notifier.successful::<Self>().is_err() {
            tracing::debug!("a program left before its buffer was made");
        }
    }
}

impl BufferHandler for Server {
    fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}
impl ShmHandler for Server {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl SelectionHandler for Server {
    type SelectionUserData = ();
}
impl DataDeviceHandler for Server {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.data
    }
}
impl PrimarySelectionHandler for Server {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primary
    }
}
impl wlr_data_control::DataControlHandler for Server {
    fn data_control_state(&self) -> &wlr_data_control::DataControlState {
        &self.wlr_control
    }
}
impl ext_data_control::DataControlHandler for Server {
    fn data_control_state(&self) -> &ext_data_control::DataControlState {
        &self.ext_control
    }
}
impl ClientDndGrabHandler for Server {}
impl ServerDndGrabHandler for Server {}
impl OutputHandler for Server {}
impl TabletSeatHandler for Server {}

smithay::delegate_compositor!(Server);
smithay::delegate_cursor_shape!(Server);
smithay::delegate_data_control!(Server);
smithay::delegate_data_device!(Server);
smithay::delegate_dmabuf!(Server);
smithay::delegate_ext_data_control!(Server);
smithay::delegate_fractional_scale!(Server);
smithay::delegate_idle_inhibit!(Server);
smithay::delegate_output!(Server);
smithay::delegate_primary_selection!(Server);
smithay::delegate_seat!(Server);
smithay::delegate_security_context!(Server);
smithay::delegate_shm!(Server);
smithay::delegate_single_pixel_buffer!(Server);
smithay::delegate_viewporter!(Server);
smithay::delegate_xdg_activation!(Server);
smithay::delegate_xdg_decoration!(Server);
smithay::delegate_xdg_shell!(Server);

/// Where a surface's window begins in it (its shadow is outside that).
fn geometry(s: &WlSurface) -> Option<smithay::utils::Rectangle<i32, Logical>> {
    with_states(s, |st| st.cached_state.get::<SurfaceCachedState>().current().geometry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wadspace_is_known_by_its_sandbox() {
        assert_eq!(space_of(&wad_gen::units::sandbox_app_id("study")).as_deref(), Some("study"));
        assert_eq!(space_of("io.wadspaces."), None);
        assert_eq!(space_of("org.example.study"), None);
    }
}
