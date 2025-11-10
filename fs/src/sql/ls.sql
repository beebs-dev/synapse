SELECT *, 
       COUNT(*) OVER() AS full_count
FROM fs_entities
WHERE workspace_id = $1
  AND parent = $2
  AND deleted_at IS NULL
ORDER BY name ASC
OFFSET $3 LIMIT $4;