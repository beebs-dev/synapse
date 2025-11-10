DELETE FROM thread_members
WHERE thread_id = $1
  AND ref_id = $2;