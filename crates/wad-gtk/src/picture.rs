//! A wadspace's picture, drawn: a wallpaper filling its widget (cover, as the
//! spike's `Wallpaper.svelte`), or cut out as a wadspace's icon says
//! (`IconPicture.svelte`, wad_model::look): the picture as it fills a 16:10
//! screen, zoomed and moved so the square the icon asks for fills the widget.
//!
//! Pictures are WadSpaces' own (`/wallpapers/art/<name>.svg`, from its
//! assets) or files on the machine (`~/Pictures/…`, a path). SVGs are drawn
//! at the size they're shown, on the screen's scale, so they stay sharp;
//! drawings are cached.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};
use wad_model::{IconLook, Wallpaper};

/// Where a wallpaper's picture is on this machine.
pub fn resolve(value: &str) -> Option<PathBuf> {
    if value.split('/').any(|p| p == "..") {
        return None;
    }
    if value.starts_with("/wallpapers/")
        || value.starts_with("/apps/")
        || value.starts_with("/icons/")
        || value.starts_with("/brand/")
    {
        return crate::assets::path(value.trim_start_matches('/'));
    }
    let p = match value.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME")?).join(rest),
        None => PathBuf::from(value),
    };
    (p.is_absolute() && p.is_file()).then_some(p)
}

/// A drawing of a picture: (file, pixel width bucket).
/// A drawing: its file, the width it's drawn at, and the file's change time
/// and size (a file replaced under the same name is drawn again).
type Key = (PathBuf, u32, Option<(std::time::SystemTime, u64)>);

thread_local! {
    static DRAWN: RefCell<HashMap<Key, Option<gdk::Texture>>> = RefCell::default();
    static SVG_SIZE: RefCell<HashMap<PathBuf, Option<(f32, f32)>>> = RefCell::default();
}

const CACHE_MAX: usize = 96;

fn is_svg(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// An SVG's own size (its viewBox).
fn svg_size(p: &Path) -> Option<(f32, f32)> {
    if let Some(s) = SVG_SIZE.with(|c| c.borrow().get(p).copied()) {
        return s;
    }
    let size = std::fs::read_to_string(p).ok().and_then(|text| {
        let tree = resvg::usvg::Tree::from_str(&text, &resvg::usvg::Options::default()).ok()?;
        Some((tree.size().width(), tree.size().height()))
    });
    SVG_SIZE.with(|c| c.borrow_mut().insert(p.to_path_buf(), size));
    size
}

/// The picture at `p`, drawn about `px_wide` pixels wide: an SVG at that
/// width, a photo no wider than that (nor than it is; 0: as it is).
pub fn texture(p: &Path, px_wide: u32) -> Option<gdk::Texture> {
    // In steps, so a resize doesn't redraw every frame: SVGs 64 px, photos 256.
    let bucket = if is_svg(p) {
        px_wide.clamp(64, 8192).div_ceil(64) * 64
    } else if px_wide == 0 {
        0
    } else {
        px_wide.clamp(256, 8192).div_ceil(256) * 256
    };
    let stamp = std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let key = (p.to_path_buf(), bucket, stamp);
    if let Some(t) = DRAWN.with(|d| d.borrow().get(&key).cloned()) {
        return t;
    }
    let made = if is_svg(p) { draw_svg(p, bucket) } else { load_photo(p, bucket) };
    DRAWN.with(|d| {
        let mut d = d.borrow_mut();
        if d.len() >= CACHE_MAX {
            d.clear();
        }
        d.insert(key, made.clone());
    });
    made
}

/// A photo, decoded at `px_wide` (0, or wider than it is: as it is), upright
/// as its camera said.
fn load_photo(p: &Path, px_wide: u32) -> Option<gdk::Texture> {
    use gtk::gdk_pixbuf::Pixbuf;
    let (_, w, _) = Pixbuf::file_info(p)?;
    let pb = if px_wide == 0 || w <= px_wide as i32 {
        Pixbuf::from_file(p).ok()?
    } else {
        Pixbuf::from_file_at_scale(p, px_wide as i32, -1, true).ok()?
    };
    let pb = pb.apply_embedded_orientation().unwrap_or(pb);
    let format = if pb.has_alpha() { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    Some(
        gdk::MemoryTexture::new(pb.width(), pb.height(), format, &pb.read_pixel_bytes(), pb.rowstride() as usize)
            .upcast(),
    )
}

fn draw_svg(p: &Path, px_wide: u32) -> Option<gdk::Texture> {
    use resvg::{tiny_skia, usvg};
    let text = std::fs::read_to_string(p).ok()?;
    let tree = usvg::Tree::from_str(&text, &usvg::Options::default()).ok()?;
    let (w, h) = (tree.size().width(), tree.size().height());
    let k = px_wide as f32 / w;
    let (pw, ph) = (px_wide, ((h * k).ceil() as u32).max(1));
    let mut pm = tiny_skia::Pixmap::new(pw, ph)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pm.as_mut());
    let bytes = glib::Bytes::from_owned(pm.take());
    Some(
        gdk::MemoryTexture::new(
            pw as i32,
            ph as i32,
            gdk::MemoryFormat::R8g8b8a8Premultiplied,
            &bytes,
            pw as usize * 4,
        )
        .upcast(),
    )
}

/// A picture's own aspect (width over height), without drawing it.
fn aspect(p: &Path) -> Option<f32> {
    if is_svg(p) {
        let (w, h) = svg_size(p)?;
        return (h > 0.0).then(|| w / h);
    }
    // A small decode: upright, as it's drawn.
    let t = texture(p, 256)?;
    (t.height() > 0).then(|| t.width() as f32 / t.height() as f32)
}

/// Draws `p` covering `dest` (cut to it), sharp at `scale`.
fn draw_cover(s: &gtk::Snapshot, p: &Path, dest: &graphene::Rect, scale: f32) {
    let Some(a) = aspect(p) else { return };
    // The picture's size covering dest.
    let (mut w, mut h) = (dest.width(), dest.width() / a);
    if h < dest.height() {
        h = dest.height();
        w = h * a;
    }
    let Some(t) = texture(p, (w * scale).ceil() as u32) else { return };
    let at = graphene::Rect::new(dest.x() + (dest.width() - w) / 2.0, dest.y() + (dest.height() - h) / 2.0, w, h);
    s.push_clip(dest);
    s.append_texture(&t, &at);
    s.pop();
}

/// A picture covering a size exactly, as a phone keeps it: only the part that's shown.
type Cut = (PathBuf, i32, i32, Option<(std::time::SystemTime, u64)>);

thread_local! {
    static CUTS: RefCell<HashMap<Cut, Option<gdk::Texture>>> = RefCell::default();
    static WAITING: RefCell<HashMap<Cut, Vec<glib::WeakRef<gtk::Widget>>>> = RefCell::default();
}

/// `p` covering `w` × `h` pixels, on a phone: made on a thread of its own, as
/// a wallpaper takes longer than a frame there. None until there's one, a rough
/// one first when it takes long; then `who` is drawn again. What was made is kept
/// for the next start.
fn cut(p: &Path, w: i32, h: i32, who: &gtk::Widget) -> Option<gdk::Texture> {
    let stamp = std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let key: Cut = (p.to_path_buf(), w.clamp(1, 4096), h.clamp(1, 4096), stamp);
    if let Some(t) = CUTS.with(|c| c.borrow().get(&key).cloned()) {
        // A rough one: who's shown it is told of the right one too.
        WAITING.with(|m| {
            if let Some(l) = m.borrow_mut().get_mut(&key)
                && !l.iter().any(|w| w.upgrade().as_ref() == Some(who))
            {
                l.push(who.downgrade());
            }
        });
        return t;
    }
    let first = WAITING.with(|m| {
        let mut m = m.borrow_mut();
        let l = m.entry(key.clone()).or_default();
        l.push(who.downgrade());
        l.len() == 1
    });
    if first {
        glib::spawn_future_local(async move {
            let k = key.clone();
            let (tx, rx) = async_channel::bounded(2);
            gtk::gio::spawn_blocking(move || {
                let (p, w, h) = (&k.0, k.1, k.2);
                let file = kept(p, w, h);
                if let Some(t) = file.as_deref().and_then(|f| read_kept(f, w, h)) {
                    return drop(tx.send_blocking(Some(t)));
                }
                if w.max(h) >= ROUGH_FROM {
                    let _ = tx.send_blocking(cut_now(p, (w / 8).max(1), (h / 8).max(1)));
                }
                let made = cut_now(p, w, h);
                if let (Some(f), Some(t)) = (file, &made) {
                    keep(&f, t);
                }
                let _ = tx.send_blocking(made);
            });
            while let Ok(made) = rx.recv().await {
                CUTS.with(|c| {
                    let mut c = c.borrow_mut();
                    if c.len() >= CACHE_MAX {
                        c.clear();
                    }
                    c.insert(key.clone(), made);
                });
                WAITING.with(|m| {
                    let m = m.borrow();
                    let who = m.get(&key).into_iter().flatten();
                    who.filter_map(glib::WeakRef::upgrade).for_each(|w| w.queue_draw());
                });
            }
            WAITING.with(|m| m.borrow_mut().remove(&key));
        });
    }
    None
}

/// The least a side has to be for a rough one to be worth it.
const ROUGH_FROM: i32 = 600;
/// How many are kept between starts.
const KEPT_MAX: usize = 60;

/// Where a big one is kept: known by what's in its file, so another picture under the same name is another one.
fn kept(p: &Path, w: i32, h: i32) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    if w.max(h) < ROUGH_FROM {
        return None;
    }
    let mut d = std::hash::DefaultHasher::new();
    std::fs::read(p).ok()?.hash(&mut d);
    Some(glib::user_cache_dir().join("wados/pictures").join(format!("{:016x}-{w}x{h}", d.finish())))
}

fn read_kept(f: &Path, w: i32, h: i32) -> Option<gdk::Texture> {
    let b = std::fs::read(f).ok()?;
    let stride = w as usize * 4;
    (b.len() == stride * h as usize).then(|| {
        let b = glib::Bytes::from_owned(b);
        gdk::MemoryTexture::new(w, h, gdk::MemoryFormat::R8g8b8a8Premultiplied, &b, stride).upcast()
    })
}

fn keep(f: &Path, t: &gdk::Texture) {
    let mut d = gdk::TextureDownloader::new(t);
    d.set_format(gdk::MemoryFormat::R8g8b8a8Premultiplied);
    let (b, stride) = d.download_bytes();
    // One of another size would never be read.
    if stride != t.width() as usize * 4 || !f.to_string_lossy().ends_with(&format!("-{}x{}", t.width(), t.height())) {
        return;
    }
    let Some(dir) = f.parent() else { return };
    let made = std::fs::create_dir_all(dir).and_then(|()| {
        let new = f.with_extension("new");
        std::fs::write(&new, &b)?;
        std::fs::rename(new, f)
    });
    if let Err(e) = made {
        return tracing::debug!("a picture isn't kept: {e}");
    }
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<_> = all.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    all.sort();
    for (_, old) in all.iter().rev().skip(KEPT_MAX) {
        let _ = std::fs::remove_file(old);
    }
}

fn cut_now(p: &Path, w: i32, h: i32) -> Option<gdk::Texture> {
    use resvg::{tiny_skia, usvg};
    let (fw, fh) = (w as f32, h as f32);
    if is_svg(p) {
        let text = std::fs::read_to_string(p).ok()?;
        let tree = usvg::Tree::from_str(&text, &usvg::Options::default()).ok()?;
        let (sw, sh) = (tree.size().width(), tree.size().height());
        let k = (fw / sw).max(fh / sh);
        let at = tiny_skia::Transform::from_scale(k, k).post_translate((fw - sw * k) / 2.0, (fh - sh * k) / 2.0);
        let mut pm = tiny_skia::Pixmap::new(w as u32, h as u32)?;
        resvg::render(&tree, at, &mut pm.as_mut());
        let bytes = glib::Bytes::from_owned(pm.take());
        let format = gdk::MemoryFormat::R8g8b8a8Premultiplied;
        return Some(gdk::MemoryTexture::new(w, h, format, &bytes, w as usize * 4).upcast());
    }
    use gtk::gdk_pixbuf::Pixbuf;
    let (_, pw, ph) = Pixbuf::file_info(p)?;
    // Sideways ones are turned after, so it's wide enough either way up.
    let k = (fw / pw.min(ph) as f32).max(fh / pw.min(ph) as f32).min(1.0);
    let pb = Pixbuf::from_file_at_scale(p, ((pw as f32 * k).ceil() as i32).max(1), -1, true).ok()?;
    let pb = pb.apply_embedded_orientation().unwrap_or(pb);
    let k = (fw / pb.width() as f32).max(fh / pb.height() as f32);
    let (cw, ch) = ((fw / k).floor().max(1.0) as i32, (fh / k).floor().max(1.0) as i32);
    let pb = pb.new_subpixbuf((pb.width() - cw) / 2, (pb.height() - ch) / 2, cw.min(pb.width()), ch.min(pb.height()));
    let format = if pb.has_alpha() { gdk::MemoryFormat::R8g8b8a8 } else { gdk::MemoryFormat::R8g8b8 };
    let bytes = pb.read_pixel_bytes();
    Some(gdk::MemoryTexture::new(pb.width(), pb.height(), format, &bytes, pb.rowstride() as usize).upcast())
}

/// A colour as CSS gives it ("#123456", "rgb(…)").
fn color(value: &str) -> Option<gdk::RGBA> {
    gdk::RGBA::parse(value).ok()
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Picture {
        pub wallpaper: RefCell<Wallpaper>,
        pub crop: RefCell<Option<IconLook>>,
        pub radius: Cell<f32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Picture {
        const NAME: &'static str = "WadPicture";
        type Type = super::Picture;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Picture {}

    impl WidgetImpl for Picture {
        fn snapshot(&self, s: &gtk::Snapshot) {
            let w = self.obj();
            let (width, height) = (w.width() as f32, w.height() as f32);
            if width <= 0.0 || height <= 0.0 {
                return;
            }
            let bounds = graphene::Rect::new(0.0, 0.0, width, height);
            let r = self.radius.get();
            let rounded = r > 0.0;
            if rounded {
                s.push_rounded_clip(&gsk::RoundedRect::from_rect(bounds, r));
            }
            match &*self.wallpaper.borrow() {
                Wallpaper::Empty => {}
                Wallpaper::Color { value } => {
                    if let Some(c) = color(value) {
                        s.append_color(&c, &bounds);
                    }
                }
                Wallpaper::Image { value } => {
                    if let Some(p) = resolve(value) {
                        let scale = w.scale_factor() as f32;
                        let dest = match &*self.crop.borrow() {
                            // The picture as it fills a 16:10 screen, zoomed,
                            // moved so (x, y) is in the middle of this square.
                            Some(icon) => {
                                let (cw, ch) = (
                                    wad_model::look::ICON_ASPECT as f32 * icon.zoom as f32 * width,
                                    icon.zoom as f32 * height,
                                );
                                graphene::Rect::new(
                                    width / 2.0 - icon.x as f32 * cw,
                                    height / 2.0 - icon.y as f32 * ch,
                                    cw,
                                    ch,
                                )
                            }
                            None => bounds,
                        };
                        s.push_clip(&bounds);
                        if crate::phone::is() {
                            let px = |v: f32| (v * scale).round() as i32;
                            if let Some(t) = cut(&p, px(dest.width()), px(dest.height()), w.upcast_ref()) {
                                s.append_texture(&t, &dest);
                            }
                        } else {
                            draw_cover(s, &p, &dest, scale);
                        }
                        s.pop();
                    }
                }
            }
            if rounded {
                s.pop();
            }
        }
    }
}

glib::wrapper! {
    /// A wallpaper filling the widget, or a wadspace's icon cut out of one.
    pub struct Picture(ObjectSubclass<imp::Picture>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Picture {
    /// `wallpaper` covering the widget, its corners `radius` round.
    pub fn new(wallpaper: &Wallpaper, radius: f32) -> Self {
        let me: Self = glib::Object::new();
        me.imp().radius.set(radius);
        me.set_wallpaper(wallpaper);
        me
    }

    /// A wadspace's icon: `wallpaper` cut out as `icon` says.
    pub fn icon(wallpaper: &Wallpaper, icon: &IconLook, radius: f32) -> Self {
        let me = Self::new(wallpaper, radius);
        me.set_crop(Some(icon));
        me
    }

    pub fn set_wallpaper(&self, wallpaper: &Wallpaper) {
        if *self.imp().wallpaper.borrow() != *wallpaper {
            *self.imp().wallpaper.borrow_mut() = wallpaper.clone();
            self.queue_draw();
        }
    }

    pub fn set_crop(&self, icon: Option<&IconLook>) {
        *self.imp().crop.borrow_mut() = icon.cloned();
        self.queue_draw();
    }

    pub fn set_radius(&self, r: f32) {
        self.imp().radius.set(r);
        self.queue_draw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::gdk_pixbuf::{Colorspace, Pixbuf};

    fn photo(path: &Path, w: i32, h: i32, grey: u32) {
        let pb = Pixbuf::new(Colorspace::Rgb, false, 8, w, h).unwrap();
        pb.fill(grey << 24 | grey << 16 | grey << 8 | 0xff);
        pb.savev(path, "png", &[]).unwrap();
    }

    #[test]
    fn a_big_one_is_kept_as_it_was() {
        let dir = std::env::temp_dir().join(format!("wad-gtk-kept-{}", std::process::id()));
        let f = dir.join("0-4x2");
        let px: Vec<u8> = (0..32).map(|i| if i % 4 == 3 { 255 } else { i }).collect();
        let b = glib::Bytes::from_owned(px.clone());
        let t = gdk::MemoryTexture::new(4, 2, gdk::MemoryFormat::R8g8b8a8Premultiplied, &b, 16).upcast();
        keep(&f, &t);
        assert_eq!(std::fs::read(&f).unwrap(), px);
        let back = read_kept(&f, 4, 2).unwrap();
        assert_eq!((back.width(), back.height()), (4, 2));
        assert!(read_kept(&f, 5, 2).is_none(), "not of that size");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_photo_is_decoded_no_wider_than_it_s_shown_and_again_when_it_changes() {
        let dir = std::env::temp_dir().join(format!("wad-gtk-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("big.png");
        photo(&p, 2000, 1000, 0x20);
        // A tile 300 px wide: decoded in its step (512), not at 2000.
        let small = texture(&p, 300).unwrap();
        assert_eq!((small.width(), small.height()), (512, 256));
        // As it is, and never wider than it is.
        assert_eq!(texture(&p, 0).unwrap().width(), 2000);
        assert_eq!(texture(&p, 4000).unwrap().width(), 2000);
        // Replaced under the same name (another size): drawn again, not the old one.
        std::thread::sleep(std::time::Duration::from_millis(20));
        photo(&p, 400, 400, 0xe0);
        assert_eq!(texture(&p, 0).unwrap().width(), 400);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
