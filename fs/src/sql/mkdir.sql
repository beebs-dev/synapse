INSERT INTO fs_entities (
    workspace_id, parent, name,
    created_at, creator_id, updated_at,
    updater_id, annotations, entity_type)
VALUES ($1, $2, $3,
        $4, $5, $4,
        $5, $6, 1)
ON CONFLICT(workspace_id, parent, name) DO UPDATE SET
    updated_at = EXCLUDED.updated_at,
    updater_id = EXCLUDED.updater_id,
    annotations = EXCLUDED.annotations,
    file_hash = NULL,
    file_size = NULL,
    entity_type = 1;