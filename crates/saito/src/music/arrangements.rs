//! Alternate soundtracks for a background. Only the presentation RNG draws from these groups.
use super::{Games, Ready, resolve_theme};
use saito_battle::content::BackgroundId;
use saito_frontend::preload::SoundParts;
use saito_match::pick::Picks;
use std::collections::HashMap;
use std::sync::Arc;

type Song = (&'static str, &'static str);
type Groups = &'static [&'static [Song]];

const EXE4_VIRUS: &[Song] = &[("exe4", "virus-battle"), ("exe5", "ds-exe4-battle")];
const EXE45_VIRUS: &[Song] = &[("exe45", "virus-battle"), ("exe5", "ds-exe45-battle")];

/// Each nonempty group gets an equal share. EXE1 and OSS sound similar, so
/// they share the original half. EXE4 and EXE4.5 each get their own half.
fn groups(game: &str, song: &str, name: &str, shared: bool) -> Option<Groups> {
    Some(match (game, song) {
        ("exe1" | "oss", "operation") => &[&[("exe1", "operation"), ("oss", "operation")], &[("exe5", "ds-exe1-battle")]],
        ("exe1" | "oss", "net-battle") => &[&[("exe1", "net-battle"), ("oss", "net-battle")]],
        ("exe1" | "oss", "final-battle") => &[&[("exe1", "final-battle"), ("oss", "final-battle")]],
        ("exe2", "virus-battle") => &[&[("exe2", "virus-battle"), ("exe5", "ds-exe2-battle")]],
        ("exe3", "virus-battle") => &[&[("exe3", "virus-battle"), ("exe5", "ds-exe3-battle")]],
        ("exe4" | "exe45", "virus-battle") if shared => &[EXE4_VIRUS, EXE45_VIRUS],
        ("exe4" | "exe45", _) if shared && name == "duo" => &[&[("exe4", "final-battle")], &[("exe45", "boss-battle")]],
        ("exe4" | "exe45", "boss-battle") if shared => &[&[("exe4", "boss-battle")], &[("exe45", "boss-battle")]],
        ("exe4" | "exe45", "tournament-battle") if shared => &[&[("exe4", "tournament-battle")], &[("exe45", "tournament-battle")]],
        ("exe45", "virus-battle") => &[EXE45_VIRUS],
        ("exe5", "virus-battle") => &[&[("exe5", "virus-battle"), ("exe5", "ds-virus-battle")]],
        ("exe5", "boss-battle") => &[&[("exe5", "boss-battle"), ("exe5", "ds-boss-battle")]],
        ("exe5", "final-battle") => &[&[("exe5", "final-battle"), ("exe5", "ds-final-battle")]],
        ("exegp", "navi-battle") => &[&[("exegp", "navi-battle")], &[("exen1b", "navi-battle")]],
        ("exegp", "rival-battle") => &[&[("exegp", "rival-battle")], &[("exen1b", "rival-battle")]],
        ("exegp", "final-battle") => &[&[("exegp", "final-battle")], &[("exen1b", "final-battle")]],
        _ => return None,
    })
}

pub(crate) struct Track {
    pub game: &'static str,
    pub song: &'static str,
    pub parts: SoundParts,
}

pub(crate) struct Arrangements(Vec<Vec<Track>>);

impl Arrangements {
    fn groups_for(games: &Games, ready: &Ready, game: &str, name: &str) -> Option<Groups> {
        let other = games.read(game);
        // Use the raw pairing before applying the EXE5DS preference. The audio-only
        // EXE4.5 catalog contains only exclusive scenes, including its own Undernet.
        let native = game == ready.content().game();
        let song = if native {
            ready.content().music_of_background(name)
        } else if let Some(of) = &other {
            of.content().music_of_background(name)
        } else {
            super::extra_background_song(ready, game, name)
        }?;
        let shared = match game {
            // All 27 EXE4 scenes recur in EXE4.5, even when only the extra
            // audio bank is mounted and its catalog omits the duplicate scenes.
            "exe4" => true,
            "exe45" => (native || other.is_some()) && ready.content().background_handle("exe4", name).is_some(),
            _ => false,
        };
        groups(game, song, name, shared)
    }

    pub fn for_background(games: &Games, ready: &Ready, id: BackgroundId) -> Option<Self> {
        let (game, name) = ready.content().background_of(id)?;
        Self::resolve(games, ready, Self::groups_for(games, ready, game, name)?)
    }

    /// Practice can switch to any background mid-round. Share the resolved
    /// song tables between scenes with the same choices.
    pub fn for_practice(games: &Games, ready: &Ready) -> HashMap<BackgroundId, Arc<Self>> {
        let mut cache = HashMap::new();
        let mut variants = HashMap::new();
        for id in (0..=u16::MAX).map(BackgroundId) {
            let Some((game, name)) = ready.content().background_of(id) else {
                break;
            };
            let Some(groups) = Self::groups_for(games, ready, game, name) else {
                continue;
            };
            let pool = cache
                .entry(groups)
                .or_insert_with(|| Self::resolve(games, ready, groups).map(Arc::new));
            if let Some(pool) = pool {
                variants.insert(id, pool.clone());
            }
        }
        variants
    }

    fn resolve(games: &Games, ready: &Ready, groups: Groups) -> Option<Self> {
        let mut available = Vec::new();
        for group in groups {
            let tracks: Vec<_> = group
                .iter()
                .filter_map(|&(game, song)| resolve_theme(games, ready, game, song).map(|parts| Track { game, song, parts }))
                .collect();
            if !tracks.is_empty() {
                available.push(tracks);
            }
        }
        (!available.is_empty()).then_some(Self(available))
    }

    pub fn pick(&self, seed: u32, round: usize) -> &Track {
        let mut picks = Picks::new(seed ^ 0x4152_5247 ^ (round as u32).wrapping_mul(0x9E37_79B1));
        let group = &self.0[picks.below(self.0.len())];
        &group[picks.below(group.len())]
    }
}
