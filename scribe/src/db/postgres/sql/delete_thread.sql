UPDATE threads
   SET deleted_at = $2,
       deleter_id = $3
 WHERE id = $1;