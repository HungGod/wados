//! What plays inside the wadspaces here (`/v1/media`, the `media` event).

use serde::{Deserialize, Serialize};

/// Something a wadspace plays, or has paused: a page's video, a music program.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    /// The wadspace it's in.
    pub ws: String,
    /// Which of its players: for [`PlayerRequest`].
    pub id: String,
    /// The song's or the video's; the page's when it doesn't say.
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub artist: String,
    pub playing: bool,
    /// Whether it can go to the next one, and to the one before.
    pub next: bool,
    pub previous: bool,
    /// When it last began to play (milliseconds since the epoch).
    pub since: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayerAct {
    Play,
    Pause,
    Next,
    Previous,
    /// It pauses, and isn't among the players until it plays again.
    Stop,
}

/// `POST /v1/media`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerRequest {
    pub ws: String,
    pub id: String,
    pub act: PlayerAct,
}

/// The players that have to pause for the one that began last: a phone
/// plays one thing at a time.
pub fn over(players: &[Player]) -> impl Iterator<Item = &Player> {
    let last = players.iter().filter(|p| p.playing).max_by_key(|p| p.since);
    players.iter().filter(move |p| p.playing && Some(*p) != last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_that_began_goes_on_alone() {
        let p = |id: &str, playing, since| Player { id: id.into(), playing, since, ..Player::default() };
        let l = [p("a", true, 5), p("b", true, 9), p("c", false, 12), p("d", true, 1)];
        assert_eq!(over(&l).map(|p| p.id.as_str()).collect::<Vec<_>>(), ["a", "d"]);
        assert_eq!(over(&l[1..3]).count(), 0);
        assert_eq!(over(&[]).count(), 0);
    }
}
