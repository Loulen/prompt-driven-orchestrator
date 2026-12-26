# Terminal pane

Every node session, shell and manager runs in tmux; the web terminal pane attaches to it, so you
can watch an agent, type into its session, or take over.

## Copy and paste in the terminal pane

Selection happens in the browser, so copy and paste work over plain `http://<host>:<port>` too: no https or `localhost` is required (#772).

| Action | How |
| --- | --- |
| Select | Drag with the mouse (Shift+drag and Option+drag on macOS also work) |
| Copy | Ctrl+Shift+C, Ctrl+C while text is selected, or the copy button in the pane toolbar |
| Paste | Ctrl+Shift+V, Ctrl+V, or right-click |
| Scroll tmux scrollback | Mouse wheel (forwarded to tmux) |

Typing or pasting while the terminal is scrolled up takes it back to the end, and the program gets the whole text. The arrows, PageUp, PageDown, Home and End scroll; the first Escape or Ctrl+C only goes back to the end, the next one reaches the program (with tmux's vi keys, which tmux picks when `EDITOR` or `VISUAL` names vi, Escape stays scrolled up: use Ctrl+C). The Chat view's **Interrupt** always reaches the agent, scrolled up or not. What PDO writes itself (a reply from the Conversation, a message to the agent) also takes the terminal back to the end.

Ctrl+C without a selection still interrupts the program in the pane. On macOS use Cmd instead of Ctrl.

If the pane shows `disconnected` on a remote origin, the daemon rejected the WebSocket origin: add it to `PDO_ALLOWED_WS_ORIGINS` (see [reverse-proxy.md](reverse-proxy.md)).

If the connection of a live pane falls (network cut, proxy, daemon restart), the pane is veiled with `Terminal connection closed` and a **Reconnect** button, which reopens the same terminal without leaving the node. A connection that stops answering without closing (laptop asleep, Wi-Fi gone behind a proxy) counts as fallen too: the daemon beats every terminal socket every 10 s, and the pane is veiled after 30 s without a beat, or as soon as the browser reports it is offline. While veiled, the pane reattaches on its own once the daemon answers again (it asks about 1 s later, then twice as long each time up to about 30 s), and at once when the browser tab shows again or the network comes back. A node that finishes while you watch is not veiled: its session ends on purpose.

## Shared terminal: one pilot, spectators

When two browsers show the same terminal (node, Manager, support agent or Run shell), only one of them pilots it (#867, [ADR-0075](../adr/0075-un-terminal-partage-n-a-qu-un-pilote-qui-seul-pese-sur-la-taille.md)). This stops the flicker of a tmux window resized by each browser in turn.

| Role | Who | What it sees and can do |
| --- | --- | --- |
| Pilot | The first browser to open the terminal | Its window size sets the terminal size, and only its keystrokes reach the session. An eye with a number above the terminal shows how many other browsers are watching. |
| Spectator | Every other browser | Read-only: keystrokes are not sent, and hovering the terminal says so. It shows the pilot's whole screen at the pilot's columns × rows, with the font reduced to fit (below a readability floor, the area scrolls). It cannot lift a declared wait: on a node waiting for an answer, the banner says to take control to reply. |
| Solo | A browser alone on the terminal, or several tabs of one browser | Nothing changes and nothing is shown. Tabs of one browser share its identity (kept in `localStorage`) and all type and resize as before. |

A spectator **takes control** with the hand icon above the terminal (**Take control**), with no confirmation. It becomes the pilot: the terminal takes its window size, at the normal font, and its keystrokes reach the session. The former pilot becomes a spectator, reads **Another browser took control** for a few seconds, and gets the hand icon in turn. Control is held per terminal: taking one does not change your role on another.

When the pilot closes the terminal, the first browser to have arrived among the others takes over. If only one browser is left, it is solo again, with the normal size and font.

### Watching without the right to type

With an extension of rights, someone who may read a session but not attach to it (a Reader of
the Run's Projet, for example) still opens its terminal: they watch it. The bar reads
**Watching**, with **Take control** greyed out; hovering it, or the terminal, says why they
can't type (« Read-only — you can't type in this terminal. » followed by the reason). Their
keystrokes never reach the session, the hand never comes to them, even when they are alone on the
terminal, and **Import** and **Detach to OS terminal** are not offered. When their rights
change, **Take control** comes back at the next connection.

A direct `tmux attach` (over SSH) and **Detach to OS terminal** open ordinary tmux clients outside these roles: they still weigh on the window size and can type.


## Reply to the agent from the panel

Under the **Conversation** and **Terminal** tabs of an agent node, a reply box sends a message to
the agent without going through the terminal. **Enter** (or Ctrl/⌘+Enter) or **Send** types it into
the agent's input **and submits it**, as is, line breaks kept (**Shift+Enter** breaks a line; see
[Typed reply](harnesses.md#typed-reply-input-profile)): it is your turn of speech, counted
by Steering like a typed message. While the agent waits for you (`pdo wait-user`, or the end of its
turn), the box turns orange and reads « Answer the agent… », and your reply lifts the wait as the
Enter you would have typed. While it works, the message is queued: the agent reads it once it
finishes what it is doing.

A sent reply leaves silently: its bubble in the conversation is the receipt. A browser that only
watches the terminal can reply too: the reply takes **no control**, the terminal stays with whoever
pilots it. The reply is then pasted after whatever the pilot typed in the agent's input and did not
submit: the agent receives both as one turn. The box shows only on the node's current iteration while its session lives, never on
an older iteration, a finished or archived node, nor a `script` node. A refusal reads under the box,
in the daemon's words, and says your text is kept.

API: `POST /runs/<run-id>/nodes/<node-id>/reply` (`{"text": "…", "iter": N, "poste": "<id>"}`, 16
KB at most), `200` with `{ok, iter, resumed, pilot_elsewhere}`: `resumed` when the reply lifted the
node's wait (`node_resumed`, source `reply`), `pilot_elsewhere` when another poste than `poste`
drives the terminal. Refused by name, nothing sent: `400 empty_text` / `text_too_long`,
`404 run_not_found` / `node_not_found`, `409 node_is_script` / `node_session_not_live` /
`run_not_live`. An extension of rights authorizes it as `node` × `send_text`. CLI:
`pdo node reply <run-id> <node-id> <text>|- [--iter <n>] [--json]`.

## Import a file into a running node

A node with a live session (running or waiting for you) can receive files from your machine, on a local or a remote instance alike, over `http://` too.

1. Drop one or more files on the node's terminal, or click the import icon in the terminal toolbar. The import window opens with the files listed; nothing is written yet.
2. **Import** writes them into the Run's Blackboard, under `.pdo/artifacts/_attachments/<node-id>/` of the Run worktree. These files are never committed and are removed with the Run. A name already there gets a suffix (`contrat-1.pdf`): nothing is overwritten.
3. The window then shows a ready-to-use text, one sentence per file naming its path relative to the worktree root. The copy icon copies it. **Copy & send to terminal** copies it too, writes it into the agent's input **without pressing Enter**, and closes the window: complete your message in the terminal and submit it yourself. PDO never tells the agent on its own. The text comes once the files are where the agent reads them: on a node that runs on a Runner an extension provides, once that Runner has them, at the same path. On a node waiting for you, your Enter lifts the wait as if you had typed the text. A browser that only watches the terminal (another browser has control) can import and copy, but the daemon refuses its send and writes nothing: a toast names who pilots the terminal and offers **Take control**.

The import is refused, and nothing is written, when the node has no live session (a `script` node, a finished node or Run, a Run without its worktree) or when the files exceed `max_attachments_mb` (Settings, 50 MB by default, counted per import, the same budget as the files attached to a new Run). On a Runner an extension provides, it is also refused, and nothing is kept, when a file is over 8 MB (`413 file_too_large_for_runner`, naming the file) or when the Runner does not take the files: unreachable, silent for a minute, or unable to write them (`502 runner_unreachable`, with the cause). Nothing is sent again on its own: import again. Behind a reverse proxy, the proxy's own body limit (nginx `client_max_body_size`) must allow the same size (see [reverse-proxy.md](reverse-proxy.md)).

API: `POST /runs/<run-id>/nodes/<node-id>/attachments[?iter=N]` (multipart, `files` parts; `201` with the iteration and each file's `name`, `path` and `size`) and `POST /runs/<run-id>/nodes/<node-id>/terminal-text` (`{"text": "…", "iter": N, "poste": "<id>"}`, 16 KB at most, pasted on one line without Enter: a line break becomes a space). With `poste`, the browser's poste, a send from a poste that watches the node's terminal while another pilots it is refused with `409 not_pilot` (« another poste has the terminal », with the pilot's Actor in `pilot`); a request without `poste` (the CLI, an extension) passes, as does a node whose terminal no browser shows. An extension of rights authorizes them as `node` × `import_files` and `node` × `send_text`.

## Native questions in the Conversation

A native question (Claude Code's `AskUserQuestion`) waiting in a node's session shows as a card in
the node's Conversation; « Submit answers » types the keys that pick the options in the dialog,
paced one by one, as a person at the terminal would. Both ways stay open: the dialog answers at the
terminal as before. The key sequence is a detail of the harness (`crates/pdo-harness`, probes),
measured on Claude Code 2.1.332: a digit picks a single-choice option and moves on, toggles a
multiple-choice box; « Type something » takes the typed text; « Review your answers » submits with
`1`. A release of the harness that redraws the dialog may need it measured again.

API: `POST /runs/<run-id>/nodes/<node-id>/native-question/answer` with
`{"answers": [{"choices": [0, 2], "other": "…"}], "index": N, "iter": N}`: one answer per question,
options numbered from 0, `index` the transcript entry of the question the card shows (an older one
is refused). `200 {ok, iter, index}` once typed; `409` with `no_pending_question`,
`already_answered`, `not_held` (no wait of PDO's hook holds the question: answer it in the
terminal), `no_native_question` or the session's refusal, `400 invalid_answer`, `502 keys_failed`;
nothing is typed on a refusal. An extension of rights authorizes it as `node` × `send_text`: a
spectator answers without taking control. The transcript page carries the questions and, once
given, the answers on the tool entry (`question`).

