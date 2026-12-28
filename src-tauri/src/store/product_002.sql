-- Show the thinking behind an idea, keep earlier thinking, and let the founder
-- overrule a call without erasing what the PM said.

ALTER TABLE ideas ADD COLUMN affected TEXT NOT NULL DEFAULT '';
ALTER TABLE ideas ADD COLUMN confidence TEXT NOT NULL DEFAULT '';
ALTER TABLE ideas ADD COLUMN confidence_reason TEXT NOT NULL DEFAULT '';
ALTER TABLE ideas ADD COLUMN assumptions TEXT NOT NULL DEFAULT '[]';
ALTER TABLE ideas ADD COLUMN investigated_at TEXT;

-- Evidence becomes findings: what was asked, what was found and on what basis.
-- Ideas that were never investigated have nothing to convert.
UPDATE ideas SET evidence = (
  SELECT json_group_array(json_object(
    'question', '', 'finding', json_extract(value,'$.claim'), 'basis', 'unstated',
    'stance', json_extract(value,'$.stance'), 'source', json_extract(value,'$.source')))
  FROM json_each(ideas.evidence))
WHERE json_array_length(evidence) > 0;

ALTER TABLE recommendations ADD COLUMN origin TEXT NOT NULL DEFAULT 'pm' CHECK (origin IN ('pm','founder'));
ALTER TABLE recommendations ADD COLUMN objection TEXT NOT NULL DEFAULT '';
ALTER TABLE recommendations ADD COLUMN displaces TEXT NOT NULL DEFAULT '';
-- Laid over `call`, never written into it. A row with a founder_call is decided:
-- later investigations leave it alone.
ALTER TABLE recommendations ADD COLUMN founder_call TEXT CHECK (founder_call IN ('pursue','narrow','test','defer','decline'));
ALTER TABLE recommendations ADD COLUMN founder_reason TEXT NOT NULL DEFAULT '';

CREATE TABLE investigations (
  id TEXT PRIMARY KEY,
  idea_id TEXT NOT NULL REFERENCES ideas(id) ON DELETE CASCADE,
  prompted_by TEXT NOT NULL DEFAULT '',
  -- What the agent was seen to do, recorded by the app and not self-reported.
  activity TEXT NOT NULL,
  -- The complete answer as returned.
  result TEXT NOT NULL,
  finished_at TEXT NOT NULL
);
CREATE INDEX investigations_idea ON investigations(idea_id, finished_at);
