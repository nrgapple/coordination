#!/usr/bin/env python3
"""Does a report go out while an agent is open, one for each computer, and does it end with the last agent, also after a kill?

  tests/watch.py

Runs agent/coord.py against a small T3 database and a server that writes down what it gets. Takes about 40 seconds.
"""
import http.server
import json
import os
import shutil
import signal
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HOME = Path(tempfile.mkdtemp())
PROGRAM = str(shutil.copy(Path(__file__).resolve().parent.parent/'agent/coord.py', HOME/'coord.py'))
got = []


class Board(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        got.append(dict(at=time.time(), path=self.path, project=self.headers.get('X-Project'), agent=self.headers.get('X-Agent'), **body))
        out = b'' if self.path == '/api/watch' else json.dumps(dict(jsonrpc='2.0', id=body.get('id'), result=dict(content=[dict(type='text', text='ok')]))).encode()
        self.send_response(200 if out else 204)
        self.send_header('Content-Length', str(len(out)))
        self.end_headers()
        self.wfile.write(out)

    def log_message(self, *a):
        pass


board = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Board)
threading.Thread(target=board.serve_forever, daemon=True).start()
(HOME/'key').write_text('none')
(HOME/'environment-id').write_text('env-1')
(HOME/'config.json').write_text(json.dumps(dict(url=f'http://127.0.0.1:{board.server_port}', t3=str(HOME), every=1.5, silent=6, clash=3, branches=3, same={'orchard-films': 'orchard'}, hide=['diary'])))


def git(at, *args):
    return subprocess.run(['git', '-C', str(HOME/at), '-c', 'user.name=x', '-c', 'user.email=x@example.com', *args], check=True, capture_output=True, text=True).stdout


def write(at, says='x', **files):
    for name, text in files.items():
        (HOME/at/f'{name}.txt').write_text(text)
    git(at, 'add', '-A')
    git(at, 'commit', '-qm', says)


# A repository with a checkout for each of two agents. Both change the same line of one file and different lines of another, and
# one has taken a third file over from the other.
lines = ''.join(f'{n}\n' for n in range(40))
(HOME/'orchard').mkdir()
git('orchard', 'init', '-qb', 'main')
git('orchard', 'remote', 'add', 'origin', 'git@github.com:example/Orchard.git')
write('orchard', fence='red\n', gate=lines, shed='old\n', tree='low\n')
for name, colour, gate in [('boss', 'green\n', 'first\n' + lines), ('film', 'blue\n', lines + 'last\n')]:
    git('orchard', 'worktree', 'add', '-qb', name, str(HOME/'trees'/name))
    write(f'trees/{name}', says=f'The {name} paints (#{len(name)}, #70)', fence=colour, gate=gate, shed='new\n')
# A third branch changes what "boss" changes too, and "film" only carries it: that is no clash between the two.
write('orchard', roof='flat\n')
for name, roof in [('else', 'steep\n'), ('boss', 'round\n')]:
    if name == 'else':
        git('orchard', 'worktree', 'add', '-qb', name, str(HOME/'trees'/name))
    else:
        git(f'trees/{name}', 'merge', '-q', 'main')
    write(f'trees/{name}', says=f'WIP roof #8, see other/orchard#99', roof=roof)
git('trees/film', 'merge', '-q', 'else')
(HOME/'trees/film/tree.txt').write_text('not committed\n')
# Branches nobody is at. One came into main as a copy and one as a single commit, so nothing is left of them. "old-lamps" has the
# first commit of "feat/lamps-12" under another id. One checkout is on no branch, and one has only files nobody has committed.
for name in ('feat/lamps-12', 'copied', 'pressed', 'old-lamps', 'none'):
    git('orchard', 'worktree', 'add', '-q', *(['--detach'] if name == 'none' else ['-b', name]), str(HOME/'trees'/name))
write('trees/feat/lamps-12', says='First lamp (#5)', lamp='one\n')
git('trees/feat/lamps-12', 'commit', '-q', '--amend', '--no-edit', '--date=@1767000000')
write('trees/none', says='On no branch', bench='long\n')
write('trees/copied', says='A well (#6)', well='deep\n')
write('orchard', says='Something else', path='gravel\n')
git('orchard', 'cherry-pick', 'copied')
git('trees/none', 'cherry-pick', 'copied')
for text in ('one\n', 'two\n'):
    write('trees/pressed', says=f'Hedge {text}', hedge=text)
git('orchard', 'merge', '-q', '--squash', 'pressed')
git('orchard', 'commit', '-qm', 'The hedge')
git('trees/old-lamps', 'reset', '-q', '--hard', 'main')
git('trees/old-lamps', 'cherry-pick', 'feat/lamps-12')
write('trees/feat/lamps-12', says='More lamps (#30, #5)', lamp='two\n')
for name in ('copied', 'pressed', 'old-lamps', 'feat/lamps-12'):
    git('orchard', 'worktree', 'remove', str(HOME/'trees'/name))
git('orchard', 'worktree', 'add', '-qb', 'shed', str(HOME/'trees/shed'))
(HOME/'trees/shed/new.txt').write_text('not committed\n')
# Not only which files there are, also whether one was written to. Of its objects git only renews the date when a merge it tries
# makes one that is there already.
files = lambda: {(str(p), 'objects' not in p.parts and p.lstat().st_mtime_ns) for at in ('orchard', 'trees') for p in (HOME/at).rglob('*')}
untouched = files()

t3 = sqlite3.connect(HOME/'statev2.sqlite', isolation_level=None, check_same_thread=False)
t3.executescript('''
create table projection_projects (project_id, title, workspace_root, project_icon_json, deleted_at);
create table orchestration_v2_projection_threads (thread_id, project_id, title, created_at, updated_at, archived_at, deleted_at, payload_json);
create table orchestration_v2_projection_runs (thread_id, status, requested_at, completed_at, ordinal, payload_json);
create table orchestration_v2_projection_subagents (child_thread_id, status, started_at, updated_at);
create table orchestration_v2_projection_turn_items (thread_id, ordinal, type, updated_at, payload_json);
create table orchestration_v2_projection_provider_turns (thread_id, started_at, payload_json);''')
iso = lambda ago=0: time.strftime('%Y-%m-%dT%H:%M:%S.123Z', time.gmtime(time.time() - ago))
for p in [('p1', 'The Orchard', HOME/'orchard', None), ('p2', 'Orchard films', HOME, None), ('p3', 'Diary', HOME, None), ('p4', 'Soup & bread', HOME, '{"kind":"emoji","emoji":"🍲"}')]:
    t3.execute('insert into projection_projects values (?, ?, ?, ?, null)', (p[0], p[1], str(p[2]), p[3]))


def thread(id, project, title, parent=None, status='completed', ago=60, archived=None, deleted=None):
    t3.execute('insert into orchestration_v2_projection_threads values (?, ?, ?, ?, ?, ?, ?, ?)', (id, project, title, iso(ago + 60), iso(ago), archived, deleted, json.dumps(dict(lineage=dict(parentThreadId=parent), modelSelection=dict(model='m')))))
    t3.execute("insert into orchestration_v2_projection_runs values (?, ?, ?, ?, 1, '{}')", (id, status, iso(ago), None if status == 'running' else iso(ago)))


thread('boss', 'p1', 'Harvest', status='running')
thread('film', 'p2', 'Cut the film', 'boss')
thread('secret', 'p3', 'Dear diary')
thread('soup', 'p4', 'Stir', status='failed')
thread('old', 'p1', 'Old', ago=200000)
thread('gone', 'p1', 'Deleted thread', deleted=iso(30))
thread('away', 'p1', 'Put away', ago=200000, archived=iso(30))


# Steps: two now, one twenty minutes ago, one too long ago, and one message, which is no step. Its memory was last summed up at 400 tokens.
for n in range(12):     # its commands name its checkout, T3 itself knows the other's
    t3.execute('insert into orchestration_v2_projection_turn_items values (?, ?, ?, ?, ?)', ('boss', -n, 'command_execution', iso(30000), json.dumps(dict(input=f'cd {HOME}/trees/boss && ls'))))
t3.execute('insert into orchestration_v2_projection_turn_items values (?, ?, ?, ?, ?)', ('boss', -20, 'command_execution', iso(30000), json.dumps(dict(input='python3 tests/gate.py'))))
for ordinal, type, ago in [(1, 'user_message', 20000), (2, 'reasoning', 20000), (3, 'compaction', 19000), (4, 'command_execution', 1200), (5, 'notification', 0), (6, 'reasoning', 0)]:
    t3.execute('insert into orchestration_v2_projection_turn_items values (?, ?, ?, ?, ?)', ('boss', ordinal, type, iso(ago), json.dumps(dict(senderThreadId='elder', beforeTokenCount=400) if ordinal in (1, 3) else {})))
for id, used, ago in [('boss', 100, 9), ('film', 300, 9), ('boss', None, 1)]:
    t3.execute('insert into orchestration_v2_projection_provider_turns values (?, ?, ?)', (id, iso(ago), json.dumps(dict(tokenUsage=dict(usedTokens=used, maxTokens=1000)) if used else {})))
now = int(time.time()) // 600


def agent(thread='boss'):
    return subprocess.Popen([sys.executable, PROGRAM, 'mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=dict(os.environ, T3CODE_THREAD_ID=thread))


def reporters():
    rows = subprocess.run(['ps', '-axo', 'pid=,ppid=,command='], capture_output=True, text=True).stdout.splitlines()
    return [tuple(map(int, r.split()[:2])) for r in rows if r.endswith(f'{HOME}/coord.py watch') or r.endswith(f'{Path(PROGRAM).resolve()} watch')]


def until(true, most, what):
    end = time.time() + most
    while not true():
        assert time.time() < end, what
        time.sleep(.1)


def is_(a, b):
    assert a == b, f'\n  got      {a!r}\n  expected {b!r}'


def end(a):
    """As T3 does it: the agent and everything that descends from it, at once."""
    rows = [r.split() for r in subprocess.run(['ps', '-axo', 'pid=,ppid='], capture_output=True, text=True).stdout.splitlines()]
    below = [a.pid]
    for pid in below:
        below += [int(p) for p, parent in rows if int(parent) == pid]
    for pid in below:
        os.kill(pid, signal.SIGKILL)
    a.wait()


agents = [agent()]
try:
    until(lambda: got, 8, 'No report')
    agents.append(agent('film'))
    time.sleep(2)
    is_(len(reporters()), 1)
    first = got[0]
    is_({t['id']: (t['project'], t['state'], t['parent'], t['title'], t.get('how')) for t in first['threads']}, dict(
        boss=('orchard', 'working', None, 'Harvest', None), film=('orchard', 'idle', 'boss', 'Cut the film', None), soup=('soup-bread', 'failed', None, 'Stir', None),
        gone=('orchard', 'idle', None, None, 'deleted'), away=('orchard', 'idle', None, 'Put away', 'archived')))
    boss, film = ({k: t.get(k) for k in ('steps', 'memory', 'opener')} for id in ('boss', 'film') for t in first['threads'] if t['id'] == id)
    is_(boss, dict(steps=dict(to=now, of=[1, 0, 1]), memory=.25, opener='elder'))
    # What its last commands had to do with, in tenths. The board makes an icon of it.
    is_(first['did'], dict(boss=dict(files=dict(gate=10), acts=dict(read=9, check=1))))
    is_(film['memory'], .75)     # it has never been full itself. What the others were counts
    is_(first['clashes'], [])     # only one of them is at work
    is_(first['projects'], dict(orchard=dict(key='orchard', name='The Orchard', repo='example/Orchard', icon=None), **{'soup-bread': dict(key='soup-bread', name='Soup & bread', repo=None, icon='🍲')}))

    def ask(a):
        a.stdin.write(json.dumps(dict(jsonrpc='2.0', id=7, method='tools/call', params=dict(name='now', arguments={}))) + '\n')
        a.stdin.flush()
        return json.loads(a.stdout.readline())
    is_(ask(agents[1])['id'], 7)
    is_([(g['project'], g['agent']) for g in got if g['path'] == '/mcp'], [('orchard', 'film')])
    quiet = agent('secret')
    agents.append(quiet)
    assert 'off the board' in ask(quiet)['result']['content'][0]['text']
    is_(len([g for g in got if g['path'] == '/mcp']), 1)

    # The agent whose program started the report is ended. T3 stays silent, so the report ends too, although somebody seems to be
    # at work, and another agent's program takes over.
    pid, _ = reporters()[0]
    end(agents[0])
    before = len(got)
    until(lambda: [r[0] != pid for r in reporters()] == [True], 20, 'Nobody took over')
    # The last agents are ended, and T3 writes down a moment later how their turns ended. The report says so and ends too.
    for a in agents[1:]:
        end(a)
    # As long as T3 writes and somebody is at work, the report goes on without them.
    pid, _ = reporters()[0]
    for _ in range(8):
        time.sleep(1)
        t3.execute("update orchestration_v2_projection_threads set updated_at = ? where thread_id = 'film'", (iso(),))
    is_([r[0] for r in reporters()], [pid])
    # Two at work change the same files.
    t3.execute("update orchestration_v2_projection_threads set payload_json = json_set(payload_json, '$.worktreePath', ?) where thread_id = 'film'", (str(HOME/'trees/film'),))
    t3.execute("update orchestration_v2_projection_runs set status = 'running', completed_at = null where thread_id = 'film'")
    until(lambda: got[-1].get('clashes'), 8, 'Nobody notices that two change the same files')
    is_(got[-1]['clashes'], [dict(who=['boss', 'film'], files=['fence.txt', 'gate.txt'], sure=['fence.txt'])])
    # Their own commits tell what each of them works on. "film" only carries what somebody else did for #8.
    is_(got[-1]['work'], [dict(who='boss', hands=[8, 4, 70], made=[8, 4, 70]), dict(who='film', hands=[4, 70], made=[4, 70])])
    is_(list(HOME.glob('try-*')), [])
    # Work that is in no release. "else" is all in "film", and what is in main under another id is not there.
    until(lambda: any(b['who'] == 'film' for b in got[-1]['branches']['orchard']), 8, 'Nobody says who is at a branch')
    found = {b['name']: b for b in got[-1]['branches']['orchard']}
    is_({name: (b['ahead'], b['behind'], sorted(b['issues']), b['loose'], b['who']) for name, b in found.items()}, {
        'film': (2, 3, [4, 8, 70], 1, 'film'), 'boss': (2, 3, [4, 8, 70], 0, 'boss'), 'feat/lamps-12': (2, 3, [5, 12, 30], 0, None), 'none': (1, 3, [], 0, None)})
    is_([found['feat/lamps-12'][k] for k in ('since', 'issues')], [1767000000, [12, 5, 30]])     # its name first, then what is named most
    assert all(b['since'] <= b['last'] and time.time() - 300 < b['last'] < time.time() for b in found.values()), found
    is_([b['last'] for b in got[-1]['branches']['orchard']], sorted((b['last'] for b in found.values()), reverse=True))
    is_(set(got[-1]['branches']), {'orchard'})     # the other project has no repository
    is_(files() ^ untouched, set())     # and nothing was written there
    t3.execute("update orchestration_v2_projection_runs set status = 'completed', completed_at = ? where thread_id = 'film'", (iso(),))
    until(lambda: not got[-1]['clashes'], 8, 'The warning stays')
    ended = time.time()
    t3.execute("update orchestration_v2_projection_runs set status = 'completed', completed_at = ? where thread_id = 'boss'", (iso(),))
    until(lambda: not reporters(), 6, 'The report goes on without an agent')
    is_([t['state'] for t in got[-1]['threads'] if t['id'] == 'boss'], ['idle'])
    assert len(got) > before
    print(f'All good. The report ended {time.time() - ended:.1f} s after the last turn')
    # An agent without the MCP server says something from a shell.
    t3.execute("update orchestration_v2_projection_runs set status = 'running', completed_at = null where thread_id = 'boss'")
    called = subprocess.Popen([sys.executable, PROGRAM, 'call', 'now', '{}'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    until(lambda: reporters(), 6, 'A call from a shell starts no report')
    called.wait()
    t3.execute("update orchestration_v2_projection_runs set status = 'completed', completed_at = ? where thread_id = 'boss'", (iso(),))
    until(lambda: not reporters(), 6, 'The report goes on after the call')
    print('All good after a call from a shell')

    # The same without a report, for what would take one long: the next release, checkouts without commits, other repositories.
    sys.path.insert(0, str(HOME))
    import coord
    known, someone = coord.projects(), dict(id='digger', project='orchard', state='working', changed=1)
    names = lambda candidate=None, *threads, of=None: {b['name']: b['ahead'] for b in (of or coord.Branches()).look(known, [someone, *threads], {'orchard': candidate})['orchard']}
    everything = {'film': 2, 'boss': 2, 'feat/lamps-12': 2, 'none': 1}
    is_(names(), everything)
    # The next release has "boss" as it is, and the lamps as copies on top of main.
    git('orchard', 'worktree', 'add', '-q', '--detach', str(HOME/'trees/next'), 'main')
    git('trees/next', 'merge', '-q', 'boss')
    git('trees/next', 'cherry-pick', 'main..feat/lamps-12')
    candidate = git('trees/next', 'rev-parse', 'HEAD').strip()
    is_(names(candidate), {'film': 2, 'none': 1})
    # Both were handed over. What the next release has already does not wait for one any more.
    (HOME/'records/ready').mkdir(parents=True)
    for name in ('boss', 'film'):
        (HOME/'records/ready'/f'{name}.json').write_text(json.dumps(dict(branch=name, sha=git('orchard', 'rev-parse', name).strip())))
    waits = lambda *heads: len(coord.Releases(HOME/'orchard', HOME/'records').ready(heads))
    one = lambda name, *heads: len(coord.Releases(HOME/'orchard', HOME/'records').items(name, *('^' + h for h in heads))) or 1
    is_((waits('main'), waits('main', candidate)), (one('boss', 'main') + one('film', 'main'), one('film', 'main', candidate)))
    write('orchard', says='Main goes on', gravel='red\n')
    is_(names(candidate), {'film': 2, 'none': 1})
    git('orchard', 'worktree', 'remove', str(HOME/'trees/next'))
    # Somebody is at work where nothing is committed, and where another branch has all that is.
    for tree in ('shed', 'else'):
        for n in range(10):
            t3.execute('insert into orchestration_v2_projection_turn_items values (?, ?, ?, ?, ?)', ('digger', len(tree) * 100 + n, 'command_execution', iso(), json.dumps(dict(input=f'cd {HOME}/trees/{tree}'))))
    is_(names(), {'shed': 0, **everything})
    (HOME/'trees/else/new.txt').write_text('not committed\n')
    look = coord.Branches()
    is_(names(of=look), {'shed': 0, 'else': 0, **everything})
    is_([(b['since'], b['last'], b['loose'], b['who']) for b in look.found['orchard'] if not b['ahead']], [(None, None, 1, 'digger')] * 2)
    # A second look asks git only about what is new.
    asked, fact = [], look.fact
    look.fact = lambda *a: asked.append(a[-1]) or fact(*a)
    look.at = 0
    is_((names(of=look), asked), ({'shed': 0, 'else': 0, **everything}, []))
    write('trees/none', says='Another bench', bench='short\n')
    look.at = 0
    is_((names(of=look)['none'], asked), (2, [git('trees/none', 'rev-parse', 'HEAD').strip()]))
    # One repository with nothing on branches, one that is broken.
    for name in ('barn', 'ruin'):
        (HOME/name/'.git').mkdir(parents=True)
        known[name] = dict(key=name, root=str(HOME/name))
    git('barn', 'init', '-qb', 'main')
    write('barn', hay='dry\n')
    look = coord.Branches().look(known, [someone, dict(someone, id='a', project='barn'), dict(someone, id='b', project='ruin')], {})
    is_((set(look), look['barn']), ({'orchard', 'barn'}, []))
    print('All good with branches')
finally:
    for a in agents:
        a.poll() is None and a.kill()
    print((HOME/'watch.log').read_text() if (HOME/'watch.log').exists() else '', end='')
    shutil.rmtree(HOME)
