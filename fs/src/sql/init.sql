CREATE TABLE IF NOT EXISTS fs_entities (
    workspace_id UUID NOT NULL,
    name TEXT NOT NULL,
    parent TEXT NOT NULL,
    entity_type SMALLINT NOT NULL,
    created_at BIGINT NOT NULL,
    creator_id UUID NOT NULL,
    updated_at BIGINT NOT NULL,
    updater_id UUID NOT NULL,
    deleted_at BIGINT,
    annotations JSONB,
    file_hash TEXT,
    file_size BIGINT,
    PRIMARY KEY (workspace_id, name, parent)
);
CREATE INDEX IF NOT EXISTS fs_entities_workspace_parent_idx
    ON fs_entities (workspace_id, parent);
CREATE TABLE IF NOT EXISTS fs_processed_files (
    workspace_id UUID NOT NULL,
    file_hash TEXT NOT NULL,
    processed_at BIGINT NOT NULL,
    dispatched_at BIGINT,
    PRIMARY KEY (workspace_id, file_hash)
);