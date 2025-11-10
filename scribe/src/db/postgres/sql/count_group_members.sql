SELECT COUNT(*) AS full_count
FROM user_group_members
WHERE group_id = $1;