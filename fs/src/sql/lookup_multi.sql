SELECT *
FROM fs_entities
WHERE workspace_id = $1
  AND file_hash = ANY($2)
  AND deleted_at IS NULL;