//! What the Builder knows: wadd's wadspaces, whether each is built, and what
//! can be put in one.

use std::collections::HashMap;
use std::path::Path;

use wad_model::variants::{AppVariant, key_kind_of, sign_in_of, variants_of};
use wad_model::{AppId, BuildState, Built, JobKind, JobStatus, Library, Wadspace, catalog};
use wad_proto::Event;

#[derive(Default)]
pub struct State {
    pub library: Library,
    /// It has said what there is.
    pub there: bool,
    builds: HashMap<String, BuildState>,
    /// The builds that are going, and how far (0 to 1).
    going: HashMap<String, f64>,
}

/// How a wadspace's build is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum How {
    Built,
    /// It has never been, or what's in it changed since.
    Not {
        changed: bool,
    },
    Going(f64),
}

/// What an event means for what's shown.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    Nothing,
    Redraw,
    /// Only how far a build is.
    Progress(String),
    Say(String),
}

impl State {
    pub fn live(&self) -> Vec<&Wadspace> {
        let mut l: Vec<_> = self.library.wadspaces.iter().filter(|w| !w.is_trashed()).collect();
        l.sort_by_key(|w| w.order);
        l
    }

    pub fn get(&self, id: &str) -> Option<&Wadspace> {
        self.library.wadspaces.iter().find(|w| w.id == id && !w.is_trashed())
    }

    pub fn how(&self, id: &str) -> How {
        if let Some(p) = self.going.get(id) {
            return How::Going(*p);
        }
        match self.builds.get(id).map(|b| b.built) {
            Some(Built::Built) => How::Built,
            b => How::Not { changed: b == Some(Built::Update) },
        }
    }

    /// Its build was asked for: it's going, as far as anyone here is told.
    pub fn started(&mut self, id: &str) {
        self.going.entry(id.to_owned()).or_insert(0.0);
    }

    pub fn stopped(&mut self, id: &str) {
        self.going.remove(id);
    }

    pub fn apply(&mut self, e: Event) -> News {
        match e {
            Event::Library(l) => {
                (self.library, self.there) = (*l, true);
                News::Redraw
            }
            Event::Wadspace(w) => {
                match self.library.wadspaces.iter_mut().find(|x| x.id == w.id) {
                    Some(x) => *x = *w,
                    None => self.library.wadspaces.push(*w),
                }
                News::Redraw
            }
            Event::WadspaceGone { id } => {
                self.library.wadspaces.retain(|w| w.id != id);
                News::Redraw
            }
            Event::Build(b) => {
                // Its job ends just before its image is there.
                if b.job.is_none() {
                    self.going.remove(&b.id);
                }
                self.builds.insert(b.id, b.state);
                News::Redraw
            }
            Event::Job { job } => {
                let j = job.job;
                let (Some(id), JobKind::Build) = (j.subject, j.kind) else { return News::Nothing };
                match j.status {
                    JobStatus::Queued | JobStatus::Running => {
                        let new = self.going.insert(id.clone(), j.progress).is_none();
                        if new { News::Redraw } else { News::Progress(id) }
                    }
                    JobStatus::Done => News::Nothing,
                    JobStatus::Error => {
                        self.going.remove(&id);
                        News::Say(j.error.unwrap_or_else(|| "It couldn\u{2019}t be built".into()))
                    }
                    JobStatus::Cancelled => {
                        self.going.remove(&id);
                        News::Redraw
                    }
                }
            }
            _ => News::Nothing,
        }
    }
}

/// An app can be put in a wadspace on this kind of machine.
fn runs_here(a: AppId) -> bool {
    // Valve makes Steam for Intel's and AMD's processors only.
    catalog::packaged(a) && !(cfg!(target_arch = "aarch64") && a == AppId::Steam)
}

/// The apps there are to choose from, by kind; one that's in it already is there whatever it is.
pub fn apps(w: &Wadspace) -> Vec<(&'static str, Vec<&'static catalog::CatalogApp>)> {
    let mut kinds: Vec<(&'static str, Vec<&'static catalog::CatalogApp>)> = vec![];
    for a in catalog::apps().iter().filter(|a| a.id != AppId::Terminal) {
        if !runs_here(a.id) && !w.has_app(a.id) {
            continue;
        }
        match kinds.iter_mut().find(|(k, _)| *k == a.category) {
            Some((_, l)) => l.push(a),
            None => kinds.push((&a.category, vec![a])),
        }
    }
    kinds
}

/// The first sentence of an app's words.
pub fn short(s: &str) -> &str {
    s.split_once([':', '.']).map_or(s, |(a, _)| a)
}

/// The names of what's in it: "WadBrowser, VS Code".
pub fn inside(w: &Wadspace) -> String {
    let l: Vec<_> = w.chosen_apps().filter(|a| *a != AppId::Terminal).map(catalog::app_name).collect();
    if l.is_empty() { "Only the Terminal".into() } else { l.join(", ") }
}

/// What in it signs in, and with which key (its id and name).
pub fn sign_ins(w: &Wadspace) -> Vec<(AppVariant, Option<(String, String)>)> {
    w.apps
        .iter()
        .flat_map(|a| variants_of(w, a.app))
        .filter(|v| key_kind_of(v).is_some())
        .map(|v| {
            let k = sign_in_of(w, &v).map(|s| (s.key.id, s.key.name));
            (v, k)
        })
        .collect()
}

/// The person's folders, by name: the ones a wadspace could be given.
pub fn folders(home: &Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    l.sort_by_key(|n| n.to_lowercase());
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_apps_words_are_short() {
        assert_eq!(short("Lay out levels: layers. More."), "Lay out levels");
        assert_eq!(short("A code editor"), "A code editor");
    }

    #[test]
    fn what_cant_be_built_isnt_offered() {
        assert!(!runs_here(AppId::Obs) && runs_here(AppId::Wadbrowser));
    }

    #[test]
    fn a_build_asked_for_is_going() {
        let mut s = State::default();
        assert_eq!(s.how("a"), How::Not { changed: false });
        s.started("a");
        assert_eq!(s.how("a"), How::Going(0.0));
        s.stopped("a");
        assert_eq!(s.how("a"), How::Not { changed: false });
    }
}
