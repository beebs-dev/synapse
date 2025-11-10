INSERT INTO agents (
    id, name,
    description, annotations,
    created_at, creator_id,
    updated_at, updater_id
)
VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
ON CONFLICT (id) DO UPDATE SET
    name = EXCLUDED.name,
    description = EXCLUDED.description,
    annotations = EXCLUDED.annotations,
    updated_at = EXCLUDED.updated_at,
    updater_id = EXCLUDED.updater_id
RETURNING *;