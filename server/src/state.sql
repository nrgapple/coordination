-- Everything the page and the board tool show, as one JSON document. Times are Unix seconds.
with shown as (
  select a.* from agents a
  where a.state = 'working' or a.changed > now() - interval '24 hours' or a.flag = 'blocked'
     or (a.leads is not null and a.changed > now() - interval '7 days')
     or a.id in (select parent from agents where state = 'working' or changed > now() - interval '24 hours')
  order by a.state = 'working' or a.flag is not distinct from 'blocked' desc, a.changed desc limit 400
)
select jsonb_build_object(
  'now', extract(epoch from now())::bigint,
  'machines', coalesce((select jsonb_agg(jsonb_build_object('id', id, 'name', name, 'kind', kind, 'env', env,
      'seen', extract(epoch from seen)::bigint, 'load', load, 'jobs', jobs, 'jobs_for', jobs_for,
      'clashes', (select coalesce(jsonb_agg(c || jsonb_build_object('told', (select coalesce(jsonb_agg(agent order by agent), '[]') from heard join agents a on a.n = one join agents b on b.n = two and one < two
                                                                             where c -> 'who' ? a.id and c -> 'who' ? b.id))), '[]') from jsonb_array_elements(clashes) c)) order by sort, id) from machines), '[]'),
  'projects', coalesce((select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('key', key, 'name', name, 'icon', icon, 'repo', repo)) order by lower(name))
      from projects where key in (select project from shown union select project from releases)), '[]'),
  'agents', coalesce((select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('n', n, 'id', id, 'project', project, 'machine', machine, 'parent', parent,
      'title', title, 'native', native, 'model', model, 'state', state, 'flag', flag, 'leads', leads, 'now', now, 'short', short, 'detail', detail, 'uses', uses, 'waits', waits,
      'issues', to_jsonb(issues), 'began', extract(epoch from began)::bigint, 'started', extract(epoch from started)::bigint,
      'changed', extract(epoch from changed)::bigint, 'said', extract(epoch from said)::bigint,
      'closed', extract(epoch from closed)::bigint, 'how', how,
      'steps', steps, 'memory', round(memory::numeric, 2), 'opener', opener, 'did', did, 'icon', icon)) order by n) from shown s), '[]'),
  -- The same branch on two computers is one: the one somebody works on, or the longer one.
  'branches', coalesce((select jsonb_agg(b order by b -> 'last' desc) from (
      select distinct on (p.key, b ->> 'name') jsonb_strip_nulls(b - 'who' || jsonb_build_object('project', p.key, 'agent', a.n,
          'closed', (select nullif(not value::jsonb @> (b -> 'issues' -> 0), false) from meta where key = 'open:' || p.key and jsonb_array_length(b -> 'issues') > 0),
          'title', (select left(value::jsonb ->> (b -> 'issues' ->> 0), 200) from meta where key = 'titles:' || p.key))) as b
      from machines m cross join lateral jsonb_each(m.branches) p cross join lateral jsonb_array_elements(p.value) b left join agents a on a.id = b ->> 'who'
      order by p.key, b ->> 'name', a.n is null, (b ->> 'ahead')::int desc) x), '[]'),
  'nudges', coalesce((select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('id', id, 'project', project, 'general', nullif(general, false), 'about', about, 'older', older, 'made', extract(epoch from made)::bigint, 'agent', agent,
      'heard', extract(epoch from heard)::bigint, 'answer', answer, 'answered', extract(epoch from answered)::bigint)) order by id) from nudges where gone is null and made > now() - interval '3 days'), '[]'),
  'shares', coalesce((select jsonb_agg(jsonb_build_object('project', project, 'until', extract(epoch from expires)::bigint) order by expires) from passes where kind = 'share' and expires > now()), '[]'),
  'releases', coalesce((select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('project', project, 'version', version, 'phase', phase, 'fixed', nullif(fixed, false),
      'since', extract(epoch from since)::bigint, 'note', note, 'sha', left(sha, 10), 'live_at', extract(epoch from live_at)::bigint, 'checks', checks, 'tested', tested, 'passed', passed,
      'items', coalesce((select jsonb_agg(jsonb_strip_nulls(jsonb_build_object('issue', issue, 'title', title, 'state', state, 'agent', agent, 'found', nullif(found, false),
                             'missed', case when r.phase <> 'live' then missed(i.project, issue, title, i.release) end)) order by id)
                         from items i where i.project = r.project and i.release = r.version), '[]'))) order by project, version desc)
      from (select *, row_number() over (partition by project order by version desc) as place from releases) r,
        lateral (select extract(epoch from min(at) filter (where now ->> 'phase' = 'testing'))::bigint as tested,
                        extract(epoch from coalesce(max(at) filter (where now ->> 'phase' = 'passed'), max(at) filter (where now ->> 'phase' = 'deploying')))::bigint as passed
                 from log where kind = 'release' and log.project = r.project and thing = 'v' || version) t
      where place <= 60), '[]')
)
