SELECT *,
    (SELECT created_at
       FROM messages
      WHERE thread_id = id
      ORDER BY created_at
       DESC LIMIT 1) AS updated_at
FROM threads t
WHERE ( ( t.creator_id = $1
        OR ($1 in (SELECT ref_id FROM thread_members WHERE thread_id = t.id)) )
AND t.deleted_at IS NULL )
ORDER BY updated_at DESC
OFFSET $2 LIMIT $3;