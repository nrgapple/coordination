-- Runs at every start. Add columns with "add column if not exists", never edit a table that is live.
create table if not exists machines (
  id    text primary key,          -- what agents call it, such as mini
  name  text not null,
  kind  text not null default 'laptop',   -- its picture: mini, laptop, tower
  sort  int  not null default 0,
  key   bytea unique,              -- sha256 of its API key
  env   text,                      -- its T3 environment, for links
  seen  timestamptz,
  load  real,
  jobs  jsonb not null default '[]'
);

create table if not exists projects (
  key     text primary key,        -- the name of its repository, else of its T3 project
  name    text not null,
  icon    text,                    -- an emoji, if T3 has one for it
  repo    text,                    -- owner/name on GitHub, for links to issues
  machine text references machines -- who told the name. Others do not change it
);

create table if not exists agents (
  n       int generated always as identity primary key,   -- the A12 people read off the screen
  id      text unique not null,                           -- T3 thread id
  project text references projects,
  machine text references machines,
  parent  text,                                           -- thread id of whoever sent it
  title   text not null default '',
  native  boolean not null default false,                 -- started inside its parent's own process
  model   text not null default '',
  state   text not null default 'idle',                   -- seen from outside: working, idle, failed, stopped
  began   timestamptz,                                    -- the current or last turn
  started timestamptz not null default now(),
  changed timestamptz not null default now(),
  now     text,                                           -- what it says of itself
  detail  text,
  flag    text,                                           -- blocked or done, until it says something new
  leads   text,                                           -- what it is in charge of. `now` in store.rs keeps it to one agent for each thing in a project
  uses    text references machines,                       -- where its work runs, when that is elsewhere
  issues  int[] not null default '{}',
  said    timestamptz,
  closed  timestamptz,                                    -- when it was archived or deleted in T3
  how     text                                            -- which of the two
);
alter table agents add column if not exists short text;       -- "now" in a few words, for the small cards
alter table agents add column if not exists waits int;        -- the agent it waits for, until it says something new
alter table agents drop column if exists told;
alter table machines add column if not exists clashes jsonb not null default '[]';   -- who there changes the same files: {who: two threads, files, sure: those git cannot combine}
alter table agents add column if not exists steps jsonb;      -- {to, of}: how many steps it took in every ten minutes, up to the slot "to" (Unix time / 600)
alter table agents add column if not exists memory real;      -- how full its context is, from 0 to 1 where it sums it up
alter table agents add column if not exists opener text;      -- thread id of the chat that opened this one, when it has no parent
create index if not exists agents_changed on agents (changed desc);
create index if not exists agents_parent on agents (parent);

create table if not exists releases (
  project  text not null references projects,
  version  int not null,
  phase    text not null default 'planned',   -- planned, combining, testing, failed, passed, deploying, live
  since    timestamptz not null default now(),
  note     text,
  sha      text,
  live_at  timestamptz,
  checks   int,                               -- ms the release checks took
  primary key (project, version)
);
create table if not exists items (
  id      bigint generated always as identity primary key,
  project text not null,
  release int not null,
  issue   int,
  title   text not null,
  state   text not null default 'planned',    -- planned, working, ready, merged, live
  agent   int references agents on delete set null,
  added   timestamptz not null default now(),
  foreign key (project, release) references releases on delete cascade
);
create unique index if not exists items_issue on items (project, release, issue) where issue is not null;
create unique index if not exists items_title on items (project, release, title) where issue is null;
-- "candidate:PROJECT" is what the watcher last said of the next release, "titles:PROJECT" are GitHub's titles of its issues, "open:PROJECT" those that are open.
create table if not exists meta (key text primary key, value text not null);
-- Browser sessions, the one-time codes that start them, and links that show one project to somebody else. Only hashes are stored.
create table if not exists passes (hash bytea primary key, kind text not null, expires timestamptz not null);
alter table passes add column if not exists project text;
-- What git says an agent works on: issues its own commits name, those not in main yet and all of the last two days.
alter table agents add column if not exists hands int[] not null default '{}';
alter table agents add column if not exists made int[] not null default '{}';
-- What it did lately: {files: {name: tenths}, acts: {build, check, read, look, web, send}}, for kinds.rs.
alter table agents add column if not exists did jsonb;
-- The icon it picked for itself, what it calls itself, and when it was last asked, see kinds.rs.
alter table agents add column if not exists icon jsonb;
-- Nobody planned it for this release. An agent works on it, so it may come in this one or in a later one.
alter table items add column if not exists found boolean not null default false;
-- Its checks have begun, so it is what it is: what is not in it waits for the one after. Such a thing is marked as moved, and goes back if git has it in after all.
alter table releases add column if not exists fixed boolean not null default false;
alter table items add column if not exists moved boolean not null default false;
-- The project a computer's job queue works for. Whoever was given a link to another one does not see the jobs.
alter table machines add column if not exists jobs_for text;
-- Work that git there has on branches and that is neither in main nor in the next release: {project: [{name, ahead, behind, since, last, issues, loose, who}]}.
alter table machines add column if not exists branches jsonb not null default '{}';

-- Who has been told that two agents (one < two) change the same files: the two themselves, and whoever puts their work together.
create table if not exists heard (agent int not null references agents on delete cascade, one int not null, two int not null, at timestamptz not null default now(), primary key (agent, one, two));
-- The owner asks whoever is in charge of the releases about work that is not done, see nudge.rs.
create table if not exists nudges (
  id       bigint generated always as identity primary key,
  project  text not null references projects,
  about    jsonb not null,                              -- the branches: [{name, issue, title, ahead}]
  older    int not null default 0,                      -- how many more there are that were left long ago
  made     timestamptz not null default now(),
  agent    int references agents on delete set null,    -- who has heard it
  heard    timestamptz,
  answer   text,
  answered timestamptz,
  gone     timestamptz                                  -- when the owner put it away
);
alter table nudges add column if not exists general boolean not null default false;    -- about everything that is not released yet, not only the pieces that were picked
alter table nudges drop column if exists picked;

-- Everything that ever changed on the board, by itself through the triggers below. Nothing is taken out of it:
-- what is removed from the board stays here with what it was, when, and by whom.
create table if not exists log (
  id      bigint generated always as identity primary key,
  at      timestamptz not null default now(),               -- when it happened, as far as that is known
  noted   timestamptz not null default clock_timestamp(),   -- when it was written down
  who     text,                                             -- an agent (A12), a computer or the owner
  project text,
  kind    text not null,                                    -- agent, release, item, project, computer, door
  thing   text not null,                                    -- A12, v154, ...
  name    text,                                             -- what it was called then
  was     jsonb,                                            -- only what changed. Nothing: it is new
  now     jsonb                                             -- nothing: it was removed
);
create index if not exists log_thing on log (thing, id desc);
create index if not exists log_project on log (project, id desc);
create index if not exists log_items on log (project, split_part(name, ' ', 1), id) where kind = 'item';

-- Which releases a piece of work stood in and did not go live with, since a part of it last did. Moved on by itself after one was
-- live, or by whoever plans them. "upto" is where it stands now.
create or replace function missed(project text, issue int, title text, upto int) returns int[] language sql stable as $$
  with mine as (select id, who, was, now from log l where l.kind = 'item' and l.project = $1
                  and split_part(l.name, ' ', 1) = coalesce('#' || $2, split_part($3, ' ', 1)) and ($2 is not null or l.name = $3))
  select array_agg(distinct v order by v) from (select (was ->> 'release')::int as v from mine
    where id > coalesce((select max(id) from mine where now ->> 'state' = 'live'), 0) and (was ? 'release' and now ? 'release' or now is null and who like 'A%')) m
  where v < $4
$$;

-- noted(KIND, {columns that say nothing or change all the time})
create or replace function noted() returns trigger language plpgsql as $$
declare
  before jsonb := case when tg_op <> 'INSERT' then to_jsonb(old) end;
  after  jsonb := case when tg_op <> 'DELETE' then to_jsonb(new) end;
  r      jsonb := coalesce(after, before);
  kind   text  := tg_argv[0];
  quiet  text[] := tg_argv[1]::text[];
  moment text;
begin
  if tg_op = 'UPDATE' then
    select jsonb_object_agg(key, old_value), jsonb_object_agg(key, value) into before, after
      from (select key, value, to_jsonb(old) -> key as old_value from jsonb_each(to_jsonb(new))) c
      where value is distinct from old_value and key <> all(quiet);
    if after is null then return null; end if;
  else
    before := jsonb_strip_nulls(before - quiet);
    after := jsonb_strip_nulls(after - quiet);
  end if;
  moment := case when kind = 'agent' and after ->> 'closed' is not null then r ->> 'closed'
               when kind = 'agent' and tg_op = 'INSERT' then r ->> 'started'
               when kind = 'agent' and after ? 'state' then case when r ->> 'state' = 'working' then r ->> 'began' else r ->> 'changed' end
               when kind = 'release' and after ? 'phase' then r ->> 'since' end;
  insert into log (at, who, project, kind, thing, name, was, now) values (
    coalesce(moment::timestamptz, now()), nullif(current_setting('board.who', true), ''), case when kind = 'project' then r ->> 'key' else r ->> 'project' end, kind,
    case kind when 'agent' then 'A' || (r ->> 'n') when 'release' then 'v' || (r ->> 'version') when 'item' then 'v' || (r ->> 'release')
              when 'project' then r ->> 'key' else r ->> 'id' end,
    case kind when 'item' then concat('#' || (r ->> 'issue') || ' ', r ->> 'title') when 'agent' then r ->> 'title' else r ->> 'name' end,
    before, after);
  return null;
end $$;
create or replace trigger noted after insert or update or delete on agents for each row execute function noted('agent', '{changed,said,native,short,steps,memory,opener,hands,made,did,icon}');
create or replace trigger noted after insert or update or delete on releases for each row execute function noted('release', '{since,live_at,fixed}');
create or replace trigger noted after insert or update or delete on items for each row execute function noted('item', '{id,added,found,moved}');
create or replace trigger noted after insert or update or delete on projects for each row execute function noted('project', '{machine}');
create or replace trigger noted after insert or update or delete on machines for each row execute function noted('computer', '{key,seen,load,jobs,clashes,branches}');

create or replace function kept() returns trigger language plpgsql as $$ begin raise exception 'The log is only added to'; end $$;
create or replace trigger kept before update or delete or truncate on log for each statement execute function kept();
