SELECT *
FROM thread_members
WHERE thread_id = $1
ORDER BY joined_at DESC
OFFSET $2 LIMIT $3;