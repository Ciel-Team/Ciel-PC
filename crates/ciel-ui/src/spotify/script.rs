//! The script run inside Spotify's own web player.

pub const SCRIPT: &str = r####"
// Runs inside Spotify's web player. It requests playlists the same way the page does, so
// your sign-in never leaves the page; only the replies reach Ciel.
(() => {
  if (location.origin !== 'https://open.spotify.com') return;
  const fetch = window.fetch.bind(window);
  const tell = (said) => window.ipc.postMessage(JSON.stringify(said));
  // Query names to use if the page has not run that query yet.
  const names = {
    libraryV3: '390c78e5b951029bad359785e69b07b536a509c581cbcd0aded5e5067f187455',
    fetchPlaylist: '21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf',
    fetchLibraryTracks: '087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240',
    profileAttributes: '08ffb4730af3746e04a8301396f20875dbbce10c75243803091a9274eacc8ac0',
    canvas: '575138ab27cd5c1b3e54da54d0a7cc8d85485402de26340c2145f0f6bb5e7a9f',
    searchTracks: 'b02683192a98dde7966b5e6655a79eeb62713eab703eda9902c932818dd52751',
  };
  let address, headers, seen;
  const ready = new Promise((resolve) => { seen = resolve; });

  window.fetch = (input, init) => {
    try {
      const url = String(input.url ?? input);
      const sent = new Headers(init?.headers ?? input.headers);
      if (url.includes('/pathfinder/') && sent.has('authorization')) {
        [address, headers] = [url.split('?')[0], sent];
        seen();
        const { operationName, extensions } = JSON.parse(init.body);
        names[operationName] = extensions.persistedQuery.sha256Hash;
      }
    } catch { /* Not one of those. */ }
    return fetch(input, init);
  };

  const ask = (operationName, variables) => fetch(address, {
    method: 'POST',
    headers,
    body: JSON.stringify({
      variables,
      operationName,
      extensions: { persistedQuery: { version: 1, sha256Hash: names[operationName] } },
    }),
  });

  // If Spotify changes its site, the new name is in the page's script.
  const rename = async (operation) => {
    const script = [...document.scripts].find((it) => /\/web-player\.[0-9a-f]+\.js/.test(it.src));
    const text = await (await fetch(script.src)).text();
    const find = (text) =>
      text.match(new RegExp(`["']${operation}["'],["']query["'],["']([0-9a-f]{64})["']`))?.[1];
    let name = find(text);
    // The search queries are in a separate script file that the main one names.
    const search = !name && text.match(/(\d+):"xpui-routes-search"/)?.[1];
    if (search) {
      for (const [, part] of text.matchAll(new RegExp(`\\b${search}:"([0-9a-f]{8})"`, 'g'))) {
        const answer = await fetch(new URL(`xpui-routes-search.${part}.js`, script.src));
        if (answer.ok) {
          name = find(await answer.text());
          break;
        }
      }
    }
    if (name) names[operation] = name;
  };

  // Spotify's clip store, which may have a clip the page's query misses. It uses
  // protobuf: the song's URI goes in field 1 of field 1.
  const stored = async (uri) => {
    const song = new TextEncoder().encode(uri);
    const sent = new Headers(headers);
    sent.set('accept', 'application/protobuf');
    sent.set('content-type', 'application/protobuf');
    const answer = await fetch('https://spclient.wg.spotify.com/canvaz-cache/v0/canvases', {
      method: 'POST',
      headers: sent,
      body: new Uint8Array([10, song.length + 2, 10, song.length, ...song]),
    });
    if (!answer.ok) return null;
    const said = new TextDecoder().decode(await answer.arrayBuffer());
    return said.match(/https:\/\/[^\s\x00-\x1f]+?\.mp4/)?.[0] ?? null;
  };

  window.ciel = async (number, operation, variables) => {
    try {
      await ready;
      let answer = await ask(operation, variables);
      let text = await answer.text();
      if (text.includes('PersistedQueryNotFound')) {
        await rename(operation);
        answer = await ask(operation, variables);
        text = await answer.text();
      }
      // The page gets a new token when it opens; Ciel asks again then.
      if (answer.status === 401 && !sessionStorage.ciel) {
        sessionStorage.ciel = 'again';
        return location.reload();
      }
      delete sessionStorage.ciel;
      let body = answer.ok ? JSON.parse(text) : null;
      if (operation === 'canvas' && body && !body.data?.trackUnion?.canvas?.url) {
        const url = await stored(variables.trackUri).catch(() => null);
        if (url) body = { data: { trackUnion: { canvas: { url } } } };
      }
      tell({ number, status: answer.status, body });
    } catch (problem) {
      tell({ number, status: 0, problem: String(problem) });
    }
  };
  tell({ ready: true });
})();
"####;
