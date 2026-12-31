//! Running wadspaces against the fake podman and systemd and fake screen
//! hands: opening (its unit, extras, socket, readiness), stopping,
//! reconciling, and the screen's sockets when the compositor restarts.

mod common;

use std::time::Duration;

use common::{drain, read, rig};
use wad_gen::BASE_IMAGE;
use wad_model::{AppId, Phase, SessionDisplay};
use wad_proto::{ErrorCode, Event, ScreenFrom};
use wadd::backend::Backend;

fn phases(events: &[Event], id: &str) -> Vec<Phase> {
    let mut out: Vec<Phase> = vec![];
    for e in events {
        if let Event::Run(r) = e
            && r.id == id
            && out.last() != Some(&r.state.phase)
        {
            out.push(r.state.phase);
        }
    }
    out
}

#[tokio::test]
async fn opening_writes_its_unit_and_extras_serves_its_socket_and_waits_for_its_desktop() {
    let rig = rig();
    rig.builds.refresh_base().await;
    rig.fake.state.lock().unwrap().desktop_after = 3;
    let id = rig.wadspace("Plain", &[AppId::Wadbrowser], &[]);
    let (_, mut rx) = rig.bus.subscribe();
    let st = rig.runs.open(&id, SessionDisplay::Window).unwrap();
    assert_eq!((st.state.phase, st.display), (Phase::Starting, Some(SessionDisplay::Window)));
    rig.runs.settled(&id).await;
    let st = rig.runs.state(&id);
    assert_eq!(st.state.phase, Phase::Ready, "{st:?}");
    assert_eq!(phases(&drain(&mut rx), &id), [Phase::Starting, Phase::Waiting, Phase::Ready]);

    // Its unit: the base, its screen folder, its extra folder.
    let unit = rig.fake.state.lock().unwrap().units[&format!("wad-{id}.container")].clone();
    assert!(unit.contains(&format!("Image={BASE_IMAGE}")), "{unit}");
    assert!(
        unit.contains(&format!("Volume={}:/run/wadspaces-display:ro,rslave", rig.screen_dir(&id).display())),
        "{unit}"
    );
    // abc is you, when rootless. (A machine's map is wad-gen's test.)
    if !nix::unistd::geteuid().is_root() {
        assert!(unit.contains("UIDMap=1000:0:1"), "{unit}");
    }
    let calls = rig.fake.calls();
    let reload = calls.iter().position(|c| c == "reload").expect("a reload");
    let start = calls.iter().position(|c| *c == format!("start wad-{id}.service")).expect("a start");
    assert!(reload < start);
    let extra = rig.state_dir().join("extra").join(&id);
    assert_eq!(read(&extra.join("display")), "screen\n");
    assert!(read(&extra.join("layout.json")).contains("\"app\": \"wadbrowser\""));
    // A socket of its own, served as io.wadspaces.<id>, in its folder.
    let listens = rig.hands.listens.lock().unwrap().clone();
    assert_eq!(listens.len(), 1);
    assert_eq!(listens[0].0, format!("io.wadspaces.{id}"));
    assert_eq!(listens[0].1, rig.screen_dir(&id).join("wayland-1"));
    assert!(rig.screen.served(&id));
    // The screen loop's tick: its clipboard bridged once its desktop is up.
    rig.screen.tick(rig.runs.on_screen()).await;
    assert!(rig.screen.bridged(&id));
    assert_eq!(rig.hands.listens.lock().unwrap().len(), 1, "served once");

    // Opened again: only shown another way (the shell places it).
    let again = rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    assert_eq!((again.state.phase, again.display), (Phase::Ready, Some(SessionDisplay::Screen)));
    assert_eq!(rig.fake.calls().iter().filter(|c| c.starts_with("start ")).count(), 1);
}

#[tokio::test]
async fn a_window_draws_one_window_full_screen_one_per_display_and_more_when_asked() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let me = nix::unistd::getuid().as_raw();
    rig.screen.register(&rig.compositor.to_string_lossy(), me, me, 2).unwrap();
    let id = rig.wadspace("Plain", &[AppId::Terminal], &[]);
    let screens = || read(&rig.state_dir().join("extra").join(&id).join("screens"));
    let unit = || rig.fake.state.lock().unwrap().units[&format!("wad-{id}.container")].clone();
    let starts = || rig.fake.calls().iter().filter(|c| c.starts_with("start ")).count();

    // In a window, on a machine with two displays: one window.
    rig.runs.open(&id, SessionDisplay::Window).unwrap();
    rig.runs.settled(&id).await;
    assert_eq!((screens().as_str(), rig.runs.state(&id).windows), ("1\n", Some(1)));
    assert!(!unit().contains("WLR_WL_OUTPUTS"), "{}", unit());

    // Add a display: it starts again, drawing two.
    rig.runs.set_windows(&id, 2).await.unwrap();
    assert_eq!(rig.runs.state(&id).state.phase, Phase::Idle, "stopped to start again");
    rig.runs.open(&id, SessionDisplay::Window).unwrap();
    rig.runs.settled(&id).await;
    assert_eq!((screens().as_str(), rig.runs.state(&id).windows), ("2\n", Some(2)));
    assert!(unit().contains("WLR_WL_OUTPUTS=2"), "{}", unit());
    assert_eq!(starts(), 2);
    // The same number again changes nothing.
    rig.runs.set_windows(&id, 2).await.unwrap();
    assert_eq!(rig.runs.state(&id).state.phase, Phase::Ready);

    // Opened again later, plainly: one window once more.
    rig.runs.stop(&id).await.unwrap();
    rig.runs.open(&id, SessionDisplay::Window).unwrap();
    rig.runs.settled(&id).await;
    assert_eq!(rig.runs.state(&id).windows, Some(1));

    // Full screen: one per display.
    rig.runs.stop(&id).await.unwrap();
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    assert_eq!((screens().as_str(), rig.runs.state(&id).windows), ("2\n", Some(2)));
}

#[test]
fn how_many_windows_each_way_of_showing_draws() {
    use wadd::runs::{MAX_WINDOWS, windows_for};
    assert_eq!(windows_for(SessionDisplay::Screen, 3, Some(1)), 3, "full screen: one per display");
    assert_eq!(windows_for(SessionDisplay::Window, 3, None), 1);
    assert_eq!(windows_for(SessionDisplay::Background, 1, Some(2)), 2);
    assert_eq!(windows_for(SessionDisplay::Window, 1, Some(99)), MAX_WINDOWS);
    assert_eq!(windows_for(SessionDisplay::Window, 1, Some(0)), 1);
    assert_eq!(windows_for(SessionDisplay::Stream, 2, Some(3)), 1);
}

#[tokio::test]
async fn what_isnt_built_or_has_no_screen_doesnt_open() {
    let mut rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Node", &[AppId::Terminal], &["terminal:nodejs"]);
    let e = rig.runs.open(&id, SessionDisplay::Screen).unwrap_err();
    assert_eq!(e.code, ErrorCode::Conflict);
    assert!(e.message.contains("build it first"), "{}", e.message);
    assert_eq!(rig.runs.open("nope", SessionDisplay::Screen).unwrap_err().code, ErrorCode::NotFound);
    let plain = rig.wadspace("Plain", &[AppId::Terminal], &[]);
    assert_eq!(rig.runs.open(&plain, SessionDisplay::Stream).unwrap_err().code, ErrorCode::BadRequest);
    // No compositor anywhere.
    rig.listener = None;
    std::fs::remove_file(&rig.compositor).unwrap();
    assert_eq!(rig.runs.open(&plain, SessionDisplay::Screen).unwrap_err().code, ErrorCode::Offline);
    assert_eq!(rig.screen.info().from, ScreenFrom::None);
}

#[tokio::test]
async fn stopping_takes_its_socket_and_stops_its_unit() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Plain", &[AppId::Terminal], &[]);
    rig.runs.open(&id, SessionDisplay::Background).unwrap();
    rig.runs.settled(&id).await;
    let st = rig.runs.stop(&id).await.unwrap();
    assert_eq!((st.state.phase, st.display), (Phase::Idle, None));
    assert!(rig.fake.calls().contains(&format!("stop wad-{id}.service")));
    assert!(!rig.screen.served(&id));
    assert_eq!(rig.hands.removed.lock().unwrap().clone(), [rig.screen_dir(&id).join("wayland-1")]);
    // Stopping what's stopped is nothing.
    let n = rig.fake.calls().len();
    assert_eq!(rig.runs.stop(&id).await.unwrap().state.phase, Phase::Idle);
    assert_eq!(rig.fake.calls().len(), n);
}

#[tokio::test]
async fn reconcile_follows_containers_that_stop_by_themselves_or_ran_before() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let a = rig.wadspace("A", &[AppId::Terminal], &[]);
    rig.runs.open(&a, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&a).await;
    // As wadd thinks it is: nobody's asked after by itself.
    let asked = || rig.fake.state.lock().unwrap().asked;
    let before = asked();
    rig.runs.reconcile().await;
    assert_eq!(asked(), before);
    // Its window was closed: its desktop halts the container.
    rig.fake.exit(&format!("wad-{a}"));
    rig.runs.reconcile().await;
    assert_eq!(rig.runs.state(&a).state.phase, Phase::Idle);
    rig.screen.tick(rig.runs.on_screen()).await;
    assert!(!rig.screen.served(&a));

    // One running before wadd started: taken on, and served.
    let b = rig.wadspace("B", &[AppId::Terminal], &[]);
    rig.fake.run_container(&format!("wad-{b}"), BASE_IMAGE);
    rig.runs.reconcile().await;
    let st = rig.runs.state(&b);
    assert_eq!((st.state.phase, st.display), (Phase::Ready, Some(SessionDisplay::Screen)));
    rig.screen.tick(rig.runs.on_screen()).await;
    assert!(rig.screen.served(&b));

    // Podman not answering changes nothing.
    rig.fake.state.lock().unwrap().down = true;
    rig.runs.reconcile().await;
    assert_eq!(rig.runs.state(&b).state.phase, Phase::Ready);
}

#[tokio::test(start_paused = true)]
async fn a_desktop_with_no_socket_isnt_asked_for_its_clipboard_forever() {
    let rig = rig();
    rig.builds.refresh_base().await;
    rig.hands.no_bridge.store(true, std::sync::atomic::Ordering::SeqCst);
    let id = rig.wadspace("Plain", &[AppId::Terminal], &[]);
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    let tries = || rig.hands.bridges.lock().unwrap().len();
    let ticks = async |n: u32| {
        let before = tries();
        for _ in 0..n {
            tokio::time::advance(std::time::Duration::from_secs(3)).await;
            rig.screen.tick(rig.runs.on_screen()).await;
        }
        tries() - before
    };
    assert_eq!(ticks(5).await, 5, "one that's coming up is asked each time");
    ticks(400).await;
    assert!(ticks(200).await <= 2, "ten minutes");
    // Stopped and opened again, it's asked at once, and has it now.
    rig.runs.stop(&id).await.unwrap();
    rig.screen.tick(rig.runs.on_screen()).await;
    rig.hands.no_bridge.store(false, std::sync::atomic::Ordering::SeqCst);
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    rig.screen.tick(rig.runs.on_screen()).await;
    assert!(rig.screen.bridged(&id));
}

#[tokio::test]
async fn a_restarted_compositor_serves_its_sockets_again() {
    let mut rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Plain", &[AppId::Terminal], &[]);
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    rig.screen.tick(rig.runs.on_screen()).await;
    let first = rig.hands.listens.lock().unwrap()[0].2;
    // The same compositor: nothing made again.
    rig.screen.tick(rig.runs.on_screen()).await;
    assert_eq!(rig.hands.listens.lock().unwrap().len(), 1);

    rig.restart_compositor();
    rig.screen.tick(rig.runs.on_screen()).await;
    let listens = rig.hands.listens.lock().unwrap().clone();
    assert_eq!(listens.len(), 2);
    assert_ne!(listens[1].2, first, "the new compositor's");
    assert_eq!(listens[1].1, listens[0].1, "at the same path");

    // Gone: its sockets are taken away, and made again when it's back.
    rig.listener = None;
    std::fs::remove_file(&rig.compositor).unwrap();
    rig.screen.tick(rig.runs.on_screen()).await;
    assert!(!rig.screen.served(&id));
    rig.listener = Some(std::os::unix::net::UnixListener::bind(&rig.compositor).unwrap());
    rig.screen.tick(rig.runs.on_screen()).await;
    assert!(rig.screen.served(&id));
    assert_eq!(rig.hands.listens.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn the_shells_session_is_the_screen_until_its_socket_goes() {
    let rig = rig();
    let me = nix::unistd::getuid().as_raw();
    // The runtime dir's newest wayland-*, until the shell says.
    assert_eq!(rig.screen.info().from, ScreenFrom::RuntimeDir);
    let shell = rig.dir.path().join("shell-wayland-1");
    let held = std::os::unix::net::UnixListener::bind(&shell).unwrap();
    let info = rig.screen.register(&shell.to_string_lossy(), me, me, 2).unwrap();
    assert_eq!((info.from, info.socket.as_deref()), (ScreenFrom::Shell, Some(&*shell.to_string_lossy())));
    // How many displays the shell says: a wadspace on the screen draws one window each.
    assert_eq!((info.monitors, rig.screen.monitors()), (2, 2));
    assert_eq!(rig.screen.register(&shell.to_string_lossy(), me, me, 3).unwrap().monitors, 3);
    // Only your own, only a socket, only an absolute path.
    // (Two others: root may say for anyone.)
    assert_eq!(
        rig.screen.register(&shell.to_string_lossy(), me + 2, me + 1, 1).unwrap_err().code,
        ErrorCode::Forbidden
    );
    assert_eq!(rig.screen.register("wayland-0", me, me, 1).unwrap_err().code, ErrorCode::BadRequest);
    let file = rig.dir.path().join("not-a-socket");
    std::fs::write(&file, "").unwrap();
    assert_eq!(rig.screen.register(&file.to_string_lossy(), me, me, 1).unwrap_err().code, ErrorCode::BadRequest);
    drop(held);
    std::fs::remove_file(&shell).unwrap();
    assert_eq!(rig.screen.info().from, ScreenFrom::RuntimeDir);
}

#[tokio::test]
async fn a_desktop_that_never_comes_up_is_an_error_and_one_that_stops_says_so() {
    let rig = rig();
    rig.builds.refresh_base().await;
    rig.fake.state.lock().unwrap().desktop_after = u32::MAX;
    let id = rig.wadspace("Slow", &[AppId::Terminal], &[]);
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    // Its container stops while it waits.
    tokio::time::sleep(Duration::from_millis(50)).await;
    rig.fake.exit(&format!("wad-{id}"));
    rig.runs.settled(&id).await;
    let st = rig.runs.state(&id);
    assert_eq!(st.state.phase, Phase::Error);
    assert!(st.state.error.as_deref().unwrap().contains("stopped before its desktop was up"), "{st:?}");
    // It can be opened again.
    rig.fake.state.lock().unwrap().desktop_after = 0;
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    assert_eq!(rig.runs.state(&id).state.phase, Phase::Ready);
}

/// `:z` reads every file's label at each start: a home gets it once, and
/// again only when its volume is another one.
#[tokio::test]
async fn a_home_is_labelled_the_first_time_and_when_its_volume_is_new() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Home", &[AppId::Terminal], &[]);
    let volume = format!("wad-{id}-config");
    let made = |at: &str| rig.fake.state.lock().unwrap().volumes_made.insert(volume.clone(), at.to_string());
    let labels = async || {
        rig.runs.open(&id, SessionDisplay::Screen).unwrap();
        rig.runs.settled(&id).await;
        assert_eq!(rig.runs.state(&id).state.phase, Phase::Ready);
        let unit = rig.fake.state.lock().unwrap().units[&format!("wad-{id}.container")].clone();
        rig.runs.stop(&id).await.unwrap();
        let line = unit.lines().find(|l| l.starts_with(&format!("Volume={volume}:"))).unwrap().to_string();
        line.contains(":z")
    };
    // Podman doesn't say which volume it is: labelled every time.
    assert!(labels().await);
    assert!(labels().await);
    made("2026-12-01T10:00:00Z");
    assert!(labels().await, "not known to be labelled");
    assert!(!labels().await, "labelled by the start before");
    // Removed and made again under the same name.
    made("2026-12-29T10:00:00Z");
    assert!(labels().await);
    assert!(!labels().await);
}

#[tokio::test]
async fn a_wadspace_trashed_stops_and_one_deleted_for_good_is_forgotten() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Trash me", &[AppId::Terminal], &[]);
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    let out = rig.docs.apply(wad_model::Op::Trash { ws: id.clone() }).unwrap();
    rig.runs.edited(&out.changed).await;
    assert_eq!(rig.runs.state(&id).state.phase, Phase::Idle);
    assert!(rig.fake.calls().contains(&format!("stop wad-{id}.service")));

    // An empty one discarded: gone for good, and what wadd kept for it too.
    let empty = rig.wadspace("Empty", &[], &[]);
    rig.runs.open(&empty, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&empty).await;
    assert!(rig.fake.state.lock().unwrap().units.contains_key(&format!("wad-{empty}.container")));
    let out = rig.docs.apply(wad_model::Op::DiscardIfEmpty { ws: empty.clone() }).unwrap();
    assert_eq!(out.changed, std::slice::from_ref(&empty));
    rig.runs.edited(&out.changed).await;
    assert!(rig.fake.calls().contains(&format!("stop wad-{empty}.service")));
    assert!(!rig.fake.state.lock().unwrap().units.contains_key(&format!("wad-{empty}.container")));
    assert!(!rig.state_dir().join("extra").join(&empty).exists());
    assert!(rig.runs.states().iter().all(|r| r.id != empty));
}

#[tokio::test]
async fn a_reconcile_while_its_starting_leaves_it_starting_as_it_was_shown() {
    // (The real race is across threads: the Starting event wakes reconcile
    // before open() has registered the bring-up. open() now does both under
    // the task map's lock, and reconcile never takes a Starting one for
    // stopped; this checks what follows from that.)
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Racy", &[AppId::Terminal], &[]);
    // Opened, and reconciled before its bring-up has made its container.
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.reconcile().await;
    let st = rig.runs.state(&id);
    assert_ne!(st.state.phase, Phase::Idle, "taken for stopped: {st:?}");
    assert_eq!(st.display, Some(SessionDisplay::Screen));
    rig.runs.settled(&id).await;
    let st = rig.runs.state(&id);
    assert_eq!((st.state.phase, st.display), (Phase::Ready, Some(SessionDisplay::Screen)), "{st:?}");
}

#[tokio::test]
async fn one_of_wadspaces_own_pictures_comes_with_it() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Dunes", &[AppId::Terminal], &[]);
    let look = |value: &str| wad_model::edit::Op::SetWallpaper {
        ws: id.clone(),
        wallpaper: wad_model::Wallpaper::Image { value: value.into() },
    };
    rig.docs.apply(look("/wallpapers/art/dunes.svg")).unwrap();
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    let copied = rig.state_dir().join("extra").join(&id).join("wallpaper.svg");
    assert!(read(&copied).contains("<svg"), "the art's picture is in its extra folder");
    // A path that climbs out of the pictures isn't taken.
    rig.runs.stop(&id).await.unwrap();
    rig.docs.apply(look("/wallpapers/../../../etc/hostname")).ok();
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    assert!(!rig.state_dir().join("extra").join(&id).join("wallpaper.svg").exists());
}

#[tokio::test]
async fn a_new_sign_in_reaches_the_wadspaces_running_and_no_others() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let on = rig.wadspace("On", &[], &[]);
    let _off = rig.wadspace("Off", &[], &[]);
    rig.runs.open(&on, SessionDisplay::Window).unwrap();
    rig.runs.settled(&on).await;
    let follow = tokio::spawn(rig.runs.clone().follow_sign_in());
    tokio::time::sleep(Duration::from_millis(20)).await;
    rig.fake.create_secret("github_token", b"gho_new\n").await.unwrap();
    let account = wad_proto::GithubAccount { login: "sam".into(), name: "Sam".into(), scopes: vec![] };
    rig.bus.publish(Event::Github { account: Some(account) });
    for _ in 0..100 {
        if !rig.fake.state.lock().unwrap().given.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let given = rig.fake.state.lock().unwrap().given.clone();
    assert_eq!(
        given.into_iter().collect::<Vec<_>>(),
        [((format!("wad-{on}"), "github_token".into()), "gho_new".into())]
    );
    follow.abort();
}

#[tokio::test]
async fn a_page_opens_in_a_wadspaces_browser_once_its_desktop_is_up() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Web", &[AppId::Wadbrowser], &[]);
    let page = "https://a.example/x?y=1";
    let sent = |rig: &common::Rig| {
        let calls = rig.fake.calls();
        calls.iter().filter(|c| c.starts_with(&format!("exec wad-{id} abc sh -c")) && c.ends_with(page)).count()
    };
    // Asked before it's opened: it waits.
    rig.runs.browse(&id, page).unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(sent(&rig), 0);
    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    for _ in 0..200 {
        if sent(&rig) == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(sent(&rig), 1, "{:?}", rig.fake.calls());

    // Only a web address, in a wadspace that has WadBrowser.
    for bad in ["file:///etc/passwd", "--private", "https://a.example/a b", ""] {
        assert_eq!(rig.runs.browse(&id, bad).unwrap_err().code, ErrorCode::BadRequest, "{bad}");
    }
    let plain = rig.wadspace("Plain", &[AppId::Terminal], &[]);
    assert_eq!(rig.runs.browse(&plain, page).unwrap_err().code, ErrorCode::Conflict);
    assert_eq!(rig.runs.browse("nope", page).unwrap_err().code, ErrorCode::NotFound);
}
