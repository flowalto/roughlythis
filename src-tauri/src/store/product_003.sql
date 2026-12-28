-- One source, up to two copies of it: a folder on this computer and a GitHub
-- repository. Columns are added, never the table rebuilt: scans, files and
-- references all cascade from it.
--
-- A source known only on GitHub has path 'github.com/<repo>' until its folder
-- is added, when the same row takes the folder's path.
ALTER TABLE sources ADD COLUMN repo TEXT;
ALTER TABLE sources ADD COLUMN ref TEXT;          -- GitHub branch; NULL means the default one
ALTER TABLE sources ADD COLUMN reads TEXT NOT NULL DEFAULT 'local' CHECK (reads IN ('local','github'));
ALTER TABLE sources ADD COLUMN skip TEXT NOT NULL DEFAULT '[]';  -- folders the founder left out

ALTER TABLE scans ADD COLUMN reads TEXT NOT NULL DEFAULT 'local';

-- Which copy, at which commit, each investigation actually read.
ALTER TABLE investigations ADD COLUMN sources TEXT NOT NULL DEFAULT '[]';
