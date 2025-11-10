SELECT 1
WHERE
  EXISTS (
    SELECT 1
    FROM workspace_members wm
    WHERE wm.workspace_id = $1
      AND wm.member_type = 0
      AND wm.member_id = $2
  )
  OR EXISTS (
    SELECT 1
    FROM user_group_members ugm
    JOIN workspace_members wm
      ON wm.workspace_id = $1
     AND wm.member_type = 1
     AND wm.member_id = ugm.group_id
    WHERE ugm.user_id = $2
  )
LIMIT 1;
