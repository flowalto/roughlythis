-- Milestones have an order, not dates. Everything else about them is kept.
ALTER TABLE milestones DROP COLUMN due;
