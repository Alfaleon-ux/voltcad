-- VoltCAD v1.7.1: collaboration workspaces, public sharing, per-user workspace settings, and encrypted user profiles.

ALTER TABLE users ADD COLUMN display_name TEXT NOT NULL DEFAULT '';
ALTER TABLE users ADD COLUMN email_hash TEXT;
ALTER TABLE users ADD COLUMN profile_enc TEXT;
ALTER TABLE users ADD COLUMN profile_completed INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN profile_version INTEGER NOT NULL DEFAULT 1;
ALTER TABLE users ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX IF NOT EXISTS users_email_hash ON users(email_hash);

ALTER TABLE workspaces ADD COLUMN owner_id TEXT REFERENCES users(id);
ALTER TABLE workspaces ADD COLUMN description TEXT NOT NULL DEFAULT '';
ALTER TABLE workspaces ADD COLUMN visibility TEXT NOT NULL DEFAULT 'private' CHECK (visibility IN ('private', 'public_view', 'public_edit'));
ALTER TABLE workspaces ADD COLUMN share_slug TEXT;
ALTER TABLE workspaces ADD COLUMN allow_public_fork INTEGER NOT NULL DEFAULT 1;
ALTER TABLE workspaces ADD COLUMN settings_json TEXT NOT NULL DEFAULT '{}';
CREATE UNIQUE INDEX IF NOT EXISTS workspaces_share_slug ON workspaces(share_slug);

UPDATE workspaces
SET owner_id = (
  SELECT m.user_id FROM members m
  WHERE m.workspace_id = workspaces.id AND m.role = 'owner'
  ORDER BY m.rowid LIMIT 1
)
WHERE owner_id IS NULL;

CREATE TABLE members_new (
  workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  user_id TEXT NOT NULL REFERENCES users(id),
  role TEXT NOT NULL CHECK (role IN ('owner', 'editor', 'viewer')),
  invited_by TEXT REFERENCES users(id),
  joined_at INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (workspace_id, user_id)
);
INSERT INTO members_new (workspace_id, user_id, role, joined_at)
SELECT workspace_id, user_id, CASE WHEN role = 'owner' THEN 'owner' ELSE 'editor' END, 0
FROM members;
DROP TABLE members;
ALTER TABLE members_new RENAME TO members;
CREATE INDEX members_user ON members(user_id);

CREATE TABLE invites_new (
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  email_hash TEXT NOT NULL,
  email_enc TEXT NOT NULL DEFAULT '',
  role TEXT NOT NULL DEFAULT 'editor' CHECK (role IN ('editor', 'viewer')),
  invited_by TEXT REFERENCES users(id),
  created_at INTEGER NOT NULL DEFAULT 0,
  UNIQUE (workspace_id, email_hash)
);
CREATE INDEX invites_email_hash ON invites_new(email_hash);
DROP TABLE invites;
ALTER TABLE invites_new RENAME TO invites;

CREATE TABLE user_workspace_prefs (
  user_id TEXT NOT NULL REFERENCES users(id),
  workspace_id TEXT NOT NULL REFERENCES workspaces(id),
  prefs_json TEXT NOT NULL DEFAULT '{}',
  updated_at INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (user_id, workspace_id)
);
