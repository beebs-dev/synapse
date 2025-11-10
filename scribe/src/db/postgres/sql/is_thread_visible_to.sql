SELECT 1 FROM threads t
LEFT JOIN thread_members tm ON t.id = tm.thread_id
LEFT JOIN user_group_members ugm ON tm.ref_id = ugm.group_id
WHERE t.id = $1
AND (t.creator_id = $2
    OR tm.ref_id = $2
    OR ugm.user_id = $2);