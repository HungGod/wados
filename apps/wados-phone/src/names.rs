//! Which of the catalog's apps a window is.

use wad_model::{AppId, catalog};

/// The app a window belongs to, from what it calls itself: its id in the
/// catalog, its name, or the last part of a longer name.
pub fn app_of(app_id: &str) -> Option<AppId> {
    let id = app_id.trim_end_matches(".desktop").to_lowercase();
    if id.is_empty() {
        return None;
    }
    // The terminal of every wadspace is foot.
    match id.as_str() {
        "foot" | "footclient" => return Some(AppId::Terminal),
        "code" => return Some(AppId::Vscode),
        _ => {}
    }
    let last = id.rsplit('.').next().unwrap_or(&id);
    let same = |s: &str| {
        let s = s.to_lowercase();
        s == id || s == last || s.replace(' ', "-") == last || s.replace(' ', "") == last
    };
    AppId::ALL.into_iter().find(|a| same(a.as_str()) || same(catalog::app_name(*a)))
}

/// What an open window is called: its app's name, else its own title.
pub fn name_of(app_id: &str, title: &str) -> String {
    if let Some(p) = crate::look::PROGRAMS.iter().find(|p| p.app_id == app_id) {
        return p.name.into();
    }
    match app_of(app_id) {
        Some(a) => catalog::app_name(a).into(),
        None if title.is_empty() => app_id.into(),
        None => title.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_is_known_by_its_name() {
        assert_eq!(app_of("foot"), Some(AppId::Terminal));
        assert_eq!(app_of("org.kde.krita"), Some(AppId::Krita));
        assert_eq!(app_of("obsidian"), Some(AppId::Obsidian));
        assert_eq!(app_of(""), None);
        assert_eq!(app_of("org.example.Nothing"), None);
        assert_eq!(name_of("io.wados.Files", "Home"), "Files");
        assert_eq!(name_of("org.example.Nothing", "Its title"), "Its title");
        assert_eq!(name_of("org.example.Nothing", ""), "org.example.Nothing");
    }
}
