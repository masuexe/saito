//! Program Advances use consecutive selected slots in selection order.
use super::folder::Chip;
use crate::{Game, ScratchPad};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Recipe {
    ingredients: Vec<Chip>,
    result: u16,
}

impl Recipe {
    fn matches(&self, picked: &[Chip]) -> bool {
        let mut wildcard = false;
        self.ingredients.len() <= picked.len()
            && self.ingredients.iter().zip(picked).all(|(want, got)| {
                if want.id != got.id {
                    return false;
                }
                if want.code == 0 || want.code == got.code {
                    return true;
                }
                if got.code != 100 || wildcard {
                    return false;
                }
                wildcard = true;
                true
            })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programs(Vec<Recipe>);

impl Programs {
    pub(super) fn from_lon(catalog: &crate::lon::Catalog) -> Self {
        Self(
            catalog
                .recipes()
                .iter()
                .map(|recipe| Recipe {
                    ingredients: recipe
                        .ingredients
                        .iter()
                        .map(|chip| Chip {
                            id: chip.id,
                            code: chip.code,
                        })
                        .collect(),
                    result: recipe.result,
                })
                .collect(),
        )
    }

    pub fn read(sp: &ScratchPad<'_>) -> Result<Self, &'static str> {
        if sp.game() != Game::Pon {
            return Err("expected PoN");
        }
        let bytes = sp
            .entry(20)
            .filter(|v| v.len() == 34 * 8)
            .ok_or("invalid PoN PA archive")?;
        let mut recipes = Vec::with_capacity(34);
        for row in bytes.as_chunks::<8>().0 {
            let word = u32::from_be_bytes(row[4..].try_into().unwrap());
            let result = u8::try_from(word >> 20)
                .ok()
                .filter(|id| (181..=208).contains(id))
                .ok_or("invalid PA result")?;
            let len = if row[0] == 0 { 3 } else { 4 };
            let mut ingredients = Vec::with_capacity(len);
            for i in 0..len {
                let id = row[3 - i];
                let code = ((word >> (5 * i)) & 31) as u8;
                if !(2..=180).contains(&id) || code > 26 {
                    return Err("invalid PA ingredient");
                }
                ingredients.push(Chip { id, code });
            }
            recipes.push(Recipe {
                ingredients,
                result: result.into(),
            });
        }
        Ok(Self(recipes))
    }

    /// The game accepts the first match, scanning by position then recipe.
    pub fn resolve(&self, picked: &[Chip]) -> Vec<u16> {
        let mut ids: Vec<_> = picked.iter().map(|chip| u16::from(chip.id)).collect();
        for start in 0..picked.len() {
            if let Some(recipe) = self.0.iter().find(|r| r.matches(&picked[start..])) {
                ids.splice(start..start + recipe.ingredients.len(), [recipe.result]);
                break;
            }
        }
        ids
    }
}

#[test]
fn one_substitution_and_exact_order() {
    let chip = |code| Chip { id: 3, code };
    let programs = Programs(vec![Recipe {
        ingredients: vec![chip(1), chip(2), chip(3)],
        result: 190,
    }]);
    let resolve =
        |codes: &[u8]| programs.resolve(&codes.iter().copied().map(chip).collect::<Vec<_>>());
    assert_eq!(resolve(&[4, 1, 100, 3, 5]), [3, 190, 3]);
    assert_eq!(resolve(&[1, 100, 100]), [3, 3, 3]);
    assert_eq!(resolve(&[3, 2, 1]), [3, 3, 3]);
    assert_eq!(resolve(&[1, 2]), [3, 3]);
}
