#!/usr/bin/env python3
"""Runs the server against an empty test database and goes through everything agents and the page do.

  tests/api.py BINARY "host=/var/run/postgresql user=ops dbname=coordination_test"

The database is emptied first, so its name has to end in _test. deploy/release runs this on the droplet.
"""
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.request

binary, database = sys.argv[1:]
if not database.split('dbname=')[1].split()[0].endswith('_test'):
    raise SystemExit('Not a test database')
PUBLIC, GATE = '127.0.0.1:18799', '127.0.0.1:18800'
env = dict(os.environ, DATABASE=database, PUBLIC=PUBLIC, GATE=GATE, OWNER='owner@example.test', SITE='http://' + PUBLIC, GATE_URL='http://' + GATE + '/coordination/enter')
subprocess.run(['psql', '-q', database, '-c', 'drop schema public cascade; create schema public'], check=True, stderr=subprocess.DEVNULL)
keys = {m[0]: subprocess.check_output([binary, 'key', *m], env=env, text=True).strip() for m in (('mini', 'Mac mini', 'mini'), ('air',), ('pc', 'Workstation', 'tower'))}


class Stay(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *a):
        return None


opener = urllib.request.build_opener(Stay)


def http(path, body=None, base=PUBLIC, method=None, **headers):
    data = None if body is None else body if isinstance(body, bytes) else json.dumps(body).encode()
    r = urllib.request.Request(f'http://{base}{path}', data, {k.replace('_', '-'): v for k, v in headers.items()}, method=method)
    try:
        r = opener.open(r, timeout=10)
    except urllib.error.HTTPError as e:
        r = e
    text = r.read().decode()
    return r.status, r.headers, json.loads(text) if 'json' in (r.headers['Content-Type'] or '') else text


def rpc(method, params=None, machine='mini', agent='', project='orchard', **headers):
    status, _, out = http('/mcp', dict(jsonrpc='2.0', id=1, method=method, params=params or {}),
                          Authorization='Bearer ' + keys[machine], X_Agent=agent, X_Project=project, **headers)
    return status, out


def tool(name, machine='mini', agent='boss', here='orchard', **arguments):
    status, out = rpc('tools/call', dict(name=name, arguments=arguments), machine, agent, here)
    assert status == 200, out
    return out['result']['content'][0]['text'], out['result']['isError']


def watch(machine='mini', release=None, titles=None, open=None, **seen):
    if release:
        seen['releases'] = dict(orchard=dict(release, **(dict(titles=titles) if titles else {}), **(dict(open=open) if open else {})))
    for t in seen.get('threads', []):
        t.setdefault('project', 'orchard')
    assert http('/api/watch', seen, Authorization='Bearer ' + keys[machine])[0] == 204


def is_(a, b):
    assert a == b, f'\n  got      {a!r}\n  expected {b!r}'


server = subprocess.Popen([binary], env=env)
try:
    for _ in range(50):
        try:
            if http('/healthz')[0] == 200:
                break
        except OSError:
            time.sleep(.1)

    # Nobody gets in without a session or a key.
    is_(http('/api/state')[0], 401)
    is_(http('/')[1]['Location'], env['GATE_URL'])
    # Only whoever draws the preview of a link gets a title and a picture instead.
    drawn = http('/', User_Agent='Mozilla/5.0 (Macintosh) facebookexternalhit/1.1 Facebot Twitterbot/1.0')
    assert drawn[0] == 200 and 'og:title" content="Coordination"' in drawn[2] and f'{env["SITE"]}/preview.png' in drawn[2] and 'app.js' not in drawn[2], drawn
    is_([urllib.request.urlopen('http://' + PUBLIC + p).headers['Content-Type'] for p in ('/preview.png', '/icon.png')], ['image/png', 'image/png'])
    is_(http('/api/state', Cookie='__Host-coordination=nonsense')[0], 401)
    is_(http('/api/watch', {})[0], 401)
    is_(http('/mcp', {}, Authorization='Bearer coord_wrong')[0], 401)
    is_(http('/mcp', {}, Authorization='Bearer ' + keys['mini'], Origin='https://evil.example')[0], 403)
    is_(http('/mcp', Authorization='Bearer ' + keys['mini'])[0], 405)
    # The gate exists only on its own port, and only for the owner.
    is_(http('/coordination/enter', X_Forwarded_Email='owner@example.test')[0], 404)
    is_(http('/coordination/enter', base=GATE)[0], 403)
    is_(http('/coordination/enter', base=GATE, X_Forwarded_Email='other@example.test')[0], 403)
    code = http('/coordination/enter', base=GATE, X_Forwarded_Email='owner@example.test')[1]['Location'].split(PUBLIC)[1]
    session = http(code)[1]['Set-Cookie']
    assert all(w in session for w in ('__Host-', 'HttpOnly', 'Secure', 'SameSite=Lax')), session
    is_(http(code)[1]['Location'], env['GATE_URL'])  # once only
    cookie = session.split(';')[0]
    is_(http('/', Cookie=cookie)[0], 200)

    def state():
        return http('/api/state', Cookie=cookie)[2]

    # MCP: the older handshake, the newer way without one, and what is wrong.
    is_(rpc('initialize', dict(protocolVersion='2025-06-18'))[1]['result']['protocolVersion'], '2025-06-18')
    is_(rpc('initialize', dict(protocolVersion='2024-01-01'))[1]['result']['protocolVersion'], '2025-11-25')
    is_(http('/mcp', dict(jsonrpc='2.0', method='notifications/initialized'), Authorization='Bearer ' + keys['mini'])[0], 202)
    meta = {'_meta': {'io.modelcontextprotocol/protocolVersion': '2026-07-28', 'io.modelcontextprotocol/clientCapabilities': {}}}
    for method in ('server/discover', 'tools/list'):
        kept = rpc(method, meta)[1]['result']
        is_([kept['resultType'], kept['cacheScope'], kept['ttlMs'] > 0], ['complete', 'private', True])
    names = [t['name'] for t in rpc('tools/list', meta, MCP_Protocol_Version='2026-07-28')[1]['result']['tools']]
    is_(names, ['now', 'release', 'board'])
    is_(rpc('tools/list', meta, MCP_Protocol_Version='2025-11-25')[1]['error']['code'], -32020)
    is_(rpc('tools/list', {'_meta': {'io.modelcontextprotocol/protocolVersion': '2030-01-01'}})[1]['error']['code'], -32022)
    is_(rpc('nonsense', meta)[0], 404)
    is_(rpc('nonsense')[1]['error']['code'], -32601)
    listed = rpc('tools/list')[1]
    is_(listed['result']['tools'][0]['inputSchema']['properties']['on']['enum'], ['mini', 'air', 'pc'])
    assert len(json.dumps(listed)) < 3700, f'The tools take too much of everybody\'s context: {len(json.dumps(listed))}'
    assert env['SITE'] in rpc('initialize')[1]['result']['instructions']

    # Agents.
    is_(tool('now', agent='', text='Hello'), ('Pass me = your T3 thread id. In a shell: echo $T3CODE_THREAD_ID', True))
    is_(tool('now', text=' '), ('text is missing.', True))
    is_(tool('now', text='Combining v11', coordinator='releases'), ('ok, you are A1', False))
    t = time.time()
    watch(env='e1', load=.5, jobs=['build'], threads=[
        dict(id='boss', title='Improve it', state='working', began=t-60, started=t-600, changed=t, model='m'),
        dict(id='kid', title='Ball parks', parent='boss', state='working', began=t-60, started=t-60, changed=t)])
    watch('pc', env='e2', threads=[dict(id='rig', title='Rig', parent='boss', state='working', began=t-60, started=t-60, changed=t)])
    is_(tool('now', agent='kid', text='Tracing   light\nin the park', state='blocked', issues=[86], on='air', detail='Two lamps left')[1], False)
    tool('now', agent='boss', text='Combining v11', short='Combining   v11 and a few words too many for a small card')
    tool('now', agent='boss', text='Combining v11')
    s = state()
    assert next(a for a in s['agents'] if a['id'] == 'boss')['short'].startswith('Combining v11 and')     # the same line again keeps it
    kid = next(a for a in s['agents'] if a['id'] == 'kid')
    is_([kid[k] for k in ('machine', 'uses', 'now', 'flag', 'issues', 'detail', 'title', 'parent')],
        ['mini', 'air', 'Tracing light in the park', 'blocked', [86], 'Two lamps left', 'Ball parks', 'boss'])
    is_([(m['id'], m['name'], m['kind']) for m in s['machines']], [('mini', 'Mac mini', 'mini'), ('air', 'air', 'laptop'), ('pc', 'Workstation', 'tower')])

    # Several may be in charge, each of something else. Whoever takes one thing over takes it from the one before.
    def leads():
        return {a['id']: a['leads'] for a in state()['agents'] if a.get('leads')}

    tool('now', agent='kid', text='Tracing', coordinator='Ball parks')
    is_(leads(), dict(boss='releases', kid='Ball parks'))
    tool('now', agent='kid', text='Tracing', coordinator='Releases')
    is_(leads(), dict(kid='Releases'))
    tool('now', agent='boss', text='Combining v11', coordinator=True)     # as older notes say it
    is_(leads(), dict(boss='releases'))
    tool('now', agent='kid', text='Tracing', coordinator='parks')
    tool('now', agent='kid', text='Tracing light in the park', state='blocked', issues=[86], coordinator='')
    is_(leads(), dict(boss='releases'))
    # A new turn after "blocked" means the owner has answered. Somebody who is no longer seen has stopped.
    watch(threads=[dict(id='kid', title='Ball parks', parent='boss', state='working', began=time.time()+1, changed=t)])
    s = {a['id']: a for a in state()['agents']}
    is_(s['kid'].get('flag'), None)
    is_([s['boss']['state'], s['rig']['state']], ['idle', 'working'])
    # Being seen again and again uses up no numbers.
    for _ in range(5):
        watch('pc', env='e2', threads=[dict(id='rig', title='Rig', state='idle', changed=t)])
    watch('pc', env='e2', threads=[dict(id='new', title='New', state='idle', changed=t)])
    is_(sorted(a['n'] for a in state()['agents']), [1, 2, 3, 4])

    def log(project='', thing=''):
        return http(f'/api/log?project={project}&thing={thing}', Cookie=cookie)[2]

    # Everything is written down, with who did it and when. The same words twice are one entry.
    is_(http('/api/log')[0], 401)
    tool('now', agent='kid', text='Tracing light in the park')
    tool('now', agent='kid', text='All lamps in', state='done')
    told = log(thing='A' + str(kid['n']))
    is_(told[0]['text'], 'Is done. “All lamps in”')
    tool('now', agent='kid', text='All lamps in', state='done')
    is_(len(log(thing='A' + str(kid['n']))), len(told))
    is_(sum('n charge of' in e['text'] for e in told), 5)
    is_([told[0]['who'], told[-1]['who'], told[-1]['text']], ['A' + str(kid['n']), 'mini', 'Started'])
    assert abs(told[-1]['at'] - (t - 60)) < 2, told[-1]     # T3's time, not the time of the report
    # What is archived or deleted in T3 is marked so, keeps its name, and stays in the log.
    watch('pc', env='e2', threads=[dict(id='new', state='idle', changed=t, closed=t, how='deleted')])
    new = next(a for a in state()['agents'] if a['id'] == 'new')
    is_([new['title'], new['how'], new['closed']], ['New', 'deleted', round(t)])
    is_(log(thing='A4')[0]['text'], 'Deleted in T3')
    watch('pc', threads=[dict(id='never seen', state='idle', changed=t, closed=t, how='deleted')])
    is_(len(state()['agents']), 4)
    # How busy somebody is and how full their memory goes to the page, and into the log it does not.
    for n in (3, 4):
        watch('air', threads=[dict(id='runner', title='Runner', state='working', began=t-60, started=t-60, changed=t, steps=dict(to=7, of=[0, n, 'x', -1]), memory=n/2 - 1.18, opener='boss')])
    runner = next(a for a in state()['agents'] if a['id'] == 'runner')
    is_([runner.get(k) for k in ('steps', 'memory', 'opener')], [dict(to=7, of=[0, 4, 0, 0]), .82, 'boss'])
    is_(len(http('/api/log?thing=A' + str(runner['n']), Cookie=cookie)[2]), 1)
    watch('air', threads=[dict(id='runner', title='Runner', state='idle', changed=t - 90000)])
    is_([a['id'] for a in state()['agents'] if a['id'] == 'runner'], [])

    # Releases: planned by hand, then followed by what git and the checks say.
    v10 = dict(version=10, sha='a'*40, at=t-5000, checks=300000, publish=10000, items=[dict(issue=1, title='One')])
    watch(release=dict(live=[v10], candidate=None, ready=[]))
    is_(tool('release', agent='kid', add=[dict(issue=2, title='Two'), dict(issue=3, title='Three', state='ready'), dict(title='Loose end')])[1], False)
    is_(tool('release', version=12, add=[dict(issue=9, title='Nine')])[1], False)
    is_(tool('release', version=10, add=[dict(issue=4)]), ('v10 is already live. The next release is v11.', True))
    is_(tool('release', version=99)[1], True)
    is_(tool('release', add=[dict(issue=5, by='A77')]), ('There is no A77.', True))
    is_(tool('release', phase='live')[1], True)

    def release(v):
        return next(r for r in state()['releases'] if r['project'] == 'orchard' and r['version'] == v)

    def names(v):
        return {i.get('issue', i['title']): i['state'] for i in release(v)['items']}

    is_(names(11), {2: 'planned', 3: 'ready', 'Loose end': 'planned'})
    is_(release(11)['items'][0]['agent'], kid['n'])
    tool('release', version=11, add=[dict(issue=9, title='Nine')])  # moves from v12
    is_([names(12), names(11)[9]], [{}, 'planned'])
    testing = dict(sha='b'*40, phase='testing', at=t-100, items=[dict(issue=2, title='Two, as on GitHub'), dict(issue=6, title='Six')])
    watch(release=dict(live=[v10], candidate=testing, ready=[]))
    # Once its checks run it is what it is. What is not in it waits for the next one, and so does whatever comes now.
    waiting = {3: 'planned', 'Loose end': 'planned', 9: 'planned'}
    is_([release(11)['phase'], release(11)['fixed'], names(11), names(12), 'fixed' in release(12)], ['testing', True, {2: 'merged', 6: 'merged'}, waiting, False])
    said = tool('release', version=11, add=[dict(issue=7, title='Seven'), dict(issue=6)])[0].splitlines()
    is_([said[0].split(': ')[1], said[1], names(11), names(12)], ['#2, #6', 'The checks of v11 have begun, so what is not in it waits for v12.', {2: 'merged', 6: 'merged'}, {**waiting, 7: 'planned'}])
    busy = dict(threads=[dict(id='kid', title='Ball parks', parent='boss', state='working', began=time.time() + 1, changed=time.time())], work=[dict(who='kid', hands=[2, 5], made=[])])
    eight = dict(issue=8, title='Eight')
    watch(release=dict(live=[v10], candidate=testing, ready=[eight, dict(issue=7, title='Seven')]), **busy)
    is_([names(11), names(12)], [{2: 'merged', 6: 'merged'}, {**waiting, 7: 'ready', 8: 'ready', 5: 'working', 86: 'working'}])
    # Put together anew it has two more of them. The others go on waiting, but for what is put into it before the checks run again.
    more = dict(testing, sha='c'*40, phase='combining', items=[*testing['items'], eight, dict(issue=5, title='Five')])
    watch(release=dict(live=[v10], candidate=more, ready=[]), **busy)
    is_([names(11), names(12)], [{n: 'merged' for n in (2, 6, 8, 5)}, {**waiting, 7: 'ready', 86: 'working'}])
    is_([tool('release', version=11, add=[dict(issue=7)])[1], names(11)[7], 7 in names(12)], [False, 'planned', False])
    tool('now', agent='kid', text='Both are in', state='done')
    watch(release=dict(live=[v10], candidate=testing, ready=[]), work=[])
    is_([names(11), names(12)], [{2: 'merged', 6: 'merged'}, {**waiting, 7: 'planned', 8: 'planned', 5: 'planned'}])
    tool('release', version=11, drop=[7, 8, 5])
    is_(names(12), waiting)
    # The coordinator's word holds until something really changes.
    tool('release', phase='combining', note='Waiting for the park')
    watch(release=dict(live=[v10], candidate=testing, ready=[]))
    is_([release(11)['phase'], release(11)['note']], ['combining', 'Waiting for the park'])
    watch(release=dict(live=[v10], candidate=dict(testing, phase='passed'), ready=[]))
    is_(release(11)['phase'], 'passed')
    v11 = dict(version=11, sha='b'*40, at=t, checks=310000, publish=9000, items=testing['items'])
    for _ in range(2):  # twice changes nothing
        watch(release=dict(live=[v10, v11], candidate=None, ready=[]))
    is_([release(11)['phase'], names(11)], ['live', {2: 'live', 6: 'live'}])
    is_(names(12), waiting)
    # Which releases went out without it: the one it stood in, not the later one it was taken out of before.
    missed = lambda v: {i.get('issue', i['title']): i.get('missed') for i in release(v)['items']}
    is_([missed(12), missed(11)], [{3: [11], 'Loose end': [11], 9: [11]}, {2: None, 6: None}])
    steps = [e['text'].split('. ')[0] for e in log('orchard', 'v11') if e['kind'] == 'release'][::-1]
    is_(steps, ['Planned', 'In testing', 'Being combined', 'In testing', 'Note: Waiting for the park', 'Being combined', 'Checks passed', 'Deploying', 'Live'])
    told = [e['text'] for e in log('orchard', 'v11')]
    assert 'Loose end moved from v11 to v12' in told and 'Added: #2 Two (planned)' in told, told
    is_(names(10), {1: 'live'})
    # GitHub's titles reach what is planned before and after they were told.
    tool('release', add=[dict(issue=40)])
    watch(titles={'40': 'Forty', '41': 'Forty-one', '3': 'Three'}, release=dict(live=[]))
    tool('release', add=[dict(issue=41)])
    is_({i.get('issue'): i['title'] for i in release(12)['items'] if i.get('issue') in (3, 40, 41)}, {3: 'Three', 40: 'Forty', 41: 'Forty-one'})
    tool('release', drop=[40, 41])
    is_(sorted((e['text'], e['who']) for e in log('orchard', 'v12')[:2]), [('Taken out: #40 Forty', 'A1'), ('Taken out: #41 Forty-one', 'A1')])
    # Old releases told later, with a gap, leave nothing planned behind them.
    watch(release=dict(live=[dict(v10, version=n, items=[]) for n in (5, 8)]))
    is_([(r['version'], r['phase']) for r in state()['releases']], [(12, 'planned'), (11, 'live'), (10, 'live'), (8, 'live'), (5, 'live')])
    is_(len(names(12)), 3)

    # What somebody works on stands in the next release by itself: from commits, linked issues and what they say.
    def work():
        return {i['issue']: (i['state'], i.get('agent'), i.get('found')) for i in release(12)['items'] if i.get('issue')}

    def look(candidate=None, hands=(9, 70), **more):
        watch(threads=[dict(id='kid', title='Ball parks', parent='boss', state='working', began=time.time() + 1, changed=time.time())],
              work=[dict(who='kid', hands=hands, made=[9, 70, 6])], release=dict(live=[], candidate=candidate, ready=[]), **more)

    n = kid['n']
    is_(tool('now', text='Combining v12, then #72')[1], False)     # whoever puts it together names everybody's
    look(titles={'70': 'Seventy'}, open=[3, 9, 70, 71, 72, 86])
    is_(work(), {3: ('planned', n, None), 9: ('working', n, None), 70: ('working', n, True), 86: ('working', n, True)})
    is_({i['title'] for i in release(12)['items'] if i.get('found')}, {'Seventy', 'Issue 86'})
    is_(log('orchard', 'v12')[1]['text'], f'A{n} works on #70 Seventy')
    before = len(log('orchard', 'v12'))
    look()     # the same again says nothing new
    is_(len(log('orchard', 'v12')), before)
    tool('now', agent='kid', text='Lamps (#71), and #5000 is not open')
    look(dict(items=[dict(issue=70, title='Seventy'), dict(issue=6, title='Six')]))
    is_(work(), {3: ('planned', n, None), 9: ('working', n, None), 70: ('merged', n, None), 86: ('working', n, True), 71: ('working', n, True), 6: ('merged', n, None)})
    assert '#71 (working)' in tool('board')[0], tool('board')
    tool('now', agent='kid', text='All lamps in', state='done')
    watch(work=[], release=dict(live=[], candidate=None, ready=[]))
    is_(work(), {3: ('planned', n, None), 9: ('working', n, None), 70: ('planned', n, None), 6: ('planned', n, None)})
    assert 'Nobody works on it any more: #71 Issue 71' in [e['text'] for e in log('orchard', 'v12')]
    # What was planned stays when nobody is at work on it, and what was planned for a later release is not in the next one as well.
    look()
    is_([work()[86][2], tool('release', add=[dict(issue=86)])[1], tool('release', version=13, add=[dict(issue=70)])[1]], [True, False, False])
    look()
    is_([work()[86], 70 in work(), release(13)['items']], [('working', n, None), False, [dict(issue=70, title='Seventy', state='working', agent=n, missed=[12])]])
    tool('now', agent='kid', text='That is all', state='done')
    watch(work=[], release=dict(live=[], candidate=None, ready=[]))
    is_([86 in work(), 71 in work()], [True, False])
    assert '#9 (working)' in tool('board')[0] and '#70 Seventy [working, A' + str(n) + ', missed v12]' in tool('board', id='v13')[0], tool('board', id='v13')[0]
    tool('release', version=13, drop=[70])
    tool('release', drop=[6, 86])
    is_([release(11)['tested'], release(11)['passed'] >= release(11)['tested'], release(11)['live_at'], release(10)['passed']], [round(t - 100), True, round(t), round(t - 5010)])

    text, wrong = tool('board')
    assert not wrong and 'v12 planned' in text and 'v11 is live' in text and 'A1 mini' in text, text
    assert 'thread kid' in tool('board', id='A' + str(kid['n']))[0]
    assert '#2 Two, as on GitHub [live' in tool('board', id='v11')[0], tool('board', id='v11')[0]
    is_(tool('board', id='A99')[1], True)
    is_(tool('board', id='é')[1], True)

    # Projects: each has its own agents, its own coordinators and its own releases.
    watch(projects=dict(gazette=dict(name='Village Gazette', repo='example/gazette', icon='📰'), orchard=dict(name='Orchard')))
    watch('pc', projects=dict(gazette=dict(name='Something else')))     # the first computer's name stays
    is_([(p['key'], p['name'], p.get('repo')) for p in state()['projects']], [('orchard', 'Orchard', None)])     # nothing happens there yet
    tool('now', agent='editor', here='gazette', text='Writing headlines', coordinator='releases')
    is_([(p['key'], p['name'], p.get('repo')) for p in state()['projects']], [('orchard', 'Orchard', None), ('gazette', 'Village Gazette', 'example/gazette')])
    is_(leads(), dict(boss='releases', editor='releases'))
    tool('now', agent='stranger', here='', text='Which project is this?')
    is_(next(a for a in state()['agents'] if a['id'] == 'stranger').get('project'), None)
    is_(tool('release', agent='stranger', here='')[1], True)
    is_(tool('release', agent='editor', project='nowhere'), ('There is no project nowhere.', True))
    # Without a watcher on its repository a release is moved on by hand, to the end, and may begin at any number.
    is_(tool('release', agent='editor', here='gazette', version=30, add=[dict(title='Weekend front page'), dict(issue=2, title='Weather')])[1], False)
    tool('release', agent='editor', version=30, phase='live')
    paper = [r for r in state()['releases'] if r['project'] == 'gazette']
    is_([(r['version'], r['phase'], [i['state'] for i in r['items']], 'live_at' in r) for r in paper], [(31, 'planned', [], False), (30, 'live', ['live', 'live'], True)])
    is_(names(11), {2: 'live', 6: 'live'})     # the other project's is untouched
    text = tool('board', agent='editor')[0]
    assert 'Village Gazette' in text and 'in charge of releases' in text and 'Orchard' not in text, text
    text = tool('board', agent='editor', project='all')[0]
    assert 'Village Gazette' in text and 'Orchard' in text, text
    assert 'v11 live' in tool('board', agent='editor', project='orchard', id='v11')[0]
    is_(tool('board', agent='editor', id='v11')[1], True)

    assert 'Signed in' in [e['text'] for e in log()] + [e['text'] for e in http('/api/log?thing=owner', Cookie=cookie)[2]]
    is_({e['project'] for e in log('gazette')}, {'gazette'})
    text = tool('board', agent='editor', id='log')[0]
    assert 'v30 Live' in text and '[A' in text and ' UTC ' in text, text
    assert 'UTC “Which project is this?”' in tool('board', agent='stranger', here='', id='A' + str(next(a for a in state()['agents'] if a['id'] == 'stranger')['n']))[0]
    # The log is only added to.
    for sql in ('delete from log', "update log set who = 'me'", 'truncate log'):
        assert subprocess.run(['psql', '-q', database, '-c', sql], stderr=subprocess.DEVNULL).returncode, sql

    # Two at work: who waits for whom, what they say without their own number, and that they change the same files.
    def two(**more):
        t = time.time()
        watch(threads=[dict(id=id, title=title, state='working', began=t - 60, started=t - 60, changed=t) for id, title in (('one', 'Fences'), ('two', 'Gates'))], **more)
        return [next(a for a in state()['agents'] if a['id'] == id) for id in ('one', 'two')]

    one, other = (a['n'] for a in two())
    says = lambda **a: (tool('now', agent='one', **a), next(a for a in state()['agents'] if a['id'] == 'one'))[1]
    for text, plain in [(f'A{one}: paths (#157)', 'Paths (#157)'), (f'[A{one}] paths', 'Paths'), (f'a{one} – paths', 'Paths'), (f'A{one} paths', 'Paths'), ('Fences: paths', 'Paths'), (f'A{one}: Fences - paths', 'Paths'),
                        (f'A{one}5 has the paths', f'A{one}5 has the paths'), (f'A{other}: paths', f'A{other}: paths'), ('Fences are up', 'Fences are up'), ('Ölt das Tor', 'Ölt das Tor'), (f'A{one}', f'A{one}'), ('é', 'É')]:
        is_([says(text=text, short=text)[k] for k in ('now', 'short')], [plain, plain])
    is_(says(text='Paths', waits_for=f'a{other}').get('waits'), other)
    assert f'waits for A{other}' in tool('board', id=f'A{one}')[0]
    is_(log(thing=f'A{one}')[0]['text'], f'“Paths”. Waits for A{other}')
    for nobody in ('A999', f'A{one}', 'somebody'):
        is_(tool('now', agent='one', text='Paths', waits_for=nobody), (f'There is no other agent {nobody}.', True))
    is_(says(text='Paths on').get('waits'), None)
    is_(tool('now', agent='one', text='Paths', waits_for='A1'), (f'ok, you are A{one}. A1 is not at work any more', False))
    is_(two()[0].get('waits'), 1)
    watch(threads=[dict(id='one', title='Fences', state='working', began=time.time() + 1, changed=t)])
    is_(two()[0].get('waits'), None)     # a new turn, and it goes on
    is_(says(text='Paths', state='done', waits_for=f'A{other}').get('waits'), None)
    assert 'The owner sees only this line' in tool('now', agent='one', text='Done', state='done')[0]
    is_(tool('now', agent='one', text='Both fences stand, looked at in three lights, the gate is open', state='done')[0], f'ok, you are A{one}')
    for sure in ([], ['src/fence.rs'], ['src/fence.rs']):
        two(clashes=[dict(who=['one', 'two'], files=['src/fence.rs', 'src/gate.rs'], sure=sure)])
    is_([m['clashes'] for m in state()['machines'] if m['id'] == 'mini'], [[dict(who=['one', 'two'], files=['src/fence.rs', 'src/gate.rs'], sure=['src/fence.rs'], told=[])]])
    is_([[e['text'] for e in log(thing=f'A{a}') if 'the same as' in e['text']] for a in (one, other)], [[f'Changes the same as A{b}, and git cannot combine it: src/fence.rs'] for b in (other, one)])
    is_(tool('now', agent='two', text='Hinges')[0].split('. You have no icon')[0], f'ok, you are A{other}. A{one} changes the same, git cannot combine it: src/fence.rs')
    # Whoever is in charge of the releases hears it too, once. The page knows who has.
    know = lambda: [c['told'] for m in state()['machines'] for c in m['clashes']]
    is_(know(), [[other]])
    is_([f'A{one} and A{other} change the same, git cannot combine it: src/fence.rs' in tool('now', agent='boss', text='Looking on')[0] for _ in range(2)], [True, False])
    is_('change the same' in tool('now', agent='editor', here='gazette', text='Other news')[0], False)
    is_(know(), [sorted([1, other])])
    two()
    is_(tool('now', agent='two', text='Hinges')[0], f'ok, you are A{other}')
    # Whoever says the same again with a little new hears so. What it did is told in full at the end, that is no repetition.
    tool('now', agent='two', text='The hinges of the gate are cast and painted, next the lock')
    is_('stood in your last line' in tool('now', agent='two', text='Hinges of the gate cast and painted, the lock is on')[0], True)
    is_('stood in' in tool('now', agent='two', text='Hinges of the gate cast and painted, the lock is on, all tried', state='done')[0], False)
    is_('stood in' in tool('now', agent='two', text='Hinges')[0], False)

    # Work on branches that is in no release: the same one on two computers once, where somebody works on it, or the longer one.
    def branch(name, ahead, **more):
        return dict(name=name, ahead=ahead, behind=3, since=1000, last=2000, issues=[], loose=0, who=None) | more

    watch(branches=dict(orchard=[branch('feat/lamps-70', 4, issues=[70], who='one'), branch('well', 2)], gazette=[branch('secret-page', 9, who='editor')]))
    watch('air', branches=dict(orchard=[branch('feat/lamps-70', 6, issues=[70]), branch('well', 3, last=3000, says='A roof over the well'), 'nonsense', dict(ahead=1)], nowhere=[]))
    found = {(b['project'], b['name']): b for b in state()['branches']}
    is_(set(found), {('orchard', 'feat/lamps-70'), ('orchard', 'well'), ('gazette', 'secret-page')})
    is_(found['orchard', 'feat/lamps-70'], dict(project='orchard', name='feat/lamps-70', ahead=4, behind=3, since=1000, last=2000, issues=[70], loose=0, title='Seventy', agent=one))
    is_([found['orchard', 'well'].get(k) for k in ('ahead', 'agent', 'title', 'says')], [3, None, None, 'A roof over the well'])
    watch(branches=dict(gazette=[]))     # what could not be looked at keeps what it had
    is_({b['name'] for b in state()['branches']}, {'feat/lamps-70', 'well'})
    watch(branches=dict(gazette=[branch('secret-page', 9, who='editor')]))

    # The owner asks whoever is in charge why work is left alone. The next answer to that agent has the question, once, and until then it can be taken back.
    J = dict(Content_Type='application/json')
    ask = lambda project='orchard', names=('well', 'feat/lamps-70', 'nothing'), **who: http('/api/nudge', dict(project=project, branches=names, older=4), **(who or dict(Cookie=cookie)), **J)
    undo = lambda id, **who: http(f'/api/nudge?id={id}', None, method='DELETE', **(who or dict(Cookie=cookie)))[0]
    is_([ask(Authorization='Bearer ' + keys['mini'])[0], undo(1, Authorization='Bearer ' + keys['mini'])], [401, 401])
    is_([ask(names=['nothing'])[0], ask(names=[])[0], ask(project='nowhere')[0]], [404, 404, 404])
    is_(http('/api/nudge', b'project=orchard', Cookie=cookie, Content_Type='application/x-www-form-urlencoded')[0], 415)
    first = ask()[2]['id']
    is_([{k: v for k, v in n.items() if k != 'made'} for n in state()['nudges']], [dict(id=first, project='orchard', older=4, about=[dict(name='well', title='A roof over the well', ahead=3), dict(name='feat/lamps-70', issue=70, title='Seventy', ahead=4)])])
    is_('The owner asks' in tool('now', agent='one', text='Rails')[0], False)     # not the one who is meant
    is_([undo(first), undo(first), state()['nudges']], [204, 409, []])
    is_('The owner asks' in tool('now', agent='boss', text='Still looking')[0], False)
    second = ask()[2]['id']
    said = tool('board', agent='boss')[0]     # whatever it calls
    assert 'The owner asks about these pieces of work' in said and 'why is it not done yet, will it be done, and when' in said and '\n- A roof over the well (well, 3 commits)\n- #70 Seventy (feat/lamps-70, 4 commits)\nBesides there are 4 older branches.' in said, said
    is_([undo(second), state()['nudges'][0]['agent'], 'answer' in state()['nudges'][0]], [409, 1, False])
    is_('The owner asks' in tool('now', agent='boss', text='Asking around', detail='The well is a copy. The lamps come with v12.')[0], False)
    is_(state()['nudges'][0]['answer'], 'The well is a copy. The lamps come with v12.')
    tool('now', agent='boss', text='On with v11', detail='Something else')
    is_(state()['nudges'][0]['answer'], 'The well is a copy. The lamps come with v12.')
    is_([e['text'] for e in log(thing='A1') if 'owner' in e['text'] or e['who'] == 'owner'][:5], ['Answers the owner: “The well is a copy. The lamps come with v12.”', "Has heard the owner's question",
        'Asks how this stands, if it will be done and when: A roof over the well (well, 3 commits), #70 Seventy (feat/lamps-70, 4 commits)', 'Took the question back', 'Asks how this stands, if it will be done and when: A roof over the well (well, 3 commits), #70 Seventy (feat/lamps-70, 4 commits)'])
    is_([http('/api/nudge', dict(seen=second), Cookie=cookie, **J)[0], state()['nudges']], [204, []])
    # How all of it stands: with who is on what, which branches nobody is on, and also when there are only older ones.
    general = lambda names, working, older=0, project='orchard': http('/api/nudge', dict(project=project, branches=names, working=working, older=older), Cookie=cookie, **J)
    is_([general([], [])[0], general([], [], 3, 'nowhere')[0], general([], [], 3)[0], [(n['general'], n['about'], n['older']) for n in state()['nudges']]], [404, 404, 200, [(True, [], 3)]])
    is_(general(['well'], ['feat/lamps-70'], 1)[0], 200)
    is_([(n['general'], [b['name'] for b in n['about']]) for n in state()['nudges']], [(True, ['feat/lamps-70', 'well'])])     # the newest takes the place of the one before
    said = tool('now', agent='boss', text='On with v12')[0]
    n = next(b['agent'] for b in state()['branches'] if b['name'] == 'feat/lamps-70')
    assert f'The owner wants an update on the work that is not released yet:\n- #70 Seventy (feat/lamps-70, 4 commits), A{n} is on it\n- A roof over the well (well, 3 commits), left alone\nBesides there is 1 older branch.' in said, said
    tool('now', agent='boss', text='On with v12', detail='The lamps are nearly done.')
    is_([state()['nudges'][0]['answer'], next(e['text'] for e in log(thing='A1') if e['who'] == 'owner')], ['The lamps are nearly done.', f'Asks what is coming and when, of what is not released yet: #70 Seventy (feat/lamps-70, 4 commits), A{n} is on it, A roof over the well (well, 3 commits)'])
    # An update covers what releases have and is not ready, too.
    is_(http('/api/nudge', dict(project='orchard', branches=['well'], working=['feat/lamps-70'], picked=[dict(title='Loose end'), dict(issue=9)]), Cookie=cookie, **J)[0], 200)
    is_([(b.get('release'), b.get('title') or b['name']) for b in state()['nudges'][0]['about']] + [state()['nudges'][0].get('general')], [(12, 'Loose end'), (12, 'Nine'), (None, 'Seventy'), (None, 'A roof over the well'), True])
    # A branch whose issue is closed is said to be: nobody has to finish it. Of others nothing is said.
    is_([b.get('closed') for b in state()['branches'] if b['name'] in ('well', 'feat/lamps-70')], [None, None])
    watch(release=dict(live=[]), open=[3, 9])
    is_({b['name']: b.get('closed') for b in state()['branches'] if b['name'] in ('well', 'feat/lamps-70')}, {'well': None, 'feat/lamps-70': True})
    watch(release=dict(live=[]), open=[3, 9, 70, 71, 72, 86])
    # Or about pieces the owner picked: what stands in a release with how often it was left out, else its branch.
    pick = lambda *some, project='orchard': http('/api/nudge', dict(project=project, picked=some), Cookie=cookie, **J)[0]
    is_([pick(), pick(dict(issue=5000), dict(branch='nothing'), dict(title='Nine')), pick(dict(issue=9), project='nowhere')], [404, 404, 404])
    is_(pick(dict(title='Loose end'), dict(issue=70), dict(branch='well'), dict(issue=2)), 200)
    is_([(b.get('release'), b.get('issue'), b.get('title'), b.get('name')) for b in state()['nudges'][0]['about']], [(12, None, 'Loose end', None), (None, 70, 'Seventy', 'feat/lamps-70'), (None, None, 'A roof over the well', 'well'), (11, 2, 'Two, as on GitHub', None)])
    is_(state()['nudges'][0].get('general'), None)
    said = tool('board')[0]
    assert 'The owner asks about these pieces of work:\n- Loose end (planned for v12, missed v11, A' + str(kid['n']) + ')\n- #70 Seventy (feat/lamps-70, 4 commits), A' in said and '#2 Two, as on GitHub (live with v11' in said and 'why is it not done yet' in said, said
    assert 'Asks how this stands' in next(e['text'] for e in log(thing='A1') if e['who'] == 'owner')
    # Somebody says it is stuck and sleeps, and what it waited for has happened. Whoever is in charge or sent it is told once when its work went live, and the owner can ask about it.
    stuck = lambda n, project='orchard': http('/api/nudge', dict(project=project, agent=n), Cookie=cookie, **J)[0]
    gate = lambda state: watch(threads=[dict(id='gate', title='A new gate', parent='boss', state=state, began=time.time() - 9, changed=time.time())])
    on = lambda agent='boss': tool('now', agent=agent, text='On with v12')[0]
    gate('working')
    tool('now', agent='gate', text='Red or green?', detail='Both fit.', state='blocked', issues=[6])
    g = next(a['n'] for a in state()['agents'] if a['id'] == 'gate')
    gate('idle')
    is_('stuck' in on(), False)     # nothing went live since
    subprocess.run(['psql', '-q', database, '-c', "update agents set said = said - interval '1 day' where id = 'gate'"], check=True)
    is_([f'A{g} sleeps and still says it is stuck, but #6 went live with v11 since' in on(who) for who in ('one', 'boss', 'boss')], [False, True, False])
    is_(tool('now', agent='boss', me='A5000', text='Done', state='done'), ('There is no A5000.', True))
    is_([stuck(1), stuck(5000), stuck(g, 'gazette'), stuck(g)], [404, 404, 404, 200])
    is_([(b['stuck'], b['now'], b['went']) for b in state()['nudges'][0]['about']], [(g, 'Red or green?', '#6 went live with v11 since')])
    said = tool('board', agent='boss')[0]
    assert f'The owner asks about A{g} (A new gate), which says it is stuck: Red or green? Both fit. #6 went live with v11 since.\nIs that still so?' in said and f'me = "A{g}", state = "done"' in said, said
    is_(tool('now', agent='boss', me=f'A{g}', text='The gate is red, as the owner said, and live with v11', detail='Nothing is open', state='done'), (f'ok, noted for A{g}', False))
    is_([next(a for a in state()['agents'] if a['n'] == g).get('flag'), log(thing=f'A{g}')[0]['who'], 'answer' in state()['nudges'][0], stuck(g)], ['done', 'A1', False, 404])
    tool('now', agent='boss', text='On with v12', detail='It is red. I said so.')
    is_([state()['nudges'][0]['answer'], next(e['text'] for e in log(thing='A1') if e['who'] == 'owner')], ['It is red. I said so.', f'Asks if A{g} is still stuck'])
    ask()     # and one that waits while a guest looks

    # An icon shows what kind of agent somebody is for now: by its title, what it says and its files, or the nearest one of the library.
    def kinds():
        return {a['id']: a['kind'] for a in state()['agents'] if a['id'] in ('one', 'two')}

    now = dict(state='working', began=time.time() + 1, changed=time.time())
    pair = [dict(id='one', title='Ladders', **now), dict(id='two', title='Acorns for winter', **now)]
    watch(threads=pair, did=dict(one=dict(files={'broadcast-camera.ts': 6, 'zoom.ts': 2}, acts=dict(build=7, check=3, read=1)), stranger=dict(files={}, acts={})))
    is_(kinds(), dict(one=dict(icon='video-camera', name='Camera', tone='look', does='building and checking'), two=dict(icon='acorn', name='Acorn', tone='talk', does='')))
    assert not any('did' in a for a in state()['agents'])
    picture = http('/i/acorn')
    is_([picture[0], picture[1]['Content-Type'], '<svg' in picture[2], http('/i/nothing')[0]], [200, 'image/svg+xml', True, 404])

    subprocess.run(['psql', '-q', database, '-c', 'update agents set icon = null'], check=True)
    # Better than the guess is what somebody picks. It is asked without a word of the guess, and gets the icons when it looks.
    told = tool('now', agent='two', text='Winter store')[0]
    assert 'no icon' in told and 'acorn' not in told.lower(), told
    is_(tool('now', agent='two', text='Winter store')[0], f'ok, you are A{other}')     # not every time
    shelf = tool('board', agent='two', id='icons')[0]
    assert 'video-camera' in shelf and 'Others have' not in shelf and len(shelf) < 3200, len(shelf)
    told = tool('now', agent='two', text='Winter store', icon='restaurant Cook')[0]
    assert 'There is no icon restaurant. Near it: ' in told, told
    is_(tool('now', agent='two', text='Winter store', icon='cooking-pot Cook')[0], f'ok, you are A{other}')
    is_(kinds()['two'], dict(icon='cooking-pot', name='Cook', tone='talk', does='', own=True))
    assert f'Others have cooking-pot (A{other})' in tool('board', agent='one', id='icons')[0]
    # When its work has changed for good, it is asked once whether that still fits.
    age = lambda: subprocess.run(['psql', '-q', database, '-c', """update agents set icon = icon || '{"asked": 1}' where id = 'two'"""], check=True)
    tool('now', agent='two', text='Database: a table for the schema')     # the first kind of work it is known by
    age()
    for _ in range(2):
        is_(tool('now', agent='two', text='Camera angle and framing of the shot')[0].count('cooking-pot (Cook)'), _)
    is_(tool('now', agent='two', text='Camera angle and framing of the shot')[0], f'ok, you are A{other}')
    is_(kinds()['two']['icon'], 'cooking-pot')

    # A link shows one project to somebody else, for a day, and nothing can be done with it.
    def shared(path, **more):
        return http(link + path, **more)

    J = dict(Content_Type='application/json')
    is_(http('/api/share', dict(project='orchard'), **J)[0], 401)
    is_(http('/api/share', dict(project='orchard'), Authorization='Bearer ' + keys['mini'], **J)[0], 401)
    is_(http('/api/share', b'project=orchard', Cookie=cookie, Content_Type='application/x-www-form-urlencoded')[0], 415)     # what a form of another site could send
    is_(http('/api/share', dict(project='nowhere'), Cookie=cookie, **J)[0], 404)
    is_(http('/api/share', {}, Cookie=cookie, **J)[0], 404)
    two(clashes=[dict(who=['one', 'two'], files=['src/fence.rs'], sure=[]), dict(who=['one', 'editor'], files=['secret.txt'], sure=['secret.txt'])], jobs=['cameras for v11'])
    subprocess.run(['psql', '-q', database, '-c', "update machines set jobs_for = 'orchard'; update agents set opener = 'editor' where id = 'one'; update agents set parent = 'editor' where id = 'two'"], check=True)
    link = http('/api/share', dict(project='orchard'), Cookie=cookie, **J)[2]['path']
    assert len(link.removeprefix('/s/')) == 40, link
    status, headers, page = shared('')
    is_([status, headers['Cache-Control'], headers['Set-Cookie'], 'data-guest' in page, 'app.js' in page], [200, 'no-store', None, True, True])
    assert 'og:title" content="Orchard"' in page and 'one day' in page and f'{env["SITE"]}{link}/preview.png' in page, page
    # Its picture in a message shows this project.
    drawn = urllib.request.urlopen('http://' + PUBLIC + link + '/preview.png')
    of_project, of_all = drawn.read(), urllib.request.urlopen('http://' + PUBLIC + '/preview.png').read()
    is_([drawn.headers['Content-Type'], drawn.headers['Cache-Control'], of_project[:4], of_all[:4], of_project != of_all], ['image/png', 'private, max-age=300', b'\x89PNG', b'\x89PNG', True])
    for word in ('sign-out', 'Sign out', 'extras', 'sharing', '<!--', '{{', env['GATE_URL']):
        assert word not in page, word
    full, seen = state(), shared('/api/state')[2]
    is_(seen['projects'], [dict(key='orchard', name='Orchard')])
    is_({a['n'] for a in seen['agents']}, {a['n'] for a in full['agents'] if a.get('project') == 'orchard'})
    is_({r['project'] for r in seen['releases']}, {'orchard'})
    is_([(r['version'], r['items']) for r in seen['releases']], [(r['version'], r['items']) for r in full['releases'] if r['project'] == 'orchard'])
    guests = {a['n']: a for a in seen['agents']}
    is_([guests[one]['id'], guests[one]['opener'], guests[other].get('parent')], [f'A{one}', 'another', None])
    is_({a.get('parent') for a in seen['agents']} - {a['id'] for a in seen['agents']}, {None})
    is_([(m['jobs'], m['clashes']) for m in seen['machines'] if m['id'] == 'mini'], [(['cameras for v11'], [dict(who=[f'A{one}', f'A{other}'], files=['src/fence.rs'], sure=[], told=sorted([1, other]))])])
    assert abs(seen['until'] - time.time() - 86400) < 60, seen['until']
    is_([(b['name'], b.get('agent')) for b in seen['branches']], [('well', None), ('feat/lamps-70', one)])
    is_(set(seen), {'now', 'until', 'projects', 'agents', 'machines', 'releases', 'branches'})
    # Not a word of the other projects, of T3's own names or of what only the owner sees, in all that comes out.
    assert not any(k in json.dumps([seen, shared('/api/log')[2]]) for k in ('nudge', 'left alone', 'is a copy', 'still stuck')), seen
    whole = json.dumps([seen, shared('/api/log')[2], *(shared(f'/api/log?thing=A{a["n"]}&project=gazette')[2] for a in full['agents']), shared('/api/log?thing=owner')[2], shared('/api/log?thing=mini')[2], shared('/api/log?thing=v30')[2]])
    for word in ('gazette', 'Gazette', 'headlines', 'Weekend', 'secret.txt', 'editor', 'stranger', 'Which project', 'example/', '"boss"', '"kid"', '"e1"', 'env', 'Signed', 'link that shows', 'New key', '"did"', 'broadcast-camera', 'secret-page'):
        assert word not in whole, word
    assert 'Tracing light' in whole and 'Combining v11' in whole
    is_(shared(f'/api/log?thing=A{next(a["n"] for a in full["agents"] if a["id"] == "editor")}')[2], [])
    first = shared('/api/log')[2]
    assert first and all(e['id'] < first[-1]['id'] for e in shared(f'/api/log?before={first[-1]["id"]}')[2])
    # It opens no other door, neither as a cookie nor as a key, and takes nothing.
    token = link.removeprefix('/s/')
    is_([http('/api/state', Cookie='__Host-coordination=' + token)[0], http('/mcp', {}, Authorization='Bearer ' + token)[0], http('/api/watch', {}, Authorization='Bearer ' + token)[0], http('/enter?code=' + token)[0]], [401, 401, 401, 303])
    is_([shared('', body={}, **J)[0], shared('/api/state', body={}, **J)[0], shared('/api/log', method='DELETE')[0], shared('/api/share', body=dict(project='gazette'), **J)[0]], [405, 405, 405, 404])
    is_([http('/s/' + token[:-1] + x)[0] for x in ('', 'zz', '%00')] + [http('/s/')[0], http(f'/s/{cookie.split("=")[1]}/api/state')[0]], [410, 410, 410, 404, 401])
    tag = shared('/api/state')[1]['ETag']
    is_(shared('/api/state', If_None_Match=tag)[0], 304)
    # The owner sees that it is open and can end it, also one that has been read before. A day later it ends by itself.
    is_([s['project'] for s in state()['shares']], ['orchard'])
    is_(log('orchard')[0]['text'], 'Made a link that shows this project to others for a day')
    is_(http('/api/share?project=orchard', method='DELETE')[0], 401)
    is_(http('/api/share?project=gazette', method='DELETE', Cookie=cookie)[0], 204)
    is_(shared('/api/state')[0], 200)
    is_(http('/api/share?project=orchard', method='DELETE', Cookie=cookie)[0], 204)
    is_([shared('')[0], shared('/preview.png')[0], shared('/api/state', If_None_Match=tag)[0], shared('/api/log')[0], state()['shares']], [410, 410, 401, 401, []])
    link = http('/api/share', dict(project='orchard'), Cookie=cookie, **J)[2]['path']
    is_(shared('/api/state')[0], 200)
    subprocess.run(['psql', '-q', database, '-c', "update passes set expires = now() - interval '1 second' where kind = 'share'"], check=True)
    is_([shared('')[0], shared('/api/state')[0], shared('/api/log')[0]], [410, 401, 401])
    assert 'This link has ended' in shared('')[2]
    assert token not in subprocess.check_output(['pg_dump', '--data-only', '--inserts', database], text=True)     # only its hash is kept
    link = http('/api/share', dict(project='gazette'), Cookie=cookie, **J)[2]['path']
    is_([(m['jobs'], m['clashes']) for m in shared('/api/state')[2]['machines'] if m['id'] == 'mini'], [([], [])])     # another project's work

    # Nothing new is said without a body, and leaving ends the session.
    tag = http('/api/state', Cookie=cookie)[1]['ETag']
    is_(http('/api/state', Cookie=cookie, If_None_Match=tag)[0], 304)
    tool('now', text='Something else')
    is_(http('/api/state', Cookie=cookie, If_None_Match=tag)[0], 200)
    http('/sign-out', b'', Cookie=cookie)
    is_(http('/api/state', Cookie=cookie)[0], 401)
    # A new key ends the old one.
    subprocess.run([binary, 'key', 'pc'], env=env, check=True, stdout=subprocess.DEVNULL)
    is_(rpc('ping', machine='pc')[0], 401)
    print('All good')
finally:
    server.terminate()
    server.wait(5)
