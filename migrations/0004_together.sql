-- An organization is an account nobody can log in to. Its members act for it, so everything that works for a person's
-- projects (addresses, profile pages, the API) works for its projects too.
ALTER TABLE users ADD COLUMN org INTEGER NOT NULL DEFAULT 0;
CREATE TABLE org_members (
  org_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  user_id TEXT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  role TEXT NOT NULL DEFAULT 'member' CHECK (role IN ('owner','member')),
  accepted INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL,
  PRIMARY KEY (org_id, user_id)
);
CREATE INDEX org_members_user ON org_members(user_id);

-- New releases on GitHub become versions here: '' for off, 'stable' or 'all'.
ALTER TABLE projects ADD COLUMN sync TEXT NOT NULL DEFAULT '';
ALTER TABLE projects ADD COLUMN sync_by TEXT NOT NULL DEFAULT '';
ALTER TABLE projects ADD COLUMN sync_at INTEGER NOT NULL DEFAULT 0;
ALTER TABLE projects ADD COLUMN sync_seen TEXT NOT NULL DEFAULT '';
ALTER TABLE projects ADD COLUMN sync_note TEXT NOT NULL DEFAULT '';
CREATE INDEX projects_sync ON projects(sync_at) WHERE sync != '';
-- Where new versions are announced on Discord. The address is a secret and never leaves the server.
ALTER TABLE projects ADD COLUMN webhook TEXT NOT NULL DEFAULT '';
