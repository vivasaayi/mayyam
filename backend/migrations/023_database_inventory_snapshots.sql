-- The latest successful schema inventory for each saved database connection.
CREATE TABLE IF NOT EXISTS database_inventory_snapshots (
    connection_id UUID PRIMARY KEY REFERENCES database_connections(id) ON DELETE CASCADE,
    collected_at TIMESTAMPTZ NOT NULL,
    snapshot JSONB NOT NULL
);
