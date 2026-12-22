CREATE TABLE users (
  id TEXT PRIMARY KEY,
  username TEXT NOT NULL UNIQUE COLLATE NOCASE,
  password_hash TEXT NOT NULL,
  recovery_hash TEXT NOT NULL,
  bio TEXT NOT NULL DEFAULT '',
  avatar_key TEXT,
  role TEXT NOT NULL DEFAULT 'user' CHECK (role IN ('user','moderator','admin')),
  trusted INTEGER NOT NULL DEFAULT 0,
  banned INTEGER NOT NULL DEFAULT 0,
  modrinth_user TEXT,
  created_at INTEGER NOT NULL
);
CREATE TABLE sessions (
  id_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  expires_at INTEGER NOT NULL
);
CREATE INDEX sessions_user ON sessions(user_id);
CREATE TABLE tokens (
  id TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  token_hash TEXT NOT NULL UNIQUE,
  hint TEXT NOT NULL,
  created_at INTEGER NOT NULL,
  last_used_at INTEGER
);
CREATE INDEX tokens_user ON tokens(user_id);
CREATE TABLE projects (
  id TEXT PRIMARY KEY,
  slug TEXT NOT NULL UNIQUE COLLATE NOCASE,
  owner_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  type TEXT NOT NULL CHECK (type IN ('plugin','resourcepack','datapack')),
  title TEXT NOT NULL,
  summary TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  icon_key TEXT,
  ai TEXT NOT NULL DEFAULT 'none' CHECK (ai IN ('none','assisted','generated')),
  ai_note TEXT NOT NULL DEFAULT '',
  license TEXT NOT NULL DEFAULT 'ARR',
  links TEXT NOT NULL DEFAULT '{}',
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','review','published','rejected')),
  review_note TEXT NOT NULL DEFAULT '',
  pending TEXT,
  created_via TEXT NOT NULL DEFAULT 'web',
  downloads INTEGER NOT NULL DEFAULT 0,
  follows INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  updated_at INTEGER NOT NULL,
  published_at INTEGER
);
CREATE INDEX projects_owner ON projects(owner_id);
CREATE INDEX projects_list ON projects(status, type, downloads DESC);
CREATE INDEX projects_updated ON projects(status, updated_at DESC);
CREATE TABLE project_tags (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('category','loader','game')),
  value TEXT NOT NULL,
  PRIMARY KEY (project_id, kind, value)
) WITHOUT ROWID;
CREATE INDEX project_tags_value ON project_tags(kind, value, project_id);
CREATE VIRTUAL TABLE projects_fts USING fts5(project_id UNINDEXED, title, summary, slug, tokenize = 'unicode61 remove_diacritics 2', prefix = '2 3');
CREATE TABLE versions (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  number TEXT NOT NULL,
  channel TEXT NOT NULL DEFAULT 'release' CHECK (channel IN ('release','beta','alpha')),
  changelog TEXT NOT NULL DEFAULT '',
  loaders TEXT NOT NULL DEFAULT '[]',
  game_versions TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft','review','published','rejected')),
  created_via TEXT NOT NULL DEFAULT 'web',
  downloads INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  published_at INTEGER,
  UNIQUE (project_id, number)
);
CREATE TABLE files (
  id TEXT PRIMARY KEY,
  version_id TEXT NOT NULL UNIQUE REFERENCES versions(id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  size INTEGER NOT NULL,
  sha512 TEXT NOT NULL,
  r2_key TEXT NOT NULL,
  scan TEXT NOT NULL DEFAULT 'pending' CHECK (scan IN ('pending','clean','review','blocked')),
  scan_report TEXT NOT NULL DEFAULT '[]',
  created_at INTEGER NOT NULL
);
CREATE INDEX files_hash ON files(sha512);
CREATE TABLE gallery (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  r2_key TEXT NOT NULL,
  title TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL
);
CREATE INDEX gallery_project ON gallery(project_id);
CREATE TABLE follows (
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  PRIMARY KEY (user_id, project_id)
) WITHOUT ROWID;
CREATE TABLE reports (
  id TEXT PRIMARY KEY,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  reason TEXT NOT NULL,
  body TEXT NOT NULL,
  resolved INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL
);
CREATE TABLE uploads (
  token_hash TEXT PRIMARY KEY,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('file','icon','gallery')),
  target_id TEXT NOT NULL,
  expires_at INTEGER NOT NULL
);
CREATE TABLE download_log (
  file_id TEXT NOT NULL,
  who TEXT NOT NULL,
  day INTEGER NOT NULL,
  PRIMARY KEY (file_id, who, day)
) WITHOUT ROWID;
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
INSERT INTO settings (key, value) VALUES ('ip_salt', lower(hex(randomblob(32))));
