SELECT *
FROM fs_entities
WHERE file_hash = $1
  AND deleted_at IS NULL;