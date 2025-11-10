INSERT INTO messages (
    id, sender_id, sender_display_name, sender_avatar_url,
    thread_id, created_at, content,
    reply_to, response_meta
) VALUES ($1, $2, $3, $4,
          $5, $6, $7,
          $8, $9);