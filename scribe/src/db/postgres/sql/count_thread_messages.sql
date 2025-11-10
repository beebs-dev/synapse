SELECT COUNT(*) AS full_count
FROM messages
WHERE thread_id = $1;