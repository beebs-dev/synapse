SELECT *,
       ts_headline('english', content, query) AS headline,
       ts_rank(content_stripped, query) AS rank,
       COUNT(*) OVER() as full_count
FROM messages m, plainto_tsquery('english', $1) query
WHERE (SELECT deleted_at FROM threads WHERE id = m.thread_id) IS NULL
  AND m.content_stripped @@ query
ORDER BY rank DESC
OFFSET $2 LIMIT $3;