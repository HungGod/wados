//! What the launcher shows, worked out from what wadd says (no GTK): its tabs
//! (Recent, All, Running, Work, Gaming, then the tags), each tab's wadspaces
//! (in every one, what's running comes first), the ones a few letters find,
//! which tab it opens on, and the ways to open the card in focus.

use wad_model::{Category, Opens, Tag, Wadspace};

/// Recent's length: the five launched most lately.
pub const RECENT: usize = 5;

/// One of the launcher's tabs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Tab {
    /// The five launched most lately.
    Recent,
    /// Every one.
    All,
    /// What's running now.
    Running,
    Work,
    Gaming,
    /// One of the library's tags (its id).
    Tag(String),
}

impl Tab {
    /// Its id, as `wadsctl home` says it (the spike's: `tag:<id>` for a tag).
    pub fn id(&self) -> String {
        match self {
            Tab::All => "all".into(),
            Tab::Running => "running".into(),
            Tab::Recent => "recent".into(),
            Tab::Work => "work".into(),
            Tab::Gaming => "gaming".into(),
            Tab::Tag(t) => format!("tag:{t}"),
        }
    }

    pub fn parse(s: &str) -> Option<Tab> {
        Some(match s {
            "all" => Tab::All,
            "running" => Tab::Running,
            "recent" => Tab::Recent,
            "work" => Tab::Work,
            "gaming" => Tab::Gaming,
            _ => Tab::Tag(s.strip_prefix("tag:")?.to_string()),
        })
    }

    /// What it says on the bar.
    pub fn label(&self, tags: &[Tag]) -> String {
        match self {
            Tab::All => "All".into(),
            Tab::Running => "Running".into(),
            Tab::Recent => "Recent".into(),
            Tab::Work => "Work".into(),
            Tab::Gaming => "Gaming".into(),
            Tab::Tag(id) => tags.iter().find(|t| &t.id == id).map(|t| t.name.clone()).unwrap_or_else(|| id.clone()),
        }
    }
}

/// One of the machine's wadspaces, as the launcher sorts them.
#[derive(Debug, Clone, PartialEq)]
pub struct Space {
    pub id: String,
    pub name: String,
    /// Its launcher tab (Work or Gaming).
    pub category: Category,
    /// Its tag's id (General's when it has none).
    pub tag: String,
    /// When it was last launched (its run's start, if that's later), ms; 0 never.
    pub launched: i64,
    pub running: bool,
}

/// The tabs: Recent, All and Running, then Work, Gaming and the tags made (General isn't one).
pub fn tabs(tags: &[Tag]) -> Vec<Tab> {
    let mut out = vec![Tab::Recent, Tab::All, Tab::Running, Tab::Work, Tab::Gaming];
    out.extend(tags.iter().filter(|t| t.id != wad_model::tags::GENERAL_ID).map(|t| Tab::Tag(t.id.clone())));
    out
}

fn latest_first(list: &mut [&Space]) {
    // Stable: ones launched at the same time keep their order.
    list.sort_by_key(|a| std::cmp::Reverse(a.launched));
}

/// What's running, the latest launched first.
pub fn running(spaces: &[Space]) -> Vec<&Space> {
    let mut out: Vec<&Space> = spaces.iter().filter(|x| x.running).collect();
    latest_first(&mut out);
    out
}

/// The five launched most lately (running or not), the latest first.
pub fn recent(spaces: &[Space]) -> Vec<&Space> {
    let mut out: Vec<&Space> = spaces.iter().filter(|x| x.launched > 0).collect();
    latest_first(&mut out);
    out.truncate(RECENT);
    out
}

/// The running ones first, then the rest, each in the order they came.
pub fn running_first(list: Vec<&Space>) -> Vec<&Space> {
    let (mut on, off): (Vec<&Space>, Vec<&Space>) = list.into_iter().partition(|x| x.running);
    on.extend(off);
    on
}

/// A tab's wadspaces (`spaces` in the library's order), running ones first.
pub fn spaces_of<'a>(tab: &Tab, spaces: &'a [Space]) -> Vec<&'a Space> {
    match tab {
        Tab::Running => running(spaces),
        Tab::All => running_first(spaces.iter().collect()),
        Tab::Recent => running_first(recent(spaces)),
        Tab::Work => running_first(spaces.iter().filter(|x| x.category == Category::Work).collect()),
        Tab::Gaming => running_first(spaces.iter().filter(|x| x.category == Category::Gaming).collect()),
        Tab::Tag(t) => running_first(spaces.iter().filter(|x| &x.tag == t).collect()),
    }
}

/// The ones `words` finds, on any tab: those whose name starts so first,
/// then a word of it, then any part.
pub fn find<'a>(words: &str, spaces: &'a [Space]) -> Vec<&'a Space> {
    let q = words.trim().to_lowercase();
    let rank = |x: &&Space| {
        let n = x.name.to_lowercase();
        if n.starts_with(&q) {
            Some(0)
        } else if n.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(&q)) {
            Some(1)
        } else {
            n.contains(&q).then_some(2)
        }
    };
    let mut out: Vec<&Space> = spaces.iter().filter(|x| rank(x).is_some()).collect();
    out.sort_by_key(rank);
    out
}

/// Where it opens: on Recent; with nothing launched yet, All.
pub fn opens_on(spaces: &[Space]) -> Tab {
    if spaces.iter().any(|x| x.launched > 0) { Tab::Recent } else { Tab::All }
}

/// The tab shown: `view` while it's still one of `tabs` (a tag deleted: All).
pub fn shown(view: &Tab, tabs: &[Tab]) -> Tab {
    if tabs.contains(view) { view.clone() } else { Tab::All }
}

// ------------------------------------------------------------ its buttons

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActId {
    /// Open (Show, if it's running): as it's set to.
    Launch,
    /// The whole screen, when it's set to open another way.
    Screen,
    /// In a window on the desktop.
    Window,
    /// Sharing the screen with another.
    Split,
    /// On the second display.
    Display,
    Focus,
    /// Its streams' menu.
    Stream,
    /// Another machine's: copy it to this one.
    Copy,
}

/// One of the round buttons under the card in focus.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub id: ActId,
    /// Its name, under it.
    pub label: &'static str,
    /// Its tooltip.
    pub hint: String,
    /// A lucide icon.
    pub icon: &'static str,
    pub primary: bool,
}

/// Another machine's card's buttons (`peer` its name): Launch (it streams
/// from there, privately, into a window here), Focus (which runs here: it
/// asks to copy it first) and Copy here.
pub fn peer_actions(name: &str, peer: &str) -> Vec<Action> {
    let act = |id, label, hint: String, icon| Action { id, label, hint, icon, primary: false };
    vec![
        Action { primary: true, ..act(ActId::Launch, "Launch", format!("Stream {name} here from {peer}"), "play") },
        act(ActId::Focus, "Focus", format!("Focus runs here: copy {name} to this machine first"), "timer"),
        act(ActId::Copy, "Copy here", "Copy it to this machine".into(), "download"),
    ]
}

/// What a tab with nothing in it says: its title and what to do. `on`:
/// another machine's name (none: this one's).
pub fn empty_text(view: &Tab, tags: &[Tag], on: Option<&str>) -> (String, &'static str) {
    match (view, on) {
        (Tab::Running, None) => ("Nothing’s running".into(), "Launch one from Recent or a tag."),
        (Tab::Running, Some(m)) => (format!("Nothing’s running from {m}"), "Launch one from Recent or a tag."),
        (Tab::Recent, None) => ("Nothing launched yet".into(), "The ones you launch show here."),
        (Tab::Recent, Some(m)) => (format!("Nothing launched from {m} yet"), "The ones you launch show here."),
        (Tab::All, None) => ("No wadspaces yet".into(), "Make one on the desktop: right-click it, or Ctrl+N."),
        (Tab::All, Some(m)) => (format!("No wadspaces on {m}"), "Pick this machine."),
        (t, None) => {
            (format!("No {} wadspaces yet", t.label(tags)), "Make one on the desktop: right-click it, or Ctrl+N.")
        }
        (t, Some(m)) => (format!("No {} wadspaces on {m}", t.label(tags)), "Pick another tag, or this machine."),
    }
}

/// What the launcher says while another machine's wadspaces haven't come:
/// asking it, or why it didn't answer.
pub fn peer_wait_text(peer: &str, error: Option<&str>) -> (String, String) {
    match error {
        None => (format!("Asking {peer} for its wadspaces"), "Over your tailnet.".into()),
        Some(why) => (format!("{peer} didn’t answer"), format!("{why}. Pick this machine, or try again later.")),
    }
}

/// The ways to open the card in focus, of `displays` displays: as it's set
/// to, first, and then the others.
pub fn actions(x: &Wadspace, running: bool, displays: usize) -> Vec<Action> {
    let name = &x.name;
    let act = |id, label, hint: String, icon| Action { id, label, hint, icon, primary: false };
    let open = if running { "Show" } else { "Open" };
    let how = match x.opens {
        _ if running => "bring it up".into(),
        Opens::Screen => "the whole screen".into(),
        Opens::Window => "in a window on the desktop".into(),
        Opens::Focus { minutes } => format!("in focus for {}", crate::overlays::focus::preset_words(minutes)),
    };
    let mut out = vec![Action { primary: true, ..act(ActId::Launch, open, format!("{open} {name}: {how}"), "play") }];
    if x.opens != Opens::Screen {
        out.push(act(ActId::Screen, "Full screen", format!("{open} {name} on the whole screen"), "fullscreen"));
    }
    if x.opens != Opens::Window {
        out.push(act(ActId::Window, "In a window", format!("{open} {name} in a window on the desktop"), "app-window"));
    }
    out.push(act(ActId::Split, "Split", format!("{name} and another, sharing the screen"), "columns-2"));
    if displays > 1 {
        out.push(act(ActId::Display, "Display 2", format!("{open} {name} on the second display"), "monitor-up"));
    }
    out.extend([
        act(
            ActId::Focus,
            "Focus",
            format!("Focus: {name} full screen for a time you set, with no leaving it until then"),
            "timer",
        ),
        act(ActId::Stream, "Stream", format!("Watch {name} from another device"), "radio"),
    ]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(id: &str, category: Category, tag: &str, launched: i64, running: bool) -> Space {
        Space { id: id.into(), name: id.replace('-', " "), category, tag: tag.into(), launched, running }
    }

    /// The spike's sample on the Surface, in its library order.
    fn sample() -> Vec<Space> {
        use Category::*;
        vec![
            sp("wadspaces", Work, "general", 1793133000000, false),
            sp("cosmic-bodybuilding", Work, "writing", 1792621800000, false),
            sp("cosmic-bodybuilding-training", Work, "writing", 1792881000000, false),
            sp("vanua-academy", Work, "studio", 1793136600000, false),
            sp("vanua-academy-client-demo", Work, "studio", 1792708200000, false),
            sp("intelligencequest", Work, "studio", 1793053800000, false),
            sp("couch-co-op", Gaming, "play", 1792967400000, false),
        ]
    }

    fn tags() -> Vec<Tag> {
        ["studio", "writing", "play"]
            .iter()
            .map(|t| Tag {
                id: t.to_string(),
                name: format!("{}{}", t[..1].to_uppercase(), &t[1..]),
                color: "#fff".into(),
            })
            .collect()
    }

    fn ids<'a>(list: &[&'a Space]) -> Vec<&'a str> {
        list.iter().map(|x| x.id.as_str()).collect()
    }

    #[test]
    fn the_tabs_are_recent_all_running_work_gaming_then_the_tags() {
        let t = tabs(&tags());
        let shown: Vec<String> = t.iter().map(|x| x.label(&tags())).collect();
        assert_eq!(shown, ["Recent", "All", "Running", "Work", "Gaming", "Studio", "Writing", "Play"]);
        assert_eq!(t[5].id(), "tag:studio");
        for x in &t {
            assert_eq!(Tab::parse(&x.id()).as_ref(), Some(x));
        }
        // General is never a tab of its own.
        let mut with_general = tags();
        with_general.insert(0, wad_model::tags::general());
        assert_eq!(tabs(&with_general).len(), 8);
    }

    #[test]
    fn each_tab_counts_its_own() {
        let s = sample();
        let counts: Vec<usize> = tabs(&tags()).iter().map(|t| spaces_of(t, &s).len()).collect();
        // Recent 5, All 7, Running 0, Work 6, Gaming 1, Studio 3, Writing 2, Play 1.
        assert_eq!(counts, [5, 7, 0, 6, 1, 3, 2, 1]);
    }

    #[test]
    fn recent_is_the_five_launched_most_lately() {
        let s = sample();
        assert_eq!(
            ids(&recent(&s)),
            ["vanua-academy", "wadspaces", "intelligencequest", "couch-co-op", "cosmic-bodybuilding-training"]
        );
        // Never launched isn't recent.
        let fresh = vec![sp("a", Category::Work, "general", 0, false)];
        assert!(recent(&fresh).is_empty());
    }

    #[test]
    fn whats_running_comes_first_in_every_tab() {
        let mut s = sample();
        // Training log opened just now, Client demo earlier today (a run's start counts as a launch).
        (s[2].running, s[2].launched) = (true, 1793200000000);
        (s[4].running, s[4].launched) = (true, 1793100000000);
        assert_eq!(ids(&spaces_of(&Tab::Running, &s)), ["cosmic-bodybuilding-training", "vanua-academy-client-demo"]);
        assert_eq!(
            ids(&spaces_of(&Tab::Work, &s)),
            [
                "cosmic-bodybuilding-training",
                "vanua-academy-client-demo",
                "wadspaces",
                "cosmic-bodybuilding",
                "vanua-academy",
                "intelligencequest"
            ]
        );
        assert_eq!(
            ids(&spaces_of(&Tab::Tag("studio".into()), &s)),
            ["vanua-academy-client-demo", "vanua-academy", "intelligencequest"]
        );
        // Recent: the five latest (Couch Co-op's sixth now), the running ones at its front.
        assert_eq!(
            ids(&spaces_of(&Tab::Recent, &s)),
            [
                "cosmic-bodybuilding-training",
                "vanua-academy-client-demo",
                "vanua-academy",
                "wadspaces",
                "intelligencequest"
            ]
        );
        // Nothing running in a tab: the library's order.
        assert_eq!(ids(&spaces_of(&Tab::Gaming, &s)), ["couch-co-op"]);
    }

    #[test]
    fn it_opens_on_recent_else_all() {
        assert_eq!(opens_on(&sample()), Tab::Recent);
        let never: Vec<Space> = sample().into_iter().map(|x| Space { launched: 0, ..x }).collect();
        assert_eq!(opens_on(&never), Tab::All);
        assert_eq!(opens_on(&[]), Tab::All);
    }

    #[test]
    fn a_tag_thats_gone_shows_all() {
        let t = tabs(&tags());
        assert_eq!(shown(&Tab::Tag("play".into()), &t), Tab::Tag("play".into()));
        assert_eq!(shown(&Tab::Tag("gone".into()), &t), Tab::All);
        assert_eq!(shown(&Tab::Running, &t), Tab::Running);
    }

    #[test]
    fn a_few_letters_find_one_the_closest_first() {
        let s = sample();
        assert_eq!(ids(&find("co", &s))[..3], ["cosmic-bodybuilding", "cosmic-bodybuilding-training", "couch-co-op"]);
        // A word in it, before just any part of it.
        assert_eq!(ids(&find(" Demo ", &s)), ["vanua-academy-client-demo"]);
        assert_eq!(ids(&find("quest", &s)), ["intelligencequest"]);
        assert!(find("zz", &s).is_empty());
    }

    #[test]
    fn another_machines_card_streams_from_there_or_copies_here() {
        let a = peer_actions("Pixel Art", "Desk");
        let names = a.iter().map(|x| x.label).collect::<Vec<_>>();
        assert_eq!(names, ["Launch", "Focus", "Copy here"]);
        assert_eq!(a[0].hint, "Stream Pixel Art here from Desk");
        assert!(a[0].primary);
        assert_eq!(a[1].hint, "Focus runs here: copy Pixel Art to this machine first");
        assert_eq!((a[2].id, a[2].hint.as_str(), a[2].icon), (ActId::Copy, "Copy it to this machine", "download"));
    }

    #[test]
    fn an_empty_tab_says_whose_it_is() {
        let t = tags();
        assert_eq!(empty_text(&Tab::Running, &t, None).0, "Nothing’s running");
        assert_eq!(empty_text(&Tab::Running, &t, Some("Desk")).0, "Nothing’s running from Desk");
        assert_eq!(empty_text(&Tab::Recent, &t, Some("Desk")).0, "Nothing launched from Desk yet");
        assert_eq!(
            empty_text(&Tab::Work, &t, None),
            ("No Work wadspaces yet".into(), "Make one on the desktop: right-click it, or Ctrl+N.")
        );
        assert_eq!(
            empty_text(&Tab::Tag("studio".into()), &t, Some("Desk")),
            ("No Studio wadspaces on Desk".into(), "Pick another tag, or this machine.")
        );
        assert_eq!(peer_wait_text("Desk", None).0, "Asking Desk for its wadspaces");
        assert_eq!(
            peer_wait_text("Desk", Some("Desk is offline")).1,
            "Desk is offline. Pick this machine, or try again later."
        );
    }

    #[test]
    fn the_ways_to_open_one() {
        let names = |a: &[Action]| a.iter().map(|x| x.label).collect::<Vec<_>>();
        let mut x = wad_model::ops::blank("wados", "WadOS", "m", 0, 0);
        let a = actions(&x, false, 1);
        assert_eq!(names(&a), ["Open", "In a window", "Split", "Focus", "Stream"]);
        assert_eq!(a[0].hint, "Open WadOS: the whole screen");
        assert!(a[0].primary && a[1..].iter().all(|x| !x.primary));
        let a = actions(&x, true, 2);
        assert_eq!(names(&a), ["Show", "In a window", "Split", "Display 2", "Focus", "Stream"]);
        // One set to open another way: that's Open, and the whole screen is still there.
        x.opens = Opens::Window;
        let a = actions(&x, false, 1);
        assert_eq!(names(&a), ["Open", "Full screen", "Split", "Focus", "Stream"]);
        x.opens = Opens::Focus { minutes: 90 };
        assert_eq!(actions(&x, false, 1)[0].hint, "Open WadOS: in focus for 1 h 30");
    }
}
