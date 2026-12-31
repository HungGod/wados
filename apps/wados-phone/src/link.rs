//! The phone's line to wadd: what it says, into the [`Store`], and what the
//! phone asks of it. wadd's client is async (tokio); its answers come back on
//! GTK's main loop.

use std::future::Future;
use std::rc::Rc;

use gtk::glib;
use wad_model::{Focus, Op, SessionDisplay};
use wad_proto::{FocusRequest, Player, PlayerAct, PlayerRequest};
use wad_wadd_client::{Failure, Incoming, Wadd};

use crate::store::{Change, Store};

pub struct Link {
    rt: tokio::runtime::Runtime,
    client: Wadd,
    store: Rc<Store>,
}

impl Link {
    /// Follows wadd, and tells it each time it's there that wadspaces go on `socket`.
    pub fn start(store: Rc<Store>, socket: String) -> std::io::Result<Rc<Self>> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("wadd-link")
            .enable_all()
            .build()?;
        let client = Wadd::here();
        let (tx, rx) = async_channel::unbounded::<Incoming>();
        {
            let _in = rt.enter();
            client.follow(move |i| tx.send_blocking(i).is_ok());
        }
        let me = Rc::new(Self { rt, client, store: store.clone() });
        let link = me.clone();
        glib::spawn_future_local(async move {
            let mut there = false;
            while let Ok(i) = rx.recv().await {
                match i {
                    Incoming::Event(e) => {
                        if !std::mem::replace(&mut there, true) {
                            link.register(&socket);
                        }
                        store.apply(e);
                    }
                    Incoming::Other(kind, _) => tracing::debug!("wadd says something new: {kind}"),
                    Incoming::Disconnected => there = false,
                }
            }
        });
        Ok(me)
    }

    fn call<T, F>(&self, call: impl FnOnce(Wadd) -> F, done: impl FnOnce(Result<T, Failure>) + 'static)
    where
        T: Send + 'static,
        F: Future<Output = Result<T, Failure>> + Send + 'static,
    {
        let task = self.rt.spawn(call(self.client.clone()));
        glib::spawn_future_local(async move {
            match task.await {
                Ok(r) => done(r),
                Err(e) => tracing::error!("asking wadd: {e}"),
            }
        });
    }

    fn register(&self, socket: &str) {
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_default();
        let socket = if socket.starts_with('/') { socket.to_owned() } else { format!("{dir}/{socket}") };
        // Safety: getuid can't fail.
        let uid = unsafe { libc::getuid() };
        self.call(
            move |w| async move { w.screen_session(&socket, uid, 1).await },
            |r| {
                if let Err(e) = r {
                    tracing::warn!("wadd doesn't put wadspaces on this phone: {e}");
                }
            },
        );
    }

    /// Opens a wadspace. What's said when it couldn't be is wadd's.
    pub fn open(&self, id: &str, done: impl FnOnce(Result<(), String>) + 'static) {
        let id = id.to_owned();
        self.call(
            move |w| async move { w.open(&id, SessionDisplay::Screen).await },
            move |r| done(r.map(drop).map_err(|e| e.message)),
        );
    }

    /// Asks for something there's no answer to but wadd's next event; what went wrong is said.
    fn ask<T, F>(&self, call: impl FnOnce(Wadd) -> F)
    where
        T: Send + 'static,
        F: Future<Output = Result<T, Failure>> + Send + 'static,
    {
        let store = self.store.clone();
        self.call(call, move |r| {
            if let Err(e) = r {
                store.tell(&Change::Toast(e.message));
            }
        });
    }

    /// Builds a wadspace's image. Whether there was anything to build.
    pub fn build(&self, id: &str, done: impl FnOnce(Result<bool, String>) + 'static) {
        let id = id.to_owned();
        self.call(
            move |w| async move { w.build(&id).await },
            move |r| done(r.map(|a| a.job.is_some()).map_err(|e| e.message)),
        );
    }

    pub fn stop(&self, id: &str) {
        let id = id.to_owned();
        self.ask(move |w| async move { w.stop(&id).await });
    }

    /// One edit of a wadspace.
    pub fn op(&self, op: Op) {
        self.ask(move |w| async move { w.op(op).await });
    }

    /// An edit that makes something: its id (none: it couldn't, and that's said).
    pub fn make(&self, op: Op, done: impl FnOnce(Option<String>) + 'static) {
        let store = self.store.clone();
        self.call(
            move |w| async move { w.op(op).await },
            move |r| {
                done(match r {
                    Ok(r) => r.created,
                    Err(e) => {
                        store.tell(&Change::Toast(e.message));
                        None
                    }
                });
            },
        );
    }

    pub fn undo(&self, id: &str) {
        let id = id.to_owned();
        self.ask(move |w| async move { w.undo(&id).await });
    }

    /// Opens a wadspace, that isn't left for `minutes`.
    pub fn focus(&self, id: &str, minutes: u32, done: impl FnOnce(Result<(), String>) + 'static) {
        let req = FocusRequest { ws: id.to_owned(), minutes };
        self.call(
            move |w| async move { w.post::<Focus>("/v1/focus", &req).await },
            move |r| done(r.map(drop).map_err(|e| e.message)),
        );
    }

    /// For something that plays. When it doesn't answer, what it does is seen.
    pub fn player(&self, p: &Player, act: PlayerAct) {
        let req = PlayerRequest { ws: p.ws.clone(), id: p.id.clone(), act };
        self.call(
            move |w| async move { w.player(&req).await },
            |r| {
                if let Err(e) = r {
                    tracing::warn!("a player: {}", e.message);
                }
            },
        );
    }

    pub fn set_wifi(&self, on: bool) {
        self.ask(move |w| async move { w.set_wifi(on).await });
    }

    pub fn set_bluetooth(&self, on: bool) {
        self.ask(move |w| async move { w.set_bluetooth(on).await });
    }
}
