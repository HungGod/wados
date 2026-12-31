//! What plays inside the wadspaces on the screen (`GET|POST /v1/media`): a
//! page's video, a music program. A program says so on its wadspace's
//! session bus (MPRIS: `org.mpris.MediaPlayer2.*`, as WebKit does for a page
//! with sound), which nothing outside sees; wadd joins each one's bus, says
//! what's there ([`Event::Media`]) and passes on play, pause and the rest.
//!
//! It only listens: a bus that's quiet costs nothing. What comes from one is
//! a wadspace's word, so there's only so much of it: a few players, short
//! texts, and looked at a few times a second at most.
//!
//! A sandbox is let alone, as with its clipboard.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use wad_gen::units::container_name;
use wad_proto::{ApiError, Event, Player, PlayerAct};
use zbus::zvariant::OwnedValue;
use zbus::{Connection, MatchRule, MessageStream};

use crate::backend::{Backend, Res};
use crate::events::Bus;
use crate::jobs::now_ms;
use crate::screen::{Hands, again_in};

const NAMES: &str = "org.mpris.MediaPlayer2";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// The most players of one wadspace.
const MOST: usize = 8;
/// The longest a title is.
const LONG: usize = 200;
/// How long after something changed it's looked at: a program says several things at once.
const SETTLE: Duration = Duration::from_millis(150);

/// A wadspace whose bus is followed.
struct Followed {
    bus: Connection,
    task: JoinHandle<()>,
    players: Vec<Player>,
}

#[derive(Default)]
struct State {
    followed: HashMap<String, Followed>,
    /// Those whose bus couldn't be joined: how often, and when it's tried again.
    waiting: HashMap<String, (u32, Instant)>,
    /// Stopped by the person: not shown until it plays again.
    away: HashSet<(String, String)>,
}

pub struct Media {
    hands: Arc<dyn Hands>,
    backend: Arc<dyn Backend>,
    bus: Bus,
    state: Mutex<State>,
}

/// What a program says it plays.
#[derive(Debug, Default, PartialEq)]
struct Said {
    id: String,
    title: String,
    artist: String,
    playing: bool,
    next: bool,
    previous: bool,
}

fn short(s: &str) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).take(LONG).collect();
    s.trim().to_owned()
}

/// A player's properties, as this shows them.
fn said(id: &str, props: &HashMap<String, OwnedValue>) -> Said {
    let yes = |k: &str| props.get(k).and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
    let meta: HashMap<String, OwnedValue> =
        props.get("Metadata").and_then(|v| v.try_clone().ok()?.try_into().ok()).unwrap_or_default();
    let text = |k: &str| meta.get(k).and_then(|v| <&str>::try_from(v).ok()).map(short).unwrap_or_default();
    let by: Vec<String> =
        meta.get("xesam:artist").and_then(|v| v.try_clone().ok()?.try_into().ok()).unwrap_or_default();
    Said {
        id: id.to_owned(),
        title: text("xesam:title"),
        artist: short(&by.join(", ")),
        playing: props.get("PlaybackStatus").and_then(|v| <&str>::try_from(v).ok()) == Some("Playing"),
        next: yes("CanGoNext"),
        previous: yes("CanGoPrevious"),
    }
}

/// Whether each program plays (by its own name on the bus), as it last said
/// by itself. Asked, WebKit can answer for another page than the one it's
/// about: a popup that plays, "Paused", for its opener that doesn't any more.
type Plays = HashMap<String, bool>;

/// Everything that plays on a bus.
async fn look(bus: &Connection, plays: &mut Plays) -> zbus::Result<Vec<Said>> {
    let dbus = zbus::fdo::DBusProxy::new(bus).await?;
    let mut all = Vec::new();
    let names = dbus.list_names().await?;
    let ids = names.iter().filter_map(|n| n.as_str().strip_prefix(NAMES)?.strip_prefix('.'));
    for id in ids.take(MOST) {
        // One that has gone meanwhile, or doesn't answer, isn't one.
        let props = async {
            let name = format!("{NAMES}.{id}");
            let who = dbus.get_name_owner(name.as_str().try_into()?).await?.to_string();
            let p = zbus::fdo::PropertiesProxy::builder(bus).destination(name)?.path(PATH)?;
            let p = p.cache_properties(zbus::proxy::CacheProperties::No).build().await?;
            zbus::Result::Ok((who, p.get_all(PLAYER.try_into()?).await?))
        };
        if let Ok((who, props)) = props.await {
            let mut one = said(id, &props);
            one.playing = *plays.entry(who).or_insert(one.playing);
            all.push(one);
        }
    }
    Ok(all)
}

/// Takes in what a signal says. Whether a program has come: that's looked at at once.
fn take_in(m: &zbus::Message, plays: &mut Plays) -> bool {
    let (head, body) = (m.header(), m.body());
    if let Ok((name, old, new)) = body.deserialize::<(&str, &str, &str)>() {
        plays.remove(old);
        return name.starts_with(NAMES) && !new.is_empty();
    }
    if let (Some(who), Ok((of, now, _))) =
        (head.sender(), body.deserialize::<(&str, HashMap<&str, zbus::zvariant::Value<'_>>, Vec<&str>)>())
        && let Some(zbus::zvariant::Value::Str(s)) = now.get("PlaybackStatus").filter(|_| of == PLAYER)
        // As many as there can be players, and those that went.
        && (plays.contains_key(who.as_str()) || plays.len() < 4 * MOST)
    {
        plays.insert(who.to_string(), s.as_str() == "Playing");
    }
    false
}

/// Joins the bus at the other end of `stream`, as its user `uid`.
async fn join(stream: std::os::unix::net::UnixStream, uid: u32) -> Res<Connection> {
    stream.set_nonblocking(true).map_err(|e| e.to_string())?;
    let stream = tokio::net::UnixStream::from_std(stream).map_err(|e| e.to_string())?;
    let bus =
        zbus::connection::Builder::unix_stream(stream).user_id(uid).method_timeout(Duration::from_secs(3)).build();
    tokio::time::timeout(Duration::from_secs(5), bus)
        .await
        .map_err(|_| "its session bus doesn't answer".to_string())?
        .map_err(|e| format!("its session bus: {e}"))
}

impl Media {
    pub fn new(hands: Arc<dyn Hands>, backend: Arc<dyn Backend>, bus: Bus) -> Arc<Self> {
        let me = Arc::new(Self { hands, backend, bus, state: Mutex::default() });
        // A shell that knew an earlier wadd forgets what it said.
        me.publish();
        me
    }

    /// Those that play first, the last that began first.
    pub fn players(&self) -> Vec<Player> {
        let s = self.state.lock().unwrap();
        let shown = |p: &&Player| p.since > 0 && !s.away.contains(&(p.ws.clone(), p.id.clone()));
        let mut l: Vec<Player> = s.followed.values().flat_map(|f| f.players.iter().filter(shown).cloned()).collect();
        l.sort_by(|a, b| (b.playing, b.since, &b.id).cmp(&(a.playing, a.since, &a.id)));
        l
    }

    fn publish(&self) {
        let e = Event::Media { players: self.players() };
        if self.bus.latest("media") != Some(e.clone()) {
            self.bus.publish(e);
        }
    }

    /// Follows what's on the screen (`want`: id, and whether its desktop is
    /// up), but for the `sealed`, and lets go of what isn't.
    pub async fn tick(self: &Arc<Self>, want: &[(String, bool)], sealed: &HashSet<String>) {
        let up: HashSet<&String> =
            want.iter().filter(|(id, up)| *up && !sealed.contains(id)).map(|(id, _)| id).collect();
        let (gone, start): (bool, Vec<String>) = {
            let mut s = self.state.lock().unwrap();
            let before = s.followed.len();
            s.followed.retain(|id, f| {
                let stays = up.contains(id) && !f.task.is_finished();
                if !stays {
                    f.task.abort();
                }
                stays
            });
            s.away.retain(|(ws, _)| up.contains(ws));
            s.waiting.retain(|id, _| up.contains(id));
            let ready = |id: &&String| {
                !s.followed.contains_key(*id) && s.waiting.get(*id).is_none_or(|(_, at)| *at <= Instant::now())
            };
            let start = up.iter().copied().filter(ready).cloned().collect();
            (s.followed.len() != before, start)
        };
        for id in start {
            let Ok(Some(pid)) = self.backend.container_pid(&container_name(&id)).await else { continue };
            let hands = self.hands.clone();
            let joined = match tokio::task::spawn_blocking(move || hands.session_bus(pid)).await {
                Ok(Ok((stream, uid))) => join(stream, uid).await,
                Ok(Err(e)) => Err(e),
                Err(e) => Err(e.to_string()),
            };
            match joined {
                Ok(bus) => self.follow(&id, bus),
                Err(e) => {
                    let mut s = self.state.lock().unwrap();
                    let w = s.waiting.entry(id.clone()).or_insert((0, Instant::now()));
                    w.0 += 1;
                    w.1 = Instant::now() + again_in(w.0);
                    // Its bus comes a moment after its desktop.
                    if w.0 == 5 {
                        tracing::warn!("{id}: what it plays isn't known: {e}");
                    }
                }
            }
        }
        if gone {
            self.publish();
        }
    }

    /// Follows the players on `bus`, `id`'s, until it ends.
    pub fn follow(self: &Arc<Self>, id: &str, bus: Connection) {
        let (me, ws, b) = (Arc::downgrade(self), id.to_owned(), bus.clone());
        let mut s = self.state.lock().unwrap();
        s.waiting.remove(id);
        let task = tokio::spawn(async move {
            let r = async {
                let signal = || MatchRule::builder().msg_type(zbus::message::Type::Signal);
                let names = signal().interface("org.freedesktop.DBus")?.member("NameOwnerChanged")?;
                let names = names.arg0ns(NAMES)?.build();
                let props = signal().interface("org.freedesktop.DBus.Properties")?.member("PropertiesChanged")?;
                let props = props.path(PATH)?.build();
                let names = MessageStream::for_match_rule(names, &b, Some(16)).await?;
                let props = MessageStream::for_match_rule(props, &b, Some(16)).await?;
                let mut changes = futures_util::stream::select(names, props);
                let mut plays = Plays::new();
                loop {
                    let l = look(&b, &mut plays).await?;
                    let Some(me) = me.upgrade() else { return zbus::Result::Ok(()) };
                    me.heard(&ws, l);
                    drop(me);
                    let Some(Ok(m)) = changes.next().await else { return Ok(()) };
                    if take_in(&m, &mut plays) {
                        continue;
                    }
                    // What's said along with it, too.
                    let _ = tokio::time::timeout(SETTLE, async {
                        while let Some(Ok(m)) = changes.next().await {
                            if take_in(&m, &mut plays) {
                                break;
                            }
                        }
                    })
                    .await;
                }
            };
            if let Err(e) = r.await {
                tracing::debug!("{ws}: its players: {e}");
            }
            // Its bus is gone, and what played on it.
            if let Some(me) = me.upgrade() {
                me.heard(&ws, vec![]);
            }
        });
        if let Some(old) = s.followed.insert(id.into(), Followed { bus, task, players: vec![] }) {
            old.task.abort();
        }
    }

    /// A wadspace's players are these now.
    fn heard(&self, ws: &str, l: Vec<Said>) {
        {
            let mut s = self.state.lock().unwrap();
            let State { followed, away, .. } = &mut *s;
            let Some(f) = followed.get_mut(ws) else { return };
            let was = std::mem::take(&mut f.players);
            for p in l {
                let old = was.iter().find(|o| o.id == p.id);
                let began = p.playing && old.is_none_or(|o| !o.playing);
                if began {
                    away.remove(&(ws.to_owned(), p.id.clone()));
                }
                f.players.push(Player {
                    ws: ws.to_owned(),
                    // One that has never played isn't shown.
                    since: if began { now_ms() } else { old.map_or(0, |o| o.since) },
                    id: p.id,
                    title: p.title,
                    artist: p.artist,
                    playing: p.playing,
                    next: p.next,
                    previous: p.previous,
                });
            }
            away.retain(|(w, id)| w != ws || f.players.iter().any(|p| p.id == *id));
        }
        self.publish();
    }

    /// `POST /v1/media`.
    pub async fn act(&self, ws: &str, id: &str, act: PlayerAct) -> Result<(), ApiError> {
        let bus = {
            let s = self.state.lock().unwrap();
            let f = s.followed.get(ws).filter(|f| f.players.iter().any(|p| p.id == id));
            f.map(|f| f.bus.clone()).ok_or_else(|| ApiError::not_found("That isn’t playing any more"))?
        };
        let method = match act {
            PlayerAct::Play => "Play",
            // Stop would have some begin again from the start.
            PlayerAct::Pause | PlayerAct::Stop => "Pause",
            PlayerAct::Next => "Next",
            PlayerAct::Previous => "Previous",
        };
        bus.call_method(Some(format!("{NAMES}.{id}")), PATH, Some(PLAYER), method, &())
            .await
            .map_err(|e| ApiError::internal(format!("It didn’t answer: {e}")))?;
        if act == PlayerAct::Stop {
            self.state.lock().unwrap().away.insert((ws.to_owned(), id.to_owned()));
            self.publish();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wad_net::fake::PrivateBus;
    use zbus::zvariant::Value;

    /// A program that plays: what was asked of it is kept.
    struct Program {
        status: &'static str,
        /// What it answers when it's asked, whatever it does.
        wrong: Option<&'static str>,
        title: String,
        asked: Arc<Mutex<Vec<&'static str>>>,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl Program {
        async fn pause(&mut self, #[zbus(signal_emitter)] e: zbus::object_server::SignalEmitter<'_>) {
            self.asked.lock().unwrap().push("pause");
            self.status = "Paused";
            self.playback_status_changed(&e).await.unwrap();
        }
        async fn play(&mut self, #[zbus(signal_emitter)] e: zbus::object_server::SignalEmitter<'_>) {
            self.asked.lock().unwrap().push("play");
            self.status = "Playing";
            self.playback_status_changed(&e).await.unwrap();
        }
        async fn next(&mut self, #[zbus(signal_emitter)] e: zbus::object_server::SignalEmitter<'_>) {
            self.title = "The next\none".into();
            self.metadata_changed(&e).await.unwrap();
        }
        #[zbus(property)]
        fn playback_status(&self) -> &str {
            self.wrong.unwrap_or(self.status)
        }
        async fn turn_wrong(&mut self, #[zbus(signal_emitter)] e: zbus::object_server::SignalEmitter<'_>) {
            self.wrong = Some("Paused");
            self.metadata_changed(&e).await.unwrap();
        }
        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, Value<'_>> {
            HashMap::from([
                ("xesam:title".into(), Value::from(self.title.as_str())),
                ("xesam:artist".into(), Value::from(vec!["One", "Two"])),
            ])
        }
        #[zbus(property)]
        fn can_go_next(&self) -> bool {
            true
        }
    }

    async fn program(on: &PrivateBus, name: &str, status: &'static str) -> (Connection, Arc<Mutex<Vec<&'static str>>>) {
        let asked = Arc::<Mutex<Vec<_>>>::default();
        let c = on.connect().await;
        let p = Program { status, wrong: None, title: format!("{name}’s song"), asked: asked.clone() };
        c.object_server().at(PATH, p).await.unwrap();
        c.request_name(format!("{NAMES}.{name}")).await.unwrap();
        (c, asked)
    }

    fn media() -> Arc<Media> {
        let f = crate::fake::FakeHands::default();
        let machine = wad_proto::MachineInfo {
            id: "m".into(),
            name: "M".into(),
            version: "0".into(),
            profile: wad_proto::Profile::User,
        };
        Media::new(Arc::new(f), Arc::new(crate::fake::Fake::default()), Bus::new(machine))
    }

    async fn until(m: &Media, what: &str, ok: impl Fn(&[Player]) -> bool) -> Vec<Player> {
        for _ in 0..200 {
            let l = m.players();
            if ok(&l) {
                return l;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("{what}: {:?}", m.players());
    }

    #[tokio::test]
    async fn what_plays_is_said_and_does_as_its_told() {
        let (bus, m) = (PrivateBus::start().await, media());
        let (_a, asked) = program(&bus, "a", "Playing").await;
        // One that has only been opened hasn't played.
        let (_b, _) = program(&bus, "b.instance1", "Stopped").await;
        m.follow("ws", bus.connect().await);
        let l = until(&m, "it's there", |l| l.len() == 1).await;
        let p = &l[0];
        assert_eq!((p.ws.as_str(), p.id.as_str(), p.title.as_str()), ("ws", "a", "a’s song"));
        assert_eq!((p.artist.as_str(), p.playing, p.next, p.previous), ("One, Two", true, true, false));
        assert!(p.since > 0);

        m.act("ws", "a", PlayerAct::Next).await.unwrap();
        until(&m, "the next one, on one line", |l| l[0].title == "The nextone").await;
        m.act("ws", "a", PlayerAct::Pause).await.unwrap();
        until(&m, "paused, and still there", |l| l.len() == 1 && !l[0].playing).await;
        m.act("ws", "b.instance1", PlayerAct::Play).await.unwrap();
        let l = until(&m, "the other plays, and is first", |l| l.len() == 2).await;
        assert_eq!(l[0].id, "b.instance1");

        // Stopped, it's gone from here until it plays again.
        m.act("ws", "a", PlayerAct::Stop).await.unwrap();
        assert_eq!(m.players().len(), 1);
        m.act("ws", "a", PlayerAct::Play).await.unwrap();
        until(&m, "it plays again", |l| l.len() == 2 && l[0].id == "a").await;
        assert_eq!(*asked.lock().unwrap(), ["pause", "pause", "play"]);
        assert_eq!(m.act("ws", "c", PlayerAct::Play).await.unwrap_err().code, wad_proto::ErrorCode::NotFound);
        assert!(m.act("other", "a", PlayerAct::Play).await.is_err());
    }

    #[tokio::test]
    async fn a_wrong_answer_isnt_taken_for_what_it_said_itself() {
        let (bus, m) = (PrivateBus::start().await, media());
        let (a, _) = program(&bus, "a", "Playing").await;
        m.follow("ws", bus.connect().await);
        until(&m, "it plays", |l| l.len() == 1 && l[0].playing).await;
        let c = bus.connect().await;
        c.call_method(Some(format!("{NAMES}.a")), PATH, Some(PLAYER), "TurnWrong", &()).await.unwrap();
        m.act("ws", "a", PlayerAct::Next).await.unwrap();
        until(&m, "another song, and it plays", |l| l[0].title == "The nextone" && l[0].playing).await;
        drop(a);
    }

    #[tokio::test]
    async fn a_program_that_ends_goes_and_so_does_a_wadspace() {
        let (bus, m) = (PrivateBus::start().await, media());
        let (a, _) = program(&bus, "a", "Playing").await;
        let (_b, _) = program(&bus, "b", "Playing").await;
        m.follow("ws", bus.connect().await);
        until(&m, "both", |l| l.len() == 2).await;
        drop(a);
        until(&m, "one ended", |l| l.len() == 1 && l[0].id == "b").await;
        // Still up: it's followed on. Not any more: nothing of it's left.
        m.tick(&[("ws".into(), true)], &HashSet::new()).await;
        assert_eq!(m.players().len(), 1);
        m.tick(&[("ws".into(), false)], &HashSet::new()).await;
        assert_eq!(m.players(), []);
        assert_eq!(m.bus.latest("media"), Some(Event::Media { players: vec![] }));

        m.follow("ws", bus.connect().await);
        until(&m, "again", |l| l.len() == 1).await;
        drop(bus);
        until(&m, "its bus ended", |l| l.is_empty()).await;
    }
}
