SELECT *
FROM fs_entities
WHERE file_hash = ANY($1)
  AND deleted_at IS NULL;