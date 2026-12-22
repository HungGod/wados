//! A phone given to a wadspace, on the fake machine.

mod common;

use std::sync::Arc;

use common::{Rig, rig};
use wad_model::SessionDisplay;
use wad_proto::{Event, UsbUse};
use wadd::usb::{FakeUsb, MachineUsb};

const PHONE: &str = "18d1:4ee7:PX8";

fn usb(rig: &Rig, fake: Arc<FakeUsb>) -> Arc<MachineUsb> {
    MachineUsb::new(&rig.state_dir(), fake, rig.fake.clone(), rig.docs.clone(), rig.runs.clone(), rig.bus.clone())
}

fn to(ws: Option<&str>) -> UsbUse {
    UsbUse { key: PHONE.into(), ws: ws.map(String::from) }
}

#[tokio::test]
async fn a_phone_goes_to_its_wadspace_and_comes_back() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Dev", &[], &[]);
    let fake = Arc::new(FakeUsb::sample());
    let u = usb(&rig, fake.clone());
    u.look().await;
    assert!(fake.inside.lock().unwrap().is_empty());

    // For it, while it isn't open: it waits.
    let now = u.assign(to(Some(&id))).await.unwrap();
    assert_eq!((now.devices[0].ws.as_deref(), now.devices[0].given), (Some(id.as_str()), false));

    rig.runs.open(&id, SessionDisplay::Screen).unwrap();
    rig.runs.settled(&id).await;
    u.look().await;
    assert!(u.status().devices[0].given);
    let was: Vec<_> = fake.inside.lock().unwrap().iter().copied().collect();
    assert_eq!(was.len(), 1);

    // Unplugged, and in again with another number: given again, and said.
    let phone = fake.plugged.lock().unwrap().remove(0);
    u.look().await;
    assert!(fake.inside.lock().unwrap().is_empty());
    let (_, mut rx) = rig.bus.subscribe();
    fake.plugged.lock().unwrap().insert(0, wadd::usb::Plugged { dev: 9, ..phone });
    u.look().await;
    assert!(fake.inside.lock().unwrap().iter().all(|i| i.2 == 9) && u.status().devices[0].given);
    let mut said = vec![];
    while let Ok(e) = rx.try_recv() {
        if let Event::Notice { title, body, .. } = e {
            said.push((title, body.unwrap_or_default()));
        }
    }
    assert_eq!(said, [("Google Pixel 8 is plugged in".to_string(), "It’s in Dev.".to_string())]);

    // Whose it is outlives wadd.
    assert_eq!(usb(&rig, fake.clone()).status().devices.len(), 0);
    let again = usb(&rig, fake.clone());
    again.look().await;
    assert_eq!(again.status().devices[0].ws.as_deref(), Some(id.as_str()));

    let now = u.assign(to(None)).await.unwrap();
    assert_eq!((now.devices[0].ws.as_deref(), now.devices[0].given), (None, false));
    assert!(fake.inside.lock().unwrap().is_empty());
}

#[tokio::test]
async fn what_wados_uses_itself_stays_with_it() {
    let rig = rig();
    rig.builds.refresh_base().await;
    let id = rig.wadspace("Dev", &[], &[]);
    let u = usb(&rig, Arc::new(FakeUsb::sample()));
    u.look().await;
    for key in ["0951:16e6:port-1-1", "0781:5583:SD1", "not:plugged:in"] {
        assert!(u.assign(UsbUse { key: key.into(), ws: Some(id.clone()) }).await.is_err(), "{key}");
    }
    assert!(u.assign(to(Some("no-such"))).await.is_err());
}
