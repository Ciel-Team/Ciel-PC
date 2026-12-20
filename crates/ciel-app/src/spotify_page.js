// Runs inside Spotify's own web player. It asks for playlists the way the page itself
// just did, so the sign-in never leaves the page. Only the answers go to Ciel.
(() => {
  if (location.origin !== 'https://open.spotify.com') return;
  const fetch = window.fetch.bind(window);
  const tell = (said) => window.ipc.postMessage(JSON.stringify(said));
  // Names of the page's questions, in case it hasn't asked one itself yet.
  const names = {
    libraryV3: '390c78e5b951029bad359785e69b07b536a509c581cbcd0aded5e5067f187455',
    fetchPlaylist: '21ea11a6ac75a5f3e01fd365d29c18e0a4a8b7dc09f89bbb5d73910190c6acaf',
    fetchLibraryTracks: '087278b20b743578a6262c2b0b4bcd20d879c503cc359a2285baf083ef944240',
    profileAttributes: '08ffb4730af3746e04a8301396f20875dbbce10c75243803091a9274eacc8ac0',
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

  // After Spotify changes its site, the new name is in the page's own script.
  const rename = async (operation) => {
    const script = [...document.scripts].find((it) => /\/web-player\.[0-9a-f]+\.js/.test(it.src));
    const text = await (await fetch(script.src)).text();
    const name = text.match(new RegExp(`["']${operation}["'],["']query["'],["']([0-9a-f]{64})["']`));
    if (name) names[operation] = name[1];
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
      // The page gets itself a new key when it opens; Ciel asks again then.
      if (answer.status === 401 && !sessionStorage.ciel) {
        sessionStorage.ciel = 'again';
        return location.reload();
      }
      delete sessionStorage.ciel;
      tell({ number, status: answer.status, body: answer.ok ? JSON.parse(text) : null });
    } catch (problem) {
      tell({ number, status: 0, problem: String(problem) });
    }
  };
  tell({ ready: true });
})();
