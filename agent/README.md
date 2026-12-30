# On a computer

`coord.py` needs Python 3.9 or newer and nothing else. It stands in its own folder, such as `~/.coordination`, with two files:

- `key`: the computer's API key, one line, readable only by its user
- `config.json`:

```json
{
  "url": "https://coordination.example"
}
```

These may be added:

| Entry | What it does |
| --- | --- |
| `"same": {"hill-farm-worker": "hill-farm"}` | Counts one project here as another. For a folder without a GitHub remote that belongs to one with it |
| `"hide": ["diary"]` | Projects that stay off the board. Nothing of them is sent |
| `"t3": "/path"` | T3's userdata folder, if it is not `~/.t3/userdata` |
| `"queue": "/path/to/queue.json"` | A job queue's own list: `{"at", "running": [{"step", "who"}], "waiting": [], "inbox": []}` |
| `"releases": {"hill-farm": {"repo": "/path", "records": "/path", "next": "/path"}}` | Only where that project is published. See `Releases` in `coord.py` |

Then add it to T3's MCP servers for the whole computer, under the name `coordination`: the command is Python, the arguments are the path of `coord.py` and `mcp`. Agents have it from their next turn on.

Try it with `coord.py watch --once`, which prints 204, and `coord.py call board '{"project": "all"}'`. While agents run, `watch.log` holds what went wrong with the report, and is empty if nothing did.

## A new coord.py

Copy it over the old one. The report starts again with it within half a minute by itself.

## Taking it off a computer

Remove `coordination` from T3's MCP servers and delete the folder. There is nothing else.
