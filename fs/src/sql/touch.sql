WITH upsert AS (
  INSERT INTO fs_entities (
      workspace_id, parent, name,
      created_at, creator_id, updated_at,
      updater_id, annotations, file_size,
      file_hash, entity_type
  )
  VALUES ($1, $2, $3, $4, $5, $4, $5, $6, $7, $8, 0)
  ON CONFLICT (workspace_id, parent, name) DO UPDATE SET
      updated_at  = EXCLUDED.updated_at,
      updater_id  = EXCLUDED.updater_id,
      annotations = EXCLUDED.annotations,
      file_hash   = EXCLUDED.file_hash,
      file_size   = EXCLUDED.file_size,
      entity_type = 0,
      deleted_at  = NULL
  RETURNING *
),
processed AS (
  INSERT INTO fs_processed_files (workspace_id, file_hash, processed_at, dispatched_at)
  SELECT u.workspace_id, u.file_hash, EXTRACT(EPOCH FROM NOW())::BIGINT, NULL
  FROM upsert u
  ON CONFLICT (workspace_id, file_hash) DO UPDATE
    SET processed_at = fs_processed_files.processed_at  -- no-op, just to enable RETURNING
  RETURNING fs_processed_files.dispatched_at
)
SELECT
  u.*,
  p.dispatched_at
FROM upsert u
LEFT JOIN processed p ON TRUE;
