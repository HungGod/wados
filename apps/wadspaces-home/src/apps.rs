//! The wadspace's apps: the launchers init put in its Desktop folder
//! (wadspaces-layout: `NN-<launcher>.desktop`, in its design's order).

use std::path::{Path, PathBuf};

use gtk::glib;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub name: String,
    /// An icon's name in the theme, or a file.
    pub icon: String,
    pub launcher: PathBuf,
}

/// One launcher; none for what a home screen doesn't show.
pub fn read(path: &Path) -> Option<App> {
    const GROUP: &str = "Desktop Entry";
    let f = glib::KeyFile::new();
    f.load_from_file(path, glib::KeyFileFlags::NONE).ok()?;
    let is = |k| f.boolean(GROUP, k).unwrap_or(false);
    if f.string(GROUP, "Type").ok()? != "Application" || is("Hidden") || is("NoDisplay") {
        return None;
    }
    Some(App {
        name: f.locale_string(GROUP, "Name", None).ok()?.into(),
        icon: f.string(GROUP, "Icon").map(Into::into).unwrap_or_default(),
        launcher: path.to_path_buf(),
    })
}

/// The apps in `dir`, in its files' order.
pub fn list(dir: &Path) -> Vec<App> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|d| d.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "desktop")).collect())
        .unwrap_or_default();
    paths.sort();
    paths.iter().filter_map(|p| read(p)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launchers_in_the_designs_order() {
        let d = tempfile::tempdir().unwrap();
        let put = |name: &str, text: &str| std::fs::write(d.path().join(name), text).unwrap();
        put("02-b.desktop", "[Desktop Entry]\nType=Application\nName=Notes\nIcon=notes\nExec=b\n");
        put("01-a.desktop", "[Desktop Entry]\nType=Application\nName=Web\nExec=a\n");
        put("03-c.desktop", "[Desktop Entry]\nType=Application\nName=Gone\nNoDisplay=true\nExec=c\n");
        put("04-d.desktop", "not a launcher");
        put("notes.txt", "a file of the person's");
        let apps = list(d.path());
        assert_eq!(apps.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(), ["Web", "Notes"]);
        assert_eq!((apps[0].icon.as_str(), apps[1].icon.as_str()), ("", "notes"));
        assert!(list(&d.path().join("nowhere")).is_empty());
    }
}
