SELECT 1
FROM user_group_members
WHERE group_id = $1 AND user_id = $2;