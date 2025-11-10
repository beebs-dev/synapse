SELECT COUNT(*) AS full_count
FROM workspaces
WHERE deleted_at IS NULL;