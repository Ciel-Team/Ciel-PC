//! Apple Music, Deezer and Qobuz: each one's web player, hidden while Ciel reads your
//! lists, as Spotify's is. `ciel_core::accounts` reads what their scripts answer.

use crate::web_player::Site;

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

mod deezer;
#[cfg(test)]
mod tests;

/// Every service Ciel reads besides Spotify.
pub const SITES: &[&Site] = &[&deezer::SITE];
