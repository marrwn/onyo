-- Run once on the database you already created.
ALTER TABLE users ADD COLUMN stats TEXT NOT NULL DEFAULT '{}';
