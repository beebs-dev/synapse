SELECT COUNT(*) AS full_count
FROM workspace_members
WHERE workspace_id = $1;