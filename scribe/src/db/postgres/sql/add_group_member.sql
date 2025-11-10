INSERT INTO user_group_members (group_id, user_id, user_role, joined_at)
VALUES ($1, $2, $3, $4)
ON CONFLICT (group_id, user_id) DO UPDATE SET
    user_role = EXCLUDED.user_role;