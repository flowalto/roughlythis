-- The folder the founder's coding agent works in, where work is left for it. Here and
-- not on sources, so there can only be one.
ALTER TABLE product ADD COLUMN main_source TEXT REFERENCES sources(id);

-- The directory a prompt was left in, and when. Where that directory is now says how
-- far the work has got, so that is never recorded here.
ALTER TABLE handoffs ADD COLUMN folder TEXT;
ALTER TABLE handoffs ADD COLUMN sent_at TEXT;
