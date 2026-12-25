import { DurableObject } from "cloudflare:workers";

// One of these per room. It sleeps between messages (hibernation), so a quiet
// room costs almost nothing. Only the Worker can reach it, after sign-in.

// Time to reconnect after a dropped line before counting as gone.
const GRACE_MS = 20_000;
export class Room extends DurableObject {
  constructor(ctx, env) {
    super(ctx, env);
    // Keep-alive pings are answered without waking the object.
    ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
  }

  async fetch(request) {
    if (request.headers.get("Upgrade") !== "websocket") return new Response("expected a socket", { status: 426 });
    const user = JSON.parse(decodeURIComponent(request.headers.get("x-user")));
    for (const old of this.ctx.getWebSockets(user.id)) old.close(4001, "replaced");
    const [client, server] = Object.values(new WebSocketPair());
    this.ctx.acceptWebSocket(server, [user.id]);
    server.serializeAttachment({ ...user, joined: Date.now() });
    await this.ctx.storage.put("code", request.headers.get("x-code"));
    await this.ctx.storage.delete(`gone:${user.id}`);
    await this.ctx.storage.put("wallpaper_v", Number(request.headers.get("x-wallpaper")));
    await this.broadcast();
    return new Response(null, { status: 101, webSocket: client });
  }

  async webSocketMessage(ws, message) {
    if (!ws.deserializeAttachment().host || typeof message !== "string" || message.length > 500) return;
    let timer;
    try {
      timer = cleanTimer(JSON.parse(message).timer);
    } catch {
      return;
    }
    if (!timer) return;
    await this.ctx.storage.put("timer", { timer, at: Date.now() });
    await this.broadcast();
  }

  async webSocketClose(ws, code) {
    await this.dropped(ws, code);
  }

  async webSocketError(ws) {
    await this.dropped(ws);
  }

  // The app was closed or the line failed. Wait a little before acting.
  async dropped(ws, code) {
    const { id } = ws.deserializeAttachment();
    const elsewhere = this.ctx.getWebSockets(id).some((s) => s !== ws && s.readyState === 1);
    // 4000 to 4002 are our own closes: already handled.
    if (code !== 4000 && code !== 4001 && code !== 4002 && !elsewhere) {
      await this.ctx.storage.put(`gone:${id}`, Date.now() + GRACE_MS);
      if (!(await this.ctx.storage.getAlarm())) await this.ctx.storage.setAlarm(Date.now() + GRACE_MS);
    }
    await this.broadcast(ws);
  }

  async alarm() {
    let next = 0;
    for (const [key, due] of await this.ctx.storage.list({ prefix: "gone:" })) {
      if (due > Date.now()) {
        next = next ? Math.min(next, due) : due;
        continue;
      }
      await this.ctx.storage.delete(key);
      const id = key.slice(5);
      if (this.ctx.getWebSockets(id).some((s) => s.readyState === 1)) continue;
      await this.depart(await this.ctx.storage.get("code"), id);
    }
    if (next) await this.ctx.storage.setAlarm(next);
  }

  // Someone is out. A departing host hands over to whoever has been here longest.
  async depart(code, userId) {
    const leaving = this.ctx.getWebSockets(userId);
    for (const ws of leaving) ws.close(4000, "left");
    const db = this.env.DB;
    await db.prepare("DELETE FROM members WHERE user_id = ? AND code = ?").bind(userId, code).run();
    const room = await db.prepare("SELECT host_id FROM rooms WHERE code = ?").bind(code).first();
    if (!room) return;
    if (room.host_id === userId) {
      const next = this.ctx
        .getWebSockets()
        .filter((s) => s.readyState === 1 && s.deserializeAttachment().id !== userId)
        .sort((a, b) => a.deserializeAttachment().joined - b.deserializeAttachment().joined)[0];
      if (!next) {
        await db.batch([
          db.prepare("DELETE FROM members WHERE code = ?").bind(code),
          db.prepare("DELETE FROM rooms WHERE code = ?").bind(code),
        ]);
        return this.end();
      }
      const user = next.deserializeAttachment();
      await db.prepare("UPDATE rooms SET host_id = ?, host_seen = ? WHERE code = ?")
        .bind(user.id, Date.now(), code).run();
      next.serializeAttachment({ ...user, host: true });
    }
    await this.broadcast(...leaving);
  }

  async setWallpaper(version) {
    await this.ctx.storage.put("wallpaper_v", version);
    await this.broadcast();
  }

  // The room got a new code, which means a new object. Everyone still in the
  // room reconnects and lands there.
  async move() {
    for (const ws of this.ctx.getWebSockets()) ws.close(4002, "new code");
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
  }

  async end() {
    for (const ws of this.ctx.getWebSockets()) ws.close(4000, "room closed");
    await this.ctx.storage.deleteAlarm();
    await this.ctx.storage.deleteAll();
  }

  async broadcast(...leaving) {
    const sockets = this.ctx.getWebSockets().filter((s) => !leaving.includes(s) && s.readyState === 1);
    const users = sockets.map((s) => s.deserializeAttachment());
    const saved = await this.ctx.storage.get("timer");
    const code = await this.ctx.storage.get("code");
    const state = {
      host_away: !users.some((u) => u.host),
      timer: saved?.timer ?? null,
      age: saved ? Date.now() - saved.at : 0,
      wallpaper_v: (await this.ctx.storage.get("wallpaper_v")) ?? 0,
      members: users.map(({ id, name, avatar }) => ({ id, name, avatar })),
    };
    for (const s of sockets) {
      try {
        const { id, host } = s.deserializeAttachment();
        s.send(JSON.stringify({ ...state, code, host, you: id }));
      } catch {
        // It closed while we were sending; its close event follows.
      }
    }
  }
}

function cleanTimer(t) {
  if (!t || !["focus", "short", "long"].includes(t.phase)) return null;
  const n = (v) => (Number.isSafeInteger(v) && v > 0 ? v : 0);
  return { phase: t.phase, running: t.running === true, remaining: n(t.remaining), total: n(t.total), blur: Math.min(n(t.blur), 100) };
}
