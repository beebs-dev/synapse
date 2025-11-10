pub const CREATE_TABLES: &'static str = include_str!("sql/create_tables.sql");
pub const CREATE_MESSAGE: &'static str = include_str!("sql/create_message.sql");
pub const CREATE_THREAD: &'static str = include_str!("sql/create_thread.sql");
pub const CREATE_THREAD_MEMBER: &'static str = include_str!("sql/create_thread_member.sql");
pub const DELETE_THREAD: &'static str = include_str!("sql/delete_thread.sql");
pub const REMOVE_THREAD_MEMBER: &'static str = include_str!("sql/remove_thread_member.sql");
pub const GET_THREAD: &'static str = include_str!("sql/get_thread.sql");
pub const THREAD_EXISTS: &'static str = include_str!("sql/thread_exists.sql");
pub const IS_THREAD_VISIBLE_TO: &'static str = include_str!("sql/is_thread_visible_to.sql");
pub const LIST_THREAD_MEMBERS: &'static str = include_str!("sql/list_thread_members.sql");
pub const COUNT_THREAD_MEMBERS: &'static str = include_str!("sql/count_thread_members.sql");
pub const LIST_THREAD_MEMBERS_BY_TYPE: &'static str =
    include_str!("sql/list_thread_members_by_type.sql");
pub const COUNT_THREAD_MEMBERS_BY_TYPE: &'static str =
    include_str!("sql/count_thread_members_by_type.sql");
pub const LIST_THREAD_MESSAGES: &'static str = include_str!("sql/list_thread_messages.sql");
pub const COUNT_THREAD_MESSAGES: &'static str = include_str!("sql/count_thread_messages.sql");
pub const LIST_THREADS_VISIBLE_TO: &'static str = include_str!("sql/list_threads_visible_to.sql");
pub const LIST_THREADS: &'static str = include_str!("sql/list_threads.sql");
pub const COUNT_THREADS: &'static str = include_str!("sql/count_threads.sql");
pub const SEARCH_MESSAGES_VISIBLE_TO_STRIPPED: &'static str =
    include_str!("sql/search_messages_visible_to_stripped.sql");
pub const SEARCH_MESSAGES_VISIBLE_TO_UNSTRIPPED: &'static str =
    include_str!("sql/search_messages_visible_to_unstripped.sql");
pub const SEARCH_MESSAGES_STRIPPED: &'static str = include_str!("sql/search_messages_stripped.sql");
pub const SEARCH_MESSAGES_UNSTRIPPED: &'static str =
    include_str!("sql/search_messages_unstripped.sql");
pub const ADD_WORKSPACE_MEMBER: &'static str = include_str!("sql/add_workspace_member.sql");
pub const CREATE_WORKSPACE: &'static str = include_str!("sql/create_workspace.sql");
pub const DELETE_WORKSPACE: &'static str = include_str!("sql/delete_workspace.sql");
pub const GET_WORKSPACE: &'static str = include_str!("sql/get_workspace.sql");
pub const GET_WORKSPACE_BY_NAME: &'static str = include_str!("sql/get_workspace_by_name.sql");
pub const LIST_WORKSPACE_MEMBERS: &'static str = include_str!("sql/list_workspace_members.sql");
pub const COUNT_WORKSPACE_MEMBERS: &'static str = include_str!("sql/count_workspace_members.sql");
pub const LOOKUP_WORKSPACES: &'static str = include_str!("sql/lookup_workspaces.sql");
pub const LIST_WORKSPACES: &'static str = include_str!("sql/list_workspaces.sql");
pub const GET_WORKSPACE_STORAGE: &'static str = include_str!("sql/get_workspace_storage.sql");
pub const GET_WORKSPACE_THUMBNAIL_STORAGE: &'static str =
    include_str!("sql/get_workspace_thumbnail_storage.sql");
pub const GET_WORKSPACE_SOURCES_STORAGE: &'static str =
    include_str!("sql/get_workspace_sources_storage.sql");
pub const REMOVE_WORKSPACE_MEMBER: &'static str = include_str!("sql/remove_workspace_member.sql");
pub const IS_USER_IN_WORKSPACE: &'static str = include_str!("sql/is_user_in_workspace.sql");
pub const ADD_GROUP_MEMBER: &'static str = include_str!("sql/add_group_member.sql");
pub const REMOVE_GROUP_MEMBER: &'static str = include_str!("sql/remove_group_member.sql");
pub const CREATE_GROUP: &'static str = include_str!("sql/create_group.sql");
pub const DELETE_GROUP: &'static str = include_str!("sql/delete_group.sql");
pub const LIST_GROUPS: &'static str = include_str!("sql/list_groups.sql");
pub const COUNT_GROUPS: &'static str = include_str!("sql/count_groups.sql");
pub const GET_GROUP: &'static str = include_str!("sql/get_group.sql");
pub const LIST_GROUP_MEMBERS: &'static str = include_str!("sql/list_group_members.sql");
pub const COUNT_GROUP_MEMBERS: &'static str = include_str!("sql/count_group_members.sql");
pub const IS_USER_IN_GROUP: &'static str = include_str!("sql/is_user_in_group.sql");
pub const GET_GROUP_BY_NAME: &'static str = include_str!("sql/get_group_by_name.sql");
pub const GET_WORKSPACE_MEMBER: &'static str = include_str!("sql/get_workspace_member.sql");
pub const GET_GROUP_MEMBER: &'static str = include_str!("sql/get_group_member.sql");
pub const LOOKUP_GROUP: &'static str = include_str!("sql/lookup_group.sql");
pub const LOOKUP_WORKSPACE: &'static str = include_str!("sql/lookup_workspace.sql");
pub const LIST_USER_GROUPS: &'static str = include_str!("sql/list_user_groups.sql");
pub const LIST_USER_WORKSPACES: &'static str = include_str!("sql/list_user_workspaces.sql");
pub const LIST_USER_WORKSPACE_IDS: &'static str = include_str!("sql/list_user_workspace_ids.sql");
pub const CREATE_AGENT: &'static str = include_str!("sql/create_agent.sql");
pub const GET_AGENT: &'static str = include_str!("sql/get_agent.sql");
pub const DELETE_AGENT: &'static str = include_str!("sql/delete_agent.sql");
pub const LIST_AGENTS: &'static str = include_str!("sql/list_agents.sql");
pub const COUNT_AGENTS: &'static str = include_str!("sql/count_agents.sql");
pub const LOOKUP_AGENT: &'static str = include_str!("sql/lookup_agent.sql");
pub const COUNT_WORKSPACES: &'static str = include_str!("sql/count_workspaces.sql");
