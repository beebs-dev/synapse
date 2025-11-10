SELECT *
FROM workspace_members
WHERE workspace_id = $1 AND member_id = $2;