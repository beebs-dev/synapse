SELECT *
FROM workspace_members
WHERE workspace_id = $1
ORDER BY joined_at DESC
OFFSET $2 LIMIT $3;