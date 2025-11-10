INSERT INTO thread_members (
    type,
    thread_id,
    ref_id,
    joined_at
) VALUES ($1, $2, $3, $4)
ON CONFLICT DO NOTHING;