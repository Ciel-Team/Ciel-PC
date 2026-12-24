//! Apple Music, read through the MusicKit its own site sets up.

use crate::web_player::Site;

pub const SITE: Site = Site {
    key: "apple",
    name: "Apple Music",
    url: "https://music.apple.com/",
    host: "music.apple.com",
    script: script!(
        "https://music.apple.com",
        r#"
  // The site sets MusicKit up, and reads the sign-in, after the page has loaded.
  const signedIn = async () => {
    let kit;
    for (let tries = 0; tries < 20; tries++) {
      kit = window.MusicKit?.getInstance?.();
      if (kit?.isAuthorized) return kit;
      await new Promise((done) => setTimeout(done, 500));
    }
    throw kit ? { status: 401 } : { problem: 'Apple Music didn’t load' };
  };
  const page = async (path, from) => {
    const kit = await signedIn();
    let reply;
    try {
      reply = await kit.api.music(path, { limit: 100, offset: from });
    } catch (problem) {
      reply = { failed: problem };
    }
    // Some failures throw, others come back inside the reply.
    const failed = reply.failed ?? reply.data.errors?.[0];
    if (failed) {
      const status = Number(failed.status ?? failed.response?.status) || 0;
      // An empty library or playlist answers as not found.
      if (status === 404) return { rows: [], next: null };
      throw { status, problem: String(failed.title ?? failed.message ?? failed) };
    }
    const rows = reply.data.data ?? [];
    return { rows, next: reply.data.next && rows.length ? from + rows.length : null };
  };
  const card = (it) => ({
    id: it.id,
    title: it.attributes.name,
    picture: it.attributes.artwork?.url.replace('{w}', 300).replace('{h}', 300) ?? null,
  });

  const operations = {
    me: async () => {
      await signedIn();
      return { name: '' };
    },
    lists: async () => {
      const lists = [{ id: 'library', title: '', picture: null }];
      for (let from = 0; from !== null; ) {
        const { rows, next } = await page('/v1/me/library/playlists', from);
        lists.push(...rows.map(card));
        from = next;
      }
      return { lists };
    },
    songs: async ({ id, from }) => {
      const path = id === 'library'
        ? '/v1/me/library/songs'
        : `/v1/me/library/playlists/${id}/tracks`;
      const { rows, next } = await page(path, from);
      return {
        songs: rows.map((it) => ({
          id: it.id,
          title: it.attributes.name,
          artist: it.attributes.artistName,
          album: it.attributes.albumName ?? null,
          seconds: it.attributes.durationInMillis / 1000 || null,
        })),
        next,
      };
    },
  };
"#
    ),
};
