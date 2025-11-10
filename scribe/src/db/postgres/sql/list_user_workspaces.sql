WITH user_groups AS (
  SELECT ugm.group_id
  FROM user_group_members AS ugm
  WHERE ugm.user_id = $1
),
direct AS (
  -- direct user membership
  SELECT
    wm.workspace_id,
    wm.perm,
    wm.joined_at,
    NULL::UUID AS via
  FROM workspace_members AS wm
  WHERE wm.member_type = 0              -- user
    AND wm.member_id = $1
),
via_group AS (
  -- membership via any group the user is in
  SELECT
    wm.workspace_id,
    wm.perm,
    wm.joined_at,
    wm.member_id AS via                 -- group id
  FROM workspace_members AS wm
  JOIN user_groups AS g
    ON g.group_id = wm.member_id
  WHERE wm.member_type = 1              -- group
),
combined AS (
  SELECT * FROM direct
  UNION ALL
  SELECT * FROM via_group
),
ranked AS (
  -- Rank memberships per workspace by strongest perm, then most recent join
  SELECT
    workspace_id,
    perm,
    joined_at,
    via,
    ROW_NUMBER() OVER (
      PARTITION BY workspace_id
      ORDER BY perm DESC, joined_at DESC
    ) AS rank
  FROM combined
)
SELECT
  w.id,
  w.name,
  w.description,
  w.annotations,
  w.created_at,
  w.creator_id,
  w.updated_at,
  w.updater_id,
  w.deleted_at,
  w.deleter_id,
  r.perm,
  r.joined_at,
  r.via
FROM ranked AS r
JOIN workspaces AS w
  ON w.id = r.workspace_id
WHERE r.rank = 1
ORDER BY r.joined_at DESC
OFFSET $2 LIMIT $3;
