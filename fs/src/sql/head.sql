SELECT *
FROM fs_entities
WHERE workspace_id = $1
  AND parent = $2
  AND name = $3
  AND deleted_at IS NULL;