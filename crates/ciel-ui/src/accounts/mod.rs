//! Apple Music, Deezer and Qobuz: each one's web player, hidden while Ciel reads your
//! lists, as Spotify's is. `ciel_core::accounts` reads what their scripts answer.

use dioxus::prelude::*;

use crate::web_player::{Site, WebPlayer, use_web_player};

/// Wraps a service's `operations` in what every script shares: it runs on its own site
/// only, posts each reply, and says when it is ready.
macro_rules! script {
    ($origin:literal, $operations:literal) => {
        concat!(
            r#"
// Runs inside the service's own web player. It asks what the player asks; your sign-in
// never leaves the page, only the replies reach Ciel.
(() => {
  if (location.origin !== '"#,
            $origin,
            r#"' || window.ciel) return;
  const tell = (said) => window.ipc.postMessage(JSON.stringify(said));
"#,
            $operations,
            r#"
  window.ciel = async (number, operation, variables) => {
    try {
      tell({ number, status: 200, body: await operations[operation](variables) });
    } catch (problem) {
      tell({ number, status: problem.status ?? 0, problem: problem.problem ?? String(problem) });
    }
  };
  tell({ ready: true });
})();
"#
        )
    };
}

mod apple;
mod deezer;
mod qobuz;
#[cfg(test)]
mod tests;

/// Every service Ciel reads besides Spotify.
pub const SITES: &[&Site] = &[&apple::SITE, &deezer::SITE, &qobuz::SITE];

/// Each service's page, in the order of `SITES`.
#[derive(Clone)]
struct Players(Vec<WebPlayer>);

/// Makes every service's page available everywhere.
pub fn use_accounts() {
    let players: Vec<WebPlayer> = SITES.iter().copied().map(use_web_player).collect();
    use_context_provider(move || Players(players));
}

/// The service called `key`, and its page.
pub fn use_player(key: &str) -> Option<(&'static Site, WebPlayer)> {
    let players = use_context::<Players>();
    let at = SITES.iter().position(|site| site.key == key)?;
    Some((SITES[at], players.0[at].clone()))
}
