SELECT *
FROM user_group_members
WHERE group_id = $1
ORDER BY joined_at DESC
OFFSET $2 LIMIT $3;