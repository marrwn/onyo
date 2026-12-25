const json = (body, status = 200) => Response.json(body, { status });
const MAX_MEMBERS = 20;
const MAX_WALLPAPER = 900 * 1024;

const sixDigits = () => String(crypto.getRandomValues(new Uint32Array(1))[0] % 1_000_000).padStart(6, "0");

const membership = (me, env) =>
  env.DB.prepare(
    "SELECT r.code, r.host_id, r.timer, r.timer_at, r.host_seen, r.wallpaper_v, m.seen_at " +
    "FROM members m JOIN rooms r ON r.code = m.code WHERE m.user_id = ?",
  ).bind(me.id).first();

// A host leaving deletes the room for everyone.
async function leave(me, env) {
  const room = await membership(me, env);
  if (!room) return;
  if (room.host_id === me.id) {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM members WHERE code = ?").bind(room.code),
      env.DB.prepare("DELETE FROM rooms WHERE code = ?").bind(room.code),
    ]);
  } else {
    await env.DB.prepare("DELETE FROM members WHERE user_id = ?").bind(me.id).run();
  }
}

async function create(me, env) {
  await leave(me, env);
  const old = Date.now() - 86_400_000;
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

function cleanTimer(t) {
  if (!t || !["focus", "short", "long"].includes(t.phase)) return null;
  const n = (v) => (Number.isSafeInteger(v) && v > 0 ? v : 0);
  return { phase: t.phase, running: t.running === true, remaining: n(t.remaining), total: n(t.total), blur: Math.min(n(t.blur), 100) };
}

// Called every couple of seconds by everyone in a room.
async function sync(me, env, body) {
  let room = await membership(me, env);
  if (!room) return json({ room: null });
  const now = Date.now();
  if (now - room.seen_at > 8000) {
    await env.DB.prepare("UPDATE members SET seen_at = ? WHERE user_id = ?").bind(now, me.id).run();
  }
  const host = room.host_id === me.id;
  const timer = host ? cleanTimer(body.timer) : null;
  if (timer) {
    await env.DB.prepare("UPDATE rooms SET timer = ?, timer_at = ?, host_seen = ? WHERE code = ?")
      .bind(JSON.stringify(timer), now, now, room.code).run();
    room = { ...room, timer: JSON.stringify(timer), timer_at: now, host_seen: now };
  }
  const members = await env.DB.prepare(
    "SELECT u.id, u.name, u.avatar FROM members m JOIN users u ON u.id = m.user_id " +
    "WHERE m.code = ? AND m.seen_at > ? ORDER BY u.name",
  ).bind(room.code, now - 20_000).all();
  return json({
    room: {
      code: room.code,
      host,
      host_away: now - room.host_seen > 15_000,
      timer: JSON.parse(room.timer),
      age: now - room.timer_at,
      wallpaper_v: room.wallpaper_v,
      members: members.results.map((u) => ({
        id: u.id,
        name: u.name,
        avatar: u.avatar ? `https://cdn.discordapp.com/avatars/${u.id}/${u.avatar}.png?size=128` : null,
      })),
    },
  });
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
  await env.DB.prepare("UPDATE rooms SET wallpaper = ?, wallpaper_v = ? WHERE code = ?")
    .bind(empty ? null : bytes, empty ? 0 : Date.now(), room.code).run();
  return json({ ok: true });
}

export async function rooms(request, url, me, env) {
  if (url.pathname === "/room/wallpaper") return wallpaper(request, me, env);
  const route = `${request.method} ${url.pathname}`;
  if (route === "DELETE /room") {
    await leave(me, env);
    return json({ ok: true });
  }
  const body = await request.json().catch(() => ({}));
  if (route === "POST /room") return create(me, env);
  if (route === "POST /room/join") return join(me, env, body);
  if (route === "POST /room/sync") return sync(me, env, body);
  return json({ error: "not found" }, 404);
}
