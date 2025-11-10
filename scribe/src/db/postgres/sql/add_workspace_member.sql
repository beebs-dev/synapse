INSERT INTO workspace_members (
    workspace_id, member_id, member_type, perm, joined_at
) VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING;