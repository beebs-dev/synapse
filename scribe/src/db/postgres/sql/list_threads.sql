SELECT *,
    (SELECT created_at
       FROM messages
      WHERE thread_id = id
      ORDER BY created_at
       DESC LIMIT 1) AS updated_at
FROM threads
ORDER BY updated_at DESC
OFFSET $1 LIMIT $2;
