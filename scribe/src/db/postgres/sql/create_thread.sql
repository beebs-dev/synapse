INSERT INTO threads (
    id, creator_id, created_at,
    title, deleted_at
) VALUES ($1, $2, $3, $4, $5);