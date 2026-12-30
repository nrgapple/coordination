#!/usr/bin/env python3
"""Puts the page and a state into one file that opens without the server.

  tests/page.py OUT.html [STATE.json] [--at HASH] [--open KEY,KEY] [--keep KEY=VALUE,…] [--slow all or log] [--guest] [--nudge [all-]waiting|heard|answered] [--press SELECTOR,SELECTOR] [--taps]

Without a state it is a made-up busy evening: a stuck agent, checks running, a computer that went quiet.
HASH is what is looked at: orchard, orchard/releases, all. KEY is what is unfolded: A3, v53, history.
--keep sets what the reader chose before: finished=0, 3 or 24, subagents=0, across=1, details=0, doing=1, side=open or shut.
--slow shows the page while the server has not answered yet, for everything or for what happened.
"""
import json
import re
import sys
import time
from pathlib import Path

WEB = Path(__file__).resolve().parent.parent/'web'


def evening():
    t = int(time.time())

    def agent(n, machine, title, state='working', model='claude-opus-5-6', parent=None, ago=40, project='orchard', **more):
        return dict(n=n, id=f'thread-{n:04}', project=project, machine=machine, title=title, native=False, model=model, state=state, issues=[], parent=parent and f'thread-{parent:04}',
                    began=t - ago*60, started=t - ago*60 - 900, changed=t - 20 if state == 'working' else t - ago*60, **{'said': t - 200, **more})
    agents = [
        agent(5, 'mini', 'Next release', leads='releases', short='Putting v55 together', now='Putting v55 together: both maps are in, waiting for the harvest clips', detail='Next: merge A4, run the release checks on the laptop, publish.\nv56 gets the new music.', ago=175),
        agent(3, 'mini', 'Maps: open the hill farm and the river orchard', parent=5, short='Tracing the light', now='Tracing the light of both maps', uses='pc', ago=172) | dict(issues=[15, 86]),
        agent(4, 'mini', 'Harvest animations: ladders, baskets and the last hand-made moves', parent=5, flag='blocked', short='Which basket clip?', now='Two basket clips fit equally well. Which one should stay?', uses='pc', ago=96) | dict(issues=[102]),
        agent(12, 'mini', 'Fresh eyes on thirteen pictures', parent=3, model='claude-haiku-5-5', now=None, ago=3) | dict(native=True),
        agent(13, 'mini', 'Look up how old barns were built', parent=3, model='claude-haiku-5-5', state='idle', now=None, ago=50) | dict(native=True),
        agent(1, 'mini', 'Sound and music', leads='sound', short='Recording rain', now='Listening to the rain on three kinds of roof', ago=60) | dict(issues=[61]),
        agent(21, 'air', 'Record footsteps on gravel', parent=1, now='Take 4 of 6', waits=1, ago=9),
        agent(22, 'mini', 'What the radio says about the weather', parent=5, state='idle', flag='blocked', short='Is the voice right?', now='All forecasts are recorded. They wait for somebody to listen', detail='Open: is the voice right?', said=t - 9000, ago=150) | dict(issues=[48]),
        agent(2, 'mini', 'How trees grow over a season', model='gpt-6.3-astra', now=None, ago=33),
        agent(8, 'mini', 'Main menu and settings', parent=5, state='idle', flag='done', short='Menu fits everywhere', now='Done: the menu fits on all sizes, checked on three phones. Open: the sound when it closes', ago=140),
        *[agent(160 + i, 'mini', title, parent=5, model='claude-sonnet-5-6', state='idle', flag='done', now='Nothing to change, looked at on both maps', ago=70 + 25*i) for i, title in enumerate(
            ['Shadows under the ladders', 'Look at last night\'s film', 'Baskets that fit on the cart', 'Read what the checks said', 'Names for the new maps'])],
        agent(70, 'mini', 'Old draft of the river', parent=3, state='idle', now=None, ago=600, closed=t - 30000, how='deleted'),
        agent(10, 'mini', 'Research: how orchards are watered', model='gpt-6.3-astra', state='idle', ago=300),
        agent(20, 'air', 'Release checks', parent=5, short='Running the checks', now='Cameras and maps passed, animations running', waits=3, ago=4),
        agent(30, 'pc', 'Cut the ladder clip', parent=4, model='gpt-6.3-astra', now='Solving take 3 of 7', ago=22),
        agent(31, 'pc', 'Bake the light of the hill farm', parent=3, state='failed', now='Blender ran out of memory', ago=12),
        agent(40, 'mini', 'Front page for the weekend', project='gazette', now='Writing three headlines to choose from', ago=6),
        agent(41, 'mini', 'Print layout', project='gazette', state='idle', flag='done', now='Done: fits on two pages', ago=400),
        agent(50, 'air', 'Shopping list by aisle', project='recipes', state='idle', now=None, ago=700),
    ]
    # How busy they were in the last three hours, and how full the memory of those is of which it is known.
    for a in agents:
        k, ago = a['n'], (t - a['began'])//600 if a['state'] == 'working' else (t - a['changed'])//600
        if a['state'] == 'working' or ago < 18:
            of = [(k*37 + i*i*13 + i*29) % 61 + (i*k) % 23 for i in range(18 if a['state'] == 'working' and ago > 17 else max(1, min(18, ago + 1)))]
            a['steps'] = dict(to=t//600 - (0 if a['state'] == 'working' else ago), of=of)
        if not a['native']:
            a['memory'] = (k*31 % 90)/100
    byn = {a['n']: a for a in agents}
    # What kind of agent each is, as kinds.rs finds it.
    for icon, name, tone, does, who in [('rocket-launch', 'Releases', 'ship', 'checking', [5, 20]), ('map-trifold', 'Places and maps', 'look', 'building and checking', [3, 70]), ('person-simple-run', 'Movement', 'motion', 'reading', [4]),
                                        ('eye', 'Fresh eyes', 'study', 'looking at pictures', [12, 160, 161, 163]), ('book-open-text', 'Reading up', 'study', 'searching the web', [13, 10]), ('microphone-stage', 'Voices and sound', 'talk', 'building', [1, 21]),
                                        ('tree', 'Tree', 'talk', '', [2]), ('layout', 'Pages and screens', 'build', 'building', [8, 41]), ('film-strip', 'Motion from film', 'motion', 'checking', [30]), ('sun', 'Light', 'look', 'building', [31]),
                                        ('newspaper', 'News', 'talk', 'building', [40]), ('basket', 'Basket', 'talk', '', [50, 162]), ('chat-circle-dots', '', 'talk', '', [164]), ('radio', 'Radio', 'talk', '', [22])]:
        for n in who:
            byn[n]['kind'] = dict(icon=icon, name=name, tone=tone, does=does)
    byn[2]['steps'] = dict(to=t//600 - 5, of=[12, 48, 40, 66, 21, 9])     # says it works, but does nothing
    byn[5]['memory'] = .93
    byn[2]['opener'] = 'an older chat'
    done = [dict(issue=86, title='Open the hill farm and the river orchard', state='merged', agent=3), dict(issue=60, title='The dog looks where it is going before it runs', state='merged')]
    items = [dict(issue=54, title='New music for the harvest', state='ready', agent=1), dict(issue=102, title='Harvest animations: ladders, baskets and the last hand-made moves', state='working', agent=4, missed=[50, 52, 53, 54, 55]),
             dict(title='Shorter pause between two days', state='planned', missed=[47, 48, 49, 50, 51, 52, 53, 54, 55]),
             dict(issue=61, title='Rain on three kinds of roof', state='working', agent=1, found=True), dict(issue=15, title='A river that freezes in winter', state='working', agent=3, found=True, missed=[54, 55])]
    live = [dict(project='orchard', version=54 - i, phase='live', since=t - 3600*(1 + i*5), live_at=t - 3600*(1 + i*5), checks=391459 - i*9000, passed=t - 3600*(1 + i*5) - 25 - i*40, sha='996b513042',
                 items=[dict(issue=47 + k, title=['Neighbours come over to help when a storm is on its way', 'The radio says what the weather will be', 'Baskets as large as real ones'][k % 3], state='live') for k in range((i*2 + 3) % 5)]) for i in range(20)]
    return dict(now=t, agents=sorted(agents, key=lambda a: a['n']), projects=[
        dict(key='gazette', name='Village Gazette', repo='example/gazette'), dict(key='orchard', name='Orchard', repo='example/orchard'), dict(key='recipes', name='Recipes', icon='🍲')],
        machines=[
        dict(id='mini', name='Mac mini', kind='mini', env='env-mini', seen=t - 5, load=.24, jobs=[], clashes=[dict(who=['thread-0003', 'thread-0005'], files=['src/maps/hill.rs', 'src/light.rs'], sure=['src/maps/hill.rs'])]),
        dict(id='air', name='MacBook Air', kind='laptop', env='env-air', seen=t - 9, load=.81, jobs=['animations for v55', 'cameras for v55', 'fences for maps', '2 waiting']),
        dict(id='pc', name='Workstation', kind='tower', env='env-pc', seen=t - 700, load=.4, jobs=[])],
        releases=[dict(project='orchard', version=56, phase='planned', since=t - 4000, items=items),
                  dict(project='orchard', version=55, phase='testing', fixed=True, since=t - 190, tested=t - 190, note='Two new maps. Goes out tonight if the checks pass.', items=done)] + live,
        branches=[dict(project='orchard', name='feat/lanterns-62', ahead=16, behind=41, since=t - 190000, last=t - 1300, issues=[62], title='Lanterns along the paths at night', loose=3, agent=4),
                  dict(project='orchard', name='feat/rain-on-the-roof', ahead=5, behind=12, since=t - 90000, last=t - 40000, issues=[], loose=0, agent=1),
                  dict(project='orchard', name='try/snow', ahead=0, behind=3, issues=[], loose=12, agent=2),
                  dict(project='orchard', name='feat/well-31', ahead=2, behind=260, since=t - 150000, last=t - 20000, issues=[31], title='The old well can be used', loose=0),
                  dict(project='orchard', name='feat/scarecrow', ahead=1, behind=4, since=t - 9000, last=t - 9000, issues=[], says='A scarecrow that turns with the wind', loose=0),
                  dict(project='orchard', name='keep/well-31', ahead=1, behind=270, since=t - 160000, last=t - 30000, issues=[31], title='The old well can be used', loose=0),
                  dict(project='orchard', name='feat/harvest-102', ahead=7, behind=2, since=t - 9000, last=t - 600, issues=[102], title='Harvest animations: ladders, baskets and the last hand-made moves', loose=0, agent=4),
                  dict(project='orchard', name='keep/radio-48', ahead=1, behind=9, since=t - 90000, last=t - 80000, issues=[48], title='The radio says what the weather will be', loose=0),
                  dict(project='orchard', name='keep/gate-9', ahead=2, behind=9, since=t - 90000, last=t - 80000, issues=[9], title='The gate squeaks', loose=0, closed=True),
                  dict(project='orchard', name='keep/dog-60', ahead=1, behind=9, since=t - 7000, last=t - 7000, issues=[60], title='The dog looks where it is going before it runs', loose=0),
                  dict(project='orchard', name='try/kites', ahead=0, behind=30, issues=[], loose=2),
                  *(dict(project='orchard', name=f'feat/{name}', ahead=n, behind=300 + 90 * n, since=t - 86400 * (5 + n), last=t - 86400 * (3 + n), issues=[], loose=0) for n, name in enumerate(['geese', 'cider-press', 'fences-2', 'a-very-long-name-of-something-that-nobody-remembers'], 1))])


def guest(state, key):
    """What the server gives to whoever has a link, see guest.rs."""
    ours = [a for a in state['agents'] if a['project'] == key]
    names = {a['id']: f"A{a['n']}" for a in ours}
    return dict(now=state['now'], until=state['now'] + 80000, projects=[{k: v for k, v in p.items() if k != 'repo'} for p in state['projects'] if p['key'] == key],
                agents=[{**a, 'id': names[a['id']], 'parent': names.get(a.get('parent')), **({'opener': 'another'} if a.get('opener') else {})} for a in ours],
                machines=[{**{k: v for k, v in m.items() if k != 'env'}, 'clashes': [{**c, 'who': [names[w] for w in c['who']]} for c in m.get('clashes', []) if all(w in names for w in c['who'])]} for m in state['machines']],
                releases=[r for r in state['releases'] if r['project'] == key], branches=[b for b in state['branches'] if b['project'] == key])


def pictures(state):
    names = {'git-branch', *(a['kind']['icon'] for a in state['agents'] if a.get('kind'))}
    lines = (line.split('|', 2) for line in (WEB.parent/'server/src/icons.txt').read_text().splitlines()[1:])
    return {name: f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 256 256">{inside}</svg>' for name, _, inside in lines if name in names}


def log():
    t = int(time.time())
    rows = [(200, 'A5', 'agent', '“Putting v55 together: both maps are in, waiting for the harvest clips”'), (900, 'A5', 'release', 'In testing. commit 996b513042'), (2400, 'A5', 'agent', '“Published v54”'),
            (2500, 'mini', 'agent', 'Started working'), (4100, 'A5', 'item', 'Taken out: #61 Rain on three kinds of roof'), (5200, 'A5', 'agent', 'In charge of releases. “Release checks for v54”'),
            (90000, 'mini', 'agent', 'Its turn failed'), (99000, 'mini', 'agent', 'Started')]
    return [dict(id=100 - i, at=t - ago, who=who, project='orchard', thing='A5' if kind == 'agent' else 'v55', kind=kind, name='Next release' if kind == 'agent' else None, text=text) for i, (ago, who, kind, text) in enumerate(rows)]


def main():
    args = sys.argv[1:]
    folded = json.dumps(args.pop(args.index('--open') + 1).split(',')) if '--open' in args else '[]'
    where = args.pop(args.index('--at') + 1) if '--at' in args else 'orchard'
    chosen = dict(pair.split('=') for pair in args.pop(args.index('--keep') + 1).split(',')) if '--keep' in args else {}
    press = args.pop(args.index('--press') + 1).split(',') if '--press' in args else []
    slow = args.pop(args.index('--slow') + 1) if '--slow' in args else ''
    how = args.pop(args.index('--nudge') + 1) if '--nudge' in args else ''
    out, *state = [a for a in args if not a.startswith('--')]
    state = json.loads(Path(state[0]).read_text()) if state else evening()
    state['now'] = int(time.time()) if not state.get('now') else state['now']
    if how:     # waiting, heard or answered, about what is left alone or about all
        t, general, how = state['now'], how.startswith('all-'), how.removeprefix('all-')
        state['nudges'] = [dict(id=7, project='orchard', older=6, made=t - 400, about=[dict(name='feat/scarecrow', ahead=1), dict(name='feat/well-31', issue=31, title='The old well can be used', ahead=2)], general=general,
                                **(dict(agent=5, heard=t - 240) if how != 'waiting' else {}),
                                **(dict(answer='#31: went out with v54, this is a copy. I am taking it away.\nScarecrow: waits for new cloth. A3 does it tomorrow, for v56.', answered=t - 60) if how == 'answered' else {}))]
    if '--guest' in args:
        state = guest(state, where.split('/')[0])
    else:
        state.setdefault('shares', [dict(project='orchard', until=state['now'] + 70000)])
    html, css, js = ((WEB/name).read_text() for name in ('index.html', 'app.css', 'app.js'))
    head, rest = html.split('  <link rel="icon"')
    if '--guest' in args:     # as the server does it
        rest = re.sub('<!--owner-->.*?<!--/owner-->', '', rest, flags=re.S).replace('<body>', '<body data-guest>')
    body = rest[rest.index('</head>'):].replace('{{home}}', '<a href="#all">Infra</a>').replace('/icon.svg?v={{v}}', 'data:image/svg+xml,' + (WEB/'icon.svg').read_text().replace('"', "'").replace('#', '%23'))
    stub = f'''const FIXTURE = {json.dumps(state).replace("</", "<\\/")}
const LOG = {json.dumps(log())}
const PICTURES = {json.dumps(pictures(state)).replace('</', '<' + chr(92) + '/')}
const NUDGED = []
const nudging = (url, how) => {{   // as the server does it
  const all = FIXTURE.nudges ||= [], body = how.body && JSON.parse(how.body); NUDGED.push([how.method, url, how.body].filter(Boolean).join(" "))
  if (how.method === "DELETE") return new Response(null, {{status: all[0]?.heard ? 409 : (all.length = 0, 204)}})
  if (body.seen) {{ all.length = 0; return new Response(null, {{status: 204}}) }}
  const of = body.agent && FIXTURE.agents.find(a => a.n === body.agent && a.flag === "blocked"); if (body.agent && !of) return new Response(null, {{status: 404}})
  if (of) {{ all.push({{id: 7, project: body.project, older: 0, made: FIXTURE.now, about: [{{stuck: of.n, title: of.title}}]}}); return new Response('{{"id": 7}}') }}
  const some = (body.picked || []).map(p => ({{issue: p.issue, title: p.title || p.branch || ""}})), names = [...body.branches || [], ...body.working || []]
  all.push({{id: 7, project: body.project, older: 0, general: !!body.working, made: FIXTURE.now, about: [...some, ...FIXTURE.branches.filter(b => names.includes(b.name)).map(b => ({{name: b.name, issue: b.issues[0], title: b.title, ahead: b.ahead}}))]}})
  return new Response('{{"id": 7}}')
}}
fetch = async (url, how) => url.includes("/api/nudge") ? nudging(url, how) : url.startsWith("/i/") ? new Response(PICTURES[url.slice(3)]) : url.includes("/api/share") ? new Response(how.method === "DELETE" ? (FIXTURE.shares = [], null) : (FIXTURE.shares.push({{project: JSON.parse(how.body).project, until: FIXTURE.now + 86400}}), '{{"path": "/s/0123456789abcdef0123456789abcdef01234567"}}'), {{status: how.method === "DELETE" ? 204 : 200}}) : {json.dumps(slow)} && ({json.dumps(slow)} === "all" || url.includes("/api/log")) ? new Promise(() => {{}}) : new Response(JSON.stringify(url.includes("/api/log") ? LOG : FIXTURE), {{headers: {{etag: "x"}}}})
const CHOSEN = {json.dumps(chosen)}
Object.defineProperty(window, "localStorage", {{value: {{getItem: k => CHOSEN[k] ?? null, setItem: (k, v) => {{ CHOSEN[k] = v }}}}}})
history.replaceState = () => {{}}
location.hash = {json.dumps(where)}'''
    js = js.replace('const opened = new Set() ', f'const opened = new Set({folded}) ')
    if '--taps' in args:
        js += '\n' + (Path(__file__).parent/'taps.js').read_text()
    js += ''.join(f'\nsetTimeout(() => document.querySelector({json.dumps(p)}).click(), {300 * i})' for i, p in enumerate(press, 1))
    Path(out).write_text(f'{head}<style>{css}</style>{body.replace("</body>", f"<script>{stub}</script><script>{js}</script></body>")}')


main()
