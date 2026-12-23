// node check.mjs — the relay's own logic, with stand-ins for Cloudflare's socket and storage.
import assert from "node:assert/strict";
import relay, { Line } from "./worker.js";

const kept = new Map();
const sockets = [];
const line = new Line({
  getWebSockets: () => sockets,
  acceptWebSocket: (s) => sockets.push(s),
  storage: { get: async (k) => kept.get(k), put: async (k, v) => kept.set(k, v) },
});
const env = { LINE: { idFromName: (id) => id, get: () => line } };
const ask = (path, init) => relay.fetch(new Request("https://link.ciel.party" + path, init), env);
const post = () => ask("/r/device-0001", { method: "POST", headers: { "x-method": "POST", "x-target": "/control", "x-ciel-auth": "signed" }, body: "{}" });

assert.equal((await ask("/nothing")).status, 404);
assert.equal((await ask("/r/bad id!")).status, 404);
assert.equal((await post()).status, 503, "nobody is listening yet");

sockets.push({
  readyState: 1,
  send(text) {
    const asked = JSON.parse(text);
    assert.deepEqual([asked.method, asked.target, asked.headers["x-ciel-auth"], atob(asked.body)], ["POST", "/control", "signed", "{}"]);
    queueMicrotask(() => line.webSocketMessage(this, JSON.stringify({ id: asked.id, code: 401, text: "unknown" })));
  },
});
const answer = await post();
assert.deepEqual([answer.status, await answer.text()], [401, "unknown"]);

// Another secret can't take a claimed id.
kept.set("secret", "someone else's");
const stolen = await ask("/ws?id=device-0001", { headers: { Upgrade: "websocket", "x-relay-secret": "x".repeat(64) } });
assert.equal(stolen.status, 403);
console.log("relay checks passed");
