SELECT
    g.id,
    g.name,
    g.description,
    g.annotations,
    g.created_at,
    g.creator_id,
    m.user_role,
    m.joined_at
FROM user_group_members AS m
JOIN user_groups AS g
  ON g.id = m.group_id
WHERE m.user_id = $1 AND g.deleted_at IS NULL
ORDER BY m.joined_at DESC
OFFSET $2 LIMIT $3;
