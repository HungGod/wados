//! The windows' pictures, as GTK textures.

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use smithay::backend::allocator::{Buffer, Format, Fourcc, Modifier};
use smithay::reexports::wayland_server::DisplayHandle;
use smithay::reexports::wayland_server::protocol::{wl_buffer::WlBuffer, wl_shm, wl_surface::WlSurface};
use smithay::utils::{Logical, Point, Rectangle, Size};
use smithay::wayland::compositor::{
    BufferAssignment, SubsurfaceCachedState, SurfaceAttributes, SurfaceData, TraversalAction,
    with_surface_tree_downward, with_surface_tree_upward,
};
use smithay::wayland::dmabuf::{DmabufFeedbackBuilder, DmabufState, get_dmabuf};
use smithay::wayland::shell::xdg::{PopupSurface, PositionerState};
use smithay::wayland::shm::with_buffer_contents;
use smithay::wayland::single_pixel_buffer::get_single_pixel_buffer;
use smithay::wayland::viewporter::ViewportCachedState;

use super::{Id, Server, geometry};

/// A surface's picture as it is now.
#[derive(Default)]
struct Picture {
    texture: Option<gdk::Texture>,
    /// Its size on the screen, in points.
    size: Size<f64, Logical>,
    /// The part of it that's shown, when not all of it is.
    src: Option<Rectangle<f64, Logical>>,
    /// The buffer's size in its own points.
    full: Size<f64, Logical>,
}

/// Offers the programs the graphics card's own buffers, where GTK takes them.
pub(super) fn offer(state: &mut DmabufState, dh: &DisplayHandle, formats: &[(u32, u64)]) {
    use std::os::linux::fs::MetadataExt;
    let formats = formats
        .iter()
        .filter_map(|&(code, m)| Some(Format { code: Fourcc::try_from(code).ok()?, modifier: Modifier::from(m) }));
    let formats: Vec<_> = formats.collect();
    let node = (128..136).find_map(|n| std::fs::metadata(format!("/dev/dri/renderD{n}")).ok());
    let (Some(node), false) = (node, formats.is_empty()) else {
        tracing::info!("the apps draw without the graphics card");
        return;
    };
    match DmabufFeedbackBuilder::new(node.st_rdev(), formats).build() {
        Ok(f) => drop(state.create_global_with_default_feedback::<Server>(dh, &f)),
        Err(e) => tracing::warn!("the apps draw without the graphics card: {e}"),
    }
}

/// Takes the new pictures of a surface and the ones in it. Whether it has one.
pub(super) fn take(surface: &WlSurface) -> bool {
    let mut has = false;
    with_surface_tree_downward(
        surface,
        (),
        |_, _, ()| TraversalAction::DoChildren(()),
        |s, st, ()| {
            let is = take_one(st);
            has |= is && s == surface;
        },
        |_, _, ()| true,
    );
    has
}

fn take_one(st: &SurfaceData) -> bool {
    st.data_map.insert_if_missing(|| RefCell::new(Picture::default()));
    let Some(p) = st.data_map.get::<RefCell<Picture>>() else { return false };
    let mut p = p.borrow_mut();
    let (new, scale) = {
        let mut a = st.cached_state.get::<SurfaceAttributes>();
        let a = a.current();
        a.damage.clear();
        (a.buffer.take(), f64::from(a.buffer_scale.max(1)))
    };
    match new {
        Some(BufferAssignment::Removed) => *p = Picture::default(),
        Some(BufferAssignment::NewBuffer(b)) => {
            p.texture = texture(&b);
            if p.texture.is_none() {
                tracing::warn!("a window's picture can't be shown");
                b.release();
            }
        }
        None => {}
    }
    if let Some(t) = &p.texture {
        let full = Size::from((f64::from(t.width()) / scale, f64::from(t.height()) / scale));
        let mut v = st.cached_state.get::<ViewportCachedState>();
        let v = v.current();
        p.full = full;
        p.src = v.src;
        p.size = v.dst.map(|d| d.to_f64()).or(v.src.map(|r| r.size)).unwrap_or(full);
    }
    p.texture.is_some()
}

fn texture(b: &WlBuffer) -> Option<gdk::Texture> {
    if let Ok(d) = get_dmabuf(b) {
        let (size, format) = (d.size(), d.format());
        let mut t = gdk::DmabufTextureBuilder::new()
            .set_display(&gdk::Display::default()?)
            .set_width(u32::try_from(size.w).ok()?)
            .set_height(u32::try_from(size.h).ok()?)
            .set_fourcc(format.code as u32)
            .set_modifier(format.modifier.into())
            .set_n_planes(u32::try_from(d.num_planes()).ok()?);
        for (i, ((fd, offset), stride)) in d.handles().zip(d.offsets()).zip(d.strides()).enumerate() {
            use std::os::fd::AsRawFd;
            let i = u32::try_from(i).ok()?;
            // Safety: `held` below keeps the fds open for as long as the texture lives.
            t = unsafe { t.set_fd(i, fd.as_raw_fd()) }.set_offset(i, offset).set_stride(i, stride);
        }
        let (held, b) = (d.clone(), b.clone());
        // The program gets its buffer back when GTK is done with it.
        let done = move || {
            drop(held);
            b.release();
        };
        // Safety: as above.
        return unsafe { t.build_with_release_func(done) }.map_err(|e| tracing::warn!("a window's buffer: {e}")).ok();
    }
    if let Ok(px) = get_single_pixel_buffer(b) {
        let bytes = glib::Bytes::from(&px.rgba8888());
        return Some(gdk::MemoryTexture::new(1, 1, gdk::MemoryFormat::R8g8b8a8Premultiplied, &bytes, 4).upcast());
    }
    let t = with_buffer_contents(b, |ptr, len, d| {
        let format = match d.format {
            wl_shm::Format::Argb8888 => gdk::MemoryFormat::B8g8r8a8Premultiplied,
            wl_shm::Format::Xrgb8888 => gdk::MemoryFormat::B8g8r8x8,
            _ => return None,
        };
        let (offset, stride) = (usize::try_from(d.offset).ok()?, usize::try_from(d.stride).ok()?);
        let size = stride.checked_mul(usize::try_from(d.height).ok()?)?;
        if d.width <= 0 || size == 0 || stride < usize::try_from(d.width).ok()? * 4 || offset.checked_add(size)? > len {
            return None;
        }
        // Safety: smithay gives the whole pool, `len` long, and the picture is inside it.
        let bytes = glib::Bytes::from(unsafe { std::slice::from_raw_parts(ptr.add(offset), size) });
        Some(gdk::MemoryTexture::new(d.width, d.height, format, &bytes, stride).upcast())
    });
    // The picture is ours now.
    let t = t.ok().flatten()?;
    b.release();
    Some(t)
}

/// The offset of a surface in the one it's part of.
fn place(st: &SurfaceData) -> Point<i32, Logical> {
    if st.role == Some("subsurface") {
        st.cached_state.get::<SubsurfaceCachedState>().current().location
    } else {
        (0, 0).into()
    }
}

/// A surface tree's surfaces, the lowest first, with where each is.
fn tree(root: &WlSurface, at: Point<i32, Logical>, mut f: impl FnMut(&WlSurface, &SurfaceData, Point<i32, Logical>)) {
    with_surface_tree_upward(
        root,
        at,
        |_, st, at| TraversalAction::DoChildren(*at + place(st)),
        |s, st, at| f(s, st, *at + place(st)),
        |_, _, _| true,
    );
}

/// A part of what an app shows: its window, one on top of it, or a menu.
pub(super) struct Layer {
    pub surface: WlSurface,
    /// Where its picture begins (its shadow included).
    pub at: Point<i32, Logical>,
    pub popup: bool,
    /// A window on top of the app's own: what's under it is dimmed and can't be used.
    pub child: bool,
}

impl Server {
    /// What an app shows, the lowest first.
    pub(super) fn layers(&self, id: Id) -> Vec<Layer> {
        let mut out = Vec::new();
        self.add_layers(id, &mut out);
        out
    }

    fn add_layers(&self, id: Id, out: &mut Vec<Layer>) {
        let Some(w) = self.window(id) else { return };
        let surface = w.top.wl_surface().clone();
        let g = geometry(&surface);
        let child = w.is_child();
        let origin: Point<i32, Logical> = match g {
            Some(g) if child => ((w.room.w - g.size.w) / 2, ((w.room.h - g.size.h) / 2).max(0)).into(),
            _ => (0, 0).into(),
        };
        out.push(Layer {
            at: origin - g.map_or_else(Default::default, |g| g.loc),
            surface: surface.clone(),
            popup: false,
            child,
        });
        self.add_popups(&surface, origin, out);
        for c in self.children(id).map(|c| c.id).collect::<Vec<_>>() {
            if c != id {
                self.add_layers(c, out);
            }
        }
    }

    fn add_popups(&self, parent: &WlSurface, origin: Point<i32, Logical>, out: &mut Vec<Layer>) {
        for p in self.popups.iter().filter(|p| p.surface.alive()) {
            if p.surface.get_parent_surface().as_ref() != Some(parent) {
                continue;
            }
            let s = p.surface.wl_surface().clone();
            let at = origin + p.surface.with_pending_state(|s| s.geometry.loc);
            let inset = geometry(&s).map_or_else(Default::default, |g| g.loc);
            out.push(Layer { surface: s.clone(), at: at - inset, popup: true, child: false });
            self.add_popups(&s, at, out);
        }
    }

    /// Where a popup goes: where it asked for, moved as it allows so all of it is on the screen.
    pub(super) fn position(&self, p: &PopupSurface, positioner: PositionerState) {
        let mut off: Point<i32, Logical> = (0, 0).into();
        let mut room = self.size;
        let mut up = p.get_parent_surface();
        while let Some(s) = up {
            let Some(q) = self.popups.iter().find(|q| *q.surface.wl_surface() == s) else {
                // A window on top of an app isn't in the corner.
                if let Some(w) = self.windows.iter().find(|w| *w.top.wl_surface() == s) {
                    room = w.room;
                    let inset = geometry(&s).map_or_else(Default::default, |g| g.loc);
                    if let Some(l) = self.layers(w.id).first() {
                        off += l.at + inset;
                    }
                }
                break;
            };
            off += q.surface.with_pending_state(|s| s.geometry.loc);
            up = q.surface.get_parent_surface();
        }
        let room = Rectangle::new(Point::from((0, 0)) - off, room);
        p.with_pending_state(|s| {
            s.geometry = positioner.get_unconstrained_geometry(room);
            s.positioner = positioner;
        });
    }

    /// Draws an app into the shell's own picture.
    pub fn draw(&self, id: Id, snap: &gtk::Snapshot) {
        let Some(room) = self.window(id).map(|w| w.room) else { return };
        for l in self.layers(id) {
            if l.child {
                let dim = gdk::RGBA::new(0.024, 0.012, 0.047, 0.62);
                snap.append_color(&dim, &graphene::Rect::new(0.0, 0.0, room.w as f32, room.h as f32));
            }
            tree(&l.surface, l.at, |_, st, at| {
                let Some(p) = st.data_map.get::<RefCell<Picture>>() else { return };
                let p = p.borrow();
                let Some(t) = &p.texture else { return };
                let (x, y) = (at.x as f32, at.y as f32);
                let shown = graphene::Rect::new(x, y, p.size.w as f32, p.size.h as f32);
                match p.src {
                    Some(src) if src.size.w > 0.0 && src.size.h > 0.0 => {
                        let (kx, ky) = (p.size.w / src.size.w, p.size.h / src.size.h);
                        let whole = graphene::Rect::new(
                            x - (src.loc.x * kx) as f32,
                            y - (src.loc.y * ky) as f32,
                            (p.full.w * kx) as f32,
                            (p.full.h * ky) as f32,
                        );
                        snap.push_clip(&shown);
                        snap.append_scaled_texture(t, gsk::ScalingFilter::Linear, &whole);
                        snap.pop();
                    }
                    _ => snap.append_texture(t, &shown),
                }
            });
        }
    }

    /// The app is on the screen as it last was: its programs may draw their next picture.
    pub fn presented(&mut self, id: Id) {
        let now = self.now();
        for l in self.layers(id) {
            tree(&l.surface, l.at, |_, st, _| {
                let mut a = st.cached_state.get::<SurfaceAttributes>();
                a.current().frame_callbacks.drain(..).for_each(|c| c.done(now));
            });
        }
    }

    /// What's under a point of an app, and where that surface begins. Nothing under a window on top is reached.
    pub(super) fn under(&self, id: Id, p: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>, bool)> {
        let layers = self.layers(id);
        let lowest = layers.iter().rposition(|l| l.child).unwrap_or(0);
        for l in layers[lowest..].iter().rev() {
            let mut hit = None;
            // The lowest first, so the last one that's hit is the top one.
            tree(&l.surface, l.at, |s, st, at| {
                let at = at.to_f64();
                let q = p - at;
                let inside = st.data_map.get::<RefCell<Picture>>().is_some_and(|p| {
                    let p = p.borrow();
                    p.texture.is_some() && q.x >= 0.0 && q.y >= 0.0 && q.x < p.size.w && q.y < p.size.h
                });
                let takes = {
                    let mut a = st.cached_state.get::<SurfaceAttributes>();
                    a.current().input_region.as_ref().is_none_or(|r| r.contains(q.to_i32_floor()))
                };
                if inside && takes {
                    hit = Some((s.clone(), at));
                }
            });
            if let Some((s, at)) = hit {
                return Some((s, at, l.popup));
            }
        }
        None
    }
}
