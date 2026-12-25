-- Find a more recent observation of one resource without scanning all sync runs.
CREATE INDEX IF NOT EXISTS idx_aws_resource_observations
ON aws_resources(account_id, region, resource_type, resource_id, last_refreshed DESC, id DESC);
