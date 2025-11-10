INSERT INTO workspaces (
    id, name, description, annotations,
    created_at, creator_id, updated_at, updater_id,

    source_bucket, source_endpoint,
    source_region, source_access_key_id,
    source_secret_access_key,
    
    thumbnail_bucket, thumbnail_endpoint,
    thumbnail_region, thumbnail_access_key_id,
    thumbnail_secret_access_key
) VALUES (
    $1, $2, $3, $4,
    $5, $6, $5, $6,

    $7, $8,
    $9, $10,
    $11,

    $12, $13,
    $14, $15,
    $16
) ON CONFLICT (id) DO UPDATE SET
    name = EXCLUDED.name,
    description = EXCLUDED.description,
    annotations = EXCLUDED.annotations,
    source_bucket = EXCLUDED.source_bucket,
    source_endpoint = EXCLUDED.source_endpoint,
    source_region = EXCLUDED.source_region,
    source_access_key_id = EXCLUDED.source_access_key_id,
    source_secret_access_key = EXCLUDED.source_secret_access_key,
    thumbnail_bucket = EXCLUDED.thumbnail_bucket,
    thumbnail_endpoint = EXCLUDED.thumbnail_endpoint,
    thumbnail_region = EXCLUDED.thumbnail_region,
    thumbnail_access_key_id = EXCLUDED.thumbnail_access_key_id,
    thumbnail_secret_access_key = EXCLUDED.thumbnail_secret_access_key,
    updated_at = EXCLUDED.updated_at,
    updater_id = EXCLUDED.updater_id
RETURNING id, name, description, annotations,
    created_at, creator_id, updated_at, updater_id;