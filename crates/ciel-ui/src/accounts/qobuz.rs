//! Qobuz, read through the API its own player calls, signed as the player signs it.

use crate::web_player::Site;

pub const SITE: Site = Site {
    key: "qobuz",
    name: "Qobuz",
    url: "https://play.qobuz.com/",
    host: "play.qobuz.com",
    script: script!(
        "https://play.qobuz.com",
        r#"
  const API = 'https://www.qobuz.com/api.json/0.2/';
  const PAGE = 500;
  // The player's requests carry these. They are noted as it sends them, and go nowhere else.
  const sent = {};
  const note = (name, value) => {
    const key = String(name).toLowerCase();
    if (key === 'x-app-id' || key === 'x-user-auth-token') sent[key] = value;
  };
  const setHeader = XMLHttpRequest.prototype.setRequestHeader;
  XMLHttpRequest.prototype.setRequestHeader = function (name, value) {
    note(name, value);
    return setHeader.call(this, name, value);
  };
  const ask = window.fetch.bind(window);
  window.fetch = (input, init) => {
    new Headers(init?.headers ?? input?.headers).forEach((value, name) => note(name, value));
    return ask(input, init);
  };
  const signedIn = async () => {
    for (let tries = 0; tries < 60; tries++) {
      if (sent['x-app-id'] && sent['x-user-auth-token']) return;
      await new Promise((done) => setTimeout(done, 500));
    }
    // The player's requests were seen with no account on them, or none were seen.
    throw sent['x-app-id'] ? { status: 401 } : { problem: 'Qobuz didn’t load' };
  };
  const call = async (path) => {
    await signedIn();
    const answer = await ask(API + path, { headers: {
      'X-App-Id': sent['x-app-id'],
      'X-User-Auth-Token': sent['x-user-auth-token'],
    } });
    // A token that has run out is dropped, and the next one waited for.
    if (answer.status === 401) delete sent['x-user-auth-token'];
    if (!answer.ok) throw { status: answer.status };
    return answer.json();
  };

  const operations = {
    // Asked of the server, so a token that has run out doesn't count.
    me: async () => {
      await call('playlist/getUserPlaylists?limit=1');
      return { name: '' };
    },
    lists: async () => {
      const { playlists } = await call(`playlist/getUserPlaylists?limit=${PAGE}`);
      const mine = playlists.items.map((it) =>
        ({ id: String(it.id), title: it.name, picture: it.images300?.[0] ?? null }));
      return { lists: [{ id: 'liked', title: '', picture: null }, ...mine] };
    },
    songs: async ({ id, from }) => {
      const path = id === 'liked'
        ? 'favorite/getUserFavorites?type=tracks'
        : `playlist/get?playlist_id=${encodeURIComponent(id)}&extra=tracks`;
      const { tracks } = await call(`${path}&limit=${PAGE}&offset=${from}`);
      const next = from + tracks.items.length;
      return {
        songs: tracks.items.map((it) => ({
          id: String(it.id),
          title: it.title,
          artist: it.performer?.name ?? it.album?.artist?.name ?? null,
          album: it.album?.title ?? null,
          seconds: it.duration || null,
        })),
        next: tracks.items.length && next < tracks.total ? next : null,
      };
    },
  };
"#
    ),
};
