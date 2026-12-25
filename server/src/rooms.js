const json = (body, status = 200) => Response.json(body, { status });
const MAX_MEMBERS = 20;
const MAX_WALLPAPER = 900 * 1024;

const sixDigits = () => String(crypto.getRandomValues(new Uint32Array(1))[0] % 1_000_000).padStart(6, "0");

const membership = (me, env) =>
  env.DB.prepare(
    "SELECT r.code, r.host_id, r.wallpaper_v " +
    "FROM members m JOIN rooms r ON r.code = m.code WHERE m.user_id = ?",
  ).bind(me.id).first();

const stubFor = (env, code) => env.ROOM.getByName(code);

async function leave(me, env) {
  const room = await membership(me, env);
  if (room) await stubFor(env, room.code).depart(room.code, me.id);
}

// Deleting closes the room for everyone, and only the host may.
async function destroy(me, env) {
  const room = await membership(me, env);
  if (!room || room.host_id !== me.id) return json({ error: "only the host can do that" }, 403);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM members WHERE code = ?").bind(room.code),
    env.DB.prepare("DELETE FROM rooms WHERE code = ?").bind(room.code),
  ]);
  await stubFor(env, room.code).end();
  return json({ ok: true });
}

async function create(me, env) {
  await leave(me, env);
  const old = Date.now() - 7 * 86_400_000;
  await env.DB.batch([
    env.DB.prepare("DELETE FROM members WHERE code IN (SELECT code FROM rooms WHERE host_seen < ?)").bind(old),
    env.DB.prepare("DELETE FROM rooms WHERE host_seen < ?").bind(old),
  ]);
  for (let attempt = 0; attempt < 5; attempt++) {
    const code = sixDigits();
    const made = await env.DB.prepare(
      "INSERT OR IGNORE INTO rooms (code, host_id, host_seen) VALUES (?, ?, ?) RETURNING code",
    ).bind(code, me.id, Date.now()).first();
    if (made) {
      await env.DB.prepare("INSERT INTO members (user_id, code, seen_at) VALUES (?, ?, ?)")
        .bind(me.id, code, Date.now()).run();
      return json({ ok: true });
    }
  }
  return json({ error: "try again" }, 503);
}

async function join(me, env, body) {
  // Ten tries a minute, so codes can't be guessed.
  const minuteAgo = Date.now() - 60_000;
  await env.DB.prepare("DELETE FROM join_tries WHERE at < ?").bind(minuteAgo).run();
  const tries = await env.DB.prepare("SELECT COUNT(*) AS n FROM join_tries WHERE user_id = ?").bind(me.id).first();
  if (tries.n >= 10) return json({ error: "too many tries, wait a minute" }, 429);
  await env.DB.prepare("INSERT INTO join_tries (user_id, at) VALUES (?, ?)").bind(me.id, Date.now()).run();

  const code = String(body.code ?? "");
  const room = await env.DB.prepare("SELECT code FROM rooms WHERE code = ?").bind(code).first();
  if (!room) return json({ error: "no room with that code" }, 404);
  const count = await env.DB.prepare("SELECT COUNT(*) AS n FROM members WHERE code = ?").bind(code).first();
  if (count.n >= MAX_MEMBERS) return json({ error: "that room is full" }, 409);
  await leave(me, env);
  await env.DB.prepare("INSERT INTO members (user_id, code, seen_at) VALUES (?, ?, ?)")
    .bind(me.id, code, Date.now()).run();
  return json({ ok: true });
}

async function kick(me, env, body) {
  const room = await membership(me, env);
  if (!room || room.host_id !== me.id) return json({ error: "only the host can do that" }, 403);
  const id = String(body.id ?? "");
  const target = await env.DB.prepare("SELECT 1 FROM members WHERE user_id = ? AND code = ?")
    .bind(id, room.code).first();
  if (!target || id === me.id) return json({ error: "they're not in the room" }, 404);
  await stubFor(env, room.code).depart(room.code, id);
  return json({ ok: true });
}

async function newCode(me, env) {
  const room = await membership(me, env);
  if (!room || room.host_id !== me.id) return json({ error: "only the host can do that" }, 403);
  for (let attempt = 0; attempt < 5; attempt++) {
    const code = sixDigits();
    const taken = await env.DB.prepare("SELECT 1 FROM rooms WHERE code = ?").bind(code).first();
    if (taken) continue;
    await env.DB.batch([
      env.DB.prepare("UPDATE rooms SET code = ? WHERE code = ?").bind(code, room.code),
      env.DB.prepare("UPDATE members SET code = ? WHERE code = ?").bind(code, room.code),
    ]);
    await stubFor(env, room.code).move();
    return json({ ok: true });
  }
  return json({ error: "try again" }, 503);
}

// Which room am I in? Asked once when the app starts and after changes.
async function status(me, env) {
  const room = await membership(me, env);
  return json({ room: room ? { code: room.code, host: room.host_id === me.id } : null });
}

async function socket(request, me, env) {
  const room = await membership(me, env);
  if (!room) return json({ error: "not in a room" }, 404);
  const host = room.host_id === me.id;
  if (host) await env.DB.prepare("UPDATE rooms SET host_seen = ? WHERE code = ?").bind(Date.now(), room.code).run();
  const user = {
    id: me.id,
    name: me.name,
    avatar: me.avatar ? `https://cdn.discordapp.com/avatars/${me.id}/${me.avatar}.png?size=128` : null,
    host,
  };
  const headers = new Headers(request.headers);
  headers.delete("Authorization");
  headers.set("x-user", encodeURIComponent(JSON.stringify(user)));
  headers.set("x-code", room.code);
  headers.set("x-wallpaper", String(room.wallpaper_v));
  return stubFor(env, room.code).fetch(new Request(request.url, { headers }));
}

async function wallpaper(request, me, env) {
  const room = await membership(me, env);
  if (!room) return json({ error: "not in a room" }, 404);
  if (request.method === "GET") {
    const row = await env.DB.prepare("SELECT wallpaper FROM rooms WHERE code = ?").bind(room.code).first();
    if (!row?.wallpaper) return json({ error: "no wallpaper" }, 404);
    return new Response(new Uint8Array(row.wallpaper), { headers: { "Content-Type": "image/jpeg" } });
  }
  if (room.host_id !== me.id) return json({ error: "only the host can do that" }, 403);
  if (Number(request.headers.get("Content-Length") ?? 0) > MAX_WALLPAPER) return json({ error: "picture too large" }, 413);
  const bytes = await request.arrayBuffer();
  if (bytes.byteLength > MAX_WALLPAPER) return json({ error: "picture too large" }, 413);
  const empty = bytes.byteLength === 0;
  const version = empty ? 0 : Date.now();
  await env.DB.prepare("UPDATE rooms SET wallpaper = ?, wallpaper_v = ? WHERE code = ?")
    .bind(empty ? null : bytes, version, room.code).run();
  await stubFor(env, room.code).setWallpaper(version);
  return json({ ok: true });
}

export async function rooms(request, url, me, env) {
  if (url.pathname === "/room/wallpaper") return wallpaper(request, me, env);
  const route = `${request.method} ${url.pathname}`;
  if (route === "GET /room/socket") return socket(request, me, env);
  if (route === "GET /room") return status(me, env);
  if (route === "DELETE /room/all") return destroy(me, env);
  if (route === "DELETE /room") {
    await leave(me, env);
    return json({ ok: true });
  }
  const body = await request.json().catch(() => ({}));
  if (route === "POST /room") return create(me, env);
  if (route === "POST /room/join") return join(me, env, body);
  if (route === "POST /room/kick") return kick(me, env, body);
  if (route === "POST /room/code") return newCode(me, env);
  return json({ error: "not found" }, 404);
}
