-- How far into a repository's history the PM has looked for finished work, and when.
ALTER TABLE sources ADD COLUMN checked_commit TEXT;
ALTER TABLE sources ADD COLUMN checked_at TEXT;

-- Why the PM says an item is built and the commit that finished it. Both are empty when
-- the founder said so. `built_seen` is 0 until the founder has been told.
ALTER TABLE roadmap_items ADD COLUMN built_why TEXT NOT NULL DEFAULT '';
ALTER TABLE roadmap_items ADD COLUMN built_commit TEXT;
ALTER TABLE roadmap_items ADD COLUMN built_seen INTEGER NOT NULL DEFAULT 1;

-- When the founder last said it is not built after all. Older commits no longer count.
ALTER TABLE roadmap_items ADD COLUMN not_built_at TEXT;
