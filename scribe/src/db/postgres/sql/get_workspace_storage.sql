SELECT source_bucket,
    source_endpoint,
    source_region,
    source_access_key_id,
    source_secret_access_key,
    thumbnail_bucket,
    thumbnail_endpoint,
    thumbnail_region,
    thumbnail_access_key_id,
    thumbnail_secret_access_key
FROM workspaces
WHERE id = $1;