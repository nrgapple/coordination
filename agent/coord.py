#!/usr/bin/env python3
"""The one file each computer has for the coordination page. Python 3.9 or later, nothing to install.

  coord.py mcp               the MCP server T3 starts for each agent. Passes everything on to the real one, says which thread
                             of which project is asking, and sees to it that one report of this computer goes out
  coord.py watch [--once]    that report: all T3 threads and the load, where a project is published also git and its checks
  coord.py call now '{"text": "..."}'     one tool from a shell, for agents without MCP
  coord.py history PROJECT   sends all past releases of a project once

Nothing here is installed to run by itself. The first agent's MCP server starts the report. It goes on as long as an agent
is open or at work, and ends with the last one. When T3 is gone it ends too, SILENT seconds later at the most.

config.json and key lie beside this file. See README.md for both.
"""
import contextlib
import itertools
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request

HERE = Path(__file__).resolve().parent
CONF = json.loads((HERE/'config.json').read_text(encoding='utf-8'))
T3 = Path(CONF.get('t3', Path.home()/'.t3/userdata'))
WINDOWS = os.name == 'nt'
EVERY = CONF.get('every', 15)       # seconds between two looks
CLASH = CONF.get('clash', 120)      # seconds between two looks at who changes the same files
AGAIN = 60                          # seconds until the same thing is sent again, as a sign of life
SILENT = CONF.get('silent', 900)    # seconds without a change in T3's database after which T3 counts as gone
if not WINDOWS:     # an app started from the Dock knows nothing of Homebrew
    os.environ['PATH'] = os.environ.get('PATH', '/usr/bin:/bin') + ':/opt/homebrew/bin:/usr/local/bin'


def post(path, body, headers=None, timeout=20):
    """Status and text. A computer that is offline is not an error here."""
    head = {'Authorization': 'Bearer ' + (HERE/'key').read_text().strip(), 'Content-Type': 'application/json',
            'Accept': 'application/json, text/event-stream', 'User-Agent': 'coord/2', **(headers or {})}
    try:
        with urllib.request.urlopen(urllib.request.Request(CONF['url'] + path, json.dumps(body).encode(), head), timeout=timeout) as r:
            return r.status, r.read().decode()
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode(errors='replace')
    except OSError as e:
        return 0, str(e)


# ---- the MCP side ----

OFF = 'This project stays off the board. Carry on without it.'


def ask(message):
    if message.get('method') == 'tools/call' and mine() in CONF.get('hide', []):
        return 200, json.dumps({'jsonrpc': '2.0', 'id': message.get('id'), 'result': {'content': [{'type': 'text', 'text': OFF}], 'isError': False}})
    head = {'X-Agent': os.environ.get('T3CODE_THREAD_ID', ''), 'Mcp-Method': message.get('method', '')}
    params = message.get('params') or {}
    version = (params.get('_meta') or {}).get('io.modelcontextprotocol/protocolVersion')
    if version:
        head['MCP-Protocol-Version'] = version
    if message.get('method') == 'tools/call':
        head['Mcp-Name'] = str(params.get('name', ''))
        head['X-Project'] = mine()
    return post('/mcp', message, head)


def mcp():
    threading.Thread(target=keep_watch, daemon=True).start()
    # The board must never hold up an agent: if it is away, the call says so and the agent goes on.
    sys.stdin.reconfigure(encoding='utf-8')
    sys.stdout.reconfigure(encoding='utf-8', newline='\n')
    for line in sys.stdin:
        if not line.strip():
            continue
        message = json.loads(line)
        status, text = ask(message)
        if message.get('id') is None:
            continue
        try:
            answer = json.loads(text)
        except ValueError:
            answer = {'jsonrpc': '2.0', 'id': message['id'], 'error':
                      {'code': -32000, 'message': f'The board does not answer ({status or "offline"}). Carry on without it.'}}
        print(json.dumps(answer), flush=True)


def call(name, arguments='{}'):
    status, text = ask({'jsonrpc': '2.0', 'id': 1, 'method': 'tools/call', 'params': {'name': name, 'arguments': json.loads(arguments)}})
    if status != 200:
        raise SystemExit(f'The board does not answer ({status or "offline"}): {text[:200]}')
    result = json.loads(text)
    print(result['result']['content'][0]['text'] if 'result' in result else result['error']['message'])
    held = lock()   # an agent without the MCP server is at work here, so this computer has something to report
    if held:
        held.close()
        start('apart', subprocess.DEVNULL).wait()
    raise SystemExit(int(result.get('result', {}).get('isError', True)))


def lock():
    """Held by whoever reports. The system lets go of it when that process ends, however it ends."""
    file = open(HERE/'watch.lock', 'a+b')
    try:
        if WINDOWS:
            import msvcrt
            file.seek(0)
            msvcrt.locking(file.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        file.close()
        return None
    return file


def keep_watch():
    """Starts the report if nobody on this computer sends one. It is a process of its own, tied to this one by its stdin:
    when this one ends, the report goes on only until nobody is at work. T3 ends an agent together with all its
    descendants, so the report is started by a go-between that is gone at once."""
    tied = []
    while True:
        held = lock()
        if held:
            held.close()
            tied = [*tied[-3:], start('apart', subprocess.PIPE)]   # whoever lets go of a pipe ends the report behind it
            tied[-1].wait()
            time.sleep(EVERY/2)
        time.sleep(EVERY/2)


def start(verb, stdin):
    own = dict(creationflags=subprocess.CREATE_NO_WINDOW | subprocess.CREATE_NEW_PROCESS_GROUP) if WINDOWS else dict(start_new_session=True)
    return subprocess.Popen([sys.executable, '-I', '-B', str(Path(__file__).resolve()), verb],
                            stdin=stdin, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, cwd=HERE, **own)


# ---- what goes on here ----

def epoch(iso):
    if not iso:
        return None
    # Python 3.9 reads neither the Z nor other than three or six decimals.
    from datetime import datetime
    return datetime.fromisoformat(re.sub(r'\.(\d+)', lambda m: '.' + m[1][:6].ljust(6, '0'), iso).replace('Z', '+00:00')).timestamp()


def database():
    """T3's own database. Read only and short, so it never holds T3 up."""
    db = sqlite3.connect((T3/'statev2.sqlite').as_uri() + '?mode=ro', uri=True, timeout=5)
    db.execute('pragma query_only = 1')
    return contextlib.closing(db)


def query(sql, *values):
    with database() as db:
        return db.execute(sql, values).fetchall()


def remote(root):
    """owner/name on GitHub. Read from the file, because not every computer has git."""
    try:
        text = (Path(root)/'.git'/'config').read_text(encoding='utf-8')
    except OSError:
        return None
    found = re.search(r'\[remote "origin"\][^\[]*?\burl\s*=\s*\S*github\.com[:/]([\w.-]+/[\w.-]+?)(?:\.git)?\s', text + '\n')
    return found and found[1]


def projects():
    """T3's projects by their ID. One that is worked on from several computers has the same key on all: its repository's name."""
    found = {}
    for id, title, root, icon in query('select project_id, title, workspace_root, project_icon_json from projection_projects where deleted_at is null'):
        repo = remote(root)
        key = repo.split('/')[1].lower() if repo else re.sub(r'[^a-z0-9]+', '-', title.lower()).strip('-') or 'project'
        other = CONF.get('same', {}).get(key)
        # Under another project's key the name is left to the computer that has the project itself.
        found[id] = dict(key=other, root=root) if other else dict(key=key, root=root, name=title, repo=repo, icon=(json.loads(icon) or {}).get('emoji') if icon else None)
    return found


def mine():
    """The project of the thread this runs in, once found out for good."""
    if not hasattr(mine, 'key'):
        try:
            row = query('select project_id from orchestration_v2_projection_threads where thread_id = ?', os.environ.get('T3CODE_THREAD_ID', ''))
            mine.key = projects().get(row[0][0], {}).get('key', '') if row else ''
        except (sqlite3.Error, OSError):
            return ''
    return mine.key


BUSY = ('running', 'starting', 'preparing', 'waiting')
# The turn that runs, else the last one. Messages may queue up behind it, or be taken back before they ran.
THREADS = """
select t.thread_id, t.project_id, t.title, t.created_at, t.updated_at, json_extract(t.payload_json, '$.modelSelection.model'),
  t.archived_at, t.deleted_at, coalesce(json_extract(t.payload_json, '$.lineage.parentThreadId'), json_extract(t.payload_json, '$.delegatedFrom.threadId')),
  (select json_array(status, requested_at) from orchestration_v2_projection_runs r
     where r.thread_id = t.thread_id and status <> 'queued' and not (status = 'cancelled' and json_extract(payload_json, '$.startedAt') is null)
     order by completed_at is null desc, completed_at desc, ordinal desc limit 1),
  (select json_array(status, started_at) from orchestration_v2_projection_subagents s
     where s.child_thread_id = t.thread_id order by updated_at desc limit 1)
from orchestration_v2_projection_threads t
where t.updated_at > ?1 or t.archived_at > ?1 or t.deleted_at > ?1
order by t.updated_at desc limit 300
"""


def threads(known):
    since = time.strftime('%Y-%m-%dT%H:%M:%S', time.gmtime(time.time() - 36*3600))
    found = []
    for id, project, title, created, updated, model, archived, deleted, parent, runs, sub in query(THREADS, since):
        if project not in known or known[project]['key'] in CONF.get('hide', []):
            continue
        native = id.startswith('thread:subagent:')
        turn, began = json.loads((native and sub) or runs or '["", null]')
        state = 'working' if turn in BUSY else {'failed': 'failed', 'interrupted': 'stopped', 'cancelled': 'stopped'}.get(turn, 'idle')
        end = dict(closed=epoch(deleted or archived), how='deleted' if deleted else 'archived') if deleted or archived else {}
        found.append(dict(id=id, project=known[project]['key'], title=None if deleted else title,   # T3 calls it "Deleted thread"
                           parent=parent, model=model or '', native=native, state=state,
                          began=epoch(began), started=epoch(created), changed=epoch(updated), **end))
    return found


class Work:
    """How many steps each agent took in every ten minutes of the last three hours, how full its memory is, and which chat opened
    it. T3's history has gigabytes and no index by time, so each thread is asked by itself, and only for what is new in it."""
    SLOT, SLOTS = 600, 18
    STEPS = """select ordinal, updated_at, type in ('user_message', 'notification', 'checkpoint', 'system_notice')
               from orchestration_v2_projection_turn_items where thread_id = ? and ordinal > ? order by ordinal desc"""
    USED = """select json_extract(payload_json, '$.tokenUsage.usedTokens') used, json_extract(payload_json, '$.tokenUsage.maxTokens')
              from orchestration_v2_projection_provider_turns where thread_id = ? and used is not null order by started_at desc limit 1"""
    # An agent sums up its memory long before it reaches the size T3 names. How long before is seen when it does.
    FULL = """select max(tokens) from (select json_extract(payload_json, '$.beforeTokenCount') tokens
              from orchestration_v2_projection_turn_items where thread_id = ? and type = 'compaction' order by ordinal desc limit 5)"""

    # A chat of its own that another one opened has no parent. Its first message knows who wrote it.
    OPENER = """select coalesce(json_extract(payload_json, '$.senderThreadId'), json_extract(payload_json, '$.linkedSender.threadId'))
                from orchestration_v2_projection_turn_items where thread_id = ? and type = 'user_message' order by ordinal limit 1"""

    def __init__(self):
        self.last, self.steps, self.full, self.known = {}, {}, {}, {}

    def add(self, threads):
        try:
            with database() as db:
                for t in threads:
                    if t['state'] == 'working' or self.known.get(t['id'], [0])[0] != t['changed']:
                        opener = None if t['parent'] else (db.execute(self.OPENER, (t['id'],)).fetchone() or [None])[0]
                        self.known[t['id']] = t['changed'], dict(steps=self.busy(db, t['id']), memory=self.memory(db, t['id']), opener=opener)
                    t.update({k: v for k, v in self.known[t['id']][1].items() if v is not None})
        except sqlite3.Error as e:   # T3 has changed these tables. The rest of the report goes on.
            print(type(e).__name__, e, file=sys.stderr, flush=True)

    def busy(self, db, id):
        first, slots, last = int(time.time()) // self.SLOT - self.SLOTS + 1, self.steps.setdefault(id, {}), self.last.get(id, -1)
        for ordinal, at, other in db.execute(self.STEPS, (id, last)):
            self.last[id] = max(ordinal, self.last.get(id, -1))
            slot = int(epoch(at)) // self.SLOT
            if slot < first:
                break
            slots[slot] = slots.get(slot, 0) + (not other)
        for old in [s for s in slots if s < first or not slots[s]]:
            del slots[old]
        return dict(to=max(slots), of=[slots.get(s, 0) for s in range(min(slots), max(slots) + 1)]) if slots else None

    def memory(self, db, id):
        used, size = db.execute(self.USED, (id,)).fetchone() or (None, None)
        if not used or not size:
            return None
        full = db.execute(self.FULL, (id,)).fetchone()[0]
        if full:
            self.full[size] = full
        return round(min(1, used/(full or self.full.get(size, size))), 2)


class Did:
    """What agents did lately: the names of the files they had to do with, and whether they built, checked, read, looked at
    pictures, searched the web or sent others. From that the board tells what kind of agent it is."""
    LAST = """select type, json_extract(payload_json, '$.fileName'), json_extract(payload_json, '$.input') from orchestration_v2_projection_turn_items
              where thread_id = ? and type in ('command_execution', 'file_change', 'dynamic_tool', 'web_search') order by ordinal desc limit 150"""
    FILE = re.compile(r'([\w-]+)\.(?:tsx?|m?jsx?|rs|py|css|html|sql|swift|sh|toml|glb|blend|kt|cs|cpp|h|go|rb)\b')
    ACTS = [('build', r"write_text|cat >|<<'?E|sed -i|apply_patch|new_string"), ('check', r'test|check|gate|cargo|npm run|curl|build'), ('send', r'subagent|delegate|"prompt"')]

    def __init__(self):
        self.at, self.found = 0, {}

    def look(self, threads):
        if time.time() - self.at >= CLASH/2:
            self.at, self.found = time.time(), {}
            with database() as db:
                for t in threads:
                    if t['state'] == 'working' or not t.get('closed') and t['changed'] > time.time() - 3 * 3600:
                        self.found[t['id']] = self.of(db.execute(self.LAST, (t['id'],)))
        return {id: did for id, did in self.found.items() if did}

    def of(self, items):
        files, acts = {}, {}
        for type, name, text in items:
            text = f'{name or ""} {str(text or "")[:4000]}'
            for file in set(self.FILE.findall(text)):
                files[file] = files.get(file, 0) + 1
            act = 'web' if type == 'web_search' else 'build' if type == 'file_change' else \
                'look' if type == 'dynamic_tool' and re.search(r'\.(png|jpe?g|mp4)\b', text[:400]) else next((act for act, how in self.ACTS if re.search(how, text)), 'read')
            acts[act] = acts.get(act, 0) + 1
        most = sorted(files, key=files.get, reverse=True)[:12]
        # In tenths, or every step would be news.
        tenths = lambda n: {k: round(10 * v/sum(n.values())) for k, v in n.items() if 20 * v >= sum(n.values())}
        return acts and dict(files=tenths({f: files[f] for f in most}), acts=tenths(acts))


def named(text):
    """The issues that a commit's first line names."""
    return [int(n) for n in re.findall(r'(?<![\w/])#([1-9]\d*)\b', text)]


class Clashes:
    """Which files two agents at work are both changing, each in a checkout of their own, and which of them git cannot combine.
    And which issues each of them works on, by the commits made there. T3 does not always know in which checkout somebody
    works. Their commands name it."""
    SAID = """select coalesce(json_extract(payload_json, '$.fileName'), json_extract(payload_json, '$.input')) from orchestration_v2_projection_turn_items
              where thread_id = ? and type in ('command_execution', 'file_change', 'dynamic_tool') order by ordinal desc limit 200"""

    def __init__(self):
        self.at, self.found, self.work = 0, [], []

    def look(self, known, threads):
        if time.time() - self.at >= CLASH and shutil.which('git'):
            self.at, self.found, self.hands = time.time(), [], {}
            chief = {t['id']: t['parent'] for t in threads if t.get('native') and t.get('parent')}
            try:
                for key in {t['project'] for t in threads}:
                    ids = {t['id']: t['state'] == 'working' for t in threads if t['project'] == key and
                           (t['state'] == 'working' or not t.get('native') and not t.get('closed') and t['changed'] > time.time() - 3 * 3600)}
                    roots = {p['root'] for p in known.values() if p['key'] == key and (Path(p['root'])/'.git').exists()}
                    if ids:
                        self.found += [c for root in sorted(roots) for c in self.between(root, ids, chief)]
            except (sqlite3.Error, OSError, subprocess.SubprocessError) as e:
                print(type(e).__name__, e, file=sys.stderr, flush=True)
            # The latest first. "hands" is not in main yet, "made" is all of the last two days.
            self.work = [dict(who=id, hands=list(dict.fromkeys(hands))[:20], made=list(dict.fromkeys(made))[:20]) for id, (hands, made) in sorted(self.hands.items()) if hands or made]
        return self.found

    def git(self, root, *args, **env):
        r = subprocess.run(['git', '-c', 'core.quotepath=off', *args], cwd=root, capture_output=True, encoding='utf-8', errors='replace', timeout=30,
                           env=dict(os.environ, GIT_OPTIONAL_LOCKS='0', **env), creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        return r.returncode, r.stdout.splitlines()

    def between(self, root, ids, chief):
        # Each checkout belongs to whoever names it most often, by its last two folders. T3's own word counts more.
        trees = {}
        for block in '\n'.join(self.git(root, 'worktree', 'list', '--porcelain')[1]).split('\n\n'):
            tree = dict((line + ' ').split(' ', 1) for line in block.splitlines())
            if 'prunable' not in tree and 'HEAD' in tree and Path(tree['worktree'].strip()).is_dir():
                trees['/'.join(Path(tree['worktree'].strip()).parts[-2:])] = tree['worktree'].strip(), tree['HEAD'].strip()
        owner = {}
        with database() as db:
            for id in ids:
                own = db.execute("select json_extract(payload_json, '$.worktreePath') from orchestration_v2_projection_threads where thread_id = ?", (id,)).fetchone()
                times = {'/'.join(Path(own[0]).parts[-2:]): 1000} if own and own[0] else {}
                for text, in db.execute(self.SAID, (id,)):
                    text = re.sub(r'\\+', '/', str(text)[:6000])
                    for tree in trees:
                        if re.search(re.escape(tree) + r'(?![\w.-])', text):
                            times[tree] = times.get(tree, 0) + 1
                for tree, n in times.items():     # somebody at work comes before somebody who has finished
                    if tree in trees and n >= 10 and (ids[id], n) > owner.get(tree, ((False, 0),))[0]:
                        owner[tree] = (ids[id], n), id
        open = {tree: {line[3:].split(' -> ')[-1].strip('"') for line in self.git(trees[tree][0], 'status', '--porcelain', '-uno')[1]} for tree in owner}
        # Only what was committed in that checkout and is not in main counts. A branch also carries what others have done.
        main = self.git(root, 'for-each-ref', '--format=%(refname)', *(f'refs/{at}/{name}' for at in ('heads', 'remotes/origin') for name in ('main', 'master')))[1]
        own = {}
        for tree in owner:
            made = {}
            for line in self.git(trees[tree][0], 'reflog', '--format=%H %ct %gs')[1]:
                sha, at, what = (line + '  ').split(' ', 2)
                if re.match(r'commit(?! \(merge)|rebase', what):
                    made.setdefault(sha, (int(at), what))
            hands, lately = self.hands.setdefault(chief.get(owner[tree][1], owner[tree][1]), ([], []))
            lately += [n for at, what in made.values() if at > time.time() - 2 * 86400 for n in named(what)]
            own[tree] = set(open[tree])
            for line in self.git(root, 'log', '--no-merges', '--name-only', '--format=%x00%H %s', trees[tree][1], '--not', *main)[1] if main else []:
                if line.startswith('\0'):
                    mine = line[1:].split(' ', 1)[0] in made
                    hands += named(line) if mine else []
                elif line and mine:
                    own[tree].add(line)
        store = Path(root, *self.git(root, 'rev-parse', '--git-common-dir')[1][:1])/'objects'
        found = {}
        for a, b in itertools.combinations(sorted(owner), 2):
            if owner[a][1] == owner[b][1] or not (owner[a][0][0] and owner[b][0][0]):
                continue
            one, two = trees[a][1], trees[b][1]
            both = own[a] & own[b]
            # What one has taken over from the other is no clash.
            both &= both and open[a] | open[b] | set(self.git(root, 'diff', '--name-only', one, two)[1])
            if not both:
                continue
            with tempfile.TemporaryDirectory(prefix='try-', dir=HERE) as aside:     # what git writes down while it tries stays out of the repository and on this drive
                code, lines = self.git(root, 'merge-tree', '--write-tree', '--name-only', '--no-messages', one, two,
                                       GIT_OBJECT_DIRECTORY=aside, GIT_ALTERNATE_OBJECT_DIRECTORIES=str(store))
            files, sure = found.setdefault(tuple(sorted((owner[a][1], owner[b][1]))), (set(), set()))
            files |= both
            sure |= both & set(lines[1:]) if code == 1 else set()
        return [dict(who=list(who), files=sorted(files)[:20], sure=sorted(sure)[:20]) for who, (files, sure) in sorted(found.items())]


def jobs():
    """What runs here without being an agent, if a job queue on this computer writes itself down."""
    file = CONF.get('queue')
    if not file:
        return []
    try:
        q = json.loads(Path(file).read_text(encoding='utf-8'))
    except (OSError, ValueError):
        return []
    if time.time() - epoch(q['at']) > 180:
        return []
    names = [f"{j.get('step') or j.get('kind') or 'job'}" + (f" for {j['who']}" if j.get('who') else '') for j in q['running']]
    waiting = len(q['waiting']) + len(q['inbox'])
    return names + ([f'{waiting} waiting'] if waiting else [])


def run(*args, cwd=None):
    return subprocess.run(args, cwd=cwd, text=True, capture_output=True, timeout=30).stdout.strip()


class Releases:
    """On the computer that publishes a project: what git, the release checks and the publisher already know, so that
    nobody has to report it. For projects whose tools/gate.mjs and tools/delivery.py write events.jsonl and ready/*.json
    into the folder "records"."""

    def __init__(self, repo, records, next=None):
        self.repo, self.db, self.next, self.titles, self.asked = Path(repo), Path(records), next, {}, 0
        self.open = []
        self.github = remote(repo)

    def items(self, *range):
        """Issues named by the commits. Those without one are not listed, and what is only begun does not count."""
        subjects = run('git', 'log', '--reverse', '--format=%s', *range, '--', cwd=self.repo)
        subjects = '\n'.join(s for s in subjects.splitlines() if not s.startswith('WIP'))
        numbers = dict.fromkeys(named(subjects))
        if any(n not in self.titles for n in numbers):
            self.ask()
        return [dict(issue=n, title=self.titles.get(n)) for n in numbers]

    def ask(self):
        """What the issues are called on GitHub and which are open, at most every two minutes."""
        if self.github and time.time() - self.asked > 120:
            self.asked = time.time()
            found = json.loads(run('gh', 'issue', 'list', '--repo', self.github, '--state', 'all', '--limit', '2000', '--json', 'number,title,state') or '[]')
            if found:
                self.titles.update({i['number']: i['title'] for i in found})
                self.open = sorted(i['number'] for i in found if i['state'] == 'OPEN')
        return dict(titles={n: self.titles[n] for n in sorted({*sorted(self.titles)[-100:], *self.open} & set(self.titles))}, **(dict(open=self.open) if self.open else {}))

    def look(self, last=3):
        file = self.db/'events.jsonl'
        events = [json.loads(line) for line in file.read_text().splitlines()] if file.exists() else []
        live = [e for e in events if e['event'] == 'live']
        gates = [e for e in events if e['event'] == 'gate' and e['mode'] == '--release']
        shown = []
        for before, e in list(zip([None] + live, live))[-last:]:
            shown.append(dict(version=int(re.match(r'v(\d+)', e['version'])[1]), sha=e['sha'], at=e['at'], checks=e['checks_ms'],
                              publish=e['publish_ms'], items=self.items(e['sha'], '^' + before['sha']) if before else []))
        return dict(live=shown, candidate=self.candidate(live[-1] if live else None, gates), ready=self.ready())

    def ready(self):
        found = []
        for file in (self.db/'ready').glob('*.json'):
            r = json.loads(file.read_text())
            if run('git', 'rev-parse', '--verify', '--quiet', 'refs/heads/' + r['branch'], cwd=self.repo) == r['sha'] and \
                    subprocess.run(['git', 'merge-base', '--is-ancestor', r['sha'], 'main'], cwd=self.repo).returncode:
                found += self.items(r['sha'], '^main') or [dict(title=r['branch'])]
        return found

    def ahead(self, home, base):
        sha = home and Path(home).is_dir() and run('git', 'rev-parse', 'HEAD', cwd=home)
        return sha and sha != base and not subprocess.run(['git', 'merge-base', '--is-ancestor', base, sha], cwd=self.repo).returncode and sha

    def candidate(self, live, gates):
        """The checkout where the release checks run or last ran, as long as it is ahead of what is live. Else the one
        where the next release is put together."""
        running = shipping = None
        for row in run('ps', '-axo', 'pid=,etime=,command=').splitlines():
            pid, took, command = row.split(None, 2)
            if re.search(r'(^|/)node tools/gate\.mjs --release$', command):
                running = (pid, took)
            elif re.search(r'tools/delivery\.py ship\b', command):
                shipping = (pid, took)
        if running:
            home = re.search(r'^n(.+)$', run('lsof', '-a', '-p', running[0], '-d', 'cwd', '-Fn'), re.M)
            home = home and home[1]
        else:
            home = str(Path(gates[-1]['log']).parent.parent) if gates else None
        base = live['sha'] if live else 'main'
        sha = self.ahead(home, base) or not running and self.ahead(self.next, base)
        if not sha:
            return None
        items = self.items(sha, '^' + base)
        checked = next((g for g in reversed(gates) if g['sha'] == sha), None)
        if shipping:
            phase, at = 'deploying', time.time() - seconds(shipping[1])
        elif running:
            phase, at = 'testing', time.time() - seconds(running[1])
        elif checked:
            phase, at = 'passed' if checked['passed'] else 'failed', checked['at']
        else:
            phase, at = 'combining', None
        return dict(sha=sha, phase=phase, at=at, items=items)


def seconds(etime):
    """[[days-]hours:]minutes:seconds"""
    days, _, clock = etime.rpartition('-')
    total = 0
    for part in clock.split(':'):
        total = total*60 + int(part)
    return total + int(days or 0)*86400


def publishers():
    return {key: Releases(**where) for key, where in CONF.get('releases', {}).items()}


def pulse():
    """Says how many seconds ago something was last written into T3's database."""
    db = sqlite3.connect((T3/'statev2.sqlite').as_uri() + '?mode=ro', uri=True, timeout=5)
    last = [None, 0]

    def quiet():
        version = db.execute('pragma data_version').fetchone()[0]
        if version != last[0]:
            last[:] = version, time.time()
        return time.time() - last[1]
    return quiet


def watch(once=False):
    held = once or lock()
    if not held:
        return
    alone = threading.Event()
    if not once:
        sys.stdout = sys.stderr = open(HERE/'watch.log', 'w', buffering=1)
        threading.Thread(target=lambda: (sys.stdin.read(), alone.set()), daemon=True).start()
    this = Path(__file__).stat().st_mtime
    releases, told = publishers(), {}
    last, sent, quiet, busy = None, 0, None, False
    env, work = (T3/'environment-id').read_text().strip(), Work()
    clashes, did = Clashes(), Did()
    while True:
        try:
            known = projects()
            seen = dict(env=env, jobs=jobs(), threads=threads(known))
            work.add(seen['threads'])
            seen['clashes'] = clashes.look(known, seen['threads'])
            seen['work'] = clashes.work
            seen['did'] = did.look(seen['threads'])
            busy = any(t['state'] == 'working' for t in seen['threads'])
            if releases:
                seen['releases'] = {key: r.look() for key, r in releases.items()}
                for key, r in releases.items():
                    if r.ask() != told.get(key):
                        seen['releases'][key].update(r.ask())
            used = {t['project'] for t in seen['threads']} | set(releases)
            seen['projects'] = {p['key']: {k: v for k, v in p.items() if k != 'root'} for p in known.values() if p['key'] in used and 'name' in p}
            key = json.dumps(seen, sort_keys=True)
            if key != last or time.time() - sent > AGAIN:
                seen['load'] = round(os.getloadavg()[0]/os.cpu_count(), 2) if hasattr(os, 'getloadavg') else None
                status, text = post('/api/watch', seen)
                if status == 204:
                    last, sent = key, time.time()
                    told.update({k: {name: r[name] for name in ('titles', 'open') if name in r} for k, r in seen.get('releases', {}).items() if 'titles' in r})
                if status != 204 or once:
                    print(status, text[:200], len(seen['threads']), 'threads in', ', '.join(sorted(used)), flush=True)
        except Exception as e:  # noqa: BLE001  T3 may be restarting, the disk away. Look again.
            print(type(e).__name__, e, file=sys.stderr, flush=True)
        # The agent that started this is gone. The report goes on for the others at work, until T3 has written down how
        # their turns ended.
        if alone.is_set():
            quiet = quiet or pulse()
            if not busy or quiet() > SILENT:
                return
        # A new version of this file: the MCP server starts it.
        if once or Path(__file__).stat().st_mtime != this:
            return
        if alone.is_set():
            time.sleep(EVERY/3)
        elif alone.wait(EVERY):
            time.sleep(EVERY/8)


def history(project):
    everything = publishers()[project].look(last=10000)
    print(post('/api/watch', dict(releases={project: everything}), timeout=60)[0], len(everything['live']), 'releases')


if __name__ == '__main__':
    verbs = {'mcp': mcp, 'watch': lambda *a: watch('--once' in a), 'apart': lambda: start('watch', sys.stdin), 'call': call, 'history': history}
    if len(sys.argv) < 2 or sys.argv[1] not in verbs:
        raise SystemExit(__doc__)
    verbs[sys.argv[1]](*sys.argv[2:])
