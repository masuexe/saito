//! The order the creator's lists keep: the game's library order (its
//! game's `library.toml`, `saito_content::library`): the chips by the
//! game's library tabs in their order and in each the order its library
//! screen lists them, the entries of each of the game's collections in
//! theirs; what isn't in it after, by key.

use saito_battle::Content;
use saito_content::library::{self, Library, Rank};
use saito_content_api::{ChipHandle, EntryHandle, NaviHandle};
use std::collections::HashMap;
use std::path::Path;

/// A game's library order, and its chips' places by key.
#[derive(Clone, Debug, Default)]
pub struct Order {
    lib: Library,
    chips: HashMap<String, Rank>,
}

impl Order {
    /// The order of game `game` in content folder `dir`; by key alone where
    /// it has none (or its file is wrong).
    pub fn load(dir: &Path, game: &str) -> Order {
        match library::load(&dir.join(game)) {
            Ok(Some(lib)) => {
                let chips = lib.chip_ranks().into_iter().map(|(k, r)| (k.to_string(), r)).collect();
                Order { lib, chips }
            }
            _ => Order::default(),
        }
    }

    /// A chip's place in the library's order, by its key in its game (a library's section and the place in
    /// it: `saito_match::build::LibraryRank`); none: no library lists it.
    pub fn chip_rank(&self, key: &str) -> Option<Rank> {
        self.chips.get(key).copied()
    }

    /// Unlisted navis keep the default order, with the form-changing navi first.
    pub fn navi_rank(&self, c: &Content, navi: NaviHandle) -> (usize, bool) {
        let key = saito_match::ids::local(&c.defs.navi(navi).key);
        let index = self.lib.navis.iter().position(|k| k == key).unwrap_or(usize::MAX);
        (index, !c.navi(navi).changes_form())
    }

    /// Sort chips (each with what is shown of it).
    pub fn chips<T>(&self, c: &Content, list: &mut [(T, ChipHandle)]) {
        library::sort_by_rank(list, |(_, h)| saito_match::ids::local(&c.defs.chip(*h).key), |k| self.chips.get(k).copied());
    }

    /// Sort entries of collection `collection`.
    pub fn entries<T>(&self, c: &Content, collection: &str, list: &mut [(T, EntryHandle)]) {
        library::sort_by_rank(list, |(_, h)| c.defs.entry(*h).id(), |k| self.lib.entry_rank(collection, k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navi_select_uses_the_games_order_without_changing_handles() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let c = saito_match::testing::exe45_content();
        let order = Order::load(&dir, c.game());
        let mut navis = saito_match::navis(&c, c.game());
        navis.sort_by_key(|&n| order.navi_rank(&c, n));
        let keys: Vec<_> = navis.iter().map(|&n| c.defs.navi(n).key.as_str()).collect();
        assert_eq!(keys, [
            "megaman", "roll", "gutsman", "numberman", "fireman", "woodman",
            "windman", "searchman", "aquaman", "thunderman", "metalman", "junkman", "protoman",
            "starman", "napalmman", "iceman", "elecman", "plantman", "knightman", "shadowman", "bass",
        ]);
    }
}
