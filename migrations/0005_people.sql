-- Where a mod has to be installed: '' for not said, 'client', 'server', 'both', or 'either' when it works on one side alone.
ALTER TABLE projects ADD COLUMN side TEXT NOT NULL DEFAULT '';
CREATE INDEX projects_side ON projects(side) WHERE side != '';
-- What a modpack is made of, read from its file.
ALTER TABLE versions ADD COLUMN contents TEXT NOT NULL DEFAULT '[]';

-- What a project's people and the moderators say to each other. staff is 1 for a moderator's side.
CREATE TABLE messages (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  user_id TEXT REFERENCES users(id) ON DELETE SET NULL,
  staff INTEGER NOT NULL DEFAULT 0,
  body TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX messages_project ON messages(project_id, created_at);
-- 1 while the last word is the author's and nobody has answered.
ALTER TABLE projects ADD COLUMN asked INTEGER NOT NULL DEFAULT 0;
CREATE INDEX projects_asked ON projects(asked) WHERE asked = 1;

-- Accounts somewhere else that log in to one here.
CREATE TABLE logins (
  provider TEXT NOT NULL CHECK (provider IN ('github','discord')),
  account TEXT NOT NULL,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (provider, account),
  UNIQUE (user_id, provider)
);
-- Someone new who still has to pick a username.
CREATE TABLE newcomers (
  ticket_hash TEXT PRIMARY KEY,
  provider TEXT NOT NULL,
  account TEXT NOT NULL,
  name TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);

-- Optional. email only holds an address its owner has confirmed. mail lists what may be sent there.
ALTER TABLE users ADD COLUMN email TEXT NOT NULL DEFAULT '';
ALTER TABLE users ADD COLUMN mail TEXT NOT NULL DEFAULT 'work';
ALTER TABLE users ADD COLUMN mail_key TEXT NOT NULL DEFAULT '';
CREATE TABLE mail_links (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('confirm','reset')),
  email TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE INDEX mail_links_user ON mail_links(user_id, kind);
ALTER TABLE notifications ADD COLUMN mailed INTEGER NOT NULL DEFAULT 0;
CREATE INDEX notifications_mail ON notifications(created_at) WHERE mailed = 0 AND seen = 0;
