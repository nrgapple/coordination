# Notes for whoever works on this next

- This repository is public. No names, addresses, hosts, keys, paths of a home folder or titles of real projects, also not in tests, pictures, commit messages or issues. The owner's own setup (computers, IDs, how to reach them) is in `~/.coordination/NOTES.md` on the computer this is published from. Read it before changing anything there.
- The server runs only what is merged to `main` and pushed, through `deploy/release`, which checks both. Never copy files to it by hand.
- Judge the page at three sizes: 390 × 844, 858 × 578 (an unfolded iPhone, wide but low) and 1440 × 900. `tests/look` photographs them with made-up data, a stuck agent and running checks included.
- The colours are Dracula. Greys and the soft red are lighter than the originals, for small text.
- Keep the page calm: one row of filters, one menu, Agents and Releases as the only two views. On a wide screen the views and the computers stand in the line with the name. Projects are switched in the panel on the left.
- A redraw changes only what differs (`put`, `match`). Never swap whole parts: Safari then jumps to the top. `tests/safari` checks it in Safari's own engine on a Mac, because Chrome does not do that.
- Whatever is still loading shows its outline (`outline`, `bone` in `web/app.js`), never a word or a wheel. `tests/look … --slow all` and `--slow log` show it.
- The tree from left to right has two sizes: with details, and small cards that show the status and either the title of the chat or what the agent is doing in a few words. New facts go into the details.
- The lines of the tree are one picture under the cards (`wires` in `web/app.js`), measured after every redraw. Whatever moves a card has to be seen by it: `--taps` checks that each line still ends at its card. Green leads to somebody at work, red to somebody stuck, orange to somebody nobody hears from. The colours mean nothing else there.
- The ring around a dot is how full an agent's memory is, up to where it sums it up, which is far below the size T3 names. The bars are its steps in every ten minutes of three hours. Neither goes into the log.
- The page scrolls as one. No frame with panes that scroll by themselves: Safari on a phone moves the frame instead and nothing scrolls any more. Only the tree from left to right scrolls sideways. `--taps` checks both.
- The page is read only. Whatever is in a blue pill is copied by a tap. Keep that the only meaning of a pill.
- What agents see has to stay small: the three tools together are under 3700 characters (`tests/api.py` checks), answers are one line. If it can be found out from outside, no agent should have to report it.
- Nothing may be installed to run in the background. The owner wants it to go away with T3 and to be found in its settings. `tests/watch.py` checks that the report ends with the last agent.
- Everything that changes is written to the table `log` by its triggers, with time and who. A new table that people see needs its trigger in `schema.sql` and its words in `log.rs`. Nothing is ever taken out of the log.
- `coord.py` reads T3's database read-only. Its history has gigabytes and no index by time: ask for one thread by its ordinal (`Work`), a search over all of it takes half a minute. T3 may change its tables with an update: then `projects()`, `threads()` and `Work` are the place, and `tests/watch.py` has the same tables in small.
- The server has 1 GB of memory for everything. The service may take 96 MB, PostgreSQL is set up small. No further services for this.
- Say what you are doing with the MCP tool `now`. This project is on its own board.
