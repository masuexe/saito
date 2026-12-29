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
        shell
            .games
            .pon
            .as_deref()
            .and_then(|data| resources::Resources::read(data, &shell.settings.pon_build))
            .map(|(assets, _)| assets.scene(None, 0))
            .unwrap_or_default(),
    );
}
