import { rooms } from "./rooms.js";
export { Room } from "./room.js";

const now = () => Math.floor(Date.now() / 1000);
const json = (body, status = 200) => Response.json(body, { status });
const hex = (bytes) => [...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("");
const random = (n) => hex(crypto.getRandomValues(new Uint8Array(n)));
const sha256 = async (text) => hex(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));

// Sign-in: the app listens on 127.0.0.1 and keeps a secret "verifier".
// Only someone holding it can turn the one-time code into a session.
async function login(url, env) {
  const port = Number(url.searchParams.get("port"));
  const challenge = url.searchParams.get("challenge") ?? "";
  if (!Number.isInteger(port) || port < 1024 || port > 65535 || !/^[0-9a-f]{64}$/.test(challenge)) {
    return json({ error: "bad request" }, 400);
  }
  const state = random(16);
  await env.DB.batch([
    env.DB.prepare("DELETE FROM logins WHERE expires_at < ?").bind(now()),
    env.DB.prepare("INSERT INTO logins (state, port, challenge, expires_at) VALUES (?, ?, ?, ?)")
      .bind(state, port, challenge, now() + 600),
  ]);
  const discord = new URL("https://discord.com/oauth2/authorize");
  discord.search = new URLSearchParams({
    client_id: env.DISCORD_CLIENT_ID,
    response_type: "code",
    redirect_uri: `${url.origin}/callback`,
    scope: "identify",
    state,
  });
  return Response.redirect(discord.toString(), 302);
}

async function callback(url, env) {
  const state = url.searchParams.get("state") ?? "";
  const row = await env.DB.prepare("SELECT port FROM logins WHERE state = ? AND expires_at > ? AND code IS NULL")
    .bind(state, now()).first();
  if (!row || !url.searchParams.get("code")) return json({ error: "sign-in expired" }, 400);

  const tokenResponse = await fetch("https://discord.com/api/oauth2/token", {
    method: "POST",
    body: new URLSearchParams({
      client_id: env.DISCORD_CLIENT_ID,
      client_secret: env.DISCORD_CLIENT_SECRET,
      grant_type: "authorization_code",
      code: url.searchParams.get("code"),
      redirect_uri: `${url.origin}/callback`,
    }),
  });
  if (!tokenResponse.ok) return json({ error: "Discord refused the sign-in" }, 502);
  const { access_token } = await tokenResponse.json();
  const meResponse = await fetch("https://discord.com/api/users/@me", {
    headers: { Authorization: `Bearer ${access_token}` },
  });
  if (!meResponse.ok) return json({ error: "could not read the Discord profile" }, 502);
  const me = await meResponse.json();

  const code = random(16);
  await env.DB.batch([
    env.DB.prepare(
      "INSERT INTO users (id, name, avatar, friend_code) VALUES (?, ?, ?, ?) " +
      "ON CONFLICT (id) DO UPDATE SET name = excluded.name, avatar = excluded.avatar",
    ).bind(me.id, me.global_name ?? me.username, me.avatar ?? null, random(5).toUpperCase()),
    env.DB.prepare("UPDATE logins SET code = ?, user_id = ? WHERE state = ?").bind(code, me.id, state),
  ]);
  return Response.redirect(`http://127.0.0.1:${row.port}/?code=${code}`, 302);
}

async function token(request, env) {
  const { code, verifier } = await request.json().catch(() => ({}));
  if (typeof code !== "string" || typeof verifier !== "string") return json({ error: "bad request" }, 400);
  const row = await env.DB.prepare("DELETE FROM logins WHERE code = ? AND challenge = ? AND expires_at > ? RETURNING user_id")
    .bind(code, await sha256(verifier), now()).first();
  if (!row) return json({ error: "sign-in expired" }, 401);
  const session = random(32);
  await env.DB.prepare("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, ?)")
    .bind(await sha256(session), row.user_id, now() + 90 * 86400).run();
  return json({ token: session });
}

async function userOf(request, env) {
  const header = request.headers.get("Authorization") ?? "";
  if (!header.startsWith("Bearer ")) return null;
  return env.DB.prepare(
    "SELECT u.* FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token_hash = ? AND s.expires_at > ?",
  ).bind(await sha256(header.slice(7)), now()).first();
}

const person = (u) => ({
  id: u.id,
  name: u.name,
  avatar: u.avatar ? `https://cdn.discordapp.com/avatars/${u.id}/${u.avatar}.png?size=128` : null,
});

// Keep only the numbers we expect, so nothing else gets stored.
function clean(stats = {}) {
  const n = (v) => (Number.isSafeInteger(v) && v > 0 ? v : 0);
  return {
    today: n(stats.today),
    last_7: n(stats.last_7),
    all_time: n(stats.all_time),
    completed: n(stats.completed),
    current_streak: n(stats.current_streak),
    longest_streak: n(stats.longest_streak),
    week: Array.from({ length: 7 }, (_, i) => n(stats.week?.[i])),
  };
}

async function friends(me, env) {
  const [mutual, incoming] = await env.DB.batch([
    env.DB.prepare(
      "SELECT u.* FROM adds a JOIN adds b ON b.from_id = a.to_id AND b.to_id = a.from_id " +
      "JOIN users u ON u.id = a.to_id WHERE a.from_id = ?",
    ).bind(me.id),
    env.DB.prepare(
      "SELECT u.* FROM adds a JOIN users u ON u.id = a.from_id WHERE a.to_id = ?1 " +
      "AND NOT EXISTS (SELECT 1 FROM adds b WHERE b.from_id = ?1 AND b.to_id = a.from_id)",
    ).bind(me.id),
  ]);
  return json({
    me: { ...person(me), friend_code: me.friend_code },
    // Progress is only ever returned for mutual friends.
    friends: mutual.results.map((u) => ({
      ...person(u),
      state: now() - u.seen_at < 1500 ? u.state : "offline",
      stats: JSON.parse(u.stats),
    })),
    requests: incoming.results.map(person),
  });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    const route = `${request.method} ${url.pathname}`;
    if (route === "POST /room/sync") return json({ error: "Update Onyo: Settings > About" }, 426);
    if (route === "GET /login") return login(url, env);
    if (route === "GET /callback") return callback(url, env);
    if (route === "POST /token") return token(request, env);

    const me = await userOf(request, env);
    if (!me) return json({ error: "sign in first" }, 401);
    // Rooms read their own bodies, so this comes before the line below.
    if (url.pathname === "/room" || url.pathname.startsWith("/room/")) return rooms(request, url, me, env);
    const body = request.method === "GET" ? {} : await request.json().catch(() => ({}));

    if (route === "GET /friends") return friends(me, env);
    // Send or accept a request: {code} for a new friend, {id} to accept.
    if (route === "POST /friends") {
      const other = await env.DB.prepare("SELECT id FROM users WHERE friend_code = ? OR id = ?")
        .bind(String(body.code ?? "").trim().toUpperCase(), String(body.id ?? "")).first();
      if (!other || other.id === me.id) return json({ error: "no one has that code" }, 404);
      await env.DB.prepare("INSERT OR IGNORE INTO adds (from_id, to_id) VALUES (?, ?)").bind(me.id, other.id).run();
      return json({ ok: true });
    }
    if (route === "DELETE /friends") {
      const id = String(body.id ?? "");
      await env.DB.prepare("DELETE FROM adds WHERE (from_id = ?1 AND to_id = ?2) OR (from_id = ?2 AND to_id = ?1)")
        .bind(me.id, id).run();
      return json({ ok: true });
    }
    // Sent when the status changes, and every 10 minutes while the app is open.
    if (route === "PUT /status") {
      if (!["focus", "break", "idle"].includes(body.state)) return json({ error: "bad state" }, 400);
      await env.DB.prepare("UPDATE users SET state = ?, seen_at = ?, stats = ? WHERE id = ?")
        .bind(body.state, now(), JSON.stringify(clean(body.stats)), me.id).run();
      return json({ ok: true });
    }
    return json({ error: "not found" }, 404);
  },
};
