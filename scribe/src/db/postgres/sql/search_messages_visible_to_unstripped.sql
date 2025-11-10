SELECT *,
       ts_headline('english', content, query) AS headline,
       ts_rank_cd(content_unstripped, query) AS rank,
       COUNT(*) OVER() as full_count
FROM messages m, plainto_tsquery('english', $2) query
WHERE ( ($1 in (SELECT creator_id FROM threads WHERE id = m.thread_id))
     OR ($1 in (SELECT ref_id FROM thread_members WHERE thread_id = m.thread_id)) )
  AND (SELECT deleted_at FROM threads WHERE id = m.thread_id) IS NULL
  AND m.content_unstripped @@ query
ORDER BY rank DESC
OFFSET $3 LIMIT $4