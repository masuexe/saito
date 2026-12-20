//! Display strings keyed by cartridge ID. Numeric rules and the original
//! Japanese name continue to come from the user's cartridge.
use crate::Chip;
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZhHans {
    pub name: String,
    pub stats: String,
    pub effect: String,
    #[serde(rename = "move")]
    pub action: Option<String>,
    alias: Option<String>,
}

static TEXT: LazyLock<BTreeMap<u8, ZhHans>> = LazyLock::new(|| {
    let rows: BTreeMap<String, ZhHans> = toml::from_str(include_str!("../locales/zh-Hans.toml"))
        .expect("invalid bundled GP translations");
    rows.into_iter()
        .map(|(id, text)| (id.parse().expect("invalid GP ID"), text))
        .collect()
});

impl Chip {
    pub fn zh_hans(&self) -> Option<&'static ZhHans> {
        TEXT.get(&self.id)
    }

    pub fn display_name(&self) -> &str {
        self.zh_hans().map_or(&self.name, |text| &text.name)
    }

    /// Each space-separated term may match a different language or the ID.
    pub fn matches_query(&self, query: &str) -> bool {
        query.split_whitespace().all(|word| {
            let term = word.to_ascii_lowercase();
            let matches = |s: &str| s.to_ascii_lowercase().contains(&term);
            matches(&self.name)
                || matches(&format!("{:03}", self.id))
                || self.zh_hans().is_some_and(|text| {
                    matches(&text.name)
                        || (!term.bytes().all(|b| b.is_ascii_digit()) && matches(&text.effect))
                        || text.action.as_deref().is_some_and(matches)
                        || text.alias.as_deref().is_some_and(matches)
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NAVIS, PROGRAMS};

    #[test]
    fn complete_editor_catalog() {
        assert!(TEXT.keys().copied().eq(PROGRAMS.chain(NAVIS)));
        for (&id, text) in TEXT.iter() {
            assert!(!text.name.is_empty() && !text.effect.is_empty());
            assert!(text.stats.contains("命中率"));
            assert_eq!(text.action.is_some(), NAVIS.contains(&id));
            assert!(!text.name.contains(['[', ']']));
        }
        assert_eq!(TEXT[&190].name, "地面复原");
        assert_eq!(TEXT[&200].name, "洛克人");
        assert_eq!(TEXT[&243].name, "普通领航员V5");
    }
}
