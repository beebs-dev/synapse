SELECT COUNT(*) AS full_count
FROM fs_entities
WHERE workspace_id = $1
  AND parent = $2;