use super::{Screen, ScreenId, Shell};

#[cfg(not(pon))]
#[derive(Default)]
pub struct Pon;

#[cfg(not(pon))]
impl Screen for Pon {
    fn show(&mut self, shell: &mut Shell) {
        shell.go(ScreenId::Menu);
    }
}

#[cfg(pon)]
mod play;
#[cfg(pon)]
pub use play::Pon;

#[cfg(pon)]
mod replay;

#[cfg(pon)]
mod resources;

#[cfg(all(test, pon))]
mod loopback;

#[cfg(pon)]
pub(super) fn preview(shell: &Shell) {
    use slint::ComponentHandle;
    let ui = shell.ui();
    let view = ui.global::<saito_ui::PonView>();
    view.set_left("".into());
    view.set_chip("".into());
    view.set_scene(
        load(shell)
            .map(|(assets, _)| assets.scene(None, 0))
            .unwrap_or_default(),
    );
}

#[cfg(pon)]
fn saved(shell: &Shell, game: doja_compat::Game) -> &[u8] {
    match game {
        doja_compat::Game::Pon => &shell.settings.pon_build,
        doja_compat::Game::Lon => &shell.settings.lon_build,
    }
}

#[cfg(pon)]
fn load(shell: &Shell) -> Option<(resources::Resources, bool)> {
    let game = match shell.game()? {
        "exepon" => doja_compat::Game::Pon,
        "exelon" => doja_compat::Game::Lon,
        _ => return None,
    };
    let data = shell.games.doja.get(game.id())?;
    let result = resources::Resources::read(data, saved(shell, game))?;
    (result.0.rules.game() == game).then_some(result)
}
