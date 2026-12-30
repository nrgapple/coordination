# Coordination

One page that shows what all your coding agents are doing: who works on what, on which computer, for whom, who is in charge, and what goes into the next release. For [T3 Code](https://t3.codes) with several computers and projects, read on a phone or a big screen. Agents report through a small MCP server.

![The page with made-up projects](docs/page.png)

The tree also opens from left to right, on a phone with small cards:

![The same agents as a tree from left to right](docs/tree.png)

| Part | What it is |
| --- | --- |
| `server/` | One Rust program: the page, its data (`/api/state`, `/api/log`), links that show one project to others (`/s/…`), the MCP server (`/mcp`) and what the computers report (`/api/watch`) |
| `web/` | The page. Plain HTML, CSS and JavaScript, built into the program. No build step |
| `agent/coord.py` | The one file on each computer. T3 starts it as an MCP server for its agents. Python only |
| `deploy/` | Everything the server needs, and `deploy/release` |
| `tests/` | See below |

## Where things come from

Most of it nobody has to report. `coord.py` reads T3's own database on each computer every 15 seconds: projects, threads, who started whom, model, working or not, how busy in the last three hours, how full its memory is, archived or deleted. It also looks into the checkouts of those at work: when two of them change the same file and git cannot combine it, the page warns until both agents have been told, which happens with the answer to their next report. It also counts the work on branches that is in no release yet. For a project that is published with a release script it can also read what git, the checks and the publisher leave behind. It only reads.

**Nothing is installed to run in the background.** T3 starts `coord.py mcp` for each agent. The first one on a computer also starts the report, a process of its own that is tied to it. It goes on as long as an agent is open or at work, says how the last turn ended, and ends. When T3 itself is gone it ends within 15 minutes. With no agent at work nothing runs. The only trace is the entry `coordination` in T3's MCP settings.

What cannot be seen from outside, agents say themselves through three tools:

- `now`: one line on what it is doing, an icon for the kind of work it does (asked for once, and again when the work has changed), the same in two to four words for the small cards, whether it is stuck, whom it waits for (`waits_for`), and what it is in charge of (`coordinator: "releases"`). Several agents can each be in charge of something. Whoever takes a thing over takes it from the one before.
- `release`: plans what goes into a release, adds a note, moves it on.
- `board`: the page as text, or everything about one agent (`A12`) or release (`v54`), or all that happened (`log`), or the icons to pick from (`icons`).

An agent is known by its number on the page (`A12`) and by its T3 thread ID. A project goes by the name of its GitHub repository, else of its T3 project, so the same project on two computers is one.

## The log

Every change to an agent, a release, an item, a project or a computer is written into the table `log` by triggers: when it happened, when it was noted, by whom, what it was and what it is. The table refuses changes and deletions. What disappears from the board, or is archived or deleted in T3, stays there. On the page it is under "What happened" and "Everything that happened".

## Setting it up

The server needs Linux, PostgreSQL with a role and database `coordination`, Caddy, and [OAuth2 Proxy](https://oauth2-proxy.github.io/oauth2-proxy/) for signing in. The proxy guards port 8800, which only the server itself reaches, and passes the Google account on in `X-Forwarded-Email`. The page then gets its own cookie for 30 days through a code that works once. The public address never trusts a header about who somebody is.

1. Put `OWNER=` and the account that may sign in into `/etc/coordination.env` on the server.
2. Copy `deploy/deploy.env.example` to `~/.coordination/deploy.env` on the computer you publish from and fill it in.
3. `deploy/release`
4. Give each computer a key, and set it up as in [agent/README.md](agent/README.md):

```sh
sudo runuser -u coordination -- env $(sudo cat /etc/coordination.env) /opt/coordination/bin/coordination key mini "Mac mini" mini
```

That prints the key once and ends an older one. The database keeps only its hash. The last word is the picture: `mini`, `laptop` or `tower`.

`server/src/schema.sql` runs at every start, so a new column goes in there with `add column if not exists`. A dump is kept for each day of the week in `/var/backups/coordination`.

## Working on it

```sh
deploy/release check          # the server's tests in an empty database on the server, with what lies here
tests/watch.py                # the report: one per computer, also after a kill, and none without an agent
tests/safari                  # on a Mac: does the page stay where it was scrolled when something changes
tests/fold                    # on a Mac, in an iPhone's engine: does it recover when folding the phone leaves it magnified
tests/look 390 844 out.png    # a photo of the page with made-up data. 858 578 is an unfolded iPhone in Safari
tests/look 858 578 - --taps   # taps through the page and prints what worked
deploy/release                # tests, then installs what is on main and pushed
```

`deploy/release` works only from a clean `main` that is the same on GitHub, and goes back to the program before if the new one does not answer.

Icons: [Phosphor](https://phosphoricons.com), MIT. The font in link pictures: [Inter](https://rsms.me/inter/), SIL Open Font License (`server/fonts/LICENSE`).
The marks of Claude and OpenAI are from [Simple Icons](https://simpleicons.org) and belong to Anthropic and OpenAI.
