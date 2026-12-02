-- One row per pushed artifact. The filesystem is the authority on file contents;
-- this table is the authority on who owns what and who may see it.

create table artifacts (
    owner_sub  text not null,
    owner_name text not null,
    name       text not null,
    visibility text not null check (visibility in ('public', 'private')),
    retracted  integer not null default 0,
    created_at text not null,
    updated_at text not null,
    primary key (owner_sub, name)
);

-- Serving resolves by owner name, so one (owner_name, name) pair must name at
-- most one artifact, or /a/{owner}/{name} would have to choose between subjects.
-- An owner who changes their login name keeps their old artifacts' URLs: the
-- name is written down per push, not resolved per request.
create unique index artifacts_owner_name_name on artifacts (owner_name, name);
