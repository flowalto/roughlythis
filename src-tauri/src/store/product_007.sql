-- The idea this one was merged into. Its own words and plan stay here, so it can be
-- split out again with whatever was merged into it before.
ALTER TABLE ideas ADD COLUMN merged_into TEXT REFERENCES ideas(id);

-- The idea the PM thinks is the same work. Only the founder merges them.
ALTER TABLE ideas ADD COLUMN same_as TEXT REFERENCES ideas(id);
