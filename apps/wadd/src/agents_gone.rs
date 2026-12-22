//! What the agent feature left behind (it's gone): `agents.json`, and the
//! sandboxes it lists that were never closed. Once: the file goes with them.
//! The sandboxes go to the Trash, so one that's wanted can be put back.

use std::path::Path;

use serde::Deserialize;

use crate::library::Docs;

#[derive(Default, Deserialize)]
#[serde(default)]
struct Left {
    sandboxes: Vec<Sandbox>,
}

#[derive(Deserialize)]
struct Sandbox {
    ws: String,
}

pub fn clean(state_dir: &Path, docs: &Docs) {
    let file = state_dir.join("agents.json");
    let Ok(bytes) = std::fs::read(&file) else { return };
    let left: Left = serde_json::from_slice(&bytes).unwrap_or_default();
    for s in left.sandboxes {
        // Only a sandbox (sealed), whatever the file says.
        if !docs.wadspace(&s.ws).is_some_and(|w| w.sealed && !w.is_trashed()) {
            continue;
        }
        if let Err(e) = docs.apply(wad_model::Op::Trash { ws: s.ws.clone() }) {
            tracing::warn!("{}: an agent's old sandbox: {}", s.ws, e.message);
            return;
        }
    }
    if let Err(e) = std::fs::remove_file(&file) {
        tracing::warn!("{}: {e}", file.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{events::Bus, store::Store};
    use wad_proto::{MachineInfo, Profile};

    #[test]
    fn its_sandboxes_go_to_the_trash_and_nothing_else_does() {
        let dir = tempfile::tempdir().unwrap();
        let bus =
            Bus::new(MachineInfo { id: "m".into(), name: "M".into(), version: "0".into(), profile: Profile::User });
        let docs = Docs::open(Store::new(dir.path()).unwrap(), bus, "m").unwrap();
        let new = |name: &str| {
            let op = serde_json::from_value(serde_json::json!({"op": "space.create", "name": name})).unwrap();
            docs.apply(op).unwrap().created.unwrap()
        };
        let (sandbox, mine) = (new("Sandbox · x"), new("Mine"));
        docs.apply(wad_model::Op::Seal { ws: sandbox.clone() }).unwrap();
        let file = dir.path().join("agents.json");
        let left = serde_json::json!({"agents": [{"id": "agent-1"}], "sandboxes": [
            {"id": "sandbox-1", "ws": sandbox}, {"id": "sandbox-2", "ws": mine}, {"id": "sandbox-3", "ws": "gone"}]});
        std::fs::write(&file, left.to_string()).unwrap();
        clean(dir.path(), &docs);
        assert!(docs.wadspace(&sandbox).unwrap().is_trashed());
        assert!(!docs.wadspace(&mine).unwrap().is_trashed());
        assert!(!file.exists(), "once");
        clean(dir.path(), &docs);
    }
}
