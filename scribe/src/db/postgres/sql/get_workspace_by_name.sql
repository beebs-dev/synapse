SELECT id, name, description, annotations,
    created_at, creator_id, updated_at, updater_id
FROM workspaces
WHERE name = $1;