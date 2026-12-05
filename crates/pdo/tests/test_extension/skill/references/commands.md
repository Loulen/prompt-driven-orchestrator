# Commands of `pdo ext test`

| Command | stdout | stderr | Exit code |
|---|---|---|---|
| `echo <words…>` | the words, space-separated | `actor: <actor>` | 0 |
| `cat` | the standard input | `actor: <actor>` | 0 |
| `exit <code>` | nothing | `actor: <actor>` | `<code>` |
| `merge <run-id>` | the Run's État de fusion as `Host::run_merge_state` reads it, JSON (`null` for a Run the core does not know) | nothing | 0 |
| `names <run-id>` | the Run's names as `Host::run_names` reads them, JSON `{name, nodes}` (archived Runs included; `null` for a Run the core does not know or forgot) | nothing | 0 |
| `panic` | nothing | nothing | 1 (the extension failed) |
| anything else | nothing | `unknown command` | 2 |
