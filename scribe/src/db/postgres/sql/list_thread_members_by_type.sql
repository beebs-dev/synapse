SELECT *
FROM thread_members
WHERE thread_id = $1 AND type = $2
ORDER BY joined_at DESC
OFFSET $3 LIMIT $4;