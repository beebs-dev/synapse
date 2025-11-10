UPDATE fs_processed_files
SET dispatched_at = $1
WHERE workspace_id = $2
  AND file_hash = $3;