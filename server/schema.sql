CREATE TABLE IF NOT EXISTS users (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  avatar TEXT,
  friend_code TEXT NOT NULL UNIQUE,
  state TEXT NOT NULL DEFAULT 'idle',
  seen_at INTEGER NOT NULL DEFAULT 0,
  stats TEXT NOT NULL DEFAULT '{}'
);
-- A row means "from added to". Friends = rows in both directions.
CREATE TABLE IF NOT EXISTS adds (
  from_id TEXT NOT NULL,
  to_id TEXT NOT NULL,
  PRIMARY KEY (from_id, to_id)
);
CREATE TABLE IF NOT EXISTS logins (
  state TEXT PRIMARY KEY,
  port INTEGER NOT NULL,
  challenge TEXT NOT NULL,
  code TEXT,
  user_id TEXT,
  expires_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS sessions (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
