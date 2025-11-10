-- name: MV
WITH RECURSIVE
args AS (
  SELECT
    $1::uuid AS workspace_id,
    $2::text AS src_full_path,   -- e.g. 'Subfolder/foo.mp4'
    $3::text AS dest_full_path,  -- e.g. 'asdf.mp4' or 'NewDir/foo.mp4'
    $4::uuid AS updater
),
moved AS (
  -- 1) Seed: the exact item being moved. Its *new* full path is exactly $3.
  SELECT
    e.workspace_id,
    e.name,
    e.parent,
    CASE WHEN e.parent = '' THEN e.name ELSE e.parent || '/' || e.name END AS full_path,
    a.dest_full_path AS new_full_path
  FROM fs_entities e
  JOIN args a ON a.workspace_id = e.workspace_id
  WHERE (CASE WHEN e.parent = '' THEN e.name ELSE e.parent || '/' || e.name END) = a.src_full_path

  UNION ALL

  -- 2) Descendants: rewrite their full paths by replacing the old root with the new root.
  SELECT
    e.workspace_id,
    e.name,
    e.parent,
    CASE WHEN e.parent = '' THEN e.name ELSE e.parent || '/' || e.name END AS full_path,
    REPLACE(
      CASE WHEN e.parent = '' THEN e.name ELSE e.parent || '/' || e.name END,
      m.full_path,
      m.new_full_path
    ) AS new_full_path
  FROM fs_entities e
  JOIN moved m
    ON e.workspace_id = m.workspace_id
   AND e.parent   = m.full_path
)
UPDATE fs_entities f
SET
  -- parent := everything before the last '/', or '' if no '/'
  parent = CASE
             WHEN POSITION('/' IN m.new_full_path) > 0
               THEN LEFT(
                      m.new_full_path,
                      LENGTH(m.new_full_path)
                      - LENGTH(SPLIT_PART(REVERSE(m.new_full_path), '/', 1))
                      - 1
                    )
             ELSE ''  -- root is empty string
           END,
  -- name := last segment after the last '/'
  name = SPLIT_PART(
           m.new_full_path,
           '/',
           array_length(string_to_array(m.new_full_path, '/'), 1)
         ),
  updated_at = EXTRACT(EPOCH FROM NOW())::BIGINT,
  updater_id = (SELECT updater FROM args)
FROM moved m
WHERE f.workspace_id = m.workspace_id
  AND f.name   = m.name
  AND (
        (f.parent = '' AND m.parent = '')
        OR (f.parent = m.parent)
      )
RETURNING f.*;
