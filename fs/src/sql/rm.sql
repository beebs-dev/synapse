-- name: RM
WITH RECURSIVE subpaths AS (
  -- 1) Seed: the exact target row
  SELECT
      workspace_id,
      name,
      parent,
      entity_type,
      CASE
        WHEN parent IS NULL OR parent = '' THEN name
        ELSE parent || '/' || name
      END AS full_path
  FROM fs_entities
  WHERE workspace_id = $1
    AND deleted_at IS NULL
    AND parent IS NOT DISTINCT FROM $2  -- handles NULL parent at root
    AND name = $3

  UNION ALL

  -- 2) Recurse only when recursive = true
  SELECT
      e.workspace_id,
      e.name,
      e.parent,
      e.entity_type,
      CASE
        WHEN e.parent IS NULL OR e.parent = '' THEN e.name
        ELSE e.parent || '/' || e.name
      END AS full_path
  FROM fs_entities e
  JOIN subpaths s
    ON $4 = TRUE
   AND e.workspace_id = s.workspace_id
   AND e.parent = s.full_path         -- parent is a full path string
   -- AND s.entity_type = 1            -- uncomment to only descend into directories
)
UPDATE fs_entities AS f
SET deleted_at = EXTRACT(EPOCH FROM NOW())::bigint,
    updated_at = EXTRACT(EPOCH FROM NOW())::bigint,  -- optional: keep timestamps consistent
    updater_id = $5
WHERE (f.workspace_id, f.name, f.parent) IN (
  SELECT workspace_id, name, parent FROM subpaths
)
RETURNING *;
