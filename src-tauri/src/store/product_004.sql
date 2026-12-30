-- The PM judges every idea together and lays out the plan. The founder changes
-- what they disagree with instead of approving each step.
--
-- recommendations, investigations, roadmap_recommendations and stories are no
-- longer read. They stay as the record of what was said and decided before.

ALTER TABLE product ADD COLUMN headline TEXT NOT NULL DEFAULT '';
ALTER TABLE product ADD COLUMN reviewed_at TEXT;

ALTER TABLE ideas ADD COLUMN take TEXT NOT NULL DEFAULT '';
ALTER TABLE ideas ADD COLUMN reasons TEXT NOT NULL DEFAULT '[]';
ALTER TABLE ideas ADD COLUMN against TEXT NOT NULL DEFAULT '';
ALTER TABLE ideas ADD COLUMN size TEXT NOT NULL DEFAULT '' CHECK (size IN ('','quick','evening','weekend'));
-- Two orders, two owners. `position` is how much the founder cares and only they
-- change it. `rank` is the PM's order of worth and only a review changes it.
ALTER TABLE ideas ADD COLUMN rank INTEGER;
-- The founder backed one of the PM's ideas. Its origin stays the PM.
ALTER TABLE ideas ADD COLUMN liked INTEGER NOT NULL DEFAULT 0;
UPDATE ideas SET take = verdict;
-- Open is 'inbox'. 'parked' and 'rejected' are both set aside.
UPDATE ideas SET status = 'inbox' WHERE status IN ('investigating','recommended');

-- Which product records an idea rests on. Tells a scan whose plans to flag.
CREATE TABLE idea_records (
  idea_id TEXT NOT NULL REFERENCES ideas(id) ON DELETE CASCADE,
  record_id TEXT NOT NULL,
  PRIMARY KEY (idea_id, record_id)
);
INSERT INTO idea_records (idea_id, record_id)
  SELECT DISTINCT r.idea_id, rr.record_id FROM recommendation_records rr JOIN recommendations r ON r.id = rr.recommendation_id
  WHERE r.status <> 'superseded';

CREATE TABLE milestones (
  position INTEGER PRIMARY KEY,
  title TEXT NOT NULL,
  proof TEXT NOT NULL,
  due TEXT NOT NULL
);

ALTER TABLE roadmap_items ADD COLUMN kind TEXT NOT NULL DEFAULT 'build' CHECK (kind IN ('build','founder'));
ALTER TABLE roadmap_items ADD COLUMN idea_id TEXT REFERENCES ideas(id);
-- Position of a milestone; NULL is not now. A pinned item is where the founder put it.
ALTER TABLE roadmap_items ADD COLUMN milestone INTEGER;
ALTER TABLE roadmap_items ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE roadmap_items ADD COLUMN built_at TEXT;
ALTER TABLE roadmap_items ADD COLUMN note TEXT NOT NULL DEFAULT '';
ALTER TABLE roadmap_items ADD COLUMN story TEXT NOT NULL DEFAULT '';
ALTER TABLE roadmap_items ADD COLUMN builds TEXT NOT NULL DEFAULT '[]';
ALTER TABLE roadmap_items ADD COLUMN worked_if TEXT NOT NULL DEFAULT '';
ALTER TABLE roadmap_items ADD COLUMN stop_if TEXT NOT NULL DEFAULT '';
ALTER TABLE roadmap_items ADD COLUMN files TEXT NOT NULL DEFAULT '[]';
UPDATE roadmap_items SET
  idea_id = (SELECT r.idea_id FROM roadmap_recommendations rr JOIN recommendations r ON r.id = rr.recommendation_id WHERE rr.roadmap_id = roadmap_items.id LIMIT 1),
  -- When it was finished was never recorded; this only says that it was.
  built_at = CASE WHEN lane = 'done' THEN created_at END,
  story = COALESCE((SELECT story FROM stories WHERE roadmap_id = roadmap_items.id ORDER BY position LIMIT 1), ''),
  worked_if = success_check;
-- Milestones and built_at replace lanes. SQLite allows this because the only CHECK
-- naming the column is the column's own.
ALTER TABLE roadmap_items DROP COLUMN lane;
