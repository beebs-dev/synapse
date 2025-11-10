CREATE TABLE IF NOT EXISTS agents (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    description TEXT,
    annotations JSONB,
    creator_id UUID NOT NULL,
    created_at BIGINT NOT NULL,
    updater_id UUID NOT NULL,
    updated_at BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS threads (
    id UUID PRIMARY KEY,
    creator_id UUID NOT NULL,
    created_at BIGINT NOT NULL,
    title TEXT,
    deleted_at BIGINT,
    deleter_id UUID
);
CREATE TABLE IF NOT EXISTS thread_members (
    thread_id UUID NOT NULL,
    ref_id UUID NOT NULL,
    type SMALLINT NOT NULL,
    joined_at BIGINT NOT NULL,
    PRIMARY KEY (thread_id, ref_id)
);
CREATE INDEX IF NOT EXISTS thread_members_thread_idx ON thread_members (thread_id) INCLUDE (ref_id, type);
CREATE INDEX IF NOT EXISTS thread_members_ref_idx ON thread_members (ref_id) INCLUDE (thread_id);
CREATE TABLE IF NOT EXISTS messages (
    id UUID PRIMARY KEY,
    sender_id UUID NOT NULL,
    sender_display_name TEXT NOT NULL,
    sender_avatar_url TEXT,
    thread_id UUID NOT NULL,
    created_at BIGINT NOT NULL,
    content TEXT,
    reply_to UUID,
    response_meta JSONB,
    content_unstripped TSVECTOR GENERATED ALWAYS AS (
        CASE
            WHEN content IS NOT NULL
            THEN TO_TSVECTOR('english', content)
            ELSE NULL
        END
    ) STORED,
    content_stripped TSVECTOR GENERATED ALWAYS AS (
        CASE
            WHEN content IS NOT NULL
            THEN STRIP(TO_TSVECTOR('english', content))
            ELSE NULL
        END
    ) STORED
);
CREATE INDEX IF NOT EXISTS search_content_stripped_idx ON messages USING GIN (content_stripped);
CREATE INDEX IF NOT EXISTS search_content_unstripped_idx ON messages USING GIN (content_unstripped);
CREATE TABLE IF NOT EXISTS messages_tool_calls (
    message_id UUID NOT NULL,
    idx INT NOT NULL,
    id UUID NOT NULL,
    function_arguments TEXT,
    function_name TEXT NOT NULL,
    function_type TEXT NOT NULL,
    PRIMARY KEY (message_id, idx)
);
CREATE TABLE IF NOT EXISTS workspaces (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    description TEXT,
    annotations JSONB,
    created_at BIGINT NOT NULL,
    creator_id UUID NOT NULL,
    updated_at BIGINT NOT NULL,
    updater_id UUID NOT NULL,
    deleted_at BIGINT,
    deleter_id UUID,

    source_bucket TEXT NOT NULL,
    source_endpoint TEXT,
    source_region TEXT,
    source_access_key_id TEXT NOT NULL,
    source_secret_access_key TEXT NOT NULL,
    thumbnail_bucket TEXT NOT NULL,
    thumbnail_endpoint TEXT,
    thumbnail_region TEXT,
    thumbnail_access_key_id TEXT NOT NULL,
    thumbnail_secret_access_key TEXT NOT NULL,

    name_unstripped TSVECTOR GENERATED ALWAYS AS (TO_TSVECTOR('english', name)) STORED,
    name_stripped TSVECTOR GENERATED ALWAYS AS (STRIP(TO_TSVECTOR('english', name))) STORED
);
CREATE INDEX IF NOT EXISTS name_stripped_idx ON workspaces USING GIN (name_stripped);
CREATE INDEX IF NOT EXISTS name_unstripped_idx ON workspaces USING GIN (name_unstripped);
CREATE TABLE IF NOT EXISTS workspace_members (
    workspace_id UUID NOT NULL,
    member_id UUID NOT NULL,
    member_type SMALLINT NOT NULL, -- 0 = user, 1 = group
    joined_at BIGINT NOT NULL,
    perm SMALLINT NOT NULL,
    PRIMARY KEY (workspace_id, member_id)
);
CREATE INDEX IF NOT EXISTS wm_workspace_user_idx
  ON workspace_members (workspace_id, member_id)
  WHERE member_type = 0;
CREATE INDEX IF NOT EXISTS wm_workspace_group_idx
  ON workspace_members (workspace_id, member_id)
  WHERE member_type = 1;
CREATE TABLE IF NOT EXISTS user_groups (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL UNIQUE,
    created_at BIGINT NOT NULL,
    creator_id UUID NOT NULL,
    deleted_at BIGINT,
    deleter_id UUID,
    description TEXT,
    annotations JSONB
);
CREATE TABLE IF NOT EXISTS user_group_members (
    group_id UUID NOT NULL,
    user_id UUID NOT NULL,
    user_role SMALLINT NOT NULL, -- 0 = member, 1 = admin
    joined_at BIGINT NOT NULL,
    PRIMARY KEY (group_id, user_id)
);
CREATE INDEX IF NOT EXISTS ugm_user_groups_idx
  ON user_group_members (user_id, group_id);
