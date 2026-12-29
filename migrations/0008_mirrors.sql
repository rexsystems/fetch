-- Projects Fetch brought here itself, for plugins others need. Who made it, and the page it comes from. Both are empty for everything else.
ALTER TABLE projects ADD COLUMN made_by TEXT NOT NULL DEFAULT '';
ALTER TABLE projects ADD COLUMN mirror TEXT NOT NULL DEFAULT '';
-- repo is the GitHub repository whose people can claim the project. seen has the ids of the versions that were brought over.
CREATE TABLE mirrors (
  id TEXT PRIMARY KEY,
  source TEXT NOT NULL CHECK (source IN ('modrinth','github')),
  ref TEXT NOT NULL COLLATE NOCASE,
  ext_id TEXT NOT NULL DEFAULT '',
  repo TEXT NOT NULL DEFAULT '',
  project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
  status TEXT NOT NULL DEFAULT 'waiting' CHECK (status IN ('waiting','running','on','refused','failed','claimed')),
  note TEXT NOT NULL DEFAULT '',
  seen TEXT NOT NULL DEFAULT '[]',
  tries INTEGER NOT NULL DEFAULT 0,
  checked_at INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  UNIQUE (source, ref)
);
CREATE INDEX mirrors_due ON mirrors(status, checked_at);
CREATE INDEX mirrors_project ON mirrors(project_id);
