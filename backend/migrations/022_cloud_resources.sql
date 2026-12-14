-- Cross-provider inventory queried by /api/cloud/resources.
CREATE TABLE IF NOT EXISTS cloud_resources (
    id UUID PRIMARY KEY,
    sync_id UUID NOT NULL,
    provider TEXT NOT NULL,
    account_id TEXT NOT NULL,
    region TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    arn_or_uri TEXT,
    name TEXT,
    tags JSONB NOT NULL,
    resource_data JSONB NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL,
    last_refreshed TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS cloud_resources_provider_updated_idx
    ON cloud_resources (provider, updated_at DESC);
CREATE INDEX IF NOT EXISTS cloud_resources_sync_idx ON cloud_resources (sync_id);
