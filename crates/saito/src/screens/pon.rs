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
#[cfg(pon)]
pub(crate) use resources::room_portraits;

#[cfg(all(test, pon))]
mod loopback;

#[cfg(all(test, pon, target_os = "linux"))]
mod watch_window;

#[cfg(pon)]
pub(super) struct Preview {
    assets: resources::Resources,
    recording: replay::Playback,
    due: web_time::Instant,
}

#[cfg(pon)]
impl Preview {
    pub fn open(shell: &Shell) -> Option<Self> {
        use slint::ComponentHandle;
        let ui = shell.ui();
        let view = ui.global::<saito_ui::PonView>();
        view.set_left("".into());
        view.set_chip("".into());
        view.set_scene(Default::default());
        let (assets, _) = load(shell)?;
        view.set_scene(assets.scene(None, 0));
        if shell.still {
            return None;
        }
        let recording = replay::list(&crate::paths::replays(), assets.rules.game())
            .iter()
            .take(3)
            .find_map(|p| replay::Playback::read(&assets.rules, p))?;
        Some(Self {
            assets,
            recording,
            due: web_time::Instant::now(),
        })
    }
    pub fn frame(&mut self, shell: &Shell, now: web_time::Instant) {
        use slint::ComponentHandle;
        if now < self.due {
            return;
        }
        let pb = &mut self.recording;
        if pb.paused {
            pb.seek(0);
            pb.paused = false;
        }
        pb.advance();
        shell
            .ui()
            .global::<saito_ui::PonView>()
            .set_scene(self.assets.scene(Some(&pb.game), pb.cursor));
        self.due = now
            + if pb.paused {
                std::time::Duration::from_secs(2)
            } else {
                crate::pon_net::TICK
            };
    }
}

#[cfg(pon)]
fn saved(shell: &Shell, game: doja_compat::Game) -> &[u8] {
    if let Some(lib) = shell.settings.doja_folders.get(game.id())
        && let Some(folder) = lib.folders.get(lib.chosen).or_else(|| lib.folders.first())
    {
        return &folder.build;
    }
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
