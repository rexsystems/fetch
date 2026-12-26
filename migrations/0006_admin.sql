-- What moderators and admins did. Names are copied in, so a line still reads right after someone is renamed or gone.
CREATE TABLE audit (
  id TEXT PRIMARY KEY,
  actor_id TEXT,
  actor TEXT NOT NULL,
  action TEXT NOT NULL,
  target_kind TEXT NOT NULL DEFAULT '',
  target_id TEXT NOT NULL DEFAULT '',
  target TEXT NOT NULL DEFAULT '',
  -- The account it concerns: the person, or the owner of the project.
  about_user TEXT NOT NULL DEFAULT '',
  note TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL
);
CREATE INDEX audit_time ON audit(created_at DESC);
CREATE INDEX audit_about ON audit(about_user, created_at DESC);
CREATE INDEX audit_actor ON audit(actor_id, created_at DESC);

-- What staff keep in mind about someone. Only staff see these.
CREATE TABLE staff_notes (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  author_id TEXT,
  author TEXT NOT NULL,
  body TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX staff_notes_user ON staff_notes(user_id, created_at DESC);

-- Why and until when someone is suspended. No end means until someone lifts it.
ALTER TABLE users ADD COLUMN banned_note TEXT NOT NULL DEFAULT '';
ALTER TABLE users ADD COLUMN banned_at INTEGER;
ALTER TABLE users ADD COLUMN banned_until INTEGER;
CREATE INDEX users_created ON users(created_at);
CREATE INDEX users_banned ON users(banned_until) WHERE banned = 1;

ALTER TABLE reports ADD COLUMN handled_by TEXT NOT NULL DEFAULT '';
ALTER TABLE reports ADD COLUMN handled_at INTEGER;
CREATE INDEX reports_open ON reports(resolved, created_at);
CREATE INDEX reports_user ON reports(user_id);
