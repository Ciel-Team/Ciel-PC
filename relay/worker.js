// The relay for Ciel Link: a paired device that can't reach another directly posts its signed
// request here, and it goes down the socket the other holds open. Only a hash of each device's
// secret is stored; the devices check the signatures themselves.

const ID = /^[A-Za-z0-9-]{8,64}$/;
const MOST = 4_000_000;
const WAIT_MS = 18_000; // The apps give up at 20 s.

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const [, kind, rest] = url.pathname.split("/");
    const id = kind === "ws" ? url.searchParams.get("id") : kind === "r" ? rest : null;
    if (!id || !ID.test(id)) return new Response("not found", { status: 404 });
    return env.LINE.get(env.LINE.idFromName(id)).fetch(request);
  },
};

function base64(bytes) {
  let text = "";
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

/** One device's line. */
export class Line {
  waiting = new Map();

  constructor(ctx) {
    this.ctx = ctx;
  }

  fetch(request) {
    return new URL(request.url).pathname === "/ws" ? this.open(request) : this.forward(request);
  }

  async open(request) {
    if (request.headers.get("Upgrade") !== "websocket") return new Response("expected a websocket", { status: 426 });
    const secret = request.headers.get("x-relay-secret") ?? "";
    if (secret.length < 32) return new Response("no secret", { status: 401 });
    // The first to claim an id keeps it, so nobody else can take a device's place.
    const hash = base64(new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(secret))));
    const kept = await this.ctx.storage.get("secret");
    if (kept && kept !== hash) return new Response("not yours", { status: 403 });
    if (!kept) await this.ctx.storage.put("secret", hash);
    for (const old of this.ctx.getWebSockets()) old.close(1000, "replaced");
    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server);
    return new Response(null, { status: 101, webSocket: client });
  }

  async forward(request) {
    const socket = this.ctx.getWebSockets().find((s) => s.readyState === 1);
    if (!socket) return new Response("That device isn't online", { status: 503 });
    const body = new Uint8Array(await request.arrayBuffer());
    if (body.length > MOST) return new Response("too large", { status: 413 });
    const id = crypto.randomUUID();
    let timer;
    const answer = new Promise((resolve) => {
      this.waiting.set(id, resolve);
      timer = setTimeout(resolve, WAIT_MS, { code: 504, text: "That device didn't answer" });
    });
    socket.send(JSON.stringify({
      id,
      method: request.headers.get("x-method") ?? "GET",
      target: request.headers.get("x-target") ?? "/",
      headers: { "x-ciel-auth": request.headers.get("x-ciel-auth") ?? "" },
      body: base64(body),
    }));
    const { code, text } = await answer;
    clearTimeout(timer);
    this.waiting.delete(id);
    const status = code >= 200 && code <= 599 && code !== 204 && code !== 304 ? code : 502;
    return new Response(String(text ?? ""), { status });
  }

  webSocketMessage(_socket, message) {
    try {
      const reply = JSON.parse(message);
      this.waiting.get(reply.id)?.(reply);
    } catch {
      // Not a reply.
    }
  }
}
