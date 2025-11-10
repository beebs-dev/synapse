SELECT *,
       ts_headline('english', content, query) AS headline,
       ts_rank_cd(content_unstripped, query) AS rank,
       COUNT(*) OVER() as full_count
FROM messages m, plainto_tsquery('english', $1) query
WHERE (SELECT deleted_at FROM threads WHERE id = m.thread_id) IS NULL
  AND m.content_unstripped @@ query
ORDER BY rank DESC
OFFSET $2 LIMIT $3;