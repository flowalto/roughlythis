-- One database per product. Three authorities never share a column:
--   observed behaviour  -> features/screens/journeys (written by scans)
--   founder corrections -> corrections (written by the founder, overlaid on read)
--   strategic intent    -> product/priorities (approved only by the founder)

CREATE TABLE product (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  overview TEXT NOT NULL DEFAULT '',
  revision INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL
);

CREATE TABLE priorities (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  beneficiary TEXT NOT NULL DEFAULT '',
  test TEXT NOT NULL DEFAULT '',
  tradeoff TEXT NOT NULL DEFAULT '',
  rationale TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL CHECK (status IN ('proposed','approved','dismissed')),
  position INTEGER NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1,
  approved_at TEXT
);

CREATE TABLE sources (
  id TEXT PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('git','folder')),
  path TEXT NOT NULL UNIQUE,
  purpose TEXT NOT NULL DEFAULT 'product code',
  baseline_scan_id TEXT REFERENCES scans(id),
  created_at TEXT NOT NULL
);

CREATE TABLE scans (
  id TEXT PRIMARY KEY,
  source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  status TEXT NOT NULL CHECK (status IN ('running','complete','failed','cancelled')),
  commit_sha TEXT,
  branch TEXT,
  dirty INTEGER NOT NULL DEFAULT 0,
  gaps TEXT NOT NULL DEFAULT '[]',
  changes TEXT NOT NULL DEFAULT '[]',
  error TEXT,
  started_at TEXT NOT NULL,
  finished_at TEXT
);

-- The manifest of the last complete scan of each source.
CREATE TABLE source_files (
  source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  fingerprint TEXT NOT NULL,
  PRIMARY KEY (source_id, path)
);

CREATE TABLE features (
  id TEXT PRIMARY KEY,
  parent_id TEXT REFERENCES features(id),
  name TEXT NOT NULL,
  purpose TEXT NOT NULL,
  behaviour TEXT NOT NULL,
  audience TEXT NOT NULL DEFAULT '',
  availability TEXT NOT NULL DEFAULT '',
  retired_at TEXT,
  revision INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE screens (
  id TEXT PRIMARY KEY,
  parent_id TEXT REFERENCES screens(id),
  name TEXT NOT NULL,
  route TEXT NOT NULL DEFAULT '',
  purpose TEXT NOT NULL,
  audience TEXT NOT NULL DEFAULT '',
  reached_from TEXT NOT NULL DEFAULT '',
  retired_at TEXT,
  revision INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE ui_elements (
  screen_id TEXT NOT NULL REFERENCES screens(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  kind TEXT NOT NULL,
  label TEXT NOT NULL,
  detail TEXT NOT NULL DEFAULT '',
  required INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (screen_id, position)
);

CREATE TABLE screen_features (
  screen_id TEXT NOT NULL REFERENCES screens(id) ON DELETE CASCADE,
  feature_id TEXT NOT NULL REFERENCES features(id) ON DELETE CASCADE,
  PRIMARY KEY (screen_id, feature_id)
);

CREATE TABLE journeys (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  actor TEXT NOT NULL,
  goal TEXT NOT NULL,
  trigger TEXT NOT NULL DEFAULT '',
  success TEXT NOT NULL DEFAULT '',
  recovery TEXT NOT NULL DEFAULT '',
  retired_at TEXT,
  revision INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE journey_steps (
  journey_id TEXT NOT NULL REFERENCES journeys(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  screen_id TEXT REFERENCES screens(id),
  action TEXT NOT NULL,
  result TEXT NOT NULL,
  PRIMARY KEY (journey_id, position)
);

CREATE TABLE source_refs (
  record_id TEXT NOT NULL,
  source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  symbol TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (record_id, source_id, path, symbol)
);
CREATE INDEX source_refs_path ON source_refs(source_id, path);

-- A correction overlays one field of one record. `observed` is what the scan
-- believed at the time, so a later scan can tell a restatement from a conflict.
CREATE TABLE corrections (
  id TEXT PRIMARY KEY,
  record_id TEXT NOT NULL,
  field TEXT NOT NULL,
  value TEXT NOT NULL,
  observed TEXT NOT NULL,
  reason TEXT NOT NULL DEFAULT '',
  conflict TEXT,
  replaces TEXT REFERENCES corrections(id),
  undone_at TEXT,
  created_at TEXT NOT NULL
);
CREATE UNIQUE INDEX corrections_active ON corrections(record_id, field) WHERE undone_at IS NULL;

CREATE TABLE ideas (
  id TEXT PRIMARY KEY,
  original TEXT NOT NULL,
  origin TEXT NOT NULL CHECK (origin IN ('founder','pm')),
  title TEXT NOT NULL,
  problem TEXT NOT NULL DEFAULT '',
  existing TEXT NOT NULL DEFAULT '',
  verdict TEXT NOT NULL DEFAULT '',
  evidence TEXT NOT NULL DEFAULT '[]',
  options TEXT NOT NULL DEFAULT '[]',
  questions TEXT NOT NULL DEFAULT '[]',
  status TEXT NOT NULL CHECK (status IN ('inbox','investigating','recommended','parked','rejected')),
  position INTEGER NOT NULL,
  needs_review TEXT,
  error TEXT,
  revision INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL
);

CREATE TABLE recommendations (
  id TEXT PRIMARY KEY,
  idea_id TEXT NOT NULL REFERENCES ideas(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  title TEXT NOT NULL,
  call TEXT NOT NULL CHECK (call IN ('pursue','narrow','test','defer','decline')),
  summary TEXT NOT NULL,
  rationale TEXT NOT NULL,
  ux TEXT NOT NULL DEFAULT '',
  priority_id TEXT REFERENCES priorities(id),
  reconsider TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL CHECK (status IN ('open','accepted','rejected','superseded')) DEFAULT 'open',
  needs_review TEXT,
  created_at TEXT NOT NULL
);

-- Which product records a recommendation rests on. Drives re-review after a scan.
CREATE TABLE recommendation_records (
  recommendation_id TEXT NOT NULL REFERENCES recommendations(id) ON DELETE CASCADE,
  record_id TEXT NOT NULL,
  PRIMARY KEY (recommendation_id, record_id)
);

CREATE TABLE roadmap_items (
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  outcome TEXT NOT NULL DEFAULT '',
  scope TEXT NOT NULL DEFAULT '',
  exclusions TEXT NOT NULL DEFAULT '',
  risks TEXT NOT NULL DEFAULT '',
  success_check TEXT NOT NULL DEFAULT '',
  lane TEXT NOT NULL CHECK (lane IN ('now','next','later','done')),
  position INTEGER NOT NULL,
  plan_status TEXT NOT NULL CHECK (plan_status IN ('none','drafting','ready','failed')) DEFAULT 'none',
  needs_review TEXT,
  error TEXT,
  revision INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL
);

CREATE TABLE roadmap_recommendations (
  roadmap_id TEXT NOT NULL REFERENCES roadmap_items(id) ON DELETE CASCADE,
  recommendation_id TEXT NOT NULL REFERENCES recommendations(id),
  PRIMARY KEY (roadmap_id, recommendation_id)
);

CREATE TABLE stories (
  id TEXT PRIMARY KEY,
  roadmap_id TEXT NOT NULL REFERENCES roadmap_items(id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  story TEXT NOT NULL,
  failure_path TEXT NOT NULL DEFAULT ''
);

-- `key` is the frame's name inside the flow; transitions point at keys.
CREATE TABLE frames (
  roadmap_id TEXT NOT NULL REFERENCES roadmap_items(id) ON DELETE CASCADE,
  key TEXT NOT NULL,
  position INTEGER NOT NULL,
  body TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (roadmap_id, key)
);

CREATE TABLE handoffs (
  id TEXT PRIMARY KEY,
  roadmap_id TEXT NOT NULL REFERENCES roadmap_items(id) ON DELETE CASCADE,
  roadmap_revision INTEGER NOT NULL,
  prompt TEXT NOT NULL,
  copied_at TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE decisions (
  id TEXT PRIMARY KEY,
  target_id TEXT NOT NULL,
  target_revision INTEGER,
  authority TEXT NOT NULL CHECK (authority IN ('founder','pm','scan')),
  action TEXT NOT NULL,
  before TEXT,
  after TEXT,
  reason TEXT NOT NULL DEFAULT '',
  created_at TEXT NOT NULL
);

CREATE TABLE messages (
  id TEXT PRIMARY KEY,
  target_id TEXT NOT NULL,
  target_label TEXT NOT NULL,
  role TEXT NOT NULL CHECK (role IN ('user','pm')),
  content TEXT NOT NULL,
  change TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX messages_target ON messages(target_id, created_at);
