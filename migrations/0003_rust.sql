-- SQLite can't change a CHECK without rebuilding the table, and rebuilding this one would delete everything that points at it.
-- So "kind" takes over from "type", which stays behind unused.
ALTER TABLE projects ADD COLUMN kind TEXT NOT NULL DEFAULT 'plugin';
UPDATE projects SET kind = type;
ALTER TABLE projects ADD COLUMN body_html TEXT;
ALTER TABLE projects ADD COLUMN trend INTEGER NOT NULL DEFAULT 0;
DROP INDEX projects_list;
CREATE INDEX projects_list ON projects(status, kind, downloads DESC);
CREATE INDEX projects_trend ON projects(status, trend DESC, downloads DESC);
CREATE INDEX versions_project ON versions(project_id, status, published_at DESC);

ALTER TABLE files ADD COLUMN sha1 TEXT;
CREATE INDEX files_sha1 ON files(sha1);

ALTER TABLE tokens ADD COLUMN scopes TEXT NOT NULL DEFAULT 'read drafts';
ALTER TABLE tokens ADD COLUMN expires_at INTEGER;

ALTER TABLE sessions ADD COLUMN id TEXT NOT NULL DEFAULT '';
ALTER TABLE sessions ADD COLUMN agent TEXT NOT NULL DEFAULT 'A browser';
ALTER TABLE sessions ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;

ALTER TABLE users ADD COLUMN totp TEXT;
ALTER TABLE users ADD COLUMN totp_on INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN totp_last INTEGER NOT NULL DEFAULT 0;
CREATE TABLE login_tickets (
  ticket_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  tries INTEGER NOT NULL DEFAULT 0,
  expires_at INTEGER NOT NULL
);

CREATE TABLE project_members (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  accepted INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (project_id, user_id)
) WITHOUT ROWID;
CREATE INDEX project_members_user ON project_members(user_id, accepted);

CREATE TABLE oauth_clients (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  redirects TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE TABLE oauth_grants (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  client_id TEXT NOT NULL,
  name TEXT NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX oauth_grants_user ON oauth_grants(user_id);
CREATE TABLE oauth_codes (
  code_hash TEXT PRIMARY KEY,
  grant_id TEXT NOT NULL REFERENCES oauth_grants(id) ON DELETE CASCADE,
  redirect_uri TEXT NOT NULL,
  challenge TEXT NOT NULL,
  used INTEGER NOT NULL DEFAULT 0,
  expires_at INTEGER NOT NULL
);
CREATE TABLE oauth_tokens (
  token_hash TEXT PRIMARY KEY,
  grant_id TEXT NOT NULL REFERENCES oauth_grants(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('access','refresh')),
  expires_at INTEGER NOT NULL
);
CREATE INDEX oauth_tokens_grant ON oauth_tokens(grant_id);
