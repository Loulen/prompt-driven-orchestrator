# Starter pipelines

Five pipelines a team can start from, built for its repository by an agent it talks with in PDO.

| Pipeline | What it does | Its input |
|---|---|---|
| `simple-conversation` | One agent you talk with in the repository | A request, or nothing |
| `pr-review` | Questions you on a merge request's intent, reviews and tests it, drafts the answer | Merge request links |
| `simple-bugfix` | Reproduces a bug, fixes it at its root cause, checks it on the running app, ships | A bug report or ticket |
| `implement-loop` | Implements a ticket, tests it as a user would, loops until it passes, ships | A ticket |
| `grill-orchestrate` | Grills a user story into tickets, designs the UI, launches one `implement-loop` per ticket, lets you validate the story | A user story |

They follow the PDSF method when the repository has its skills, and work without them otherwise.

## Before you start

- **PDO runs** on your machine (`pdo daemon`, then <http://localhost:5172>) or on a shared
  instance; the `pdo` CLI reaches it through `PDO_DAEMON_URL`.
- **The agent's harness is logged in** on the machine that runs the Runs (`claude`, `opencode`…).
  The first time it opens your repository, Claude Code asks whether you trust the folder: answer
  it in the node's terminal, or open the repository once with `claude` beforehand.
- **Your code host's CLI is logged in** (`glab auth status`, `gh auth status`), and git can push
  to the repository: the pipelines open merge requests and read tickets with it. PDO does not set
  up these accesses.
- **PDSF, if you use it**, is installed in the repository first (`install.sh`, then
  `/build-factory`): the setup reads what `/build-factory` wrote.
- `python3` and `zip` are installed.

## Set up

```bash
scripts/starter-pipelines/init-pdo-pipelines.sh <path to your repository>
```

The script imports the `setup-starter-pipelines` pipeline and launches it on your repository. Open
PDO, select the Run « Set up starter pipelines », and talk with the agent in its node: it reads
the repository, proposes how to fill each project-specific part of the prompts, checks them with
you, imports the pipelines and makes them available. Its output lists them, with the order to try
them in.

Running the script again replaces the setup pipeline and its skill; the pipelines a previous Run
created stay, and you change them on their canvas.

## How it is made

- `skill/pdo-starter-pipelines/templates/`: the five pipelines as PDO portable documents. Their
  structure and layout are fixed; their prompts hold blanks written `{{name}}`.
- `skill/pdo-starter-pipelines/SKILL.md`: how the agent finds each blank's value and checks it with
  you.
- `skill/pdo-starter-pipelines/fill.py`: writes the values into the templates, and refuses a
  missing one.
- `setup-starter-pipelines.yaml`: the one-node pipeline the script launches.
