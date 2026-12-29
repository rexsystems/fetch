-- What the file calls itself: a plugin's name, or a mod's ids. Other files name it that way when they need it.
ALTER TABLE versions ADD COLUMN names TEXT NOT NULL DEFAULT '[]';
-- 1 once the file was read for those names. Files from before this are read by the job in Settings, and each failed try counts down from 0.
ALTER TABLE versions ADD COLUMN named INTEGER NOT NULL DEFAULT 0;
CREATE INDEX versions_unnamed ON versions(named) WHERE named < 1;
-- The names of a project's public versions, kept like its tags. A dependency points to the one public project that has its name.
CREATE TABLE project_names (
  name TEXT NOT NULL COLLATE NOCASE,
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  PRIMARY KEY (name, project_id)
) WITHOUT ROWID;
CREATE INDEX project_names_project ON project_names(project_id);

-- Where the author says a dependency is. It counts for every version of the project, and wins over the name.
-- A project here is in target_id. Somewhere else is in source, ext_id and url. With neither, it points nowhere on purpose.
CREATE TABLE targets (
  project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
  name TEXT NOT NULL COLLATE NOCASE,
  target_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
  source TEXT,
  ext_id TEXT,
  url TEXT,
  PRIMARY KEY (project_id, name)
) WITHOUT ROWID;
CREATE INDEX targets_target ON targets(target_id);
