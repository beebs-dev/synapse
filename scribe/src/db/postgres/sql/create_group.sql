INSERT INTO user_groups (id, name, created_at, creator_id, description, annotations)
VALUES ($1, $2, $3, $4, $5, $6)
ON CONFLICT (id) DO UPDATE SET
    name = EXCLUDED.name,
    description = EXCLUDED.description,
    annotations = EXCLUDED.annotations
RETURNING *;