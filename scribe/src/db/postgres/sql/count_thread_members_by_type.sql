SELECT COUNT(*) AS full_count
FROM thread_members
WHERE thread_id = $1 AND type = $2;