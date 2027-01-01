# Changelog

One entry per version, newest first: what changes on screen, the new seams for extensions and the
breaking changes, each marked **Breaking**. The binary embeds this file: "What's new" shows its
latest entries. The full history lives in the git log and in the
[GitHub Releases](https://github.com/Loulen/prompt-driven-orchestrator/releases), generated from
the commits. The history of PDO 1.x, up to 1.132.0, is archived in
[docs/CHANGELOG-v1.md](docs/CHANGELOG-v1.md).

Nobody writes here by hand: each change writes its entry and its semver level in a fragment of
[changelog.d/](changelog.d/README.md), and the CI of `main` assembles the fragments into the
version's entry when it releases.

The project follows semantic versioning. It has **no backward-compatibility goal**: a break is
announced here, never hidden by keeping dead fields. One constraint is not negotiable: **historical
data stays readable**. An archived Run opens and is costed whatever version wrote its payload.

## 2.149.2

- A Run no longer stays "Awaiting you" for good when two nodes of a loop finish at the same moment
  and only one of them asks for another lap: the loop goes on, a node after it is no longer
  skipped, and the Run completes. A Run with no path left to End still waits, with the same reason.
- When the cost cap of a loop refuses its next lap and another node is retried, the Run goes back to
  "budget reached" once that node is done: it no longer completes over the refused lap.

## 2.149.1

- A Run created just before PDO stopped starts by itself when PDO is back, whoever created it: by
  hand, by a Trigger or by an extension, and even when its first node was recorded as started but
  its session had not opened yet. It used to show Running with nobody at work, then to wait
  for the user after two minutes. Its extensions are told of it and its Runner is asked for before
  its first node starts; a Run paused in between has its creation finished when it is resumed. For
  extension authors: `on_create` and `on_create_with_data` may come twice for the same Run, and the
  reference now says so.
- A node that could not be launched says why, down to the first cause. On a Runner provided by an
  extension, the reason used to stop at `seed batch 1/1 of run ...`. A node started by hand (the
  Start button, `pdo node start`) now says it too, at once: it used to answer "started", then to
  show "session_died" with a wrong cause. The node's panel then reads "Launch failed", or "Launch
  unanswered" when its Runner did not answer, instead of "Session died".
- A node started by hand on a Runner slow to answer no longer holds back the nodes of every other
  Run until its launch ends.
- A node started by hand just as its Run is paused is refused with the reason, and no session opens.
  The answer used to be "started" while its agent was stopped at once.
- A node started again just after its Run ended keeps its agent. The clean-up of ended Runs could
  stop it a few seconds later, mostly on a Runner provided by an extension while a process of
  another ended Run was slow to stop; the node then read "Session died".

## 2.149.0

- **Breaking**: a pipeline with a collection of several nodes is now refused at launch, and the
  message names the collection and its nodes: a collection holds one node. Before, only its first
  node ran, and the Run ended up waiting for a person. Such a pipeline is refused even when its
  list would be empty. The editor still opens it, and a Run already in progress goes on.

## 2.148.7

- A sandboxed Run whose image cannot start the `pdo` of the machine (typically a `pdo` built from source on a Linux newer than the image) now fails while its sandbox is prepared, instead of leaving its node running for ever. The Info tab names the missing glibc version, or the system or architecture mismatch, and says what to do: install a published version of `pdo`, or choose a compatible image in the staging profile, then launch a new Run.
- The "Run shell" window is exposed to screen readers as a named dialog. While it is open, the `[` and `]` keys no longer collapse the panels behind it. Opening it puts the keyboard in the shell, Tab no longer reaches the page behind it, and closing it gives the focus back to the button that opened it. With the keyboard in the shell, Escape goes to the shell: close the window with its Close button or a click outside.
- The "More actions" menu of a Run, pipeline or Trigger row gives the keyboard focus back to its button when it closes, and a window or a confirmation opened from the row gives it back to the button that opened it. Before, the next Tab started again from the top of the page.
- The command palette (Ctrl+K), opened from the "More actions" button of a Run, pipeline or Trigger row, gives the keyboard focus back to that button when it closes.
- Ending a rename of a Run or a pipeline with Enter or Escape leaves the keyboard focus on its row, so the keys of the row and of the list (F2, the arrows, Delete) go on answering. A rename started right after another one is no longer closed when the first one ends.
- The confirmation of an action on several Runs, pipelines or Triggers takes the keyboard focus when it opens, on Cancel, keeps Tab inside, and gives the focus back to what opened it, or to the list when that is gone. Escape closes it without clearing the selection any more.

## 2.148.6

- An image list opened from a Run shows one image at a time, the one the header names: "Next file",
  "Previous file" and the arrow keys now change the image, where only the file number moved.

## 2.148.5

- "Edit project" scrolls to the reason when it refuses a Save, a variable or a local folder: with
  many repositories or on a small screen, the message could stay out of view.
- Saving a project that was deleted elsewhere says "no such project" instead of blaming a proxy: the
  project routes answer an unknown project with `{"error": "no such project"}`, no longer plain text.

## 2.148.4

- A manager that answers or resolves a review comment as soon as it starts is no longer refused with "unknown review comment": its reply, resolve or reopen waits until the comment is recorded, five seconds at most. An id nobody is sending is still refused at once.

## 2.148.3

- A click on a node of a Run at work always opens the panel of that node. The cards were hidden for an instant each time the Run changed, and a click could fall on the background.

## 2.148.2

- In Settings, Projects, the error of a repository that cannot be added (a refused clone, a folder already taken, a folder that is not a repository) shows whole, on several lines if needed, instead of being cut with its end in a tooltip.
- That error goes away as soon as another way to add a repository is chosen.
- In a narrow window, a repository of a Project keeps its name and its actions on screen: its role and source branch go under its path. The folder of a new empty repository stays on one line, cut in its middle.

## 2.148.1

- The form of a Trigger shows the harness set with `--harness` in the row "Agent", as a Custom
  combination with the model its Runs start with, instead of "Inherit". Picking "Inherit" or
  another agent there replaces it; saving without touching the row keeps it.

## 2.148.0

- **Reopen takes the conversation up again.** On an interrupted agent node, "Reopen" resumes the
  agent where it was, at the same iteration: it keeps the partial files and the nodes after it, and
  asks for no confirmation. It used to start a new agent. When the node stopped because its outputs
  were refused, its work conflicted or its delivery failed, the agent is told why, in its own
  session if it is still there. When no conversation can be resumed, a new agent starts on the
  partial files and a message says why. When the harness is missing or unknown, nothing starts and
  the node says so, instead of "Session died", also when a Run set aside resumes on a Runner without
  it: once the harness is there, "Reopen" resumes the agent, which asks its question again if it was
  waiting for an answer. Every gesture named "Retry" still starts afresh, and so does "Reopen" on a
  script node. `pdo node recover` does the same as the button. A role that grants "retry" but not
  "recover" on a node sees "Reopen" greyed out.
- **A Run set aside keeps the whole conversation of its agents.** What was said in the last seconds
  before could be missing once the Run resumed, and lost for good on the same Runner. The Runner now
  sends all of it before the sessions stop; when it cannot, the set aside is refused and the
  sessions go on. A `pi` conversation is no longer damaged when its Run resumes on a Runner whose
  path is longer or shorter.
- **A Retry goes to its end when its page is closed or reloaded.** Its node could be left pending,
  with nothing started and no cause shown.
- **An answer that could not be delivered stays announced** on the node until its agent is back,
  also after a "Reopen" that was refused.
- **A refused `pdo complete` says the node is interrupted, not failed**, and that a person can
  reopen it: the agent no longer reports a dead end.

## 2.147.5

- In a menu, a click or a tap on an entry that opens a submenu keeps that submenu open instead of closing it. The menus of the extensions follow the same rule.

## 2.147.4

- While a window is open, the messages at the bottom right sit above its footer, so they no longer
  cover its buttons nor take their clicks (`Run` in an expanded New Run, for instance). Their
  duration does not change. The messages of the extensions follow the same rule.

## 2.147.3

- The box of a loop surrounds its own nodes on a pipeline saved without node positions, in "Edit
  for this run", the pipeline editor and the Run view.

## 2.147.2

- Archiving a Run whose pull request was merged on the remote after the last fetch is no longer
  refused with "archiving would lose work". Before it refuses work as not merged, PDO fetches the
  repository once (10 seconds at most, with the credentials of the person archiving, else the
  daemon's) and checks every Run it would archive again. `pdo run archive --dry-run`,
  `pdo run retry` and `pdo reap` do the same, so a dry run may refresh the remote-tracking refs.
- When the remote cannot be read, the refusal stays and says how old it is, in the command line and
  in the archive dialog: "Could not refresh from the remote (...). Verdict as of the last fetch, ...".

## 2.147.1

- Marking a node done is refused for its true reason once its Run is cancelled or parked: a stopped
  node reads "is Stopped: cannot complete", an interrupted one "is Interrupted: cannot complete",
  instead of "was never started". The node panel shows that refusal when the node stops while its
  Approve is on its way, no longer says that the node is now failed, and forgets the refusal once the
  node runs again.
- The Chat view says why an Approve was refused, under its head. It said nothing before.

## 2.147.0

- `pdo trigger create` and `update`: a Trigger given secondary repositories (`--secondary-repo`,
  `--read-only-repo`), or a new main one (`--repo`), now fires. Its main repository was missing
  from the list, or was still the former one, and every fire was refused. A Trigger already stored
  that way is repaired by `pdo trigger update <id> --repo <main>`.
- Extensions (contract 1.9): a `run/new` section receives every repository chosen in New Run,
  `context.repositories`: the main one first, then the others. `context.repository` is unchanged.
  An extension that relies on the new field asks for contract 1.9.

## 2.146.18

- `pdo node recover` on the same Runner now tells the agent that its session was resumed: its last
  command may have been cut, and the background tasks, services and files under `/tmp` of its node
  may be gone. It checks them and carries on by itself, instead of sitting idle until someone writes
  to it. A node that was waiting for a person waits again after a recover, with the same question
  and proposed answers, and its agent is told to keep waiting; so does a node relaunched after its
  Runner was lost.

## 2.146.17

- Archiving a Run keeps the name and the status of its open tab, and End keeps its check when the Run had completed. Opening an archived Run, or reloading its page, no longer shows its pipeline's name first.
- A node still at work when its Run is archived reads stopped from then on: its timer no longer runs on.
- A Run or a pipeline slow to open no longer takes the center back from the Run, the pipeline, the Trigger, the tab or the page opened after it. A click on the tab already in front gives up a link still opening: the address names that tab again.
- A link to a mounted page follows the same rule: the last thing asked for keeps the center, whichever answers first. A link to a page nobody mounted gives the address back to what is on screen.
- The way back to the parent of a child Run shows over that child Run only, no longer over a pipeline opened after it.

## 2.146.16

- On the Review page, a sent comment stays on its line as long as the diff on screen shows that line. When the code changed since the diff was loaded, a send or a reply now brings up the "The Run tip moved since this diff was loaded" banner with its Reload button, on a finished Run too; only after Reload is the comment called outdated, or moved to its new line.

## 2.146.15

- New Run: after a pipeline or an agent profile is picked with the mouse, the focus returns to its field, so Ctrl+Enter, Escape and Tab work again.
- Settings, Stats, Marketplace and the extension pages: closing one gives the focus back to what opened it, so New Run hears Ctrl+Enter and Escape again after its "Manage staging profiles".
- New Run: Tab, Shift+Tab and a click leave the Repo field for the control they aim at, and the field shows its shortened path again.
- New Run: Tab and a click leave "Clone into" for the control they aim at, and Enter or Escape there goes back to "change" (to the Repo field once the repository is known to be already cloned), instead of the "Auto" checkbox.
- New Run: Ctrl+Enter in "Clone into" clones and launches at once, instead of only ending the edit.
- New Run and the node's prompt: a click on a heading or on the foot of the skill list keeps the focus in the prompt.
- New Run: the repository list no longer opens by itself once a URL is cloned.

## 2.146.14

- In the Classic theme, the first two series of a chart in the Chat view no longer share the same green: the second one is blue. A pie has 7 slices at most, each with its own colour; with more, it is not drawn, and its file under Files shows the agent's text. The guide given to agents now states the limits of a chart: 6 series, and 7 slices in a pie.

## 2.146.13

- In the Runs list, the bolt that opens a Run's Trigger stays visible and clickable while the row's
  buttons show: the Run's name is cut earlier.

## 2.146.12

- New Run opened from Settings, Stats or the Marketplace now shows in front of them instead of hidden behind, and Escape closes only the one in front. Cancelled, the screen under it is as you left it. Once the Run is launched, that screen closes (Settings asks first when it holds unsaved changes) and the Run shows. After "Manage staging profiles", closing Settings gives New Run back with what you typed.
- In New Run, choosing again the project already selected while its repository is being checked no longer leaves the form stuck on "Choose a repository first".

## 2.146.11

- The session cap counts every item of a collection: a node that runs once per item of a list takes
  one slot per item at work, no longer one for them all. A list longer than the free slots now runs
  in turns, and PDO never starts more agents than the cap.
- An item that finds no free slot waits for its own, then starts, in the order of the list. The items
  at work beside it complete as usual: `pdo complete` is no longer refused to them, and the Run no
  longer stops short. The node's iterations menu shows which items wait, and an item that waits shows
  "Waiting for a free session slot" in place of a terminal.
- The death of an item is told at once, even while other items wait for a slot.

## 2.146.10

- In a terminal, "Copy selection" can be pressed again when you select the same text a second time, after a copy or after typing.

## 2.146.9

- On the Review page, a comment being typed is no longer lost when the text of the file arrives or
  when you click "Reload": the box stays open with its whole text, the caret and the keyboard, and
  so does a draft being edited. When its line is no longer in the diff, the box moves to the top of
  the file and stays in view; when its file or the whole comparison is gone, the text is kept as a
  draft, the page says so, and the rest of the sentence triggers none of its shortcuts.
- A comment unfolded by hand stays unfolded when the diff is reloaded.
- During "Reload" the diff stays on screen instead of "Loading diff...", and a reload that fails
  leaves it there.
- While the text of a file loads, every line of its diff shows its own text: from the second hunk
  on, each number showed the text of a later line.

## 2.146.8

- On the Review page, "Send now" and "Send all to manager" send the text on screen when a draft is
  being edited, and a draft saved, changed or deleted while comments are being sent keeps its new
  state.
- Review comments sent at the same moment, from one page or from two tabs, are all recorded and all
  reach the manager. Before, one of them could be lost.
- Review comments sent while the manager is being started, by "Start manager" or with a new run,
  reach the manager once. Before, they could be recorded without ever reaching it.

## 2.146.7

- New Run keeps the repository you click after a change of Project. For a person who cannot browse the folders, the first click could put the most recently used repository in the field instead.
- New Run and New Trigger keep the Project you choose after you close the form and open it again. For a person who cannot browse the folders, the form could go back to the previous Project and repository by itself.
- New Run and New Trigger keep the repository you choose while the form is still loading. It could be replaced by the main repository of the last Project once the Projects arrived.

## 2.146.6

- A node stays "Running" while the subagent, command or monitor its agent launched in the background
  still works, however much the agent wrote since the launch. Past 256 KiB of transcript, PDO forgot
  that work: it could show "Awaiting you" for nothing, complete the node or set its Run aside, which
  cut the work short.
- Background work launched before a stopped session was resumed no longer counts: it died with that
  session. A job with no end, such as a dev server, now keeps its node "Running" until it ends, the
  agent stops it or the session is resumed; the agent calls `pdo wait-user` to ask you something
  meanwhile.

## 2.146.5

- Skill bank, Files: a click on the file already open, by its row or its pencil button, no longer
  throws away its unsaved changes. It does nothing.
- Skill bank, Files: the "Unsaved changes." question has its own line under the file's name, so Save,
  Discard and Stay are all visible. Discard was cut and Stay was out of view.
- Skill bank, Files: in a narrow window, the file list goes above the editor instead of squeezing it
  until its text and buttons were out of reach.
- Skill bank, Files: the editor shows a short file name in full and "unsaved" on one line. The hint
  about the save shortcut gives way when there is no room for it.
- Skill bank, Files: in a short window, the error of a refused save and the editor's Save and Revert
  can be reached by scrolling. They were cut off.

## 2.146.4

- `pdo project member add`, like adding a repository to a Project in the UI, now refuses a path that
  is not a folder on the daemon's machine (`no such folder on the daemon's machine: <path>`, exit 1,
  a 400 over HTTP). The Project kept a repository no Run could use. A script that adds a path before
  creating its folder must now create the folder first.
- Settings > Projects: in a window about 1280 px wide, the list of Projects now goes above the
  repositories, whose paths were cut to a few letters and whose "Repository" head ran under "Role".

## 2.146.3

- After a restart of PDO (an Update, for instance), an agent still at work on a Runner is no longer
  taken for dead, and its session closed, when that Runner links again. PDO keeps what the Runner
  declares alive, and waits for its first report before it calls a session dead.
- Recover of an interrupted node resumes its conversation when its Run was moved to another Runner
  since (set aside, or drained), and when its Runner no longer has that conversation but PDO does.
  When it cannot, it gives the real reason. On a Run still set aside, it is refused at once and
  leaves nothing in the journal.

## 2.146.2

- A collection that leads to End with a "reason:" now halts the Run with that reason, read on the
  first item of the list. The Run used to end completed and the reason was lost. An empty list
  halts it too; an edge with a condition is unchanged.

## 2.146.1

- A Retry of a node placed before a collection now plays the whole new list, items 1 to N, then
  what follows. The Run used to end `completed` without the work, or to stay stuck until it read
  as stalled. An item still at work is stopped first, and the results of the items before are
  cleared.
- A node fed by a collection and by another branch no longer waits forever when the Run does not
  take the branch to the collection.
- A collection fed by several nodes now waits for all of them, then plays the list of the one that
  carries it. It used to start on the first node to complete, and to play nothing when that one had
  no list.
- A collection behind a loop that ran out of laps now plays its whole list when the loop gets one
  more lap after a Retry beside it. The Run used to end `completed` without the items.
- A loop that leaves for a collection at its last lap, and a route forced into a collection, now
  play the whole list, once the other nodes that feed the collection are over. The first item used
  to start without its item, or alone.
- On a Run, the badge of a collection that never started its items no longer shows a count.

## 2.146.0

- **Breaking**: a pipeline that holds a node of the old type `switch` or `loop` is now refused at
  launch, and the message names the node and says how to write it today. Before, a `switch` started
  the nodes of every branch, and a `loop` could leave its Run running for good. The editor still
  opens such a pipeline, and a Run already in progress goes on. "Retry all" now checks the pipeline
  before it archives the original Run, which stays in place when the launch is refused.

## 2.145.10

- A node still at work when its Run completes, is skipped or fails is now shown "Stopped", with the
  reason (`the Run completed while this node was at work`), its timer stopped and its last terminal
  output kept. It stayed "Running" for ever on a Run that was over. When a Run ends does not change.

## 2.145.9

- A `claude` node no longer loses two minutes, or hangs for ever in a subagent, on an `rm` whose
  target Claude Code cannot read (`rm -f $DIR/*.png`, `cd /tmp/x; rm shots/*`): PDO refuses it at
  once and tells the agent how to write it, and the preamble says how to delete files. What Claude
  Code lets through still runs.
- Any other permission question Claude Code leaves on the screen of a `claude` node, at any moment
  of its session, now shows "Awaiting you" within seconds, with what to do in the terminal, instead
  of a misleading "Running". The wait lifts once the question is answered. A question that counts
  down to its own refusal alerts nobody.

## 2.145.8

- Restarting a node on a provided Runner no longer stops its agent and then refuses to start it
  again. Starting the Pipeline Manager right after stopping it no longer answers that it is already
  running, nor leaves a running Pipeline Manager that PDO shows as stopped.
- The terminal of a node on a provided Runner no longer stays blank after a Restart: the size of the
  browser, and what is typed, are kept when they arrive while the terminal opens.
- `pdo complete` no longer gives up after 30 seconds and says that nothing was decided when the
  completion is still on its way: it waits for the answer, and says when a Runner cut from PDO keeps
  the completion for later. `pdo fail`, `skip`, `wait-user`, `reap`, `disk`, `run list` and `review`
  wait for their answer too.

## 2.145.7

- Fixed: on a remote Runner, a Run clones, fetches and pushes with the git identity of its Project,
  as New Run announces, also after a daemon restart or once the Run is resumed.

## 2.145.6

- Ctrl+K: "Selection" is about the tab in front. With a pipeline open over a Run at work, Enter no
  longer pauses that Run, and "Report a bug..." starts from the pipeline on screen.

## 2.145.5

- Claude Code's new trust questions, "Trust this repository?" and "Trust this folder?" (seen on
  2.1.358), are recognized like the older "Quick safety check": within seconds the node shows
  "Awaiting you" with the line to choose and a warning that the cursor starts on "No, exit".
  Choosing "No, exit" fails the node with what was asked instead of "session died". Review
  comments sent to a Pipeline Manager that stands on one of these questions are held until it is
  answered, instead of being typed into it.

## 2.145.4

- An agent that runs "pdo run cancel" on its own Run no longer leaves it paused: the Run ends
  halted, with the reason "cancelled".

## 2.145.3

- A cancelled Run stays cancelled when the provider of its lost Runner relaunches one of its nodes,
  before or during the cancel. The relaunch is refused (`relaunch_refused`) with the Run's status,
  for any Run that ended. Only a person reopens such a Run, with "Relaunch node".
- A Run moved to another Runner while it was ended names that Runner, no longer the lost one, once
  a person reopens it or when the relaunch is refused.
- A Runner lost while it launches a node loses that node like any other: it reads "Runner lost" and
  its provider can relaunch it. Until the loss is declared, its reason code is `runner_unreachable`,
  no longer `spawn_aborted`.
- A Run cancelled while it is cloned on the Runner it was just given names no Runner: it never
  went there.

## 2.145.2

- In a bounded loop, a node fed by several nodes of the loop now waits for them at every lap, not
  at the first one only. It used to start on the first of them from lap 2 on, and judged what the
  others had written a lap earlier, or left the Run running with nothing at work. A node after the
  loop waits the same way for the nodes that feed it, and a branch not taken at a lap never holds
  anyone.
- A node still at work when its loop starts another lap now runs that lap too once it is done, when
  the lap leads to it. It used to miss it. This can add one execution per node and lap.
- A route forced to a branch that was not taken now always runs its target, then what follows it. On
  a halted Run, the target or the node after it was sometimes skipped again before the target
  started. On a Run waiting for a route, on a failed one, or while another branch worked, nothing
  was launched and the Run could stay running with nothing at work.
- On a Run waiting for a route or stopped at the cap of a loop, a branch not taken no longer stays
  skipped once you edit its condition and re-open the Run, start one of its nodes by hand, or raise
  the cap: what follows it runs.
- A Run paused just as a loop starts another lap goes on after Resume. Nothing started any more, and
  the Run stayed running with nothing at work, or waited for you on a launch reported as aborted. A
  pause that falls during the launch of the next node now leaves the Run paused, and Resume launches it.
- `pdo run region <run> <loop> --bump N` gives N more laps to a loop whose cap is a number too, where
  it did nothing. For a cap given by a variable, a bump of several laps gave one only.
- In a loop whose cap is a variable, a condition that reads this variable, such as an exit at the
  last lap, now follows the cap in force: raised or lowered by hand, or by a Retry before the loop.
  The exit used to fire at the former last lap, along with the next one.
- In a loop with a cost cap, two nodes that end almost together no longer leave the Run waiting on
  "budget reached" while the next lap runs, after which it never completed. A lap that started under
  the cap runs to its end, and the cap holds the one after it.
- A Run waiting on an exhausted loop keeps saying so when you resume it, re-open it or set the same
  cap again. It could name a node before the loop and advise a route from it. Without a loop, the
  message names the node whose routing left no way to the end, not one before it.
- A route forced from a node out of a loop always starts its target, even when another node of the
  loop ran out of laps on a refusal. The Run then waits for you and names that loop and its cap: it
  does not complete, on a Resume, a Reopen or a Retry of the target either, and a node that ends
  later beside the loop no longer replaces that reason. One more lap given to the loop from there
  runs before the Run ends.

## 2.145.1

- Running `pdo complete` again on a finished Run now says the node is already complete and exits 0, instead of claiming that the node failed. `pdo skip` says so too when it changes nothing.
- `pdo fail` on a node that is already over no longer fails or interrupts its Run: it changes nothing and says so. When a `pdo skip` and a `pdo complete` reach the same node one after the other, the second one changes nothing and says so.
- When `pdo complete` is refused because the node or its Run already ended, the message no longer claims that the node is now failed.

## 2.145.0

- Each Run has a private folder of its own, outside its worktree, that only the user its sessions
  run as can read. It is made before the first node and removed when the Run is archived or
  forgotten; one that cannot be removed leaves the archive incomplete, with its path. Every session
  of the Run reads its path in `PDO_RUN_PRIVATE_DIR`, in a sandbox too.
- Extensions (contract 1.8): `RUN_PRIVATE_DIR` (`{run_private_dir}`) names that folder in a variable
  given to a node or to the Pipeline Manager, resolved at each launch, Retry and resume.
  `Extension::runner_private_dirs` lets a provided Runner make and remove the folders itself, for
  sessions that run as another Unix user. A Runner of an earlier version refuses a launch that names
  the folder: update its `pdo`.
- An extension (contract 1.8) can impose the Sandbox on the Runs of the daemon's machine
  (`Host::impose_sandbox(Some(SandboxFloor::Sandboxed))`, `None` lifts it). It applies where a Run
  is placed: a Run without a choice that lands there runs in the profile `full`; one that chose
  `off` is not refused, it waits for a remote Runner (`AssignmentRequest::embedded_excluded` tells
  the provider). A Run on a provided Runner and a session outside a Run are not concerned. Without
  Docker the Run fails, it never falls back to the host. What an installed extension imposes holds
  from the start of the daemon, before its process answers.
- The `start` of an installed extension can call its Host; the calls were refused until it returned.
- New Run says who imposes the Sandbox, what "Default" and "Off" then lead to, and warns when
  Docker is missing. `GET /settings` gives it as `sandbox_floor`, a raised Run as
  `sandbox_imposed_by`.
- Extensions (contract 1.8): a provider of Runners can refuse a sandboxed Run too, with
  `AssignmentRefusal::for_sandboxed_too()`. The Run is not created and its creation says why, with
  the remedy. Without it, the refusal of a sandboxed Run is still ignored.
- Give a Run a secret while it runs: `pdo secret set <NAME>` reads it without echo (or on the
  standard input), and every node of that Run uses it with `pdo secret exec <NAME> -- <command>`,
  which sets the variable for that command only. `pdo secret list` shows the names; no command and
  no event shows a value. Whoever can answer a node of the Run can give one. The secret is erased
  when the Run ends, a child Run or another Run never sees it, and the kept transcript shows
  `[masked by PDO]` in its place. Each node is told how to use one.
- API: `PUT /runs/{run_id}/secrets/{name}`, `GET /runs/{run_id}/secrets` (names only), the event
  `run_secret_given` and the Run's `secrets`.
- Extensions (contract 1.8): `RunnerPrivateDirs` gains `put_secret`, `secret_names` and
  `remove_secrets`, for a provided Runner whose sessions run as another Unix user; without them, a
  secret given to one of its Runs is refused with a reason. A provided Runner of an earlier version
  refuses it too: update its `pdo`.
- An agent's terminal keeps at least 12 rows, however short its panel: the area scrolls instead,
  starting from the agent's input box, and the wheel reaches the rows above. A short terminal hid
  that box, and the messages sent from the Conversation were then refused as if a dialog were open.
- A Run set aside keeps its conversation: its transcript, its search and its cost read from the
  daemon's copy until it resumes, where they came up empty.
- A node that waits with proposed answers (`pdo wait-user --option`, `--multi`) still proposes them
  after its Run was set aside, then resumed without an answer.
- An agent asks for a secret by its name instead of having it pasted in the conversation:
  `pdo secret request <NAME>`. The Run awaits you, the node's banner names the secret, and its
  Conversation opens a card with a masked field: "Give it to the Run", or "Refuse". Whoever can
  answer the node can answer the card; the others see the request without the field. The agent
  resumes knowing only that the secret is available, or that it goes on without it.
  Under the Terminal, the card is laid out low and leaves the agent's input box in sight.
  `pdo secret set` answers the same request, and it survives a Run set aside.
- `pdo secret refuse <NAME> --node <id>` refuses a request from a terminal, and
  `pdo secret exec` says what became of a request when the secret is missing.
- API: `POST /runs/{run_id}/nodes/{node_id}/secret-requests`,
  `POST /runs/{run_id}/nodes/{node_id}/secret-requests/{name}/refuse`, the wait cause
  `secret_requested` with its `secret`, and `requests` in the Run's `secrets`.

## 2.144.2

- A Run with nothing at work and nothing left to start no longer stays "running" for ever. If it had
  reached `End` (the daemon stopped just before it could write it), it is completed when the daemon
  starts again. Otherwise it waits for you after about two minutes, and its reason says what it waits
  for: a node that starts on demand only, a loop that nothing drives on, a node held by an edge back
  without condition, or a node `End` still waits for. Runs already stuck are sorted out the same way at
  the first start of this version, so several of them may ask for you at once.
- A node whose harness PDO does not know (a custom one that was removed, for instance) is interrupted at
  once, with "Unknown harness" and its name on its banner (`harness_unknown`), instead of leaving its Run
  silent.

## 2.144.1

- On an ended Run that runs in a sandbox, Start manager, "Send to manager", Retry, Start, Restart,
  Skip, Recover and the Manager's commands that reopen the Run bring its container up first. They
  used to answer that all went well, then the session died in the stopped container. When the
  container cannot be brought up, the gesture is refused with the cause and the Run stays as it was.
- Stop manager on such a Run stops its container too, unless the Run shell is open in it.
- A Skip that is refused no longer reopens an ended Run.

## 2.144.0

- Retry on a node inside a collection runs again only the item you look at: the other items keep
  their results and their live sessions, and what follows the collection runs again once the item
  is done. The Run then ends, or waits for you if another item failed. It used to delete finished
  results and leave the Run running forever. `pdo node retry` and its preview take `--iter <n>` to
  name the item; without it, the node's latest item runs again.
- A Run whose collection has a failed or stopped item, and nothing left at work, now waits for you
  and names the item, instead of staying running forever.

## 2.143.20

- Retry on a node inside a loop keeps what the earlier laps produced: the first node of the loop
  starts again with the reviewer's remarks of the lap before. They used to be deleted, and its agent
  was told the reviewer had produced nothing.

## 2.143.19

- In the conditions of an edge, a value can be typed by hand again: a list under `in` or `not in`
  reads `PASS, FAIL` as you type it, instead of filling up with brackets and quotes, and a decimal
  such as `1.5` is no longer saved as `15`. The numbers of a list are now saved as numbers, so
  `iter in 3, 4` matches laps 3 and 4. A list of numbers saved before this version keeps its quotes
  (`["3","4"]` in the Value field) and still never matches a number: type it again to repair it.
- `pdo pipeline draft save` now lands on an edge whose condition was edited in the editor, and on
  an output added there: it answered "saved" while the draft kept the old value. Its answer names
  only what changed in the draft: "unchanged" when the same edge was edited again since the last
  `draft show`.

## 2.143.18

- Panel dividers stay under the pointer while dragged, at every UI scale. At the default 120 %,
  they used to move 1.2 times as far.

## 2.143.17

- Terminal: text typed or pasted after scrolling up takes the terminal back to the end and reaches
  the agent whole, instead of being lost or cut. Replies sent from the Conversation do too.
- Chat view: Interrupt reaches the agent, whether its terminal is scrolled up or not, and says so
  when it could not.

## 2.143.16

- A Retry pressed while a node's session is still being created (a slow machine, after a wait for a
  free session slot, a Restart or a recovery) leaves one agent at work: the late session is stopped
  when it arrives. Two agents used to work in the same folder, the first one absent from the Run
  view. A Stop pressed while `pdo node recover` creates the session leaves none either, and a node
  stopped while its Run resumes after being set aside stays stopped.
- A terminal open while the session of its node is still being created on the daemon's machine (a
  Retry on a slow machine) attaches by itself once the session exists. It used to stay on "Terminal
  connection closed" until Reconnect was pressed.

## 2.143.15

- With a Homebrew install, an update that is undone no longer turns the `bin/pdo` link into a plain file: PDO can still update itself, and `brew upgrade` works again. Before, PDO said "Install method not detected" and `brew upgrade` failed while `pdo` stayed at the old version. An install already in that state is not repaired by itself: run `brew unlink pdo && brew link --overwrite pdo` once, then restart the daemon. The update that brings this fix still runs the previous rollback.
- An undone update now replaces the binary with a new file instead of writing into the one in place, whatever the install method.

## 2.143.14

- A node that waited for a session slot when its Run was paused or cancelled starts on Resume or
  Reopen as soon as a slot is free, instead of waiting for a node to end elsewhere. At a full cap,
  the answer to Resume and Reopen says that the node still waits for the cap. The other commands
  that bring a stopped Run back (an injected artifact, a forced route, a raised loop limit) start
  its waiting nodes too.

## 2.143.13

- In a loop, a node whose launch fails at lap 2 or later (a missing `claude`, a worktree git cannot make) now stays at that lap instead of going back to lap 1. Reopen, Retry, Restart, Recover and Start all start that lap and the loop goes on: before, some were refused, and others left the Run running for good or ended it with a lap missing. The node panel shows the lap that failed, and the earlier laps can still be picked.
- The node panel no longer shows the prompt of another iteration, nor "Loading" for ever: an iteration that never started says "No prompt", and its own prompt appears once it starts.
- A node started again from a terminal or another browser while its panel is open unfolds its terminal, instead of keeping it folded and marked "ended".

## 2.143.12

- A Run cancelled just as it ends no longer answers "halted" to then show "completed": it stays halted, or, if it had already ended, the cancel is refused and the Run stays completed.
- A Run paused just as it ends, or parked because a loop ran out of laps, no longer shows as completed: it ends on resume, or waits for you. If it had already ended, the pause is refused.
- The same holds when a node ends its Run with `pdo fail` (with `auto_fail`) or `pdo skip`: a cancel or a pause accepted at that moment is no longer lost. On a paused Run, the failure or the skip takes effect on resume.

## 2.143.11

- The durations of a node whose Runner was lost and came back with its session are right again: the node panel and Stats, Performance both count from the node's first start and keep the time it waited for you before the loss. Past Runs are corrected too, so the medians of a past period can move.
- In Stats, Performance, the Active duration of a node that waited for you no longer reads one second away from the node panel: it is Total minus Waiting, in whole seconds, in both places.
- A finished node's or Run's duration no longer reads one second less than in Stats, Performance: the canvas card, Chat mode, the Run's Info tab, the child Runs of the Orchestration tab and a bug report all round to the second.
- In Chat mode, the band that opens a node's section always shows the whole duration: when it lacks room, the start and end times shorten first, then the node's name, each in full on hover.

## 2.143.10

- A change made to a pipeline file outside PDO is no longer lost when a save follows within a second: it is kept as an "external edit" version, merged into the draft, and the open editors say so.

## 2.143.9

- When the agent of one item of a collection dies, PDO now says so, whichever item it is: the item
  and its node read `interrupted` within 30 seconds, and the Run waits for you until every dead item
  is started again, while the other items finish their work. Before, only the death of the last item
  was told, and the end of another item erased it: the Run stayed `running` for ever. A Run already
  stuck this way asks for you at the first check after the update; `pdo run reopen <run>` starts its
  dead items again, and `pdo node recover <run> <node> --iter <n>` starts one. Finished items keep
  their results.
- A start of the daemon, and the loss of a Runner, now check every item at work too.

## 2.143.8

- The browser tests no longer fail on a stacked pull request, or when main moves during the job: Playwright no longer makes the clone shallow, and the Diff tab test compares a Run with the commit it was cut from.

## 2.143.7

- With "wait for started nodes" on, a Run no longer forgets how it reached End while another node
  works: a route forced to End completes it, and a loop that leaves through another member than the
  one closing the lap ends it as it left, halted with its reason or completed. Some Runs that ended
  completed over a loop that gave up now end halted.

## 2.143.6

- A Run halted by an edge into `End` with a `reason:` now marks the branches it did not take as
  Skipped, as a completed Run does: they say why they did not run and offer their run button.
  Forcing a route or reopening the Run takes those skips back, so the branch can still run.

## 2.143.5

- In a pipeline that waits for its started nodes, a collection no longer ends the Run too early or too late. The Run used to halt, or complete, while other laps or a node launched by the collection were still at work, and to stay "running" for ever when the collection reached End before another node was done.
- In a pipeline that waits for its started nodes, a Run that left on an edge to End with a reason keeps that reason when the last node to finish also leads to End. The Run used to end "completed" and the reason was lost.
- A Run that halts, or is cancelled, while one of its nodes is being launched now stops that node too. It used to work on in the ended Run and read "Running" for ever. Two nodes that end a Run at the same moment no longer write its end twice.
- A Run halted by an edge to End with a reason now stops the nodes still at work, and each says why. They used to read "Running" for ever, their timer going on. Cancelling a Run also stops every running lap of a collection, not only the latest.
- A loop that is out of laps, or closed by hand, and leaves through an edge to End with a reason now ends its Run "halted" with that reason. Depending on the order of the edges in the pipeline, the Run could end "completed" and the reason was lost.
- In a pipeline that waits for its started nodes, a legacy loop node whose done port leads to both End and another node no longer leaves the Run "running" for ever: the Run ends once that node is done.

## 2.143.4

- A command sent to a Run that does not exist answers "run not found" and writes nothing. Killing, skipping, completing, renaming or injecting with a mistyped Run id used to answer "ok". A refused `start_node` no longer leaves a `command_issued` event.
- Starting a node of an ended Run while the session cap is reached no longer reopens that Run: a refused Start leaves the Run as it was.
- Retrying a node of an ended Run no longer reopens that Run when the retry is refused, for example because its sandbox was never prepared or its lost Runner cannot be replaced.
- Resuming or reopening a Run whose sandbox cannot be prepared leaves the Run as it was, instead of `running` with nothing live. A second Resume or Reopen while the sandbox is being prepared is refused, instead of starting another preparation. The container a refused Resume or Reopen started on an ended Run is stopped, unless the shell or the Pipeline Manager of that Run is open in it.
- A Run that ended before its sandbox was ready no longer says the preparation is in progress: `sandbox_prep` reads `failed`, the "Preparing the sandbox" banner goes away, and a refused Start, Retry or Restart says to resume or reopen the Run.
- Recovering a node of an ended Run no longer reopens that Run when the recovery is refused. At the session cap, a recovery that would resume the session is refused with `session_cap_reached`, where it used to answer that the node was queued although nothing queued it.

## 2.143.3

- An agent that runs `pdo node done` on its own node no longer leaves the Run stuck: its session
  ends and the next nodes start.
- The panel of an edge, and the path of the chat mode, no longer say "fired" or "taken" for the edge
  going back in a loop when the review passed: they used to, because its target had already run.
- A file imported into a running node (dropped on its terminal, or `pdo node attach`) now reaches
  the Runner its session works on when an extension provides it, at the path the import window
  gives. The window shows the text for the agent only once the file is there. If the Runner cannot
  be reached or does not take the files, the import is refused with the cause and nothing is kept;
  a file over 8 MB, which the link to such a Runner does not carry, is refused by name before
  anything is written. Nothing changes for a node that runs on the daemon's machine.
- A file chosen within a second of opening the import window of a node is no longer lost: the list
  could stay empty, with "Import" off and nothing said.
- A Retry could still launch a node twice, be refused with "still live", or leave the Run running
  for good on a loop's old lap when a node of the same Run was finishing, or a command was moving
  the Run forward, at the same moment. A Retry now waits for the launches under way in its Run, and
  nothing else is launched there until it is done.
- A Retry now stops the agents of the nodes after the retried one that are still at work or waiting
  for someone, each lap of a collection included. They used to go on in the Run's worktree, shown
  nowhere, beside the node that was starting again. The Retry asks first when it stops one, and
  `pdo node retry --preview` names them.
- `pdo node skip` on a node at work now ends its agent, as marking it done does. The agent used to
  go on in the Run's worktree beside the next nodes.
- The play button on a node of the canvas answers a click anywhere on it: an edge passing by the
  corner of the card used to take the click and open its own panel.
- The panel of an edge, and the path of the chat mode, no longer say "fired" or "taken" for a branch
  the Run did not take. The condition of the edge is now named as such: it was shown as the last
  value received, which it is not.

## 2.143.2

- A tool call its session never answered reads "no result" with a neutral icon in the Conversation and in Chat mode once its node has ended, as in the Transcript tab: it showed a green check. An answer written a few seconds after the node ended now shows without a reload.

## 2.143.1

- A node that starts just as the previous one ends no longer stays "Interrupted" with "server exited unexpectedly": PDO asks tmux again.

## 2.143.0

- **Behavior change**: the pilot guard of a hosted session is now asked for terminating it too,
  through the Host and by the session's id. Whoever it refuses does not end the session: `403`
  with its sentence, or `404` without one when the refusal is concealed. An extension that ends
  its guarded sessions on behalf of an Actor needs that Actor to pass the guard. Sessions without
  a guard are unchanged. An extension that relies on it asks for contract 1.7.

## 2.142.4

- A stopped or an interrupted node can be skipped while other nodes of the Run still work: it reads "Skipped" and the Run goes on without it. The skip was refused until the Run was parked.

## 2.142.3

- Reopening a Run whose agent's session died starts the dead nodes again, each at its own lap and
  over its partial files. It used to answer that all was well and start nothing.
- `pdo run reopen --json`, and the resume of a stopped Run over HTTP, name the nodes they start, or
  say why nothing started. On a finished Run, they answered `noop` while a node was starting.
- After a Run is cancelled then reopened, the terminal already open on a node shows its new session
  by itself instead of staying on the last screen of the old one.
- `pdo run reopen --help` says that it also reopens a Run parked by an incident.
- A Retry is no longer refused, nor its loop left stuck, when PDO moves the Run forward at the same
  moment (its pipeline file was just written, for instance): the reset is now seen as one step.

## 2.142.2

- The Pipeline Assistant no longer wires an exhaustion edge on a bounded loop: a loop that reaches its max_iter parks the run awaiting you, to raise the cap or cancel the run.
- On a Run, loop counters, the region inspector and edge conditions show the value of a pipeline variable instead of its name.
- When a Run's folder is removed while a node works, its completion is now refused instead of committing the repository's pending changes on the branch you have checked out.
- A node where several branches meet now reads only the branches whose edge fired. A node that ran
  but whose conditional edge into it did not match is no longer handed as an input: its agent is
  told "the branch from its upstream was not taken in this Run", and a script gets an empty
  `PDO_INPUT_<PORT>` for it, so a port fed by several conditional edges carries the file of the
  edge that fired. The node panel's inputs list the same branches, for a past lap too. Inside a
  loop, a lap no longer reads a member that only ran at an earlier lap.
  A loop exit that never fired (the loop ran out of laps) is now not taken for the node it feeds:
  add an `else` edge to keep reading the last lap. A script that scanned every upstream folder to
  find the fired branch can drop that workaround.
- After Restart clean on a running node, its open terminal shows the new session by itself instead of staying on "Terminal connection closed".

## 2.142.1

- A node that starts on the daemon's machine during the 30 second liveness check is no longer taken for dead and interrupted with a message about its harness login.
- A Retry on a node placed before a bounded loop no longer leaves the Run "running" for good: the loop goes on at its next lap, with as many laps as it was allowed before (at most 3: a Retry during lap 2 goes on at lap 3 of 5, a second one during lap 3 at lap 4 of 6; a maximum changed by hand counts), a loop ended by hand opens again, a lap still at work is stopped, and the files of the laps already played are kept. The loop's corner and inspector read the raised bound (`3/5`, not `3/3`).
- "Edit for this run" is no longer refused because a loop went past its declared number of laps, unless the edit changes that number; a number changed there counts for the laps under way, also after a Retry or `pdo run region --max`.
- Stopping a `script` node now stops its script: it no longer runs on until its timeout and writes into the Run's worktree after the Stop.
- A chart on screen, in Stats or in a message of the chat, takes the colours of the page when the theme, the dark mode or the status palette changes. It kept the old ones until the page was reloaded.

## 2.142.0

- A provided Runner declares the versions of the harnesses installed on its machine (runner
  contract revision 10): at the opening of its link, then each time one changes, probed every
  `--harness-probe-ms` (10 minutes by default) and before each node, without restarting `pdo
  runner`. An extension reads them, with those of the daemon's machine, through the new
  `Host::harness_versions`; a Runner of an earlier build declares none and is simply absent.

## 2.141.2

- A release is out for Linux as soon as its Linux builds are done. Its Mac archive joins it once a
  Mac machine has built it, and no longer delays the release nor the next one. Until then a Mac
  keeps its version: Homebrew answers that PDO is already installed, and the install script says
  that the archive is not there yet and changes nothing.

## 2.141.1

- PDO no longer misses what you edit in a pipeline file outside PDO right after a save. It said nothing, and the next save erased that edit for good. PDO now needs about a second to notice the edit, then says that the file changed and keeps the edit as a version. A save made in PDO within that second still erases it, as before. A save that PDO reads again several times no longer passes for an outside edit.
- A loop node that waited for a free session at its second lap or later now starts once a session frees, instead of leaving its Run running for good.
- A condition on an edge now reads the field from the output the edge carries. Before, when two outputs of a node had a field of the same name, the last declared output decided the branch.

## 2.141.0

- **Breaking**: releases no longer carry a binary for Intel Macs. A PDO already installed there keeps
  running, but Homebrew, the install script and the Update button have nothing newer to install.
  Nothing changes for macOS on Apple Silicon, nor for Linux on x86_64 and ARM64.
- The interface starts faster: the page loads the list of Runs first (462 KB of compressed code instead of 1,492), then the canvas, the terminal, Settings, Stats and the other views in the background.
- A burst of events re-renders only what changed: typing, scrolling and opening a Run stay fluid on an instance with many active Runs.
- A visit after the first downloads nothing that did not change: the page, the shared modules and the bundles of the extensions are checked with an ETag. A file of the interface that no longer exists answers 404 instead of the page.
- A view whose code does not load (the network fell, the daemon was updated under an open tab) says so and offers to reload the page, which goes on working: what is typed elsewhere stays.
- Settings leaves the memory of the page when it closes.
- On an instance with a long history, a Run launches faster and a node hands over to the next one faster: both read
  the live Runs instead of every Run ever launched. The daemon also starts faster: it serves before it checks the
  archived Runs.
- The list of Runs and the disk page answer faster on such an instance.
- One damaged row in the database no longer keeps the daemon from starting: the other Runs stay available.
- A Trigger keeps the agent profile chosen in its form: its Runs start with that profile, and the
  Trigger shows it again when reopened. Before, the choice was dropped without a word on creation
  and on edition, and the Runs used the inherited agent. Back on "Inherit", the choice is cleared.
- An open conversation keeps following an agent whose session died during a tool call and was
  resumed. Before, it stopped 50 entries after that call and showed nothing new until the panel was
  opened again or the page reloaded. The Transcript tab and Chat mode had the same defect. An
  answer to that call that lands late still shows, however far back the call is.

## 2.140.1

- A node started by hand (the Start button, or the Pipeline Manager's `start_node`) runs on the agent chosen for it, as when the pipeline starts it: harness, model, effort and skills, with the images and files of the Run in its prompt. It used to ignore that choice and to receive no skill.
- **Behavior change**: starting a node by hand on a harness that is not installed is now refused, with the reason. The node used to start on the instance's default harness (`claude` unless changed).
- Several starts of the same node sent at the same moment launch it once: the late ones answer that it is already running. Each of them used to be recorded, and the Run counted sessions that did not exist.

## 2.140.0

- An interactive agent node takes an interface template: the "Template" button beside its
  Interactive toggle uploads an HTML page (at most 1 MB) the agent starts from to write its own
  page, with a "Template usage prompt" telling it what to do with it. The template is replaced,
  downloaded and removed from its menu, read only in a Run, and follows the pipeline through
  versions, restore, duplicate, export and import. `pdo pipeline template show|set|remove|prompt`
  does the same from the command line.
- An interactive node that carries an interface template receives it when it starts: the file is
  copied into the Run's artifacts (never committed, delivered to a provided Runner too), its path
  is named in one line of the preamble, and the "Template usage prompt" follows the node's prompt
  when it holds text. A Run keeps the template and usage prompt of its launch, and a node keeps
  the file its start received, even when it resumes.
- A node's panel lists the pages it mounted, in a Pages section of its I/O tab under the Live artifacts, newest first: each opens in the center or alone in a browser tab, and the list follows mounts and unmounts without a reload. When the node waits for you, its wait banner offers Open with its newest page, except for a harness dialog or a child run's wait. A page a node of the Run on screen mounted without a guide opens beside that node's panel, its terminal included.
- `pdo page mount --replace` (and `"replace": true` on `POST /pages`) replaces a page mounted under the same name in one call: the page never answers 404 in between, the Run's log holds one event (`page_mount.replaced`), and the gesture is allowed to whoever may unmount the old page. Without the option, a name already mounted is still refused.
- The files of a mounted directory carry an `ETag`: a request with `If-None-Match` on an unchanged file answers `304` without body, so an open page can check for a new version without downloading it.
- Releasing an interactive node without naming the iteration (`pdo node release` without `--iter`, the release route or the `release_node_completion` command without `iter`) now releases its current iteration instead of the first one, which a relaunched node no longer waits on.
- **Behavior change**: a Reply is no longer sent while a dialog of the agent's harness (a permission request, a menu) holds its terminal in place of the input box: its Enter could pick the dialog's default option unseen. Nothing is sent, the text is kept, and the Reply box offers to open the terminal; the route refuses it with `409 harness_dialog_on_screen`, for a mounted page to say the same. A native question on screen, a harness without an input profile and a terminal another poste drives keep the previous behavior.

## 2.139.0

- One verification command for contributors: `make test SCOPE=UNIT|INTEGRATION|FULL` (UNIT by
  default) replaces `make fast`, `make scoped`, `make gate` and `make e2e`. Each level computes its
  plan from the diff since the branch the run started from (`BASE=`, else `PDO_SOURCE_BRANCH`),
  runs its steps from the cheapest to the most expensive, stops at the first failure and ends on the
  duration of each step. UNIT tests the touched crates alone and runs `vitest related`;
  INTEGRATION adds their dependents, clippy, `cargo check`, the exported types and doctests; FULL
  runs every CI step, E2E included. A doc-only delta stops after the structural checks; at UNIT,
  an embedded Markdown file such as the CHANGELOG no longer runs the tests of its crate. UNIT refuses a change to the extension contract's surface that neither raises
  `CONTRACT_MINOR` nor declares `Contract: unchanged (<why>)`.
- `make test` remembers: UNIT reruns only the steps that failed and those the delta since its
  last pass touches; INTEGRATION and FULL answer "already green on <sha>" at once on a commit
  already green at that level or above, with a clean tree and the same toolchain. `FRESH=1`
  forces a complete pass.
- The verification measured before and after: `make bench-gates REF="<before> <after>" PAIRS=default`
  applies the same diffs (a central crate, the front alone, CHANGELOG and docs, a one-line fix
  after a failure) on each ref and times every level it has; `make bench-replay RUN=<id>` sets the
  `make scoped` passes of a real Run against one UNIT pass now, iteration by iteration.
- Every node knows the branch its run started from: `PDO_SOURCE_BRANCH` (the branch the launch
  named, else the default the run retained) for agent and script nodes alike, one line of the
  agent's preamble, and each secondary repository's base branch in `PDO_SECONDARY_BASE_BRANCHES`
  (`alias=branch` lines) and on its line of the preamble.
- Fixed: in a tour, Next is disabled again when you undo a step that was already done when it
  opened, such as clearing the name "implementer" after Previous.
- Fixed: in the First run tour, reopening the folder explorer after picking the wrong folder starts
  at /tmp again, where the training repository is.
- Fixed: a tour step that lights two canvas cards, such as "Connect tester to End", brings both
  into view together: the second one is no longer left under the inspector.
- Fixed: the first card of the Overview tour now tells you to open the Runs tab first when you
  start the tour from another tab.
- Fixed: during a guided tour, a click on the dimmed area now applies a name you typed in a field,
  like any click outside the field, instead of keeping the field focused with the name unapplied.
- Pipeline inspector: when a port name is refused, the message scrolls into view instead of staying
  below the visible part of the pane. In the "First pipeline" tour, the step that names the second
  output lights that message too, instead of leaving it under the dimmed area.
- Fixed: a double-click on Next, Previous or Skip in a tour moves one step only: it no longer
  skips the step after.
- A Run created while it waits for a Runner no longer carries a blank "waiting" reason, remedy or
  link in the answer of POST /runs: a blank text from the Runner provider counts as nothing said.
- Daemon database: reads no longer wait for a write in progress, and each write costs fewer disk
  syncs. `pdo.db` switches to WAL at the first start, with nothing to do. To copy it, use
  `sqlite3 pdo.db ".backup copy.db"`, or stop the daemon and copy it with `pdo.db-wal` and
  `pdo.db-shm`.
- Page guide: a link may lead to a route of the page's own app (`#/administration/roles`) or to
  its index with a query (`./?x=1`), where both were refused. `pdo page mount --help` documents
  the guide format: `title` and `link` required, `text` optional, and every accepted link.
  A relative link holding a backslash is now refused: a browser reads it as `/`.
- Fixed: a Run created with an input and no name now shows its placeholder name "Untitled run ..."
  until it is renamed, even with the Pipeline Manager off, instead of having no name at all. The
  commit PDO writes for what a Node left uncommitted names the Run's Pipeline while the Run still
  has its placeholder name.
- New seam: an extension that opens a hosted session may name a pilot guard, an Operation of its
  own (`OpenSession::guarded_by`, `pilot_guard` on the wire). The core records it with the session
  and asks it, before its own Operation, for every gesture that drives the terminal: opening it,
  popping it out, taking control, laying a text, configuring and relaunching. Whoever it refuses
  gets no terminal at all, not even read-only. Sessions without a guard are unchanged.
- The terminal says why it stays empty: `GET /sessions/<id>/pty/access` answers how the
  caller may open a session's terminal, or the refusal its PTY upgrade gets, and the interface
  shows that sentence over a terminal it may not open. A refused "Detach to OS terminal" says
  its sentence in a toast instead of failing silently. The route answers `404` for a session
  with no terminal to open.
- A concealed refusal of the pilot guard answers `404`, with no sentence, on every gesture it
  guards by the session's id: the terminal, its access route, the window, configuring and
  relaunching.
- Fixed: "Detach to OS terminal" on a session absent from the daemon's tmux answers `404`, no
  terminal session, instead of a `500` when the window failed to attach. The access route and
  the window word that `404` as for a terminal a concealed refusal hides, so neither tells them
  apart.
- Releases are cut by the CI of `main`: each change writes its CHANGELOG entry and its semver level
  (`level: patch|minor|major`, and `api:` when it touches the extension API) in a file of its own,
  `changelog.d/<ticket>-<slug>.md`, instead of under a shared `## Unreleased`. On every push to
  `main`, the CI takes the highest level of the fragments left, bumps the versions, assembles the
  fragments into the version's entry, numbers the draft ADRs, commits `chore(release)`, tags it and
  publishes, one push after the other in their order. `make release-bump DRY_RUN=1` shows the plan;
  `make unreleased-to-fragment` moves a former `## Unreleased` entry into a fragment.

## 2.138.0

- An archived Run whose teardown left folders on the disk (a permission, a copy that failed) shows
  it: the header of the Archived section counts these Runs in red (the count comes from the daemon,
  folded or not), the row carries a warning and "Archive incomplete - <size> left on disk", not
  dimmed, and its Info tab a banner with what is left, the cause and the last attempt. "Retry" (in
  the banner, or "Retry archive cleanup" on the row) needs the right to archive; it queues the
  teardown again and says "Retrying..." until it ends: the banner goes with a toast "Archive
  completed - <size> reclaimed", or updates with the new cause. HTTP: `{"kind":
  "retry_teardown"}` on `POST /runs/<id>/commands` answers `202` at once (`409` on a Run not
  archived); CLI: `pdo run retry-teardown <id>`. The `run_archive_incomplete` payload gains
  `bytes_left`; its `cause` names the error and the folder that refused it; a Retry that meets the
  same cause says it again. `GET /runs` rows carry `archive_incomplete`, and the header
  `X-Archive-Incomplete-Count` counts them among the Runs the query keeps, before the page (read it
  with `archived=only`). The extension API reference documents `run_archived`,
  `run_archive_incomplete` and `run_teardown_done`.
- Archiving a Run of a provided Runner also asks the Runner what the Run's clone holds that its
  remote does not: uncommitted files and commits never pushed (a node interrupted before its
  delivery). The `409 work_not_retained` names them with the reason `runner_clone` and the
  `runner`. A Runner that cannot tell (cut off, silent for more than a few seconds, or below
  protocol revision 9) refuses the archive with the reason `runner_unreachable`; `force` archives
  anyway; `pdo run archive` prints "Runner <id> unreachable, cannot read its clone". Runner
  contract: new `CloneState` request under protocol revision 9.
- A node on a provided Runner keeps the end of its transcript: what the harness writes once `pdo
  complete` answered (its result) reaches the Transcript panel, `pdo node transcript` and the cost.
  The Runner sends it as a last delta once the session stopped and its processes exited (what pi
  writes while it stops goes too), under protocol revision 8; an older Runner or daemon keeps the
  previous behavior.
- The Conversation panel reads a command run in claude's bash mode (`!`) as the person's line, `!
  command`, and its output as a notice, without the raw `<bash-input>` and `<bash-stdout>` tags.
  The Transcript tab shows the same command and its output as code blocks, without the tags.
- `make demo-daemon` copies pi's `models.json` with its `auth.json`: a host whose only pi provider is
  a custom one runs pi nodes on a demo daemon.
- **Breaking**: archiving a Run first checks that its work is retained, for the Run and every child
  it archives: in each repository it writes to, no commit since its fork, or its work merged into its
  source branch (merge, fast-forward, squash, rebase), or its head held by another branch (local or
  remote-tracking); and no uncommitted file in its worktree. Otherwise the archive is refused with a
  `409 {"error":"work_not_retained","runs":[...]}` listing, by Run and repository, the commits and
  files that would be lost, and nothing is touched. What git cannot read counts as not retained.
- `cleanup_run` takes `force: true` to archive anyway and `dry_run: true` to answer the same verdict
  in a `200` without touching anything; `pdo run archive --force` and `pdo run archive --dry-run`
  speak them. `retry_all` and `pdo run retry` are refused the same way and take `force` too.
- `pdo reap` never forces: it skips the Runs whose work is not retained and lists them at the end of
  its output.
- The archive dialog checks, as it opens, that the Run's work is kept elsewhere ("Checking that its
  work is kept elsewhere...", Archive waits for the answer). A work not retained turns it into
  "Archive this run and lose its work?": it lists, by Run then by repository, the branch, the
  reason, the commits (short sha and subject), the uncommitted files and a provided Runner that did
  not answer, a child run marked as such, and its button "Archive anyway" archives with force. An
  archive refused at send (the state changed meanwhile) reopens the dialog on what would be lost.
- The bulk Cleanup tells refused Runs apart from failures ("2 archived, 2 refused"): each refused
  Run lists what it would lose, folded to a summary past the first, "Archive anyway (2)" archives
  them only with force, and Close leaves them selected.
- Archiving a Run no longer loses its transcript: its transcripts are copied into its durable store
  (`~/.pdo/runs/<id>/transcripts`) before anything is removed, with the secrets PDO recognises
  (Anthropic, GitHub, GitLab, PDO and AWS tokens, private keys, JWTs, authorization headers,
  `*TOKEN*=`-style assignments, the Run's declared secret variables) replaced by a marker. The
  Transcript panel, `pdo node transcript`, the transcript search, the cost and Stats of an archived
  Run read that copy. Under a Racine des Runs, the transcripts no longer stay behind in the
  repository once the Run is archived. `pdo run forget` removes the copy too. The full stop after
  a masked token stays in the text. A Transcript panel open while its Run is archived reads the
  masked copy again, with no page reload.
- If the copy cannot be written, the Run is archived but keeps its folder, and a new
  `run_archive_incomplete` event (payload `cause`, `left_on_disk`) sets `archive_incomplete` on the
  Run's state.
- Archiving a Run answers once the Run and its children are archived, in a few seconds for a parent
  of many children: `200 {"status":"archived","archived_children":[...]}`, every Run archived from
  the answer on. Its teardown (end-of-run tidy, copies of its outputs and transcripts, then the
  removal of its worktrees, branches, snapshots and folder) goes on in the background, at most 4 Runs
  at a time; the disk is reclaimed a moment later, and `pdo disk` lists an archived Run as long as
  its folder is still there. Meanwhile, the transcript, outputs and pipeline of an archived Run read
  from its worktree until their durable copy is there. Its page mounts are released before the
  answer.
- A daemon stopped during a teardown resumes it at its next boot, for every archived Run whose
  folder is still on the disk; an archive left incomplete is retried there too. A teardown that ends
  after an incomplete archive appends a new `run_teardown_done` event, which clears
  `archive_incomplete`.
- A Run on the embedded Runner keeps its transcripts when the harness deletes its own files (Claude
  Code does after 30 days): at the end of each node attempt, and when the Run is archived, its
  conversations are copied into its transcripts mirror, `<repo>/.pdo/runs/<id>/transcripts` (claude
  project folders with subagents and the Pipeline Manager, pi and copilot sessions, a session given
  its own `CLAUDE_CONFIG_DIR` included). Once the Run is no longer live, the Transcript panel, `pdo
  node transcript`, the transcript search, the cost and Stats read the mirror; a sandboxed Run is
  copied from its staged home. A copy already made is not written again.
- `pdo disk` and `GET /disk/health` count the transcripts mirror in the footprint of a Run whose
  folder is under a Racine des Runs, outside the repository.

## 2.137.0

- The commit PDO writes for what a Node left uncommitted now names the Run and the Node:
  "<Run> > <Node> iter-<N>: completed" (the Run's name, else its Pipeline's; the Node's name,
  else its id), instead of "<node-id> iter-<N>: completed". Earlier commits keep their subject.
- A port mount made by a node on a remote Runner serves the app listening in loopback of that
  Runner's machine, through the link the Runner already opened to the daemon: no inbound port, SSH
  key nor cloud access. The mount follows the Runner its Run is on at each connection, so a Run set
  aside then taken up on another Runner keeps the same link. Its 502 says when nothing listens on
  the port of that Runner, when the Runner is disconnected, and when its `pdo` is too old to carry
  it. A Runner that does not answer is told disconnected after 5 s, then within a second while it
  stays silent. One mount carries at most 32 connections at once.
- **Breaking** (Runners): the runner contract reaches revision 7, a port stream of a mount de port.
  A Runner on an older `pdo` keeps running its Runs, but the port mounts of its Runs answer a 502
  until it is updated.
- `pdo page mount <name> --port <port>` mounts the port of an app listening in loopback of the
  daemon's machine and serves it, in HTTP and WebSocket and without any rewrite, at the root of its
  own origin `<name>.<Pages domain>`. A new instance setting, "Pages domain" (`pages_domain`,
  `PDO_PAGES_DOMAIN`), defaults to `pages.<host of the Public URL>`, `pages.localhost` for a local
  daemon; it needs a wildcard DNS record and certificate. Only PDO may frame the app. Nothing
  listening answers a 502 that names the port, an unmounted name a 404, both on a styled page that
  follows the light or dark scheme and that only PDO may frame.
- A port mount is entered through PDO only: its entry link `<Public URL>/pages/<name>/open` (printed
  by `pdo page mount --port` and `pdo page list`) checks that you may read the page, then hands the
  mount's origin a one-use ticket, traded there for its own cookie (8 h, your rights checked again
  every minute). Without that cookie the app sends you back through PDO, by way of the sign-in page
  when you are signed out; unmounting cuts every session at once, open WebSockets included. The
  app's script cannot act on PDO with your session. A browser that drops the mount's cookie (a
  frame whose PDO is another site, as `localhost` is for `*.pages.localhost`) shows a page that
  opens the app in its own tab, instead of looping through PDO. A person who may not read the page
  gets a readable refusal page.
- A port mount opens in a tab of PDO's center panel, beside its reading guide: the app in a frame
  entered through PDO, which keeps its state while you look at another tab and cannot replace PDO.
  Its tab shows where the app runs (the Runner, or `daemon` for the daemon's machine, and its
  port), red when the app stops answering (the daemon's 502 shows in the frame), with Reload, a
  menu to copy the link to the tab with its guide or to the app alone, and "Open in a new tab"
  for a login that refuses frames (a tab of its own, reused, which cannot reach back to PDO's).
  The guide's entries take the frame to their path at the app's own origin, `/login` included; an
  anchor scrolls the page the guide last led to. The daemon's pages at a mount's origin (502,
  refusals) are styled cards; a 502 names the mount, its port and the daemon's machine. A page
  unmounted while you read it says so in its tab, which stays until you close it, a directory
  mount included. `GET /pages` gives a port mount its `origin` and its `runner`; `GET
  /pages/<name>/answers` says whether its app takes a connection.
- Settings > General has a "Pages domain" row under the Public URL: its placeholder is the default
  derived from the Public URL, its tooltip the wildcard DNS record and certificate it needs and
  where the value comes from, the note under it the address a mount gets. Save is greyed while
  the Public URL or the Pages domain typed is not one.
- PDO served at its Public URL on another host than `localhost` (`http://pdo.localhost:5172`, to
  frame a port mount in local) opens its WebSockets without `PDO_ALLOWED_WS_ORIGINS`.
- `pdo page mount --port` prints the link to PDO's tab (with its guide) before the app's entry link.
- A tab of the tab bar narrows, its name ellipsed, before the strip scrolls; the tab shown keeps
  its whole name. In a narrow bar (a port mount's tools beside the tabs), a tab not shown gives its
  close button's room to its name, the button coming over it on hover. A port mount's chip always
  names its machine; a long Runner name is ellipsed first, never the port.
- A reload on a mounted page's tab opens that page again: the address names it (`#/pages/<name>`).
- The right panel, collapsed while the window was resized, opens again at its width in pixels,
  not at its old share of the window.
- **Breaking** (API clients): at PDO's origin, a request that is not a GET, HEAD or OPTIONS and comes
  from another site or a neighbour one (`Sec-Fetch-Site` `same-site` or `cross-site`, else an
  `Origin` that is not PDO's) is refused with a 403, on every route, the extensions' included, and
  so is a WebSocket opened from there. An origin listed in `PDO_ALLOWED_WS_ORIGINS` passes. The CLI,
  the agents and PDO's interface are not affected.
- **Breaking** (extension and API clients): a page mount sent by `GET /pages` has either a
  `directory` or a `port`, and a port mount has no `directory`.
## 2.136.0

- Extensions: contract version 1.5, additive: the UI seams `openSettings` and `openPanel`, and
  `RunnerProvider::wait_reason`. An extension built for 1.4 still runs.
- Fixed: firing, editing or deleting a Trigger that does not exist answers 404, trigger not found,
  before any authorization, instead of a Rights refusal judged outside any Project. A Trigger that
  exists keeps its refusal.
- New Run: the Run button no longer waits for the repository's branch list; a Run launched
  meanwhile starts from the repository's default branch, and the footer says "default branch".
  A secondary repository whose path changes no longer keeps the previous path's base branch.
- A branch fetch cut short (its window closed mid-fetch) no longer makes every later fetch of that
  repository fail with "the in-flight fetch ended without a result" until the daemon restarts.
- Every Run terminal names the Run first, then what runs in it: "<Run> > <node>", the Manager
  and the Run shell alike, in split, enlarged and minimized views; a node terminal's bar also shows
  its iteration and status in split view. The tmux session name moves to a chip whose tooltip gives
  it in full and whose click copies it for `tmux attach`, the bar confirming the copy.
- Fixed: in Settings, picking another category closes the skill bank instead of leaving it
  over the new page.
- The pipeline editor warns when no path leads to End; the pipeline still saves and launches,
  and its Run stops once nothing is left to run.
- New seam: an extension's UI opens the core's Settings on a category and a section,
  `openSettings({ category, section })` of `@pdo/extension-ui` and `CommandHost.openSettings`, and
  its own `topbar/end` panel or page, `openPanel("<extension>:<id>")` and `CommandHost.openPanel(id)`,
  with no click on the core's DOM. The categories of Settings become a public contract of the module.
  A panel already open stays open, the focus back inside; Settings already open moves there.
- Fixed: Settings sent to another category while open (from Settings › Diagnostics, say) keeps the
  unsaved changes of its form instead of dropping them.
- Fixed: the First pipeline tour says to press Enter after naming the image_list output, and warns
  that Escape drops the name and then closes the tour.
- Each output of a node shows when it was written, the exact date on hover; the date survives
  archiving the Run.
- New seam: a Runner provider says why a Run waits for a place, `RunnerProvider::wait_reason`
  (`WaitReason { reason, remedy, link }`), `None` by default. `POST /runs` answers it as `waiting`
  beside `queue_rank`, and `pdo run create` prints it under "waiting for a Runner": the reason,
  what to do so that the Run waits less, and the link where to do it.
- A mounted page whose read an extension refuses as concealed answers exactly like a page nobody
  mounted (`404`, same body), so the answer no longer reveals that the page exists.
- Pasting an image with Ctrl+V (Cmd+V) on a node's terminal opens the import window with the image
  already listed; a text paste still goes to the terminal.
- Fixed: past 99, the counter of an extension icon in the top bar shows a solid dot instead of "99+",
  so the icon stays readable; the exact count is in its tooltip.
- Fixed: a Run on a remote Runner keeps its creator's git credentials after a daemon restart or once
  its Runner is back, so its nodes deliver again on a private HTTPS forge.
- The "Import a pipeline" window no longer promises a draft for a Claude Code workflow: it says the
  import creates a new test pipeline, which is what it writes (version v1, flask 0).
- An agent node now finds the folder of each output port and its live folder already created when it
  starts, as a script node did, so a shell redirect writes its report on the first try.
- On a provided Runner, a node whose outputs were mirrored by its completion and its end at the same
  time no longer fails its delivery with "No such file or directory".
- For contributors: the repository's grilling skill offers "I want an explanation" on every closed
  question, and its closing question asks which point remains in the same answer.

## 2.135.1

- `pdo skill show` labels a skill PDO seeds itself "provided by PDO, read-only" instead of "provided
  by an extension"; the pipeline-doctor skill loses a stray drafting note.

## 2.135.0

- Agrandir shortcut: Ctrl+Shift+Enter (⌘⇧↩ on a Mac) enlarges the terminal or the Conversation of the
  node on screen, and collapses it back to split, wherever the focus is, the terminal and a text
  field included; nothing reaches the agent or the field. Without a target the keystroke stays the
  browser's. The Expand and Collapse buttons end their tooltip with the shortcut, which replaces
  "Esc" on Collapse.
- On a dialog in the foreground (New Run, an artifact, a confirmation, an extension's modal, the
  import window…), Ctrl+Shift+Enter toggles its Expand, exactly as the button left of ✕ does, size
  remembered per kind of dialog; that button's tooltip ends with the shortcut. In an artifact, while
  a mermaid diagram shows, it opens the first visible one in the viewer instead; with the viewer
  open (a diagram or an image), it closes it, as Escape. The command palette, Settings, Stats, the
  extensions' pages, the support agent's terminal and the dialogs without the modal gestures hide
  what is under them from it. Ctrl+Shift+Enter no longer submits a dialog (Ctrl+Enter still does)
  nor follows a palette row. Tab stays inside the import window.
- Front: a shortcut registry (`shared/lib/shortcuts.ts`: `matches`, `label`, the one "the user is
  typing" guard `isTyping`) and a foreground registry (`shared/lib/foreground.ts`,
  `useForegroundSurface`): a surface registers in its layer as a target or as a screen, and the one
  Agrandir listener aims at the highest.

## 2.134.4

- For contributors: the GitHub CI now runs the frontend's vitest suite on every pull request and on
  main, so the pull request that breaks a test goes red; `make gate` lists it once, as a CI step.

## 2.134.3

- For contributors: a cargo build without the frontend dependencies says how to build without the
  UI; `make scoped` does it by itself on a diff without frontend, and `make gate` no longer lets an
  inherited `PDO_SKIP_FRONTEND_BUILD` empty the UI its smoke step checks.

## 2.134.2

- For contributors: `make scoped` and `make gate` end their log with a stable `GATE: OK` or
  `GATE: FAILED <steps>` line, and the agent docs give their duration and the command that runs
  them in the background without cutting them.

## 2.134.1

- For contributors: `make fast` now checks the CHANGELOG language (English ASCII, no ticket id,
  no issue number) in seconds, and its error names the line and the fix. `AGENTS.md` lists the
  form rules the gates check.

## 2.134.0

- The daemon compresses its answers (gzip) for the clients that accept it: the interface and the
  lists load faster on a remote instance. A client that asks for no compression, such as the `pdo`
  command line, gets its answers as before.

## 2.133.4

- A bounded loop no longer stalls when a member that runs on some laps only (a human validation
  reached after a reviewer's GO, a fixer run on a FAIL) rejects on its first run: that member now
  runs the region's lap (iteration 2 on lap 2, session `…-iter-2`, artifacts under `iter-2/`), and
  its `else` edge starts the loop's next lap. Before, it ran iteration 1, its return edge was
  dropped and the Run stayed `running` with nothing alive. Runs already stuck stay stuck: start
  the loop's entry node again. The node's iteration selector counts up to the last lap it ran
  (`3/3` for laps 1 and 3), never `3/2`. Thanks to Taklin1.

## 2.133.3

- Importing a pipeline with its skills puts the skills it recreates under a folder named
  *imported with <pipeline>*, in English like the rest of the interface. A folder created earlier
  under its French name keeps that name, and later imports of the same pipeline still go into it.

## 2.133.2

- `pdo run wait` rides out a daemon restart or a slow daemon: instead of exiting 1 on the first
  lost connection, it reconnects with a growing delay (2 s up to 30 s), keeping its place, so a
  child run that ended meanwhile is still returned. Each attempt prints a line on stderr. It gives
  up when `--timeout` elapses (exit 2, or 1 if the daemon never answered); without `--timeout` it
  keeps trying. **Breaking** for scripts: exit 1 now means the daemon never answered or refused
  the call, no longer a connection lost mid-wait. The `pdo-orchestrate` skill says so (version 5).

## 2.133.1

- Copying from a node's terminal works with Cmd+C on macOS, and every copy gesture (Ctrl+C or
  Cmd+C on a selection, the Copy button, Ctrl+Shift+C) gives the same text: Claude Code's
  two-column margin, its `●`/`⏺` bullet and the trailing spaces are dropped, so a command pastes
  straight into a shell, and a YAML or code block keeps its relative indentation. Ctrl+C without
  a selection still interrupts the session. Thanks to Hedgencia.

## 2.133.0

- Extensions: contract version 1.4. The catalogue no longer lists the operation `open_assistant`
  of the pipelines, and the core starts no session of the kind `library_assistant` any more: the
  Pipeline assistant opens the support agent. The kind stays readable, so an extension written for
  1.0 to 1.3 that names either still compiles and runs unchanged.
- The edge panel edits a condition holding an `any` without losing it: an "Any of" group lists
  its clauses, each edited as a row, next to the AND rows; "Add "Any of"" starts one from
  scratch, and the X on its header removes it. A member the panel cannot represent is shown as
  written and kept. Opening then saving an edge gives its condition back key for key; a gesture on
  a row rewrites that row only.
- `pdo pipeline draft show <id>` prints a pipeline's shared draft, the one the editor and every
  open canvas show, unsaved changes included, with its nodes' prompts; `pdo pipeline draft save
  <id> <file>` writes it live on every open canvas, signed by the calling Actor, without recording a
  version. A YAML that does not parse is refused with its reason, the draft unchanged; so is a
  prompt for a node the YAML does not define, and the YAML's warnings are printed. `show` prints
  the YAML as the editor writes the file, the prompts as comments, so its output saves back as it
  is. The canvas says who wrote from the command line ("You wrote from the command line"), one line
  for a run of writes, each edge or node named as it now stands. A write that only removes (an
  edge, a node) reaches the open canvases too, where it used to stay unseen until the next write.
- `pdo pipeline save` of what the last version already holds records no new version.

- PDO seeds a new managed skill, `pipeline-doctor`: best practices for designing a pipeline (start
  from the human, size, layout on the canvas, node prompts, declared outputs), with references on
  the pipeline YAML and on editing the shared draft. Like every skill PDO manages, it is locked in
  the bank and delivered to the support agent. Seeded skills can now carry reference files.
- A condition `when: {any: [A, B]}` reads "A or B" on its edge, in the editor and in the Run view
  ("Verdict = Pass or iter ≥ 5"), instead of an unreadable dump of the list. Condition pills now
  write their operators as symbols (`≥`, `≤`, `≠`), like the edge panel.
- The Pipeline assistant button (the agent glyph left of `(i)` on a pipeline's canvas) opens the
  support agent's window, the question ready to finish: `/pipeline-doctor source pipeline : <name>
  question : `. The agent works on the shared draft with `pdo pipeline draft`, live on the canvas,
  without recording a version. **Breaking**: the library assistant is gone: its Assistant tab in
  the Pipeline info panel, its `/sessions/libassist`, `/sessions/libassist/focus`,
  `/sessions/libassist/save` and `/sessions/libassist/draft` routes (now 404, as is any other
  unknown address under the daemon's API paths but `/runs/`, where the page used to answer), its idle-timeout
  instance setting (`libassist_idle_ttl_secs`, ignored if still sent), the draft notice of kind
  `assistant` and, for extensions of rights, the Operation `pipeline` × `open_assistant`. An agent
  writing the draft shows among its participants as "Agent". A `pdo-libassist-*` session left
  running by an older daemon is reaped.

## 2.132.1

- A provided Runner no longer loses its link for good when a node completes with many large files.
  A completion carries the node's whole iteration, `live/` included, in one message, and so does
  the Fin de nœud, with the session's transcripts; past 16 MiB the daemon's end broke the link,
  and the completion, kept until applied, was sent again at each opening: the Runner linked and
  broke about twice a second, every Run on it lost its link, the node stayed `running` and its
  terminal said "runs on another Runner". The files of each message now fit in 12 MiB together.
  They cross in this order: the outputs out of `live/`, the main transcript, the subagents'
  transcripts, then the files of `live/` (the live relay already brought them). An output left
  on the Runner leaves its `.not-shipped.md` note, like a file over 8 MiB, unless the daemon
  already holds the file (from the live relay or the completion): it keeps it, with no note
  beside it. A transcript left is logged by the Runner. The Runner sends no frame past what the link carries, and logs it as an
  error instead of breaking the link of every Run it holds: a reply too large reaches the daemon
  as an error saying so, and an agent's call too large (`pdo complete`, `pdo page mount`,
  `pdo ext` with large files) is answered `413 too_large` instead of "the link is down", logged
  by the Runner. Its message says how much a Runner sends at once (about 9 MB of files per
  command) and what to do: send fewer or smaller files, for example split the page into several
  mounts. The refusal of a command over 50 MB of files says the same: past the 50 MB, about 9 MB
  cross at once. In the node panel, a live folder counts only the files that reached PDO, and a
  live folder, an image port or a Markdown or HTML output lists the files that stayed on the
  Runner under "Stayed on the Runner": each chip opens its note in PDO's viewer. The note gives
  the file's size in MB and no longer cites internal references.
## 2.132.0

- The status bar's gauge shows the capacity of the Runners when a provider of Runners gives it: the
  Runs that hold a place on the places (server icon), `· N lost` in red, `· N waiting` in amber,
  the whole gauge amber once every place is taken (past it included, while a Runner drains). Its
  tooltip lists each Runner (state, Runs on places), the Runs waiting, and the sessions of the
  daemon's machine; a click opens the page the provider names. Without a provider, the sessions
  gauge does not change.
- New seam: a provider of Runners gives its capacity, `RunnerProvider::capacity()`
  (`RunnerCapacity`, `RunnerCapacityLine`, `RunnerCapacityTone`; `None` by default), and signals a
  change with `Host::runner_capacity_changed()`, announced on `/ws` as `runner_capacity_changed`.
  `GET /sessions` gains `capacity`, present only when the provider gives one. Additive: an
  extension that gives none runs unchanged.
- Extensions: contract version 1.3. The Host gains `Host::runner_capacity_changed()` and a
  provider of Runners `RunnerProvider::capacity()`. An extension written for 1.0, 1.1 or 1.2 runs
  unchanged.

## 2.131.0

- The setup Run's agent (`pdo-starter-pipelines` skill, version 2) now stops at three points and
  waits for the user: after the table of the five pipelines, after the list of missing
  prerequisites, and on the values table. It shows every blank with its proposed value, where it
  was found and "inferred" when nothing writes it down, then asks "Approve these values" or "Change
  a value": nothing is written, filled or imported before that approval. With no remote, it
  proposes "no push, no merge request" first, and the report links are relative Markdown links
  (`[<name>](#/pipelines/<id>)`), never the daemon's address. Each table no longer depends on the
  agent writing it as a reply (Claude Code folds what it writes while thinking into a one-line
  summary): the setup node declares three live artifacts, `pipelines`, `prerequisites` and
  `values`, which the agent writes and the Run view shows, and the full table goes in the preview
  of the question's first option. The skill also asks every inferred value in its own question
  (a method blank set by its rule is not "inferred"), shows the full table again in each approval,
  keeps a typed value word for word, and checks an existing pipeline with `pdo pipeline export`.
  Since a question with a preview takes no typed answer in Claude Code's dialog, each inferred
  value also offers "Another value", whose text is then asked in a question without preview, and the
  prerequisites say whether the code host's CLI is logged in without copying its accounts and
  hosts.
  The setup node and the interactive nodes of `pr-review` and `simple-conversation` now carry the
  `pdo-interactive` skill they invoke. A daemon that already imported `setup-starter-pipelines`
  keeps its copy, without the live artifacts: delete it to get the new one at the next setup.
- A native question's card in a node's Conversation view now shows an option's preview (the table
  or mockup Claude Code's question dialog shows beside it) as Markdown above the options: the
  first option's preview until one is picked, the picked option's after, and the answered
  option's once answered. Answering such a question from the card works: in Claude Code's dialog a
  question with a preview takes its option's digit, then Enter (the digit alone only moved the
  cursor, and the card ended on "Still open?"). The card offers no "Other" field on that question,
  as the dialog has none.
- The source branch's sync button no longer says "Gap unknown — the last fetch failed" for a
  repository with no remote: it reads "No remote: nothing to fetch", and its popover says there is
  nothing to fetch or compare with, and offers no "Fetch again". The popover opens in a layer of
  its own, above the window it is in, and flips up when there is no room below: the bottom of the
  "Set up starter pipelines" window no longer cuts it.
- Ctrl+K › "Set up starter pipelines…" (also under "New pipeline" in an empty Pipelines list) opens
  a window that says what the setup agent does and lists the five starter pipelines. Pick the
  Project (one alone is preselected) and the branch of its primary repository, shown read-only,
  then "Set up" (Ctrl+Enter): the window closes on the "Set up starter pipelines" Run, its
  interactive node in view. With no Project yet, "New project" opens the Project window; the
  Project created is selected and the focus moves to "Set up". A refused setup stays in the window
  with the route's message. When the pipeline list already holds starter pipelines (by their
  template name, or a "(2)" copy of it), an "Already set up once" banner says a new setup imports
  copies and leaves them unchanged. A Project without repository gets one from the window's Repo
  row ("Add a local folder…"), and the window reads the Projects again when the browser window
  comes back, so a repository added from the CLI shows without reopening it.
- The Project window (New project, its pencil in Settings › Projects) has "Add a local folder…"
  under its repositories: the folder picked is validated as a git repository, then listed and
  checked. On a blank instance, with no recent repository, it is the way to name the first one.
- Ctrl+K: with a query, the Commands group comes first when its best match is as good as a Run's
  or a Pipeline's, and the selection's group leads only when one of its Actions matches by its own
  name; matched only through the selected Run's name, it ranks with the other groups by its match.
- `pdo starter-pipelines setup <project> [--source-branch <branch>]` and its route `POST
  /starter-pipelines/setup` start the "Set up starter pipelines" Run of a Project, on the branch
  given (the Project's default otherwise), and print its id and link. Its single interactive node
  has the `pdo-starter-pipelines` skill. The setup pipeline `setup-starter-pipelines` ships with
  PDO and is imported, as a test pipeline, only when the registry has none: an edited one is kept
  and used. The route asks `run` x `create`, and `pipeline` x `create` when it imports, in the
  Project; a refusal is a `403 operation_refused` and creates nothing.
- The skill bank's "PDO" folder holds a new built-in skill, `pdo-starter-pipelines`: how an agent
  builds a team's first pipelines from its repository, with the five starter pipeline templates
  (`simple-conversation`, `pr-review`, `simple-bugfix`, `implement-loop`, `grill-orchestrate`) as
  its reference files. Locked like the other built-in skills, it is rewritten with its templates
  when a new version of PDO changes them. The Support agent does not receive it. A built-in skill
  can now carry reference files. The beta kit `scripts/starter-pipelines/` is removed.
- `pdo pipeline fill` fills starter pipeline templates without Python and without the daemon:
  `--list` prints the blanks (`{{name}}`) of each template, `--values <file.json> --out <dir>`
  writes them filled, a multi-line value indented as the line of its blank. A blank left without
  a value, or a `{{` left after the fill (named with its line), is refused (exit 1) and nothing
  is written; an unused value is a warning, and `--list` warns of a `{{` that is no blank.

## 2.130.0

- Extensions: contract version 1.2. The Host gains the read of the instance's effective session
  cap, `Host::session_cap()`. An extension written for 1.0 or 1.1 runs unchanged.
- `make stress FILTER='<filterset>' [RUNS=3]` runs the tests a nextest filterset selects several
  times on a loaded CPU and counts in how many runs each failed or leaked, for a test that fails
  in a gate and passes alone. `make fast` refuses a `std::thread::sleep` in the daemon's
  integration tests unless a `// blocking:` comment says why it never freezes the test's daemon.
- New seam: an extension reads the instance's effective session cap, `Host::session_cap()`
  (`SessionCapRead`): the stored setting, else `PDO_SESSION_CAP`, else the default, the value the
  admission applies, read again at each call. `None` by default and with the `NeutralHost`.
- On a provided Runner, a node whose session is slow to start is no longer interrupted as
  `session_died` before its session exists: from its start until the Runner answers its launch,
  the liveness sweep counts the session alive. A node stopped or restarted while its session
  starts leaves no session of the replaced Tentative running on the Runner.
- Stopping a node records it as `stopped` at once, before its session is stopped: on a provided
  Runner whose session is still starting, the node no longer shows `session_died` until the
  Runner answers the launch. Retry and Cancel record their stop first too.
- On a provided Runner, the terminal of a node opened while its session starts stays open and
  shows the session once it exists, instead of closing at once. Opening a terminal records its
  `node_taken_over` once the terminal attaches, not before.
- `pdo runner` starts in milliseconds again on a machine that kept hundreds of dead tmux sockets:
  looking for the sessions a previous process left, it skips a socket no server listens on
  instead of running `tmux` on each.
- The `session_died` cause of a node on a provided Runner gives the memory available, the free
  swap and the state of the tmux server of that Runner's machine, read there, instead of the
  daemon's. A `pdo runner` of an earlier build sends none, and none are shown: update `pdo runner`
  with the daemon. The runner contract moves to revision 6 (field `host` of `session_ended` and
  `sessions_probe`); an older peer ignores it.
- A `pdo runner` that stops the sessions a previous process left also removes the tmux sockets
  no server listens on any more, instead of leaving them in the user's tmux folder.
- The core's tests no longer leave daemons, Runners or tmux sockets running: the update tests
  stop the daemon an update relaunched before removing its folder, and the test Runners run in a
  process group of their own, stopped on a panic too, or at the next test when a test was
  killed outright. The socket of a test Runner's tmux server goes with it, even when that server
  exited on its own just before the test ended.
- Fix: `node recover` (and Retry, Restart, a relaunch the Runner provider asks) after the loss of
  a provided Runner looks for the node's conversation first, in the daemon's transcript mirror,
  before the Run is assigned again. The node resumes that conversation and its Point de reprise on
  whichever Runner the Run moves to, the embedded Runner included; it no longer restarts saying
  "the session died before its agent wrote one" when a conversation exists elsewhere. Without a
  conversation in the mirror, it restarts with the reason "conversation absent from the daemon".
- Fix: "Relaunch" on a node whose Runner was lost (banner, node bar, canvas, Ctrl+K) is always its
  recover. Without a conversation in the mirror it restarts the same iteration from its Point de
  reprise instead of starting the next one, resets no downstream node, and a toast says why (its
  cause, the whole reason in its tooltip). `pdo run events` shows the mechanism and the reason of
  a recover, an Affectation to the embedded Runner, and the loss of a Runner ("<Runner> lost:
  <why>") or its return ("<Runner> back") instead of repeating its clone; the restart a
  recover falls back to names who relaunched.
- Fix: the new Affectation of a relaunch is asked as the Run's creator (`AssignmentRequest.actor`),
  as a Reprise is, never without an actor: the Run keeps its creator's credentials on its new
  Runner. A provider reads `relaunch_of` to prefer the Runner the Run was on.
- A Run no longer leaves processes running behind it. When a Run ends, its Runner stops its node
  sessions and every process whose working directory is in its workspace (a server or watcher an
  agent started detached), its Pipeline Manager aside; when it is archived, everything, then the
  workspace goes. `SIGTERM`, then `SIGKILL` ten seconds later. The embedded Runner does it on the
  daemon's machine; a provided Runner does it itself, told at each opening of its link and at each
  end or archive the Runs it is still entrusted (runner contract revision 6, `EntrustedRuns`), so
  what it missed while it was down, or what a previous process of it left, goes too. Update `pdo
  runner` with the daemon: an older one is never told and keeps what it kept. A `pdo runner` that
  stops ends every session and process left in its workspaces. The `Tmux` port gains
  `pane_pids` and `server_pid` (default: none).
- On a provided Runner, a node whose agent ended its turn on a background task still running (a
  command, a monitor, a background subagent) no longer shows "Awaiting you": the Runner relays
  the transcript before the turn end, so the daemon sees that work open. A wait declared anyway
  on a late transcript lifts at the next sweep once the transcript shows the work open. Update
  `pdo runner` with the daemon: with an older one, the wait waits for that sweep, and a set-aside
  asked in the meantime may not see the work yet.
- A Run whose waiting node still has background work open is no longer set aside (`POST
  /runs/{id}/set-aside`, `Host::set_aside_run`): the refusal is `node_working`, its reason says
  "background work still open". A delay waits for that work like for a node at work, then
  refuses with `turn_not_ended` (its reason now ends "still at the end of the delay"). Its
  session and its work are left running. At a Drain's deadline, such a node is cut.
- The session cap bounds the daemon's machine only: the nodes of a Run assigned to a provided
  Runner no longer count against it, nor wait for it. Node sessions of the embedded Runner and
  hosted sessions still count, and the status bar gauge shows that count. An instance whose Runs
  ran on provided Runners now starts more embedded nodes at the same cap.
- Fix: a node `waiting` for a session slot refuses an agent's completion. A Restart throttled at
  the cap left its iteration `running`, and a late `pdo complete` of the session it replaced was
  accepted. `pdo complete`, the turn-end auto-completion and a completion relayed by a Runner are
  now refused with `node_waiting` (exit 4, nothing recorded), and so are its `pdo fail` and
  `pdo skip` (exit 4 too, with the same guided text). A person (Approve, now offered on a
  `waiting` node) or the Pipeline Manager still marks the node done, even one that never started:
  nothing is delivered for it, and its declared outputs must be there. The node panel reads such a
  node `Waiting` (no longer `Running` with a ticking duration), attaches no terminal to it, and a
  keystroke on it no longer records a take-over.
## 2.129.1

- On a provided Runner, after a Retry of a node whose Runner was presumed lost, the terminal of the
  previous iteration stays readable: when the Runner comes back and the daemon stops that earlier
  session, it freezes its pane first, as a reap does.

## 2.129.0

- On a provided Runner, an isolated node starts again: it receives its skills (the Run's, its
  own, and `pdo-components`) in its sub-worktree on the Runner instead of being refused with
  `skill delivery failed`. On a provided Runner, delivered skills are excluded from git there as
  on the daemon: no node commit, Run branch or Point de reprise carries them. The Runner reads
  the skills a seed names (`RunnerRequest::Seed.skills`): update `pdo runner` with the daemon, or
  an older one leaves them untracked there.
- An agent that stages everything (`git add -A`) no longer commits the prompt, settings and
  artifacts PDO writes under `.pdo/` of its working directory: the launch leaves a
  `.pdo/.gitignore` ignoring them (and itself) when `.pdo/` has none. The `.pdo/` paths the
  repository versions stay as they are.
- A reply, from the Mode Chat or the node panel, is typed into the agent's input instead of
  pasted: the agent receives exactly the text, line breaks included, with no `<pasted_content>`
  tag and nothing left from an earlier message. Each built-in harness (`claude`, `copilot`, `pi`,
  `opencode`) declares an input profile, measured on its binary; a harness declared in
  `descriptors.yaml` may declare one (`input`), and without one the reply is pasted as before.
  See [Typed reply](docs/reference/harnesses.md#typed-reply-input-profile).
- The text being written in the reply box is a draft per Run, kept on the device: it stays
  through a change of Run, a switch to the Mode Canvas (whose box shows the same text) and the
  next node taking over. It is emptied once sent and kept when the reply is refused.
- Mode Chat: the head's Terminal shows the node's terminal in place of the thread and the
  reply box, the Path and the Runs staying; the same button brings the thread back. The draft
  is typed into the agent's input, not sent, on the way in, and what the input holds comes back
  into the draft on the way out. Nothing is typed into a terminal another person drives.
- Mode Chat: the recipient shows only when two nodes have a live session; the keyboard hint moves
  to the send icon's tooltip; a reply leaves without a "Sent" line, its bubble in the thread
  being the receipt. When the agent waits for you, one line above the box says for what: its
  question, or the permission, the harness's dialog or the silent wait only its terminal shows,
  with "Open the terminal".
- The node panel's reply box (Mode Canvas) sends on Enter like the Mode Chat's, Shift+Enter
  breaking a line, the keys in Send's tooltip; a sent reply leaves without a "Sent" line there
  too, and a refusal says the text is kept. The Mode Chat's Terminal button keeps its name while
  pressed ("Back to the conversation" in its tooltip). On a phone, a toast shown over the open
  terminal sits on its bar instead of its input line.
- Claude Code's folder trust dialog ("Quick safety check") is recognized as a blocking dialog of
  the harness: the node waits for you with "Claude Code is asking you", in the banner and above
  the reply box.
- Mode Chat: the live artifacts move to the Path's Files, in a "Live artifacts" section under the
  Outputs, for the iteration or all of them: each row gives the type (`component · table` for one
  the thread shows), the path and the time of the last write, pulses once at each new write and
  opens in the enlarged panel. The thread keeps only the live artifacts that carry a component,
  under the action that first wrote them, in their node's section, updated in place; the others are
  no longer previewed in the thread.
- Mode Chat: an agent quiet for 30 s after a message of its own no longer reads "is working…": the
  line says it seems to wait at its prompt, and counts from that message.
- API: `POST /runs/<run>/nodes/<node>/input` types a text into a node's agent input without
  Enter, `POST /runs/<run>/nodes/<node>/input/take` reads it back and empties it.
- Mode Chat on a phone is laid out for 390 px: the head's icons (Runs, Approve, Terminal, Path,
  Canvas view) and the drawers' icons sit centred in 44 px targets; the Path drawer and the Runs
  drawer carry their title once; an injected component takes the thread's width on one header
  line (Expand as an icon; the file and the write time move to the caption's tooltip and to the
  enlarged panel's header), and a diagram
  fits that width, its zoom and full screen in Expand; the reply is one 44 px line with 36 px
  proposed answers, without the recipient selector nor the keyboard hint. The node's counter
  reads the same in the head, on its Path card and on the loop card (the lap of its own loop,
  `2/5`, never another loop's), from the loop's first lap on.
  The Path's exits no longer overlap when two share the column. The Files of the Path drawer, the
  enlarged panel's Close and the diagram's full-screen exit are 44 px targets too, the Files'
  tools shown without hover; enlarged, a diagram fits the panel's width. So are the Path drawer's
  Inputs and Outputs heads, its node cards, loop cards and exit conditions (however short, "else"
  included), a file's row and the file name that opens it, the row kept within the drawer. The
  proposed answers of a single choice stay on one line beside "proposes", scrolling sideways when
  they overflow. A thread opens at its bottom even when a component grows once drawn.
  The thread stays on its latest line while components draw and the on-screen keyboard opens; a
  sent reply brings it back down, then the person's bubble into view.
- An injected component is written once, in a live artifact: the "pdo-components" skill (version
  3, delivered to every agent node) teaches only the Markdown file of `live/`, no block in the
  message and no double write, and now lists the chart and the diagram too. The terminal shows the
  file's write instead of the raw description. In Mode Chat the component sits under the row of
  actions that wrote its file ("1 action · Write live/results.md"); a rewrite updates it in place
  and moves it under the newer write, its header reading "12:47 · 2nd write". A live artifact no
  write of the thread names stays at the thread's foot. A block written in a message (earlier
  Runs) is still rendered. New seam: `placeLiveArtifacts` (`run/model/liveAnchor`), and
  `ConversationView`'s `anchor` prop.
- Mode Chat's thread reads at a glance: the agent speaks in neutral bubbles on the left, the
  person in primary-tinted bubbles on the right, tool calls fold into one quiet line ("3 actions ·
  Bash ls, Read README.md"), and a node running alongside slots its messages in at their time,
  under a label with its colour, status and name. An injected component (table, chart, form,
  diagram) leaves the message bubble for one frame at the thread's width; its header holds the
  kind, the caption, the live file and its write time, the component's own tools (diagram zoom,
  "Show the values" of a chart, which now hides its values table until asked) and Expand. A block
  PDO cannot render stays text in its bubble. A sent form reads "Sent as your reply".
  **Breaking**: in Mode Chat the reply is one line, "To <node>", a field that grows with the text
  and the send icon; **Enter sends and Shift+Enter breaks the line** (it was Ctrl+Enter). A
  proposed answer now fills the line instead of sending, under "<node> proposes". The node panel's
  Conversation keeps Ctrl+Enter. New seams: `threadParts` (`run/model/injectedBlocks`),
  `interleave` (`run/model/threadInterleave`), `sendsReply` (`run/model/reply`), `blockHead`
  (injected catalogue), `ComponentFrame` and the frame slot `useComponentFrame` / `FrameTools`.
- Mode Chat, around the thread: a file the agent read or wrote reads `live/architecture.md` (or its
  name) in the actions line, the full path in its tooltip; a node alongside folds its actions the
  same way, marked with its colour. A live artifact that mixes text and components shows whole,
  inside the frame's margin. A form already answered stays "Sent" after a reload and shows the
  values it sent; a live form the agent writes again is posed afresh. Expand on a component, in a
  message or a live artifact, says its caption once, puts its tools in the header and gives it the
  panel's width; its meta line names the kind only (`MarkdownArtifactModal`'s `component`). An
  opened or answered form says "Comment" once (the toggle gives way to the note). On a phone, the
  enlarged panel fits the screen whatever the UI scale. A diagram's return edge stays inside its frame. "Ask about" prefills
  "About <part>: " (it was in French). Picking a node in the thread or the Path puts it in the
  address (`#/runs/<id>/nodes/<node>`), so Back returns to the node read before. New seams:
  `liveFormAnswer` and `formAnswer` (`run/model/conversation`, the reply text; `formAnswered`
  is gone), `formReplyValues` (`run/model/formReply`), the injected reply context's `answer`
  (it was the boolean `answered`), `ExpandedFrame`, `writeNodeAddress` (`app/useSelectionAddress`).
- The Run's page is tidied in both modes. The top bar no longer switches between Mode Chat and Mode
  Canvas: the switch is an icon at the end of the Run's tab row (Mode Canvas, "Chat view") and at
  the end of the thread's head (Mode Chat, "Canvas view"). The thread's head is one line: the
  node's status, the breadcrumb pipeline › node, then icons (Approve as a check, Terminal, the
  switch); the Run's name, duration and cost leave it. The Path reads as a small flow (previous,
  current node with Approve at its foot, "Next · when it completes" with each condition as the
  canvas's edge pill and a loop as a dashed card) and no longer guesses a "likely" exit. The Runs
  list, the Path and the node's detail panel collapse to a rail from a button in their header, or
  with `[` and `]`; the state is kept on the device. On a phone the drawers stay, with no collapse.
- In Mode Chat, an agent message can carry an interactive diagram: an `openui` block with an
  `Architecture` component (nested groups, nodes with status and badges, typed edges, a legend)
  that PDO lays out itself. A click on a part shows its detail, and "Ask about" fills the reply
  box with a sentence about that part, left unsent. Buttons zoom, reset and go full
  screen; the wheel zooms in full screen only. It scrolls sideways on a phone. New seams:
  `layoutArchitecture` and `askAboutText` in `run/model/`.
- In Mode Chat, form fields are thumb-sized on a phone (53 px high, 16 px text) and the form takes the full width of its bubble.
- In Mode Chat, an agent can ask a short form: fields for a short text, a choice (one or several
  options) or a yes/no box, with an optional comment under "Comment". Submit sends your values as
  your next message in readable text ("Form reply: env: staging, migration: yes"). A required
  field left empty is flagged before anything is sent; a form already answered is not sent twice.
  New seams: the `Form` component of the catalogue and `formReplyText` / `formErrors` in
  `run/model/formReply.ts`.
- In Mode Chat, an agent message can carry a chart: an `openui` block with `Chart` draws bars, lines
  (several series), a pie or scatter points. The legend and the values sit under the plot, so they
  read on a phone; hovering shows the value. A chart with empty, ragged or non-numeric data stays on
  screen as the text the agent wrote.
- Every agent node now receives a short, locked "pdo-components" skill (badge "Built in"):
  it teaches the `openui` syntax and asks the agent to also publish each component as a live
  artifact, a Markdown file in `live/` holding the same block. Guidance only, never required.
- A live artifact that holds an `openui` block renders as the component, in the Mode Chat thread
  and in the artifact viewer of the Canvas view, with no "injected" label in its header.
- In Mode Chat, an agent message can carry a table: a fenced `openui` block written in OpenUI Lang
  shows as a table you sort by clicking a header, readable on a phone. A block PDO cannot render
  (invalid, unfinished, or not a known component) stays on screen as the text the agent wrote. New
  seams: `splitInjectedBlocks` and the closed catalogue in `run/components/chat/injected/`.
- Chat view on a phone: the Runs list (menu icon) and the Path with its Files (Path icon) open as
  full-screen drawers over the header, closed by their cross or Escape, and the Runs drawer closes
  when you pick a Run. The hint line above the reply box is gone, touch targets are 44 px, and the
  page follows the on-screen keyboard. The enlarged artifact panel fills the screen. The canvas on
  a wide screen is unchanged.
- Chat view: while the agent works, a line under the last event of the thread says what it does
  (the tool call in progress, or "<node> is working…"), the time since its turn began, and an
  Interrupt button that presses Escape in the node's terminal (it says so when another browser has
  control). The live artifacts of the node show in the thread as a cut preview with Expand, which
  opens the enlarged panel. An interactive node has Approve above the reply box, and the options of
  a declared wait stay buttons above it. Retry, Start, Restart, Stop, the terminal and the settings
  stay in the canvas.
- Chat view: the page of a Run has a second layout centred on the conversation, next to the canvas.
  The list of the Runs sits on the left and the thread of the current node in the centre, with its
  reply box. The top bar's Chat view and Classic view (canvas) icons switch between the two, on the
  same address; the choice is kept per device, and a narrow screen opens the Chat view by default.
## 2.128.0

- Interactive nodes under GitHub Copilot: when the agent ends its turn, the node and its run turn
  "Awaiting you" with "The agent finished its turn and waits for you" on the banner, as under
  Claude Code and pi. Copilot reports its turn end to no hook, so the liveness sweep declares the
  wait, about a minute after the turn ended. A turn the agent ends while a background shell
  (detached included) or a background subagent it launched still runs declares nothing, and no
  longer auto-completes a node at its turn end; the harness support table's **Background work**
  row is now present for `copilot`.
- Claude Code nodes: a turn the agent ends while background work it launched still runs (a
  background command, a monitor, a background subagent) no longer turns an interactive node
  "Awaiting you", and no longer auto-completes a node at its turn end. The node stays running until
  that work has ended. `pdo complete --auto` answers the new refusal `background_work_open` (409,
  recoverable, nothing recorded). The seeded `pdo-interactive` skill (v7) tells the agent that work
  with no end, such as a dev server, needs `pdo wait-user`.
- The harness support table (`docs/reference/harnesses.md`) gains a **Background work** row:
  present for `claude` and `pi` (whose turn end comes once nothing runs), absent for the others.
- Interactive node: the "The agent finished its turn and waits for you" wait lifts by itself
  when the agent takes up a turn again on its own (woken by the end of a job it ran in the
  background). Within 30 s the node and its run are running again; the log's `node_resumed` says
  `source: agent_resumed`. A wait the agent declared (`pdo wait-user`, its native question) keeps
  its question until you answer.
- `pdo run events <run>` adds the cause of a `node_awaiting_user` (`cause turn_ended`) and what
  lifted a wait, `node_resumed` (`source agent_resumed`, `source reply`).
- Interactive nodes under `pi`: when the agent ends its turn, the node and its run turn "Awaiting
  you" with "The agent finished its turn and waits for you" on the banner, as under Claude Code. A
  wait the agent already declared keeps its message.
- Runner contract: a node's launch and resume commands carry an optional `interactive` field. A
  Runner that predates it reads the node as not interactive.

## 2.127.0

- A Retry, a Restart or a `pdo node recover` always starts the Tentative it promises, even when
  the session of the previous one still runs on the same Runner (a Runner presumed lost, a Retry
  at the next iteration): the launch first stops every live session of an earlier Tentative of
  the node, at any iteration, and the node's terminal shows the new session. A second launch of
  the same Tentative stays a no-op. The laps of an open collection region run side by side: a
  lap's launch stops only the earlier attempts of its own lap, never a sibling lap. On a provided
  Runner, a `pdo complete` is attributed to the session the launch created, never to one it found,
  and each lap of a collection completes its own iteration: the Run no longer hangs when two laps
  run there side by side. On the canvas, a collection member whose barrier is still open shows a
  lap that failed, was interrupted or still runs instead of the last lap's completion.
- Extensions: a node's session carries its Tentative from its creation, in its tmux environment
  and exported to its agent as `PDO_ATTEMPT`, a name the core sets (never overwritten by an
  extension's variable). A session launched before this version, which carries none, counts as
  earlier: the next Tentative of its node stops it.
- Installing or updating an extension no longer fails now and then with "Text file busy": its
  freshly written executable is started again while another process of the daemon still holds it.
- Runner contract: the node command gains `iterations` (`in_sequence` | `side_by_side`), which
  live sessions of the node a launch stops; absent, `side_by_side` (only earlier attempts of the
  same iteration). A compatible addition.
- The `Tmux` port of the session context gains `new_session_with_env` and `session_env`; a
  session created over a live one of the same name no longer erases that one's end markers.
- "Relaunch node" of a node whose provided Runner was lost, when it resumes its conversation,
  starts a new Tentative too. Resumed on the Runner only presumed lost, it stops the session of
  the lost Tentative still alive there instead of failing, and never adopts it; resumed on
  another Runner, a `pdo complete` from that session is never applied. A resume in place and
  the Reprise of a Run set aside keep their Tentative.
- Runner contract: a resume (`ResumeNode`) first stops the live sessions of the earlier attempts
  of its iteration, as a launch does, and is refused as the benign loser when a later attempt
  already runs.
- A provided Runner presumed lost that comes back gets its nodes back by itself: when its
  provider signals it (`Host::runner_place_freed`, the signal that places may have freed, to send
  when a Runner links again), the daemon reaches it again and the node its loss interrupted runs on, on the
  same Tentative and the same conversation, with no gesture and nothing relaunched. A session
  there of an earlier Tentative (the node was relaunched elsewhere or on that Runner meanwhile),
  of a node or Run that ended, is stopped, only if it still runs that Tentative. A node
  interrupted for another cause stays interrupted; one the session cap leaves no room for too.
- Runner contract, revision 5: at the opening of a link, `pdo runner` declares its live node
  sessions with their Tentative (`sessions` in its answer to the opening, each `{session, run_id,
  node_id, iter, attempt}`, `attempt` absent for a session that carries none). A compatible
  addition: a Runner of an earlier revision declares nothing, and nothing happens.
- A node a Runner back gets again keeps its chronometer: its time counts from its first start,
  not from the reattach. "Relaunch node" refused while its Runner came back meanwhile says so,
  and relaunches nothing.
- The pipeline editor warns about a `when:` written as text (`when: "iter >= max"`): such a
  clause never fires, a loop's exit included. A clause is a mapping of predicates, e.g.
  `when: { iter: { gte: $max } }`. The warning leads with its fix, "Show" unfolds it whole when
  the banner cuts it, the edge's pill is marked, and `pdo pipeline save` prints it too (the save
  answer carries the file's `diagnostics`). The editor's banner sets the code a warning quotes
  in backticks as code.
- A Retry, a Restart or a Relaunch of a bounded loop's member after its first lap no longer
  hangs the Run: the next member, reset by the retry, runs that same lap again instead of lap 1,
  and the loop goes on to its exit.

## 2.126.2

- Provided Runners: a node relaunched on another Runner after the loss of its own finds the outputs
  it had written, in `out/` and in every other output folder (an image port's folder, for one). The
  Runner relays them to the daemon while the node runs (at each beat
  and each turn end, up to 4 MiB per report, files of 8 MiB at most), and the relaunch restores
  them; they were lost, although the relaunch message said the files were restored. The message now
  says what comes back: the files git tracks from the Point de reprise, and the outputs as the
  Runner last relayed them. While the node runs, the Run page shows its outputs on a provided Runner
  as on the embedded one.
- Runner contract: protocol revision 4 adds the best-effort event `outputs_changed`. A Runner
  sends it only to a daemon of revision 4 or later; an older Runner relays no outputs.

## 2.126.1

- Provided Runners: a node starts when the Run's artifacts pass 16 MiB. The daemon sends them to the
  Runner in batches under the link's frame limit (they went in one frame, which broke the Runner's
  link for every Run on it and interrupted the node at each retry). No frame over 16 MiB leaves the
  daemon: one that would is refused before the link.
- Provided Runners: a file over 8 MiB is not shipped to or from the Runner (the limit was 64 MiB). It
  stays where it is and leaves a `<file>.not-shipped.md` note naming its size and the limit; a
  declared output kept on the Runner completes its node through its note, which the I/O panel shows
  as "Stayed on the Runner".
- A node interrupted because its outputs were refused says why in its banner ("Outputs refused")
  with the violation, and a markdown artifact is served as UTF-8.

## 2.126.0

- Extensions: contract version 1.1. The Host can set a Run aside, drain a provided Runner and
  relaunch a node after a proven loss; a Runner provider is told when the core lifts a drain. An
  extension written for 1.0 runs unchanged.
- Provided Runners: a node on a provided Runner leaves a Point de reprise at each turn end where it
  hands back to you (a declared wait, or any turn end of an interactive node), its work in progress
  (tracked and untracked files, not what git ignores, nor what a delivery leaves out: PDO's
  artifacts and prompts, provisioned files) pushed on a hidden ref of the Run's remote
  (`refs/pdo/runs/<run>/<node>/shared` for the Run's worktree, `…/<node>/<iter>` for an isolated
  iteration), deleted when the Run ends. When its Runner is lost, its banner and its node bar say
  Relaunch (they said Reopen and Retry), which (like `recover_node`) moves the Run to another
  provided Runner from that ref, and resumes the agent's conversation there when the daemon's mirror
  holds it (claude with its subagents, mirrored at each turn end; pi with the working directory of
  its session header rewritten); the agent is told its machine was lost and that its last command
  may have been cut. Without a conversation to resume, the node restarts as before.
- Provided Runners: a node resumed on a Runner that did not launch it completes with its outputs
  (its completion used to reach the daemon without them).
- A resumed session is watched for its harness's dialogs, as a launched one: Claude Code asking again
  to trust its managed settings on another Runner turns the node "Awaiting you" (it stayed
  "Running").
- Runner contract: protocol revision 2 adds `PushResumePoint` (answered with `PushedResumePoint`),
  `RestoreResumePoint`, `WriteConversation` and the first message of a `ResumeCommand`. A Runner or
  a daemon of revision 1 keeps working without the Point de reprise.
- Harnesses: the resume templates of `claude` and `pi` gain a `{prompt}` hole, empty on every
  resume but one on another Runner.
- Provided Runners: a Run whose nodes all wait for you can be **set aside**: its sessions stop and
  its place on the Runner is given back, its work in progress pushed as a Point de reprise and its
  conversations completed in the daemon's mirror. Its nodes still wait for you, marked "set aside"
  (a moon) on the canvas, in the Runs list and in the node's header; the node opens on its
  Conversation, its terminal shows the last screen read-only with a Resume button. An answer, Resume
  or a message to its Pipeline Manager resumes it, on the Runner it left or on another one, each
  session told it changed machine and handed the answer; with every Runner full it waits ahead of
  the new Runs ("Waiting for a Runner to resume · 1st in line"), the answer kept. A restart of the
  daemon reads it back set aside. Refused with why: a node at work, a conversation the mirror lacks,
  a node that cannot resume its session, a Run sandboxed or on the embedded Runner.
- `POST /runs/{run_id}/set-aside {"turn_delay_secs"?}` and `pdo run set-aside <run> [--turn-delay
  <secs>]` set a Run aside (verb `set_aside`); `resume_run` and `pdo run resume` resume a Run set
  aside. The Run gains `set_aside` and `last_resume`, a node `set_aside`, the reply's answer
  `set_aside`; new events `run_set_aside`, `run_resume_asked`, `run_resume_waits`, `run_resuming`,
  `run_resume_refused`, `run_resume_done`.
- Extension API (minor, compatible): `Host::set_aside_run(SetAsideRequest)` sets a Run aside, with
  an optional delay for a node at work to end its turn, or answers a `SetAsideRefusal` with a
  stable code; `AssignmentRequest::previous_runner` names the Runner a Reprise comes from;
  `RunnerProvider::forget` is also called when a Run is set aside. See
  `docs/reference/extension-api.md`, "A Run set aside".
- Provided Runners: a Runner can be **drained**. It takes no new Run; each of its Runs is set aside,
  a node at work given a delay to end its turn (60 s on the Runner's stop signal), then cut, set
  aside and resumed at once on another Runner, the agent told that its last command may have been
  cut. A Run between two nodes moves too, its next node launched on the other Runner from the work
  of the last one. `pdo runner` drains on `SIGTERM`: it announces the Drain to the daemon, refuses every new
  launch and stops once drained (`--drain-turn-ms`, `--drain-grace-ms`; at once without a link or
  with a daemon that drains nothing).
- Provided Runners: a `pdo runner` that starts first stops the sessions a previous process left on
  its root (tmux servers of a process killed without stopping), and declares how many at its link's
  opening, zero included (nothing declared when one could not be stopped, nor when the sessions of
  a tmux server could not be read; started without a UTF-8 locale, it still reads them).
- Provided Runners: a Run whose Reprise was refused a Runner that drains says so while it waits
  (`set_aside.waits_because`, "the Runner … it was given to drains", instead of "every Runner that
  carries it is full"), and the waiting Runs are asked again when a Runner is declared lost.
- Runner contract: protocol revision 3 adds `FromRunner::Draining`, `ToRunner::Drained` and
  `Welcome::inherited_sessions_stopped`. A Runner or a daemon of revision 2 keeps working without
  the Drain. New event `node_relaunch_asked`; a Run set aside gains `set_aside.cut`.
- Extension API (minor, compatible): `Host::drain_runner(DrainRequest)` drains a Runner and answers
  a `DrainReport`; `RunnerProvider::runner_draining` and `RunnerProvider::runner_drained` tell the
  provider a Runner drains (on its stop signal or asked, with the deadline) and is drained;
  `RunnerModeArgs::inherited_sessions_stopped` gives the extension's transport the sessions a
  previous process left, stopped, to declare at its opening; `Host::relaunch_node(NodeRelaunch)`
  relaunches a node its Runner's loss interrupted, for a loss the provider proved (the core never
  calls it itself). See `docs/reference/extension-api.md`, "A Runner drained".
- Provided Runners: a Runner drained on its stop signal takes Runs again by itself once it comes
  back as a new process (a new Instance): a Run set aside resumes there on its answer, a waiting Run
  or a new Run goes there, without restarting the daemon and without the Runner being declared lost
  (it used to stay drained for ever). The core asks which process answers only when the provider
  names that Runner in an Affectation, through the provider's `open_link`, never at each walk of
  the waiting Runs. The same process linking again keeps the Drain; a Drain its provider asked is
  never lifted by a link. While a Runner drains, a Run its provider gives it is asked again about
  once a second, its warning written once per Run and per Drain (the daemon looped on it, thousands
  of lines a minute).
- Runner contract: `Welcome::instance` (revision 3) says which process of the Runner answers, new at
  each start of `pdo runner`.
- Extension API (minor, compatible): `RunnerProvider::runner_drain_lifted(runner)` tells the provider
  the Drain of a Runner on its stop signal is lifted (a new Instance linked); nothing by default.

## 2.125.3

- Terminals: a mouse click that shows a terminal gives it the keyboard focus (the Manager tab of
  Pipeline info, the "More tabs" menu, "Start manager", a node's Terminal tab, a node on the graph,
  a Run row on the home page), so you can type right away. Keyboard navigation (arrows, Enter,
  Space) keeps the focus where it was.

## 2.125.2

- Runs on a provided Runner: an artifact injected on a finished node's output (`pdo run inject`, the
  Manager's correction, a local skip's outputs) replaces the Runner's copy at the next launch or
  resume of the Run. The Runner used to keep its stale copy, and the next node read it.

## 2.125.1

- Developers: the Markdown artifact modal's diagram tests look up the diagram's "Expand" and
  "Zoom in" buttons inside the "Diagram zoom" toolbar, so the modal frame's buttons of the same
  name no longer break them. Nothing changes on screen.

## 2.125.0

- Trigger detail: the Fires section gains an "Outcome" menu that keeps only some outcomes (Fired,
  Skipped overlap, …). The daemon filters before its cap of the last 200 fires, so an old "Fired"
  buried under overlaps shows up. The browser remembers the choice, the same for every Trigger; a
  filter that keeps nothing says so, with "Clear filter".
- `GET /triggers/{id}/fires` accepts `?outcome=fired,error`; an unknown outcome is a `400` naming
  the admitted ones. `pdo trigger fires <id> --outcome fired,error` does the same.

## 2.124.0

- Developers: the front's interface texts gain a translation seam (react-i18next, one file of
  texts per module, typed keys). The daemon indicator of the status bar uses it first; nothing
  changes on screen. See `docs/reference/i18n.md`.

## 2.123.0

- Modals: every modal of the kit, the core's and the extensions', resizes by its edges and corners
  (centred, within the window), expands to the window with a 16 px margin (the button left of ✕,
  or a double-click on the title bar), and zooms its body from 50 to 200 % (− % + in the title
  bar, a % chip on a narrow modal, Ctrl+wheel, Ctrl+= / − / 0 while the focus is in it). Size,
  expanded state and zoom are remembered per kind of modal, in this browser. A large modal (the
  bug report, a Projet's edit) opens at min(1280px, 85 % of the window) instead of 680 px.
- Extension UI API: `Modal` and `ConfirmDialog` carry these gestures by default and gain two
  optional props: `gestures={false}` to remove them, `frameKey` to name the kind of modal for the
  memory (default: the `data-testid`; neither: not remembered). `size="l"` opens at the reading
  width. The kit's cadre de modale (`useModalFrame`) frames any other dialog of the core.
- Artifacts and New Run: a node's output (and any artifact) and New Run open at min(1280px, 85 %
  of the window) instead of 900 px, and resize, expand and zoom like the other modals; the zoom
  enlarges the artifact's text, images and diagrams, not its title bar. The artifact's text
  follows the modal's width (no 76-character cap). The artifact modal and New Run each remember
  their own size, expanded state and zoom, kept across iterations and files; What's new too.
- Modals: the core's own dialogs carry the same gestures. The agent profile, the skill import and
  paste, the file import into a node, the file explorer and a node's YAML export open at the
  reading width; the Pipeline's confirmations (validate, run a draft, overwrite the default
  pipeline, finish editing, a changed template, a bulk action), its New, Import and Add-from-YAML
  dialogs, the update confirmation and the Stats absorption dialogs keep their compact width. Each
  has its own memory, and a ✕ next to Expand where it had none.
## 2.122.0

- **What an extension will do in PDO is written by the core, with a warning that it runs
  unconfined. Breaking.** The Capabilities tab of the Marketplace, the install window and a new
  "Capabilities…" entry in the menu of every row of Settings › Extensions (compiled extensions
  included) show the same block: "Rights and identity" first and framed when the extension declares
  `identify`, `admit` or `authorize`, then what it does (one label of the core per declared hook, a
  hook PDO cannot describe by its name), then what it adds, each line with its origin. An extension
  that declares no hook says it receives them all. Under it, always: "Runs with PDO's rights,
  unconfined". `pdo ext install` without `--accept-capabilities` prints the same list and warning
  (with `--json`, the same refusal as the daemon's, `confirmation_required` and its `powers`, on
  standard output). The author-written capabilities are gone: a version of `GET /marketplace`
  carries `powers` instead of `capabilities`, so does the `422 confirmation_required` of an install,
  and an extension of `GET /installed-extensions` carries `powers`. An index entry without `hooks`
  now means "declares none", and an install, an update or a rollback is refused when the index and
  the handshake disagree on it either way, or on what the extension adds (a screen, a Settings page,
  commands, web addresses, skills): an executable cannot add more than the Administrator confirmed.
  That refusal names both sides with the labels of the list, for the hooks as for what it adds
  ("It adds: Answers its own web addresses, under /ext/ (routes). The index announced: nothing.").
  With `--json`, `pdo ext install` and `pdo ext update` print a refusal as JSON (`error`,
  `message`) on standard output, the daemon's as it came and the CLI's own (an extension not
  installed, a version not published), so a script tells the refusals apart by `error`.
  The update and remove confirmations of an extension that answers rights say "It decides rights and
  identity". An update to a version that does more than the running one asks first, on screen and
  in the CLI, naming only what it adds ("1.1.0 does more than 1.0.0: Decides who may do what in
  every Projet (authorize)."): `POST /marketplace/update` answers `422 consequences_to_confirm`
  without `confirmed`, and `pdo ext update` needs `--yes`. The installed extension of `GET
  /marketplace` carries its `powers`.
- **A fresh PDO lists a Source of extensions by default, `Loulen/pdo-extensions`.** Its Marketplace
  is no longer empty, and nothing is installed by itself. The Source shows a "Default" mark in
  Settings > Extensions > Sources and in the Marketplace's Manage Sources (`(default)` in
  `pdo ext source list`, `"default": true` in `--json` and `GET /extension-sources`). Removing it
  asks "Remove this default Source?" and is for good: it does not come back at a restart or an
  update; added again by hand, it is an ordinary Source. An instance updated from an earlier version
  lists it at its next start. **New seam for Distributions**: `Config::with_default_sources` declares
  the default Sources where the binary is composed, PDO's (`pdo::DEFAULT_EXTENSION_SOURCES`)
  without it; a default a later version adds arrives on existing instances, a removed one does not
  return. `PDO_EXTENSION_DEFAULT_SOURCES=off` lists none (the demo daemons, the E2E, the smoke
  test).

- **PDO's open source extensions are published from one repository, `Loulen/pdo-extensions`.** It is
  a Source: add it in the Marketplace and its extensions list from its index. Each extension has
  its own folder and version, and a tag `<id>-v<version>` publishes that one: checked against the
  crate's version before building, built for the four platforms, an immutable Release, then the
  index regenerated and committed. The example extension to start from moves there
  (`extensions/example`, never published) and the template repository is archived: the extension
  guide gives the steps to take the example out into one's own repository, and the release
  reference describes the tag and index workflow and the release order of the core, that
  repository and a Distribution when the kit changes.

- **A Source publishes an index, and the core reads only that. Breaking.** An Administrator adds a
  Source as a GitHub repository (`owner/name`, or its URL: PDO reads `pdo-index.json` on the
  default branch, without the API quota for a public repository, with the token for a private one)
  or as the **https address of an index** hosted anywhere. The Marketplace lists each extension of
  the index with its versions and installs from the addresses the index gives; the size and the
  SHA-256 it announces are checked, then the handshake must match. An unreachable, refused,
  malformed or unknown-format index (or a version listed twice) is an error of that Source and
  hides nothing of the others. The token of a private Source is presented to the host of the
  index only. Reading GitHub Releases and the per-Release manifest are gone, with no fallback.
  The field of "Add a Source" is "Source": it says which form it recognised, refuses `http://` (but to this machine) and any other form with a sentence, and a Source given by an address shows without `https://`,
  with a globe. `GET /marketplace/readme` returns `{markdown, base}` (the README's address,
  against which its relative links resolve); a version has no `tag` and carries `adds`; a Source
  has no `problems`; the API path of a Source is one percent-encoded segment
  (`/extension-sources/<source>`). `pdo ext source add` takes either form. The layout of the index
  is in `docs/reference/extension-release.md`. A Field's error now sits under its control instead
  of narrowing it.

- **An extension's README reads in the Marketplace as it does on GitHub.** Its HTML is kept (a
  centred title, badges, `<picture>` media, a table of features), sanitized with GitHub's
  allow-list, and its relative links and images resolve against the address the README was read at
  (links to a file on GitHub, images from its raw content). `GET /marketplace/readme` adds the
  README's `base` address. The images of a private Source do
  not load: the browser has no token to read them.

- **Update, choose a version, remove or purge an installed extension.** The Marketplace shows when a
  Source publishes a newer compatible version (a badge on the store icon, "Installed · 1 update",
  an **Update** button on the row and in Settings › Extensions › Installed); nothing updates by
  itself. **Update** is one click: the new version is downloaded and checked first (size, SHA-256,
  what its executable declares), then the old process stops, the new one starts on the same data
  folder, and the extension's screen reloads, with no restart of PDO. A version that fails its
  checks, its handshake or its start leaves the previous one running, with the reason in an
  "Update refused" banner. The previous version stays on disk, so choosing it again needs no
  download. The **Versions** tab lists every published version, an older one included ("Roll back
  to this", which asks first: "Content written by 1.2.0 may not read in 1.1.4."), and an
  incompatible one says why. **Remove** keeps the extension's data folder; a removed extension with
  data shows "Its data is still here", **Install** finds it again, and **Purge its data…** deletes
  it after a confirmation that names the folder (refused while the extension is installed). Updating,
  rolling back or removing an extension that declares the hooks that answer authorization or identity
  always asks, naming the consequence. Operations hors Projet on `installed_extension`: the verbs
  `update` and `purge` join `create`, `delete` and `restart`. On the command line: `pdo ext update
  <id> [--version <v>] [--yes]`, `pdo ext purge <id> [--yes]`, `pdo ext remove <id> [--yes]`. A new
  extension seam: `Extensions::replace` swaps a registered extension in one step, with no moment
  when its id is unregistered.

- One number tells whether an extension runs on a PDO: the **contract version**, two parts, shown
  as **Extension API 1.0** in the header of Settings › Extensions › Installed and printed by the new
  `pdo ext contract` (`--json`; `GET /installed-extensions/contract`). An additive change raises the
  minor, a removal, a rename or a change of meaning the major; an extension is accepted when its
  major is the PDO's and its minor is not above it, and the previous major still runs during a
  transition. A refusal at install says which side is too old. The shared UI module's major, which
  was the Rust API crate's major, is now the contract's, and an installed extension is no longer
  judged on the crate version it requires. **Breaking** for an installed extension built before
  this: its handshake carries no contract version and it is refused as too old; rebuild it against
  the kit. The `contract` of a Release manifest is this number (`1.0`), not a crate version.
- A frozen extension per living major of the contract is kept in the test suite
  (`crates/pdo/tests/frozen/`): it replays its hooks, its Host calls and its screen against the
  real daemon, so removing or renaming something an extension uses fails the suite. `make
  release-bump` refuses a release whose wire or UI surface grew (a `feat` or a breaking commit on
  the extension API, the kit or the shared module) while the contract number did not move.
- A development guide for extension authors,
  [docs/reference/extension-development.md](docs/reference/extension-development.md): the model,
  a first extension from an empty folder, the protocol without the kit, the contract version and
  how long a major lives, building per platform, publishing in a Source, and what an installed
  extension cannot do.
- **Marketplace.** A new window, opened by the store icon in the top bar (before Stats), lists the
  extensions the instance's **Sources** publish. A Source is a GitHub repository whose Releases
  carry extensions: public, or private with a read token you enter (kept in a private file of the
  daemon, never shown again, replaceable). Each extension shows its versions, whether each fits
  this instance and why not ("Built for an older PDO", "No build for this platform", "Compiled
  in this PDO"), its README and its **Capabilities**, what it declares it will do. **Install**
  asks you to confirm them, downloads the executable of the instance's platform, checks its size
  and SHA-256 against the manifest, checks that what the executable declares is what the manifest
  published, then starts it without restarting PDO. Settings › Extensions gains a **Sources**
  section (add, read again, replace a token, remove: the extensions installed from a removed Source
  keep running and show "No Source"). The same gestures exist on the command line: `pdo ext
  source add|list|remove|refresh|token`, `pdo ext available`, and `pdo ext install <id>
  --accept-capabilities`, each with `--json`. The new Resource `extension_source` (`create`,
  `update`, `delete`, `refresh`) is asked to the rights extensions; reading stays open.
  `source` and `available` join the words an installed extension cannot take as its id.

- A public template repository, [`Loulen/pdo-extension-template`](https://github.com/Loulen/pdo-extension-template),
  gives an extension author a working start: one hook, one route and one screen written with the
  extension kit, `make build` for the screen and the executable, `pdo ext install --file dist/<id>`
  to try it, and a release workflow that publishes a GitHub Release per tag with, for each
  extension, its manifest, its UI bundle and one executable per platform PDO ships on. The layout
  of a Release (several extensions per repository included) is in
  [docs/reference/extension-release.md](docs/reference/extension-release.md). The template reads
  the kit by commit until a PDO tag carries it.

- Settings › Extensions has a new **Installed** section: every extension of the instance,
  compiled or installed, with its version, source and state (running, starting, restarting, or
  failed with its reason). **Install from a file** adds an extension from a folder or an executable on the
  daemon's machine, at once and without a restart; its screen, routes and CLI verbs appear in the
  open UI, and **Remove** takes them away (its data is kept). A restart is in the row's menu. The
  gestures are Operations outside a Project on the new Resource `installed_extension` (`create`,
  `delete`, `restart`): without the right they stay visible, greyed with the reason.
- New CLI: `pdo ext install --file <path>`, `pdo ext list`, `pdo ext remove <id>` and
  `pdo ext restart <id>` (`--json` on each).
- An installed extension runs in its **own process**, which the daemon starts, watches and stops
  with itself. The daemon and the process talk HTTP/JSON over a private Unix socket (Linux and
  macOS; no TCP port), the daemon relays `/ext/<id>/…` to it (streams and WebSocket included),
  and `502 extension_unavailable` answers while it is down. New crate `pdo-extension-kit`: an
  extension written against the `Extension` trait becomes installable by calling
  `pdo_extension_kit::run(extension)` from its `main`.
- Extension API: the registry of extensions changes while the daemon runs. The `/ws` stream
  announces `extensions_changed`, and the UI reads `GET /ext` again, so an entry appears in or
  leaves the top bar without a reload. The UI and manifest wire types are now deserializable.
  New `GET`/`POST /installed-extensions`, `DELETE /installed-extensions/{id}` and
  `POST /installed-extensions/{id}/restart`.
- An installed extension uses the Host like a compiled one: every method of the `Host` trait
  (authorize, publish, create and read Runs, drive hosted sessions, write to nodes, and the rest)
  goes through its channel with the same answers, and the daemon knows who calls from the
  channel's secret, never from what the caller states. Its CLI verbs (`pdo ext <id> …`) run with
  their exit code and output, are listed by `pdo ext`, and its skills reach the Banque de skills
  when it starts and leave when it is removed.
- Extension API: new **Appel entre Extensions**. `Host::call_extension(actor, callee, name,
  payload)` calls another extension by name and answers its JSON; the callee implements
  `Extension::on_call` and learns who calls. An absent callee, an unknown call or a failing one
  is a typed refusal (`extension_absent`, `unknown_call`, `call_failed`). Additive: no extension
  changes. The types that cross the channel (`NewRun`, `EntityRef`, `OperationApplied`,
  `Resource`, the refusals…) are now deserializable, and `ExtensionSkill` serializes.
- An installed extension now does everything a compiled one does: every hook of the Extension API
  crosses the channel (`identify`, `admit`, `display_name`, `authorize`, `on_create`,
  `validate_create`, `on_event`, the node and session environments and preambles,
  `trigger_suspension`, `git_env`, `guard_ended` and the bug report hooks), except
  `runner_provider` and `runner_transport`, which stay for compiled extensions. It declares the
  hooks it implements at the handshake and the daemon sends it only those: put
  `#[pdo_extension_kit::extension]` on the `impl Extension` block, which reads them from the code
  (new `Extension::hooks`, and the new crate `pdo-extension-macros` behind the attribute). Without
  it the daemon sends every hook, and the kit says so at startup.
- An extension that fails never takes PDO with it. A crashed, hung or nonsensical process gives
  the neutral answer after a deadline (1 s on the request path, 2 s on the launch path, logged with
  the extension's id): `authorize` and `validate_create` refuse, every other hook takes its
  default. The process restarts after 1 s, 2 s, 4 s, 8 s, and stops after 5 crashes in a row; its
  state shows in Settings › Extensions › Installed ("Restarting (2 of 5)", "Stopped after 5
  crashes", Restart in the row's menu) and in `pdo ext list`. Its routes answer `502
  extension_unavailable` meanwhile. Restarting or removing a down extension is never blocked by
  its own `authorize`.
- Extension API: the wire types that cross the channel (`Authorization`, `Admission`, `EntityRef`,
  `GitOperation`, `GitEnv`, `GuardEnd`, `NodeLaunch`, `SessionLaunch`, `TriggerRef`, `BugReport`
  with its screenshot as base64, `BugReportDestination`) are now deserializable; the new
  `channel::Hook`, `HookSet` and the hook request types are documented in the reference.
## 2.121.0

- An extension declares its own icon: `UiContributions::with_icon(url)`, an SVG it serves (API
  0.54). Its sections in the Projet editor and the New Run form, and the "Added by" mark of its
  Settings sections, show it before its first page's icon; an extension without a page no longer
  shows the first letter of its name there. Additive: `icon` is absent from `GET /ext` when the
  extension declares none, and nothing changes for it.

## 2.120.2

- The CLI names a skill of the bank by its name as well as its id wherever it selects one:
  `pdo project skill add|set|remove`, `pdo trigger create|update --skill` and
  `pdo run create --skills` accept the name `pdo skill list` prints (a skill an extension delivers
  included), and store the id. The label defaults to the skill's name in the bank, no longer its
  id.

## 2.120.1

- In the top bar, Settings sits right of the Dark mode toggle, next to the account: the right-hand
  group reads New run, Stats, Dark mode, Settings, then the account.

## 2.120.0

- An extension that decides where a Run runs reads the model of each agent node of its pipeline,
  with its harness: `AssignmentRequest::node_models` and `PipelineHarnesses::node_models`
  (`NodeModel { node, harness, model }`, in pipeline order, the nodes on the Run's own harness
  included). The model is the one the core resolves when the node launches (its own Agent, the
  Run's, the Projet's, the default of whoever starts it, the instance's); a node with no explicit
  model has `model: null`. Additive: a consumer that ignores the field is unchanged.

## 2.119.0

- A mermaid diagram of a markdown output opens large: Expand, last in its block's bar, opens it in
  the viewer, fitted, redrawn from its source as a vector in the current Theme and mode (sharp at
  any zoom) on a card, with the same zoom, pan and closing as an image. The images and diagrams of
  a markdown output form one series in the order of the document: Expand on a diagram or a click
  on an image opens the viewer on it, ‹ › and ← → go through the others, "N of M" counts them
  (two identical ones stay two). An invalid diagram has no Expand and is left out of the series.
- A mermaid diagram of a markdown output zooms in place: its block keeps the diagram's natural
  height, capped at 420 px, and opens fitted (a small diagram stays at its natural size). Ctrl +
  wheel or a pinch zooms toward the pointer without zooming the page, a drag pans, and a bar shown
  on hover or keyboard focus holds Fit, Zoom in and Zoom out; zoom out stops at the fitted view,
  zoom in at 4 ×. The wheel alone still scrolls the document and shows, for a moment, "Pinch or
  Ctrl + scroll to zoom". An invalid diagram stays raw code, with no bar.
- The image lightbox becomes a zoomable viewer: an image opened large (an `image` / `image_list`
  output, a node's thumbnails, the Start's input images, an image of a markdown output) zooms with
  the wheel or a pinch toward the pointer, without zooming the page, and pans by dragging anywhere.
  A bar at the bottom holds Zoom out, the zoom in % of the natural size, Zoom in, Fit and "N of M".
  It opens fitted to the screen within a 48 px margin, never past the image's natural size, at any
  UI scale (100 % is one screen pixel per image pixel), and comes back fitted on every change of
  image; zoom out stops at the fitted view, zoom in at 8 ×. **Breaking** (behaviour): a click on the image no longer closes it; Escape, ✕ or
  a click on the backdrop made without dragging do, and the focus goes back to the opener (the images
  of an `image` / `image_list` output and of a markdown output are now buttons, reachable with Tab).
## 2.118.0

- New Run closes as soon as a Run on a provided Runner is assigned. Its row in the Runs list says
  "Preparing on <Runner> · cloning…", and its page shows a preparation banner (its Runner and
  phase, a progress bar, Stop, and that the page can be left) with the same line above the canvas,
  its nodes greyed; the banner gives way to the first node without a reload. A Run on the embedded Runner shows
  nothing of it, and a Run that prepares shows no duration yet.
- A Run whose preparation failed says "Clone failed on <Runner>" (or "Provisioning failed")
  with its cause and its remedy apart, and offers **Start again**, which opens New Run on its
  Projet, repositories, pipeline and prompt. `GET /runs/{id}` carries that failure as
  `preparation_failure` (`runner`, `runner_name`, `phase`, `cause`, `remedy`, `code`), and
  `GET /runs` too, for its row in the Runs list: "failed · clone failed: <cause>".
- New Action location for extensions, `run/failure`: buttons in the banner of a failed Run, handed
  the failure (`failure.reason`, and for a failed preparation `phase`, `cause`, `remedy`, `code`),
  so an extension offers the remedy it owns for the refusal it matches (`when` on
  `failure.code`). Banners of the kit take a `progress` bar.

## 2.117.0

- Extension API (0.51): the Affectation of a Run names, for each harness other than the Run's, the
  nodes that run on it (`AssignmentRequest::harness_nodes`, each node by its id and name), so a
  provider of Runners can say which node a Runner cannot carry. And an extension reads the
  harnesses a pipeline would launch before its Run exists (`Host::pipeline_harnesses`): the same
  harnesses and nodes, resolved for the person who asks as the core resolves the Run they create
  (their Projet, their default, the agentic profiles), and refused where they may not read the
  pipeline or the Projet. No more reading the pipeline's file to preview it.

## 2.116.0

- A Run on a Runner an extension provides is answered as soon as it is assigned, without waiting
  for that Runner to clone it: `POST /runs`, `pdo run create` and a Trigger's fire return in under a
  second, the Run **preparing** (new status `preparing`, with its Runner and its phase, `cloning`
  then `provisioning`) in its detail, the Runs list and `pdo run status`. Its first node starts once
  the clone is done; nothing starts before, not even its Pipeline Manager.
- A clone that fails on that Runner fails the Run at once with the cause, in its journal and
  `pdo run status`, instead of answering `502`; one whose remote refuses the credentials fails it
  with the named refusal (host, whose credentials, remedy). **Breaking**: `POST /runs` no longer
  answers `409` `git_credentials_refused` nor `502` for a clone on a provided Runner: read the
  Run's status, or pass `pdo run create --wait-prepared`, which waits for the preparation (exit `1`
  for a failed clone, `5` for a refused one).
- A Run stopped while it is prepared ends without starting anything; a daemon restarted during a
  preparation resumes it. A Run that leaves the queue for a Runner and whose clone is refused now
  says so with the named refusal too.

## 2.115.0

- A node on a Runner an extension provides publishes its live artifacts: the files it writes in
  the `live/` folder of its iteration reach the daemon within a beat of the Runner (5 s by
  default) and follow each rewrite, a rename included, so the node panel, `pdo node io` and `GET
  /runs/{id}/nodes/{node}/io` show them with their `updated_at` instead of "not produced". Only
  what changed travels, at most 4 MB per node and per beat (a larger file goes alone) and never a
  file over 8 MB; the daemon writes each file whole. A Runner older than the daemon relays nothing
  and nothing breaks.
- `pdo page mount` from a node on such a Runner sends the page's folder: the daemon mounts its
  own copy, kept under `.pdo/pages/` of its repository, served under `/pages/<name>/` after the
  node ended and removed when the page is unmounted or its Run archived. `pdo ext <id>` sends the
  files its arguments name, and the extension reads its copy of them. Past 50 MB for one command,
  the command is refused before it leaves, naming the file or the folder and its size.
- Runner contract: the best-effort event `live_artifacts` (the files written in a Tentative's
  `live/` folder, compressed, and the ones gone). `POST /pages` takes the page's `files`, and
  `POST /ext-cli/{id}` the `files` its arguments name, each `{path, content}` in base64; both
  routes take a body up to about 75 MB.

## 2.114.0

- A provided Runner clones the second Run of a repository in seconds: it keeps a reference
  repository per `origin` under its root (`.reference/`), updates it by an incremental fetch and
  clones the Run from it locally, secondary repositories included. Before serving it, it checks
  the access to the `origin` with the Run's credentials: someone the `origin` refuses gets nothing
  from it, and the Run is refused with git's cause as before. The Runner removes those unused for
  7 days and the least recently used past 10 GiB (`pdo runner --reference-max-age`,
  `--reference-max-size`); `--reference off` clones every Run as before and keeps none. A Runner of
  an earlier version clones as before. The Run's journal says how long the clone took on the
  Runner and what it did with the reference repository (`pdo run events`, the `run_assigned`
  line), and the Run's Info tab shows the duration beside its Runner.
- Extension API: `ReferenceRepos` and `RunnerModeArgs::reference_repos()`, the Runner's setting of
  its reference repositories read from its command line as the core reads it, to show in the
  Runner's card.

## 2.113.0

- A Run on a Runner an extension provides has its build caches purged there too: at its end, and
  with `pdo run purge-caches`, which says what it freed on that Runner, or why it could not (a
  Runner of the previous protocol, lost or unreachable). The daemon's copy of the Run is purged as
  before.
- The disk health is per Runner: `GET /disk/health` lists every Runner under `runners` (the
  daemon's own first), `pdo disk` gives each provided Runner its block with the age of its last
  report, and Settings › System › Disk shows them under the daemon's disk. The level, and so the
  banner and the status bar, is the worst of every Runner.
- A node on a provided Runner gets `RUSTC_WRAPPER=sccache` when sccache is on that Runner's
  `PATH`.
- The runner contract speaks protocol 3 (the purge of the caches, the disk report with the
  heartbeat) and still 2: a `pdo runner` of the previous version links and does without them.

## 2.112.0

- Extensions (API 0.48): `Host::run_names(run_id)` names an archived Run too, though `GET /runs`
  leaves it out; it answers `None` only for a Run the core does not know or forgot. A Run archived
  before the upgrade is named as well, from its summary.
  **Breaking** for an extension that read `None` as "archived": read the Run's status instead
  (`GET /runs/<id>`). The memory this costs is one entry per Run of the log, under 1 KiB each.

## 2.111.0

- The cost of a Run on a provided Runner rises while its nodes run: `pdo run status`, the node
  header and the cost cap of a loop read the transcript the Runner relays, a replayed message
  counting once. The cost stays once the Run is done or the daemon restarted, and Stats count the
  Run like one on the embedded Runner. `pi` sessions are relayed and shipped with the node's end
  too. After a cut of the link, the daemon tells the Runner how much it holds, and the Runner
  resends at once what went unanswered.
- A loop whose cost cap you removed for a Run (`pdo run region <run> <region> --max-cost none`)
  no longer shows the pipeline's cap in its corner, written without its dollar sign.

## 2.110.0

- The transcript of a node on a provided Runner reads while the node runs: the Transcript panel,
  `pdo node transcript` and the search in a Run's transcripts show what the session wrote,
  including while an interactive node waits for you, instead of nothing until the node ends.
  The Runner relays what the transcript gains every 2 seconds (`pdo runner --transcript-ms`),
  without a hole or a duplicate across a cut of its link; the node's end still brings the whole
  transcript. A Runner or a daemon of an earlier version relays nothing, as before.

## 2.109.0

- A Run whose clone the remote refuses the credentials of, on a Runner an extension provides (its
  repository, a secondary one, the push of its branch), is refused at its creation instead of
  failing with an opaque `500` or `502`: `POST /runs` answers `409` `run_refused` with the host,
  whose credentials it refused (the ones provided for the person, or the daemon's) and what to do,
  `refusal.code` `git_credentials_refused`; `pdo run create` exits `5` and a Trigger's fire is
  recorded refused. Nothing of the Run is created.
- Extension API: `GitEnv::hint`, the sentence that ends the message of a refused git operation,
  read even when the extension gives no variable; it is the remedy of a Run refused that way.
  Without it, the message is unchanged.
- Extension API: `AssignmentRequest::harnesses`, every harness the nodes of a Run can launch: its
  own harness first, then the ones its agent nodes pin or name, once each.

## 2.108.2

- "What's new": the **Update** button asks first whether the caller may apply an update. Refused,
  it is greyed with the refusal's sentence as its tooltip, as in Settings › General › Version &
  update, instead of opening the confirm dialog and then failing.

## 2.108.1

- `node recover` of a node that ran on a Runner an extension provides resumes its conversation when
  that Runner is still connected: the daemon asks the Runner where the conversation is and resumes
  the same harness session there, in the Runner's clone, instead of restarting it with "no
  conversation to resume". A node whose Runner was lost still starts again from the last commit
  that Runner pushed, without its conversation.

## 2.108.0

- A Run can wait for a Runner: when every Runner that could carry it is full, it is created but
  nothing of it starts. The list of the Runs shows it under a neutral hourglass, "waiting for a
  Runner · 1st" in place of its pipeline; its view says "Waiting for a Runner · 1st in line",
  with Stop, which ends it without starting anything; its duration does not run and its Info says
  "Created" until it starts. `pdo run create` says it waits, and where in line. It starts by
  itself, in order of creation, when a place frees, and still waits after a restart of the daemon.
  A Run stopped while it waited has its Reopen greyed, with why: Retry all asks for a Runner again.
- A Run no Runner can carry is refused at its creation, with the reason and the remedy: `POST
  /runs` answers `409` (`code: run_refused`), `pdo run create` exits `5`, and a Trigger's fire is
  recorded "Refused", its view showing "Last fire refused" in red. No Run is created, no branch
  is pushed.
- Extension API: `Assignment::Wait` and `Assignment::Refused(AssignmentRefusal)` (a stable code, a
  reason, a remedy), `AssignmentRequest::waiting`, and `Host::runner_place_freed`, which has the
  core ask again for the Affectation of the waiting Runs, oldest first. **Breaking** only for a
  provider that matches `Assignment` exhaustively. The Run status `waiting_for_runner`, the event
  `run_waiting_for_runner`, the `queue_rank` of `POST /runs`, `GET /runs` and `GET /runs/{id}`,
  and the `never_had_a_runner` of `GET /runs/{id}` are new on the wire.
- Extension API: `AssignmentRequest::harness`, the harness the Run runs on, its inherited Agent
  resolved (the Projet, the default of whoever starts it, the instance), on every path: `POST
  /runs`, `pdo run create`, a Trigger's fire, Retry all, a waiting Run asked again, a relaunch
  after a lost Runner. A provider can set aside the Runners that do not carry that harness.
- Extension API: `RunNewContext.agent`, the harness the field Agent of New Run names, "Inherit"
  resolved through the Projet, the caller's default and the instance (`null` when it cannot be
  told). A `run/new` section receives a new context at each change of the field, so it can say
  where the Run will go.
- The *Overview* tour: its card "Archive this Run" advances as soon as the Run is archived, instead
  of waiting until Skip, and points at the Archived section the Run moved to (it no longer
  promises an archive icon the row does not show). Its recap says the Run is archived.
- Pipeline editor: the condition and the outputs set on an edge are no longer lost at a reload
  after a segment merge left two equal waypoints on it. The shared draft now tells two equal
  elements of a list apart (the second one is no longer taken for the first).
- A Run that waited for a Runner starts when it leaves the queue: its Info says "Started" at
  that moment, "waited 1m 53s for a Runner" beside it, and its duration counts its execution
  only. `GET /runs/{id}` carries its `left_queue_at`; `started_at` stays its creation. A Run
  stopped while it waited shows neither "Started" nor a duration: it was only "Created". The
  same holds for the tooltip of its row in the list (`GET /runs` carries `left_queue_at` and
  `never_had_a_runner` too), the duration of a bug report, and the Banner of a Run cut from local
  state, which says "Cut from …" until it starts.
- A refused Run reads "The Run is refused: <reason>. <remedy>" with one full stop, whether the
  reason ends with one or not, in New Run, the `error` of the `409` and `pdo run create`, which
  prints that same sentence. A Trigger's "Last fire refused" shows the reason alone.
- New Run: a refusal at the launch shows whole right above Run, whatever the form's scroll, and
  no toast covers Cancel and Run.
- `pdo run create` says on its first line that the Run waits: "Run … created, waiting for a
  Runner · 2nd in line".

## 2.107.0

- Dropdowns, menus and popovers opened in a Modal: a click on a trigger hidden under the Modal's
  foot scrolls it into view and the panel stays open, instead of closing at once. The panel opens
  on the side where it fits within the Modal's body, so it no longer covers the foot; it flips up
  when there is no room below. A scroll that moves the trigger still closes it.
- Settings › System › Disk shows the disk of the runs at every level, below the warning threshold
  too: an administrator reads each filesystem's use and free space, the thresholds and the largest
  runs; anyone else reads the level. The banner and the status bar still speak only from the
  warning threshold on.

## 2.106.0

- Stats by link: `#/ext/<extension>/stats/tab/<path>` opens Stats on the extension's tab, period
  back to 30 days, from the address bar, a markdown link or an extension. A link toward an
  extension without a Stats tab shows the deep links' error toast. The pages' links do not change.
  The address then gives way, in place, to the one of the screen under Stats (the open page, else
  the selected Run, its node's link kept, or Pipeline). Followed on a Run, Stats stays open over it.
- Extension API: `StatsTabContext` gains `path`, the `<path>` of the deep link that opened the tab,
  absent when Stats opened otherwise.
- Extensions: the `Host` reads the history of the Runs, derived at each read from the
  event log and the transcripts. `Host::runs(actor, RunPeriod)` lists the Runs started in a period
  that the Actor may read, each under its Pipeline after absorption, with the key it was launched
  with, its Pipeline version, its state before any archive, its parent Run and its Projet
  (`HistoricRun`); a malformed or inverted period is refused with `400`. `Host::run_events(actor, run_id)` answers a Run's events in the frozen shape of
  `/ws` (`RunEvent`, the Actor of a gesture in `payload.actor`). `Host::run_steering(actor,
  run_id)` answers the steering messages of each agent attempt (`NodeSteering`), read as Stats ›
  Performance reads them, "unreadable" with its reason rather than `0` for a harness without a
  steering source. A Run unknown or unreadable by the Actor is `404`; the `NeutralHost` answers
  `503`.
- Stats › Performance: the steering messages of a claude node follow the origin of its turns: a
  turn another session or a resume wrote is no human message, and a message typed while the agent
  works (queued) now counts.
- Pipeline by link: `#/pipelines/<name>` opens the Pipeline's template with Pipeline info, from the
  address bar, a markdown link or an extension; the open page and Stats close. Followed from a
  screen of the app, "Back to <screen>" leads the editor's toolbar and returns to it ("Back to
  <tab>" from an extension's tab of Stats, reopened through its deep link over the Run, the node or
  the home it was open on, however the link was followed; "Back" alone from a core tab of Stats;
  from a Run's view, that Run selected again, as with the browser's Back). Once the Pipeline opens,
  its own address `#/pipelines/<scope>/<id>` takes the link's place, in the same history entry. A name the library does not hold shows the warning
  toast "Pipeline not found" and the screen stays, its address too.
- Extension UI: `@pdo/extension-ui` writes that link, `pipelineLink(name)` (since 0.45), the name
  percent-encoded, and says whether the library still holds the Pipeline, `usePipelineKnown(name)`.
- Extension API: `NodeConfigContext` gains `skills`, the skills of the node's Node tier (id and
  name, `[]` when none; never the instance, Projet or Run tiers), following the inspector's edits
  without a reload. On a node of a Run, `readOnly` is true and `skills` lists the ones frozen at
  spawn once its NodeRun spawned; "Edit for this run" now hands `readOnly: true` too (it was
  `false`). The read-only Config of a Run's node now shows the extensions'
  `node/config` sections too.
- Extension API: `Host::run_merge_state` reads a Run's merge state in git: for each repository
  where the Run has commits since its fork point, whether its source branch holds them (by
  ancestry, or by patch equivalence after a squash or a rebase) and the commit date of the commit
  that integrated them; "no deliverable" for a Run without commit, "unreadable" (never "not
  merged") where git cannot tell, and whether the Run is archived. Computed at each read, nothing
  stored. A Run without repository has "no deliverable"; a Run under the Runs root is read in its
  frozen folder, a Run on a provided Runner in the daemon's mirror.
- Archiving a Run now keeps, in its `run_archived` event, the head it had in each repository
  (`payload.heads`), so its merge state stays readable once its branch is cleaned.

## 2.105.0

- Your default agent profile: Settings › Agents opens on a new "My default" section (chip
  "Yours"), where you choose one of the instance's named profiles, or "None · inherit the
  instance". It applies to your Runs when neither the Run nor its Project names a profile, to the
  Runs of the Triggers you edited last, and to the hosted sessions you open: the chain is now
  Instance < You < Project < Run < Node, the first tier that names a profile supplying harness,
  model and effort. It follows you from one device to another, and a change reaches the nodes
  started after it, never a started one. A deleted profile reads `deleted` in the selector and
  the next tier applies. The instance's own row is renamed "Instance default".
- New Run: the Agent field stays "Inherit" and says what it inherits ("cheap (your default)",
  "all_purpose (project)"), with a line under it and the whole chain in its tooltip, your default
  named there even when the Project wins; your default deleted, the line turns amber and the
  instance applies. The footer names the profile. The support agent's window opens on your
  default when you have no last choice, and its footer says what Enter opens (the last choice,
  your default agent, or the agent shown).
- Inspector › Config: an Agent section shows the profile a node was launched on, the tier that
  supplied it (`Actor` for your default) and the resolved harness · model · effort. Runs started
  before read back with their harness alone.
- Hosted sessions an extension opens without naming a harness now resolve by the full chain
  (Project, the default of who opens or relaunches them, the instance), model and effort
  included; a model or an effort the extension gives still applies. Their "Configuration" panel
  says so ("Inherit · cheap (your default)", "all_purpose (project)"), their header shows the
  harness the chain gives.
- New seams: `GET`/`PUT /actors/me/agent-default` (`{ profile_id }`, an unknown profile refused
  with a 400, only a person keeps one); the `NodeStarted` payload's `agent_tier` and
  `agent_profile_id`, and `NodeState.agent` (`{ tier, profile_id, model, effort }`); the tier
  `actor` of the agentic-profile chain.
- Runs root (Settings › Sandbox & worktrees, first section; `runs_root` in `GET`/`PUT /settings`
  and `pdo settings set runs_root=<path>`): where a new Run's folders go, its worktree,
  sub-worktrees, snapshots and copy of its pipeline. Empty, as before, in the repository
  (`<repo>/.pdo/runs/<id>/`); set (an absolute path or one under `~/`), under
  `<root>/<repository name>/<id>/`, with a preview of the paths under the field. The root is read
  when the Run is created and the Run keeps its folder, frozen in its state (`run_dir`): changing
  the root moves no Run, and teardown, Review, LOC and Diff read that folder, as do the purge of
  its build caches, the disk health and an extension's `Host::run_worktree`. `.pdo/pipelines/`
  stays in the repository. A Run assigned to a Runner an extension provides keeps its folder in
  its repository, where the daemon mirrors that Runner's workspace.
- Run without repository: New Run › Repo › No repository (its last option), `POST /runs`
  `no_repo: true`, `pdo run create --no-repo --project <id>`. Its nodes work in a `work/` folder
  of the Run (under the Runs root, else `~/.pdo/runs/<id>/`), with no git: no branch, commit,
  merge-back, Diff nor Review, only its artifacts remain; a node's git command fails as outside a
  repository. It is launched in a Project, mandatory (400 without one), and names no repository
  nor branch (400 otherwise). A creation that names no repository and does not ask for
  `no_repo` is still refused, as before.
  Its run state carries `no_repo: true`; its Diff and Review tabs are absent, and its refs, diff
  and Review routes answer `409 run_without_repository`, one JSON body and one sentence for all,
  raw diff included (`pdo review diff|repos` say it has no repository; its Review page, reached
  by its address, says so too, without asking for refs nor showing a pair to pick). Its Info panel
  reads "Repo: no repository"; the disk health and the reapable Runs name no repository for it
  (`effective_repo` empty, "(no repository)" in `pdo disk`), never the daemon's folder. It is
  never offered to a Runner an extension provides: it runs on the embedded one.
- Declared environment variables: name = value pairs posed in the environment of a Run's
  sessions, agents and scripts alike, on four layers merged by name at each session's launch:
  the instance (Settings › General › Environment variables) < the Project (Edit project ›
  Environment) < the Run (New Run › Env, `POST /runs` `env`, `pdo run create --env NAME=VALUE`) <
  the node (its `env:` key in the pipeline YAML). A value may cite `{run_id}`, `{node_id}`,
  `{iter}`, `{run_dir}`, `{worktree}` and `{repo}`, replaced for each session
  (`CARGO_TARGET_DIR={run_dir}/target`). `PATH`, `HOME` and `PDO_*` are refused with a 400 naming
  the variable, at every layer (a node's `env` that names one is a pipeline that does not parse).
  A value marked secret (the eye) is stored and given to the sessions, never read back: the API,
  the CLI and the UI mask it. Values reach the session by its launch file, never a command line.
  A change only reaches the sessions launched after it; the inspector's Config tab
  shows, under Environment, what a node received at spawn, with its layer, a long value wrapped
  whole. An inherited variable redefined in Edit project keeps its `+`, which goes to the
  redefinition.
- New seams: `GET`/`PUT /settings/env` and `/projects/{id}/env` (`[{ name, value, secret }]`, the
  whole layer replaced; a secret sent with a `null` value keeps the one stored), `pdo settings env`
  and `pdo project env <id>` (`--file` replaces), `POST /runs`' `env`, the node's `env` key, and
  the `NodeStarted` payload's `declared_env` (`NodeState.declared_env`). A declared variable wins
  over an extension's `node_env` / `session_env` of the same name.
- Review of several repositories: a Run that writes in writable secondary repositories is reviewed
  one repository at a time. A selector before the refs (repository icon, name, `1/2`) lists the
  primary and each writable secondary with its role, its changed files and its comments; a
  read-only secondary is not reviewed (the tooltip names it). Changing repository changes the file
  tree, the diff, the refs (`origin/<branch>` by default, the fork point, the snapshot's commits
  as "Run tip", its working tree) and the comment count of the header; the URL carries
  `?repo=<alias>`. A Run of one repository shows no selector. The Diff tab of the inspector has
  the same selector.
- Review comments are anchored in their repository: each row of COMMENTS carries a grey line
  `repository · file:line`, those of another repository stay listed, greyed, and a click opens
  their repository. Comments written before stay on the primary. The message sent to the manager
  lists the repositories with their folder and names the repository of each comment. The send
  bar holds the drafts of every repository: a draft of another repository shows its chip as
  `repository · file:line`, which opens it, and "Send all to manager" sends it with the others.
- New seams: `GET /runs/<id>/review/repos`; a `repo` query on `GET /runs/<id>/refs`,
  `/runs/<id>/diff/structured`, `/runs/<id>/file` and `/runs/<id>/review/comments`; `repo` on a
  sent comment (`review_comment_sent`) and on the send's input. Kit: `Select` gains `meta` (muted
  text after the value in the trigger) and `title`.
- Settings › Projects: each repository of a Project has a Role, chosen in a menu on its row in
  place of the "default" chip and "Make default": Primary (the target New Run preselects, one
  per Project; the former one becomes Included · read-write), Included · read-write, Included ·
  read-only, or Not included. The repository list gains its column heads (Repository, Role,
  Remote). An existing Project includes nothing and launches as before.
- New Run: the primary repository's chip says `primary`; the repositories the Project includes by
  default are checked under "Also", each with a Read-write / Read-only menu that changes this Run
  only, with a note "Checked from <Project>'s defaults (Settings › Projects)". The footer counts
  the extra repositories (`shop-web@main +2 repos`).
- `POST /runs` and `pdo run create --project <id>` without a repository launch on the Project's
  launch defaults, exactly what New Run prechecks: its primary, then its included repositories in
  their mode. A repository given wins. A Project without a repository is refused with a 400 that
  names it.
- New seams: `PATCH /projects/{id}/members` (`{ path, role }`, role `primary`,
  `included_read_write`, `included_read_only` or `not_included`; the primary cannot be demoted)
  and `pdo project member role <id> <path> <role>`; the Project's wire form gains `included`
  (`[{ path, read_only }]`, absent when none), which `pdo project show` prints.
- New Run opened prefilled by an extension (`openNewRun`): each field given wears a ruby edge until
  its first modification, the focus goes to the Pipeline, which stays empty (no default Pipeline,
  Run waits for it), and a repository given replaces the Project's defaults. Without a prefill,
  nothing changes.
- Extension UI API (a minor): `NewRunPrefill.origin`, a short text shown in a chip beside the
  Project (cut, whole in its tooltip), never recorded on the Run. The test extension's `new-run`
  page sets it.
- A Run whose launch names no branch starts from the remote: the branch its repository fixes in
  the Project (cut from its tracking ref, `origin/develop`), else the default branch of the remote
  (`origin/HEAD`, e.g. `origin/main`), fetched by the daemon just before the cut; without a remote,
  the local HEAD's branch, which the Run names as its source, saying why ("Started on the local
  HEAD · no remote"). It holds for New
  Run, `POST /runs`, `pdo run create --project` and each secondary repository. A branch chosen by
  hand is still cut as it is, without a fetch; a Trigger keeps its branch, and a Run created from a
  node session its fetch-free cut.
- New Run: the Branch field opens on the default (`origin/main`, a globe, `default`), with
  "Fetching origin…" while the form fetches; how fresh it is and how many commits it has over your
  local branch are on hover. The quick pick lists it first, under Default, then the local branches,
  "cut as they are"; each row shows its tip's subject and age. Without a remote: a disk, the local branch and an amber `local` chip, the
  reason on hover.
- Settings › Projects: a Source branch column, "remote default" unless a branch is fixed for the
  repository by exception (`develop`); the Runs' own `pdo/run-…` branches are not offered. A
  repository without a remote reads its local HEAD instead (`main · local`).
- Review: the source side opens on `origin/<source branch>` as it is at the moment of the Review,
  compared like a pull request (from the merge base); the fork point and the local branch stay in
  the list, under one Other group, which opens on a line saying what the remote source is; the
  reset button names the refs as the pickers do (`origin/main → Working tree`), behind an arrow
  that says it goes back. A Run without a tracking branch opens on its fork point as before. The
  details of the Branch field, the Review's ref pickers and the Agent field's chain show in the
  design system's tooltip instead of the browser's (kit: `TextTooltip`, one fact per line).
- New seams: `PATCH /projects/{id}/members` also takes `source_branch` (a branch, or `null` back to
  the remote's default; `role` becomes optional, a body naming neither is a 400), and
  `pdo project member branch <id> <path> [<branch>|--clear]`; the Project's wire form gains
  `source_branches` (`[{ path, branch }]`, absent when none), which `pdo project show` prints.
  `GET /repos/branches`, `POST /repos/fetch` and `POST /repos/fast-forward` answer
  `default_source` (`{ name, kind: remote|fixed|local_head, local, ahead_of_local,
  last_commit_at, last_commit_subject }`), read from
  the branch given in `?fixed=`. `GET /runs/{id}/refs` lists `upstream` and `source` (the local
  branch) and makes `upstream` the `default_from` when it resolves; a Run cut on the default
  branch records it as its `source_branch` (`origin/main`).

## 2.104.0

- Dates: one Date relative across the interface, the exact instant on hover. A Run's row ends on
  its last activity instead of its duration (`now`, `12m`, `3h`, `yesterday`, `Mon`, `28 Nov`), its
  tooltip giving the last activity, the start and the end; the Appearance switch "Duration" of the
  Runs list is now "Last activity". The Run's Info tab says Started, Last activity and Ended
  (`41 min ago`), each a switch of the Appearance; a node's properties say Started and Ended for the
  iteration on show. The other dates said "since" (versions, triggers, reviews, skills, live
  artifacts, branches, update checks, telemetry) read the same way: minutes, hours and days give
  way to the date after 30 days, and a date under a minute old reads "just now".
- Archiving a Run no longer blocks: its confirmation closes as the archive is sent, the row waits
  (dimmed, a spinner for its status, "archiving"), the status bar counts the operation, and the Run
  moves to Archived. A refusal gives the row back and says the daemon's message in a toast. The
  other confirmations still wait for their action, locked.
- New seam (UI API of the extensions, a minor): `ConfirmDialog` of `@pdo/extension-ui` takes
  `closeOnConfirm`: the dialog closes as the confirmation is given, never busy nor locked; the work
  goes on in the status bar (`trackOperation`) and its failure is said once, in an error toast.
- Navigation: one row is highlighted at a time, across the Runs, Triggers and Pipelines lists:
  the one of the active tab of the canvas (the Selection). Opening a Pipeline after a Run moves
  the highlight to the Pipeline, and your Presence leaves the Run; a Pipeline opened by a Trigger
  highlights the Trigger.
- The address follows the Selection: `#/runs/<id>` stays in the address while the Run is open, and
  a Pipeline gets `#/pipelines/<scope>/<id>` (the scope tells apart two Pipelines of the same id).
  Each opening is a browser history entry: "Back" reopens the previous Selection, the bare address
  is the home, and a shared link opens the same thing. An unknown Pipeline link opens the home with
  an error.
- The mark of the brand and a new Home button (at the head of the extensions' icons, tooltip
  "Home") lead back to the home from anywhere, a full-window extension page or Settings included:
  the tabs stay open, none is active, nothing is selected.
- Opening a Run opens its landing node: the node waiting for someone, else a failed one, else a
  running one; else the Run's panel. Once per opening: a node you click is never replaced by a
  live update.
- The Run given to extensions follows the Selection: none while a Pipeline, a Trigger or the home
  is selected. Leaving a Run that waits for someone for another Run no longer leaves the right
  panel empty, and the home shows no Save button.
- Runs list filters: Project, Pipeline and Launched by take several values (a Run passes on any
  value of an axis, and on every axis), with a summary on the control ("2 pipelines"), "Only" on a
  row's hover and "All" to clear. The filter is kept by the browser, the Date excepted: a reload
  or a return from Settings finds it, a value that no longer exists (a deleted Project) is
  ignored, and the funnel's badge counts the axes in force.
- Run search: a magnifier in the Runs header (shortcut `/`) unfolds a field that finds a Run by a
  few letters of its name, its Pipeline or its id, archived Runs included, and underlines the
  letters found. It narrows the list with the filter; Escape empties it; it is never kept. The
  command field's fuzzy match also finds the best alignment now (`loop` finds `implement-loop`).
- Archived Runs load on demand: the list no longer loads them. The Archived section shows their
  count, loads 50 at its opening, the most recently archived first, then 50 more when you reach
  its bottom; its rows show when each Run was archived, and the status it ended on (Completed,
  Failed…). The filter and the search apply to them; a search that finds archived Runs alone opens
  the section on them, and the section folds again when that search ends.
- A Run's row keeps its hover actions on its first line: its date stays whole and keeps its
  tooltip of exact dates within reach. Opening a node's terminal no longer counts as activity of the Run (typing
  in it still does).
- **Breaking** (HTTP API): `GET /runs` leaves the archived Runs out. `archived=only` lists them
  alone, the most recently archived first, and `archived=include` lists every Run (`pdo run list`
  asks for it). The list also takes `project`, `pipeline` and `launched_by` (repeatable),
  `date_mode` with `date_from` and `date_to`, `q` (the fuzzy search), `offset` and `limit`, and
  `project_attr.<key>` beside `attr.<key>`; `X-Total-Count` gives how many Runs the query keeps,
  every page together. A list entry carries `archived_at`, and `parent_name` and `parent_status` when
  its parent is readable. Archiving records its date (the Run's end for a Run archived before).
- `GET /runs/<id>` carries `archived_at` too, for an archived Run. A `GET /runs` entry of an
  archived Run carries `archived_from`, the status it ended on (absent for a Run archived live).

## 2.103.0

- The execution of Runs goes through a versioned runner contract (`crates/pdo-runner`): the node
  command, the progress events, the node end, the heartbeat and an opening handshake with a
  protocol version. A node end is sent again until acknowledged and applied once per attempt, and
  an attempt is never launched twice. Today's execution (tmux, git worktrees and merges, Docker) is
  its first implementation, the embedded Runner, inside the daemon. Nothing changes on screen.
- `node_started` carries `attempt`: the launch of the iteration it opens, from 1 (a restart opens
  the next one, a reattach keeps its own). A log written before reads attempt 1.
- New seam (extension API 0.41): an extension provides Runners. `Extension::runner_provider`
  answers where each Run runs (`Assignment`) and opens a link to a Runner (`RunnerProvider`,
  `FrameLink`, `FrameSink`, opaque `RunnerFrame`s); `Extension::runner_transport` opens the link
  of a `pdo runner` process, the hidden mode of the binary that executes the Runs assigned to it
  in a clone of their branch; `Host::runner_lost` interrupts the nodes of a lost Runner. A Run on
  such a Runner has its branch pushed to its repository's `origin` after every node, its agent
  API and terminal relayed, its outputs and transcript brought back. Without a provider nothing
  changes.
- A node interrupted because its Runner was lost says so (`runner_lost`): its banner reads
  "Runner lost · unpushed work lost · Reopen restarts from the last pushed commit"; Reopen starts
  it again on another Runner from the last commit the lost one pushed. The Run detail names the
  Runner a Run runs on (`runner`, `runner_workspace`), shown as a "Runner" row of the Run's Info
  tab (Settings › Appearance can hide it), and its log records it (`run_assigned`). The prompt of
  a node run on a provided Runner opens in the node detail, with the paths the agent read.
- The runner contract speaks protocol 2: a peer speaking only protocol 1 is refused at the
  opening.
- New seam (extension API 0.41): `RunnerProvider::forget(run_id)`, empty by default. The core
  calls it when it drops an Affectation the provider gave, because the creation of the Run (or
  its relaunch on a new Runner) failed after it, or because it did not keep the Runner named (a
  sandboxed Run, a repository without `origin`): the provider frees the Run's place. A provider
  that does not implement it compiles and behaves as before.
- Creating a Run on a provided Runner no longer holds a worker of the daemon's runtime while it
  waits for the Runner: a provider whose `FrameLink::send` wakes a tokio task (a writer fed by a
  channel) gets its frames during the creation instead of timing out. `FrameLink::send`
  documents it.
- A Run creation the Runner refuses (a clone that fails, a provisioning, a secondary
  repository) answers and logs the whole chain of causes, git's message included.
- A node relaunched on the same provided Runner, come back with its disk, starts again from the
  last pushed commit: the Runner resets its clone to the commit the daemon reset its mirror to
  (`PrepareRun::reset_to` on the runner contract): a commit it never pushed, and the files the
  node left untracked, are dropped.
- A node whose session dies on a provided Runner (its agent exits, crashes or is killed) is
  interrupted within seconds, as on the embedded Runner, instead of staying "running": its cause
  gives the exit code (or the signal) and the last ~20 lines of its terminal, read on the Runner
  (`session_died`). A session that ends after its `pdo complete` is no death.
- A node whose harness is not installed on its provided Runner is interrupted at its launch with
  "harness `<name>` not found on Runner <runner>" (`harness_binary_missing`). The daemon's own
  `PATH` no longer decides for a Run that runs elsewhere.
- A node whose harness binary is absent from the daemon's machine is interrupted under
  `harness_binary_missing`, naming the harness, instead of leaving its Run "running" with no node
  and no cause. Its cause reads as on a provided Runner ("harness `<name>` not found on Runner
  embedded: …"), and so does a force-spawn's refusal.
- The node's banner says "Harness missing · install it, then Reopen" for a harness absent from the
  machine, the sandbox image or the Runner, and shows a dead session's last lines one per line,
  scrolled to the last.
- The probe of the user's interactive `PATH` keeps only the `PATH`: what the shell's rc files
  print (Ubuntu's sudo hint on a fresh `HOME`) no longer leaks into it and into the causes that
  name it.
- A provided Runner's dead session no longer outlives a Runner gone: it closes its own pane a
  minute after its exit, so no tmux server stays behind.
- A node whose harness stops at start on a dialog only a person may answer no longer stays
  "running" in silence: within seconds it turns "Awaiting you", on the embedded Runner as on a
  provided one (cause `harness_dialog`). The first dialog recognized is Claude Code's trust of an
  organization's managed settings: the node's banner reads "Claude Code is asking you · Trust your
  organization's managed settings? Answer 1 (yes) or 2 (exit) in the terminal", the Run's Info tab
  "Awaiting you" with the node's name; what to answer sits whole under the banner's title. Answering
  in the node's terminal resumes it; 2 exits the harness and the node then fails (reason
  `harness_dialog_exit`, the Run waits for you with the same words, never as a session that died),
  its Failed banner saying what was asked without the machine code. PDO never answers in your
  place. Waiting alerts and Stats › Performance count it as a wait. A daemon launched with
  `PDO_DAEMON_NO_CLEANUP=1` watches the dialogs too, its reaper and stale sweep still off.
  place. Waiting alerts and Stats › Performance count it as a wait.
- New seam (extension API 0.41): `RunnerProvider::runner_name(&RunnerId)`, the id by default.
  The core records it with the Affectation (`run_assigned` carries `runner_name`, the Run detail
  `runner_name`) and names the Runner by it: the "Runner" row of the Run's Info tab (its id in the
  tip), a refused creation in the CLI and the toast, a node's cause. A provider that does not
  implement it shows the id, as before.
- A Run creation a provided Runner refuses (its clone failed there) answers `502 Bad Gateway`
  instead of `500`, with the same chain of causes, and deletes the `pdo/run-…` branch it had
  pushed to `origin` for that Runner: no branch stays behind for a Run that does not exist. Nor
  does its directory on the Runner's disk.
- A node whose push its remote refuses at the delivery on a provided Runner is titled "Push to
  origin failed", git's cause kept, instead of "Could not reach the daemon" (at Approve and
  Auto-approve) or "Session died" (on its banner). Any other failed delivery reads "Delivery
  failed". A script node keeps that title too: `pdo complete` now reads `500 delivery_failed` as
  the daemon's ruling (exit 4, "the node is now INTERRUPTED"), so the script's wrapper no longer
  runs `pdo fail` over it.
- An Approve whose delivery fails (a push the remote refuses) leaves the Run as it was: it no
  longer reopens it first, which left it "running" with no node live.
- A provided Runner declared lost is logged once: reading the terminal of one of its sessions no
  longer repeats it as a warning every two seconds.
- "Session died · work presumed intact" only when established, after a harness that exited with
  code 0. A session killed, or exited with a non-zero code, reads "Session died · killed by signal
  9" (or "exit code 3"); a session found gone reads "Session died". The cause stays under the
  line. This holds on the embedded Runner too.
- The causes a provided Runner writes (a session that died, a harness missing there) name it as
  its provider does, not as it named itself.
- Runs created at the same time in one repository are all created: their `git worktree add` no
  longer run at once (git read the half-written folder of another one, "failed to read
  .git/worktrees/…/commondir", and refused a Run with a 500).
- The log of a provided Runner declared lost counts only the Runs still active on it, no longer
  the ended ones.
- An open node panel follows the iteration a Retry starts: its banner and its terminal are the new
  iteration's, even when the panel was opened by a link or showed an older iteration.
## 2.102.0

- Node panel: the session's tools (Import, Copy, Expand, Detach to OS terminal) sit right of the
  `Terminal | Conversation` tabs and act on the tab on screen. Under the Terminal they are the
  terminal's, moved out of its bar (an enlarged terminal keeps them in its own bar). Under the
  Conversation, Import opens the same import, Copy copies the text selected in the thread, and Expand
  lifts the Conversation and its reply box over the app (Esc closes it); Detach to OS terminal
  stays a gesture of the Terminal.
- Node panel, Conversation: the answers an agent proposes with `pdo wait-user --option "<choice>"`
  (repeatable) show as buttons above the reply box. One click sends the choice to the agent as your
  reply and lifts the wait; with `--multi`, check several, then "Send N selected" sends them
  together, joined by a comma. The reply box stays free for any other answer.
- `pdo wait-user --option <choice>` (repeatable, at most 8, 80 characters each) and `--multi`; the
  route `POST /runs/{run_id}/nodes/{node_id}/wait-user` takes `options` and `multi`, refused
  `400 multi_without_options` for `multi` with no option. The node's `awaiting` carries `options`
  and `multi` while the wait lasts. The `pdo-interactive` skill (version 6) teaches them.
- Node panel, Conversation: a native question of the agent (Claude Code's `AskUserQuestion`) shows
  as a card, "Your input needed": each question with its options as chips (one, or several for a
  multiple choice) and "Other, or add a note…" for your own answer, then one "Submit answers",
  greyed until each question has an answer. PDO picks the answers in the agent's dialog with the
  keys a person would press; the dialog stays usable in the terminal. Answered here or at the
  terminal, the card reads "✓" and the answers; a question no wait of PDO holds says "answer it
  there" with "Open the terminal". A spectator answers without taking control.
- New route `POST /runs/{run_id}/nodes/{node_id}/native-question/answer` and command
  `pdo node answer <run> <node> --pick Q=OPTION --other Q=TEXT`, authorized as `node` ×
  `send_text`; refusals `no_pending_question`, `already_answered`, `not_held`,
  `no_native_question`, `invalid_answer`. The transcript page's tool entry carries `question` (the
  questions, and the answers once given).
- Reply from a node's panel: under the Conversation of an agent node (not under its Terminal, where
  you type in the terminal itself), a reply box sends the agent a message (Ctrl/⌘+Enter, or Send), pasted and submitted into its session as
  your turn. While the agent waits for you it turns orange ("Answer the agent…") and the reply
  lifts the wait; while it works the message is queued, and shows in the thread all the same (Claude
  Code's queued message is read), its line breaks kept. A spectator of the terminal replies too,
  without taking control. The box shows on the node's current iteration while its
  session lives; a refusal reads under it. New route `POST /runs/{run_id}/nodes/{node_id}/reply`
  (`node` × `send_text`, `node_resumed` source `reply`) and command `pdo node reply`.
- Turn end of an interactive node: under a harness that signals its turn end (today Claude Code,
  through its `Stop` hook), an interactive node whose agent ends its turn turns "Awaiting you", and
  its Run with it, even when the agent asked its question in prose without `pdo wait-user`. The
  banner reads "The agent finished its turn and waits for you"; the waiting alerts (notification
  and chime) ring for it. A wait already declared (`pdo wait-user`, a native question, a refused
  completion) is never replaced, its message and cause kept; a non-interactive node never waits on
  its turn end. The typed answer, the completion release and every other lift of a declared wait
  lift it, and Stats › Performance counts it as waiting time. New wait cause in the event log,
  `turn_ended`.
- The `--settings` file of a `claude` node now always carries a `Stop` hook, which runs
  `pdo wait-user --turn-ended` (a mode out of the help, for the hook only), after
  `pdo complete --auto` when turn-end auto-completion is on. New route
  `POST /runs/{run_id}/nodes/{node_id}/wait-user/turn-ended`.
- Node panel: the panel of an agent node gains `Terminal | Conversation` tabs at the head of the
  session zone, icons only, each named in its tooltip. It opens on the Terminal by default; the **Conversation** is one click away, on its
  tab or in Settings › Appearance › Node panel. The thread is the iteration's transcript,
  chronological and anchored at the bottom, followed live without moving a reader who scrolled up:
  the agent's messages on the left, a person's on the right, the prompt PDO gave folded on a dotted
  line, consecutive tool calls folded into one row named after its first call (spinning on the step
  in progress), PDO's `[pdo-runtime]` lines centred, as are the turns the harness writes itself (a
  background task that finished, an interruption). The Terminal tab is the layout of before; the
  I/O, Transcript and Orchestration tabs and Approve ▾ do not move. The tab chosen is part of the
  Actor's Appearance, so another browser opens on it too; Settings › Appearance gains a "Node
  panel" block, its "Opens on" row beside a preview of the panel in that mode. A script node, or a
  harness whose transcript PDO does not read, opens on its terminal, the Conversation tab greyed
  with the reason. A node waiting on a dialog only its terminal shows offers "Open the terminal",
  which switches that panel, until that wait ends, without changing the choice; a thread still
  empty points at the terminal too, where a first-launch dialog may hold the agent.
- Stats › Performance: the notice Claude Code writes into a session when a background task ends no
  longer counts as a steering message.

## 2.101.0

- Disk health: when the filesystem that holds the Runs is 90 % full or more, a banner "Disk almost
  full" shows under the top bar on every screen. An administrator reads the free space, the mount
  and the % used, and the 3 largest Runs, each opening its Run; someone else is told that Runs may
  fail to build and to contact an administrator, with no figure. The banner cannot be dismissed: it
  leaves when the level drops, and a toast says "Disk back under 90 %". From 80 %, the status bar
  shows administrators the drive and its % (amber, then red at 90 %), whose detail lists the largest
  Runs with their build caches.
- New route `GET /disk/health` and its command `pdo disk [--json]`: each filesystem holding Runs
  (`mount`, `total_bytes`, `available_bytes`, `used_pct`, `level`), the global `level`, the
  `thresholds`, and the footprint of each non-archived Run, live ones included (`run_id`,
  `pipeline_name`, `status`, `effective_repo`, `footprint_bytes`, `build_cache_bytes`), largest
  first, with `measured_at`. The free space is read at each request; the footprints come from a
  measure the daemon runs at boot then every 5 minutes, never during a request. A build cache is a
  directory holding a valid `CACHEDIR.TAG`. Someone who may not update the instance settings gets
  `level`, `thresholds` and `measured_at` only. The thresholds (80 / 90 by default) are set by
  `PDO_DISK_WARN_PCT` and `PDO_DISK_CRITICAL_PCT` on the daemon.
- Disk: at the end of every Run (completed, failed, halted, skipped), the daemon purges its build
  caches, every directory of its worktree, sub-worktrees and secondary repositories tagged by a
  valid `CACHEDIR.TAG` (Cargo's `target/`, for one). The branch, the worktree, the outputs and the
  transcripts stay; the bytes freed go to the daemon's log, and a failed purge never holds the end
  of the Run. A `CACHEDIR.TAG` without the norm's signature purges nothing, and the purge follows no
  symbolic link.
- New command `purge_caches` (`POST /runs/{id}/commands`) and `pdo run purge-caches <run-id>`:
  the same purge on demand for a Run that is not running (awaiting you, paused, or finished and not
  archived); it answers the bytes freed and the directories purged. A running Run is refused (409).
  Extensions: a new verb `purge_caches` on the Runs.
- Node sessions: when `sccache` is on the session's `PATH` and the daemon does not set
  `RUSTC_WRAPPER` itself (even empty), a Node's session gets `RUSTC_WRAPPER=sccache`, so a Run
  rebuilds its dependencies from the shared cache. Not in a sandboxed Run, whose container has its
  own `PATH`.

## 2.100.0

- Extension API 0.40: a contribution at a masquable location (`run/item`, `run/item/people`,
  `run/info`, `marker/item`, `trigger/item`, `pipeline/item`) may declare itself hidden by default,
  `UiContribution::hidden_by_default()` (`hidden_by_default: true` on the wire, absent when false).
  Settings › Appearance shows its switch off by default, like the core's elements hidden by default;
  showing it is a deviation ("changed", "Default: Hidden"), and "Reset to defaults" hides it
  again. A row of the lists and a card of the Run canvas count it in their height only once shown.
  Ignored at any other location, `statusbar` included. The existing contributions stay shown by
  default; the Apparence document and the daemon do not change.
- Test extension: a second `run/item` mark, `QuietBadge` ("Quiet"), declared hidden by default.
- Extensions (API 0.40): `Host::public_url()` answers the instance's Public URL (an origin with its
  scheme, without a trailing `/`), resolved as for the agents: the stored setting, else
  `PDO_PUBLIC_URL`, else the machine's address. Read again at each call, so a changed setting is
  answered without a restart. The `NeutralHost` answers `DEFAULT_PUBLIC_URL`
  (`http://localhost:5272`). An extension writes absolute links into the app with it.

## 2.99.0

- Extensions (API 0.39): a page may guard its close, `shell.setCloseGuard(guard | null)`, with
  `guard: () => boolean | Promise<boolean>`. The core asks it, and waits for it, before any
  gesture of the user that leaves the page: on a page of the top bar, ✕, Escape, a second click on
  its entry, opening Settings, Stats or another page, going back to the Workbench; on a page of
  the Settings, leaving them or another rail entry. `true` lets the gesture go on, `false` keeps
  the page open; the page shows its own confirmation. `shell.close()` does not ask it, a guard that
  throws or rejects lets the page close, a gesture made while it waits is ignored, and the
  browser's Back is not guarded. The shell of a full-window surface consumes the Escape it
  handles (`preventDefault()`), so a confirmation the guard opens on Escape stays up. The type `CloseGuard` and the interface `PageShell` are in
  `pdo-extension-ui.d.ts`.
- Test extension: its page has a "Modified" switch that guards the page's close behind its own
  confirmation.

## 2.98.0

- Extensions (API 0.38): `Host::run_worktree(run_id)` answers where the files of a Run are
  (`RunWorktree { path, branch, present }`: the worktree of its primary repository, the Run's
  branch, and whether the worktree is on disk), synchronously and from memory, so an extension may
  call it from its `authorize`. An archived Run answers its worktree absent; an unknown or
  forgotten Run, `None`.
- Run toolbar: the extensions' `run/toolbar` actions now open the group of Review and Pipeline
  info, with no separator of their own, right before Review.

## 2.97.0

- Native questions: under a harness that declares a native question tool (today Claude Code,
  `AskUserQuestion`), a node turns "Awaiting you" as soon as the dialog opens, with the first
  question on the banner (cut to 100 characters, followed by "(+N)" when the dialog holds N more),
  and back to "Running" as soon as the user picks an option with the arrows and Enter, with no typed
  byte needed. Cancelling the dialog (Esc) keeps the wait, lifted by the next typed answer. Holds on
  every node of the harness, interactive or not, with or without turn-end auto-completion.
- Harness catalogue: a new capability, the native question tool (its name and the hooks that frame
  it); only `claude` declares it. The `--settings` file of a `claude` node now always carries the
  `PreToolUse` / `PostToolUse` hooks of the tool, plus the `Stop` hook when turn-end
  auto-completion is on. A harness without the capability gets no question hook.
- `pdo wait-user` gains two modes the hooks run, out of the help: one reads the hook's JSON input on
  stdin to compose the banner (an unreadable input declares the wait without a message), and
  `--lift` lifts the node's wait when its cause is `declared`, never a refused completion nor a
  `children_pending` marker. New route `POST /runs/{run_id}/nodes/{node_id}/wait-user/lift`. The
  event log gains a `NodeResumed` source, `harness_answer`.
- Agent instructions: the seeded skill `pdo-interactive` (`skill_version` 5) and the common preamble
  stay generic over harnesses. On a node whose harness declares a native question tool PDO frames,
  the preamble tells the agent to ask through the dialog without running `pdo wait-user` before it:
  the harness's hooks declare the wait, so the node no longer turns "Awaiting you" seconds before
  the dialog, nor does the hook's banner overwrite the agent's. Elsewhere the agent declares the
  wait, then asks through the harness's native question tool if it has one, otherwise in text. A
  question asked in text is always declared; with the dialog, only the context goes in text.
- Contributor skills: the `grilling` copy follows its upstream and routes a round through the
  harness's native question tool.

## 2.96.4

- Contributor docs: GitHub issues of `Loulen/prompt-driven-orchestrator` are reserved for reports
  from outside people, filed through the "Report a bug" window (destination GitHub). Internal specs
  and tickets live in the `pm` Backlog `CORE`, whose board has no `To do` status: new items enter
  `Needs triage`, and `ready-for-agent` means `type=tech` in `Full auto`.

## 2.96.3

- Run view: a Start or End marker that carries an extension decoration (`marker/item`) keeps the
  horizontal centre of its pill, as in the Pipeline editor, instead of growing to the right. Its
  edges to and from the work cards stay straight. The pill's width is measured with canvas text
  metrics, falling back to an estimate where no `OffscreenCanvas` exists.

## 2.96.2

- Sandbox: `prepare` writes a completion marker (`<staging>/.prepared`) as its last step, and
  `ensure_ready` re-prepares a staging that lacks it. A daemon killed during the walk of a `full`
  profile no longer leaves a Run with silently truncated skills or plugins: the next boot recovery,
  resume or run shell completes the staging and the next spawn re-applies the `claude` set. A
  staging made by an older daemon has no marker, so each live sandboxed Run is re-prepared once
  after the upgrade.

## 2.96.1

- Frontend e2e suite: a global setup/teardown (`frontend/e2e/run-ledger.ts`) reaps every Run the
  suite created on the e2e daemon (`cleanup_run`, then `DELETE /runs/<id>`) and fails the suite when
  a `pdo/run-*` branch, a worktree registration or a Run it owns remains. The suite no longer leaks
  worktrees and branches into the repository it runs from. `PDO_E2E_KEEP_RUNS=1` keeps them for
  debugging.

## 2.96.0

- Extensions (API 0.37): `Host::run_names(run_id)` answers how people name a Run and its Nodes
  (`RunNames { name, nodes }`: its name, else its Pipeline's, and the name of every named Node),
  synchronously and from memory; `None` for an unknown, archived or forgotten Run. An extension's
  command line can now show a Run and a Node by their names rather than ids.
- The run summaries are rebuilt once from the event log at the first start of this version (they
  now carry the names of the Nodes).

## 2.95.0

- Extensions (extension API, minor): `Host::run_project(run_id)` returns the Projet a Run was
  launched in, the `project_id` that `GET /runs/<id>` shows, and `None` for an unknown or forgotten
  Run or a Run in no Projet. It is synchronous: an extension may call it from its own `authorize`
  to place an Operation on a Run in the Run's Projet instead of the one a client names.

## 2.94.0

- Extensions (extension API, minor): a `HostedRefusal` built from a refused Operation carries its
  `Denied` (`HostedRefusal::denied`, `HostedRefusal::refused`, `From<Denied>`). An extension that
  opens, relaunches or drives a hosted session answers the refusal with `denied.into_response()`:
  the person reads the Droits extension's refusal sentence, the same body as a refusal of the
  core. `message` and `Display` are unchanged.

## 2.93.0

- Extensions (extension API, minor): `SessionLaunch::working_dir`, the absolute path of the folder
  a session outside any Run runs in, given to `session_env` and `session_preamble` for the support
  agent (`<home>/.pdo/support/<session>`), the library assistant (`<repository>/.pdo/pipelines`)
  and a hosted session (its folder, resolved again at each relaunch); `null` for a Node and the
  Pipeline Manager. An extension that sets a `CLAUDE_CONFIG_DIR` can trust that folder ahead of
  time.

## 2.92.0

- New command `pdo service refresh [--port] [--bind] [--dry-run]`: rewrites the installed service
  unit only when the binary in place renders it differently (`unchanged`, or `rewrote <path>` then
  `systemctl --user daemon-reload`), without checking the port, enabling anything or creating a
  unit; `--dry-run` prints the diff. Run it after updating by hand.
- The one-click Update of a supervised daemon no longer checks the port: the new binary runs
  `pdo service refresh` instead of `pdo service install`, and its output lands in the update log
  (`unit` lines). A slow or authenticated daemon no longer makes the Update roll back. Under
  launchd, the restart boots the job out and in again so a rewritten plist is read. The rollback
  still runs `pdo service install` with the restored binary.
- Extensions: `pdo service refresh` asks `authorize` for `service` × `update` (not on
  `--dry-run`), for the local operator, like `install` and `uninstall`.

## 2.91.0

- New extension seams on the Start and End markers of a Run (extension API, minor): `marker/item`
  puts an extension's decorations on a fixed one-line row under the marker's title, on the canvas
  of a Run being read (not in the pipeline editor, not in a Run edited for itself); `marker/detail`
  adds an extension's sections to the Start and End inspectors, after the core's. Both hand over
  the marker as `entity` and as `marker` (`run`, `node`, `type`, `reached`), so `when: { eq:
  ["marker.type", "end"] }` keeps a contribution to End. A decorated marker takes a card's width
  and 47 px; the rest of the graph goes down by as much, and the row stays reserved while End is
  not reached. Work node cards stay bare. Settings › Appearance › Run canvas gets an
  "Extensions" group with a switch per marker decoration; "Compact nodes" does not hide them.
  Without an extension, Start and End are unchanged.

## 2.90.3

- When the one-click Update of a Distribution fails and rolls back, the reason and the update log
  now name the version that failed (e.g. `v0.90.0`) instead of the core version the Distribution
  appends to its `--version` line. The Update executor reads the new binary's version from the
  first version-shaped word of `--version`, no longer the last word; vanilla PDO is unchanged.

## 2.90.2

- The one-click Update (Settings › Update) works again on an instance where an identity extension
  (`iam`) requires sign-in. Its `pdo service install` step took the running daemon, which refuses
  anonymous calls with `401`, for a foreign process: the step refused and the Update rolled back.
  The port probe now recognises PDO's own `401 {"error": "unauthenticated"}` as a PDO daemon; any
  other `401` still counts as foreign. `pdo service install` on a machine where a signed-in-only
  daemon already runs now enables the unit for boot without starting a second instance.

## 2.90.1

- The harness reference (`docs/reference/harnesses.md`) gains a section "Where a harness key
  lives": the order in which `claude` and `pi` look for their key, the `!command` form of `pi`, and
  how to price a custom model. The *Sandbox staging set* row of `pdo docs support-table` points to it.

## 2.90.0

- On a Run canvas, the Model cell of a node card (Settings › Appearance › Run canvas) now leads
  with the logo of the harness the node runs on, for example the Claude logo then `opus`, or the
  Copilot logo then `gpt-5.6-sol`. A harness without a mark shows its initial square. Script nodes,
  nodes that inherit the run agent and have not started yet, and the pipeline editor keep the type
  glyph. The Appearance preview shows the logos too.

## 2.89.1

- The progress counter of a bulk action keeps the total it started with. During a Cleanup in the
  Runs tab, archived Runs leave the list while the action runs, and the counter used to lower its
  total until it read "4/3"; it now reads 0/3, 1/3, 2/3. The fix covers every bulk action:
  Runs Retry and Pause, Triggers, Pipelines.

## 2.89.0

- An update that breaks the instance now undoes itself. Before the update command runs, the daemon
  keeps a snapshot of its databases (its own and those of its extensions, consistent despite the
  WAL) and of the binary in place. The attempt is `succeeded` only once the restarted daemon answers
  in another version, within 90 s; otherwise the executor stops it, puts the binary and the
  databases back, restarts and records the attempt `failed`, rolled back, with its reason. A
  failed update command still leaves the running daemon untouched and restores nothing.
- The update's waiting screen lists its steps (snapshot, command, restart) and, when the new version
  does not answer, the restore, then ends on "Update failed · back on vY" with the reason, "Open
  the log" and "Close". Settings › Version & update shows such an attempt as "rolled back"
  with its short reason; `pdo update status` ends with the last attempt and why it failed.
- The attempt record (`GET /update`'s `last_attempt`) gains `to_version`, `reason`, `rolled_back`
  and `verify_timeout_secs`. A daemon writes its readiness marker
  (`~/.pdo/update/daemon-<port>.json`) once it serves. Test seams: `PDO_UPDATE_UPGRADE_COMMAND`
  (the command an Update runs), `PDO_UPDATE_VERIFY_TIMEOUT` (seconds) and
  `PDO_UPDATE_INSTALLED_VERSION` (the version the daemon declares).
- Seam for extensions: a new UI location, `app/banner`, the application banner. An extension's
  component shows as a full-width line under the top bar, on every screen, drawn with the kit's
  `Banner` (a status icon, a fact, one action), one under the other in the catalogue's order. It
  decides alone whether to show: rendering nothing takes no room. The person cannot dismiss it.
  Settings, Stats and the extensions' full-window pages open under it.
- Seam for distributions (non-breaking addition): `Config::with_release_credential(provide)` lets a
  binary that declares its release channel supply, at run time, the identifier its version check
  presents to the release source. `provide` is asked at every check: its answer goes as
  `Authorization: Bearer` to `latest` and to the release notes, so a new identifier is used from
  the next check on, without a restart; `None` sends no header. The update command receives the
  same identifier under `PDO_GITHUB_TOKEN`, for a command that downloads from a private source; the
  attempt's log, its record and the API never show it, and the daemon the update restarts (or puts
  back) does not inherit it. Without a provider, the operator's `PDO_GITHUB_TOKEN` keeps that role.

## 2.88.0

- Every change you send to the daemon now shows while it runs. Its button turns busy (a spinner,
  "Approving…", "Launching…", "Saving…") and takes no second click. The status bar's daemon
  icon, now right of the sessions counter, joins the connection and the work in flight: a grey
  check when connected and idle, a turning ruby ring with the number of operations past 300 ms
  (their name, or their list with durations, on hover or focus), a red cross when the connection
  is lost. A failure always shows a toast with the daemon's message; a success shows one only when
  it took more than 2 s. Reads and refreshes stay silent.
- Seam for extensions: `@pdo/extension-ui` exports `trackOperation(label, work, { done, icon })`,
  so the mutations an extension sends with its own client show in the same indicator and toasts,
  and `usePending()`, which turns a `Button` busy through its new `pending` prop.
- A confirmation now waits for its action: archiving a Run, forgetting one, deleting a Pipeline
  or a Trigger. While the daemon works, its button spins ("Archiving…") and the window is locked:
  Cancel, its cross, Escape and a click outside do nothing. It closes once the action succeeds. A
  failure keeps it open, with the daemon's message in a banner at its top and the button turned
  "Retry"; the failure shows there only, not in a toast as well. The archive confirmation takes
  the kit's layout: the consequence on one line, the Run id in mono, and for a Run still live the
  id's suffix to type. Destroying a loop by deleting its last edge asks in the same window.
- Seam for extensions: `ConfirmDialog` of `@pdo/extension-ui` waits for an `onConfirm` that hands
  back a promise (`pendingLabel`, `failedTitle`, `retryLabel`, `confirmDisabled`), and `Modal`
  takes `locked` while its action runs.
- A node shares its Run's worktree by default; isolation is an opt-in. A new `agent` added on the
  canvas starts on Shared in the inspector's Worktree choice and is saved with
  `isolated_worktree: false`, like a `script`. Tick Isolated for a node that runs in parallel with
  another one, or whose commits must be attributed to it alone. The node library follows the same
  default. A NodeRun already started keeps the worktree it started in.
- The Public URL always has a value: without one set in Settings or in `PDO_PUBLIC_URL`, it is the
  machine's address, `http://<host name>:<port>` (`http://localhost:<port>` for a daemon bound to
  the loopback). Agents receive it in `PDO_PUBLIC_URL` and their preamble, and `pdo page mount`,
  the copied link of a mounted page and the `/metrics` address in Settings › Telemetry use it, so
  their links open from another machine with nothing to set. Settings › General shows the address
  an empty field uses as its placeholder, and the setting's tooltip names its source.
- `GET /settings` discloses `public_url.default`, and `public_url.effective` is never `null`;
  `POST /pages` always returns `public_url`.
- **Report a bug**: a new window, opened from Ctrl+K (Support group, "Report a bug…") and from
  Settings › Diagnostics › Bug report, files a bug of the core on its public GitHub issues. It
  takes a description and a screenshot (paste it anywhere in the window, or choose a file), joins
  the details of a Run (statuses, failure reasons, durations) and the structure of a Pipeline,
  both checked and prefilled from the selection, and always the version, the daemon's OS and the
  installed harnesses. Prompts never go to the public tracker. The Preview tab shows the markdown
  that leaves and can be edited. "Open GitHub issue" opens a new issue on the "Bug report"
  template, its fields prefilled, and copies the screenshot to the clipboard to paste it there.
- The repository has an issue template, "Bug report" (`.github/ISSUE_TEMPLATE/bug_report.yml`),
  with the same fields, labelled `needs-triage`.
- **Report a bug: Send to**. The window's footer chooses where the report goes: "PDO issues
  (GitHub)" first, then the destinations the extensions offer you, grouped under each extension's
  name. Toward an extension's destination, "Include prompts" can be checked when it accepts them,
  and "Send to <destination>" sends the report (text, fields, screenshot, prompts if checked)
  through the daemon: the window stays locked while it leaves, then closes on a toast naming the
  item created, with "Open" to follow its link; a refusal stays in the window. The last
  destination is remembered per Actor and preselected next time.
- Extension API: an extension declares Destinations de bug report
  (`Extension::bug_report_destinations`, per Actor: id, label, icon, whether it accepts prompts)
  and receives the reports sent there (`Extension::receive_bug_report`), answering the reference
  and the link of what it created (`BugReport`, `BugReportFields`, `Screenshot`,
  `BugReportSent`). `ExtensionContext` moves to its own module; its path from the crate root is
  unchanged.
- Routes and CLI: `GET /bug-report/destinations` (`pdo bug-report destinations`), `POST
  /bug-report` (`pdo bug-report send <extension>/<id> --description … [--screenshot …]`) and
  `PUT /bug-report/last` (`pdo bug-report last <destination>`).
- `GET /settings` states the daemon's system in `host_os` (`Linux 6.8.0 (x86_64)`).
- Kit (`@pdo/extension-ui`): `Select` takes `invalid` (the failed edge, `aria-invalid`), and a
  `Tabs` item takes `mark`, a short word after its label (`edited`).
- **The support agent knows the extensions and reads the core's code.** Its folder receives the
  skills PDO manages, its own and those the extensions bring, as a Run's worktree does: an
  extension's skill is how the agent learns to use it, even closed source. It reads the core's code
  at the exact version of the instance: `pdo support source` (`POST /sessions/support/source`)
  clones the public repository at the instance's tag under `~/.pdo/core-source/` the first time,
  then reuses it; a version without a public tag is never cloned, and the agent is told.
  `PDO_CORE_SOURCE_URL` points the clone at a mirror.
- **Support agent.** Ctrl+K has a Support group: "Open support agent…", or "Ask the support
  agent: <your text>". The "Open support agent" window picks the agent (an agentic profile, or
  Custom: harness, model, effort; only harnesses installed on this machine) with an optional
  question; your last choice is preselected and Enter opens it. The agent opens in the enlarged
  terminal, with your rights, outside any Run; Minimize or Escape hides it and it goes on, End
  session ends it. With an agent open, "Ask the open agent" sends the question straight into it,
  and choosing another agent asks before it closes the open one. It survives a page reload. Routes
  `GET`/`POST`/`DELETE /sessions/support` and `POST /sessions/support/ask`; command
  `pdo support open|ask|status|close`.
- **Support agent in the status bar, and its idle timeout.** The right end of the status bar holds
  the support agent's entry: the logo of its harness while one lives (a click brings its terminal
  back, an amber dot says it answered since you minimized it), "?" otherwise (a click opens the
  "Open support agent" window). With no input for the "Support agent idle timeout" (Settings ›
  General › Runtime limits, 1800 s by default, its own setting), every tab asks "Still there?"
  with a 60 s countdown: Keep (the default, and Escape) keeps it, Close now ends it, no answer
  closes it and a toast says so. New: route `POST /sessions/support/keep`, command
  `pdo support keep`, setting `support_idle_timeout_secs` (env `PDO_SUPPORT_IDLE_TIMEOUT_SECS`),
  `/ws` message `support_agent_changed`; `GET /sessions/support` adds `last_input_at`,
  `last_output_at` and `still_there`.
- Harnesses show their logo (Claude, GitHub Copilot, opencode, pi; the initial on the harness's
  colour for any other): in the agent picker of New run, of a node and of Settings, and in the
  node header, where it replaces the harness's letter.
- Extension API: `SessionKind::SupportAgent`, the kind of the support agent's session in the launch
  hooks and the session events.

### Upgrading

- An `agent` node whose YAML has no `isolated_worktree` line now works in the Run's shared
  worktree instead of a sub-worktree of its own, in pipelines and in node library entries alike.
  No migration rewrites them. Add `isolated_worktree: true` to the nodes that need their own
  worktree, typically agents that run on parallel branches. Pipelines saved from the editor already
  state the line and keep their meaning.

## 2.87.1

- A modal no longer closes when a press starts inside it and the release ends over the backdrop,
  for example a text selection or a textarea resize dragged out of the dialog: it closes only when
  the press and the release both land on the backdrop. Applies to every modal, including the
  kit `Modal` used by extensions, which get the fix with no change.

## 2.87.0

- Shift+Enter inserts a new line in the web terminals (node terminal, Manager tab, library
  assistant, run shell) instead of submitting: it sends Alt+Enter's sequence, which Claude Code
  reads as a new line. Nothing to set up on the user's machine. In the run shell, Shift+Enter no
  longer runs the command; Enter does.

## 2.86.0

- Closing a pipeline or Run tab that holds unsaved work, with its × or a middle click, now asks
  first in the "Discard unsaved changes?" window; Cancel keeps the tab. Reloading or closing the
  browser tab raises the browser's own alert while such work is open. A clean tab or a synced
  shared draft still closes at once.

## 2.85.0

- Alone on a terminal, its bar no longer reads "You pilot", only `attached · live`: the chip
  appears with the first other browser watching ("You pilot | 1 watching") and leaves with the
  last one.

## 2.84.0

- The canvas toolbar's Library and Script node icons moved into the `+` menu, which now reads
  Node, Script node, Note, Node from YAML…, then Library ▸. The Library opens as a side submenu
  with its count, its search field and the saved nodes: a click adds the node to the canvas, the
  trash beside it removes it from the library. Its former "Node from YAML…" row is gone, the same
  item sits one level up.

## 2.83.0

- New seam (extension API 0.29, a minor): `Banner` of `@pdo/extension-ui` takes `wrap`. The
  title and the text wrap onto several lines, both at body weight and the text under the title,
  instead of ending in an ellipsis: a whole sentence fits a narrow column, the actions stay on the
  right. Without `wrap` the banner is unchanged.

## 2.82.1

- The extension contract states that `pdo service install` / `uninstall` ask `authorize` of
  extensions that were never started (no data folder, no `Host`, no `skills`): the rustdoc of
  `Extension`, `start`, `skills` and `authorize`, and the reference page.

## 2.82.0

- In a node's I/O tab, each Live artifact shows as a card, like an Output: a border, its name
  large, its type badge, its tools always there and its whole frontmatter in a band under the
  line. The live dot, the `free` badge and "not produced" (a dashed card) stay; a live artifact
  still carries no verdict.

## 2.81.0

- Extensions: `/shared/tokens.css` exposes `--brand-accent`, the Acogni ruby of the logo in the
  current mode under every Theme, so a page served outside the interface paints the logo ruby
  under Classic without copying its values. The served logos (`/shared/brand/mark.svg`,
  `lockup.svg`) paint their accent with it instead of `--primary`: a page that recoloured an
  inlined logo through `--primary` no longer does.
## 2.80.4

- A Run whose Start is wired straight to End ends as soon as it starts: with no node to launch, it
  completes at once (or halts at once on the edge's `reason:`) instead of staying `running`
  forever. A Run that also launches nodes from Start ends once they are done.

## 2.80.3

- The Runs list (`GET /runs`, `pdo run list`, the web UI) shows Runs newest created first again,
  even when several Runs start in the same second: it sorts by the creation instant (millisecond
  `started_at`), then by append order, instead of by Run id, whose random suffix shuffled Runs of
  the same second. The order is the same on every reload.

## 2.80.2

- A relaunched hosted agent session resumes its conversation when an extension gives its launches a
  `CLAUDE_CONFIG_DIR` (a personal Claude account or API key): the core now looks for the
  conversation under that folder, where `claude --resume` will look, instead of `~/.claude`, and
  starts a new conversation when it is not there.
## 2.80.1

- A deep link `#/ext/<extension>/topbar/end/<path>` opens the extension's page again when the
  extension declares a panel before it at `topbar/end`: it used to open the panel full-window. A
  link only ever opens a page; toward an extension with only a panel or actions there, it shows
  the "no page" error toast.

## 2.80.0

- A node's Retry asks first when it ends a live session or resets downstream nodes that hold
  artifacts, in the same confirmation window as the Stop, from the node panel's controls, its
  banners, the canvas ▶ and the Ctrl+K palette: one line per consequence ("Ends its live
  session", "Resets N downstream nodes"), always in the danger tone. A Retry of a failed,
  stopped, completed or interrupted node with nothing downstream still goes at once. The palette
  now offers Retry on a running or a skipped node, as the node panel does. The former Retry dialog
  is gone.
- A node's Stop, its Restart clean and the stale node's Stop ask first, in one confirmation window
  from the node panel's controls, its banners and the Ctrl+K palette: the node's name, what the
  gesture ends, in the danger tone; Cancel, Escape or a click outside send nothing, Confirm or
  Enter sends it as before. The Stop's (i) says that Retry starts a fresh agent, and how to resume
  the conversation by hand in the run's worktree until the run is archived. A gesture the caller
  may not make stays greyed and opens nothing. Escape on an open tooltip now closes the tooltip
  alone, not the window under it.
## 2.79.0

- In the Skill bank's "Import skills from a source" popup, the box left of "N skills found" becomes
  a real checkbox: checked when every valid skill not imported yet is checked, indeterminate when
  some are, empty otherwise. A click deselects them all when all are checked, else selects them
  all; it is disabled with no such skill or during the import. "Select all valid" and "Deselect
  all" stay.

## 2.78.1

- Harness probes no longer leave Bun's native libraries in `/tmp`: the version and
  catalogue probes (daemon boot, the version re-check behind Settings) run each harness binary with
  a private temp dir and delete it afterwards; a temp dir left by a process stopped mid-probe is
  removed after an hour, on a later probe. `opencode` left a ~4 MB `.<hex>-00000000.so` per launch.
- A clone shows as done only once its repository is in the Projets it was asked for: a Projet
  read right after the clone ended could still miss it.

## 2.78.0

- New seam, the Provenance of a Run an extension creates: `NewRun::from_source(Provenance::new(label,
  link))` gives the Run a short label and a deep link of the interface (`#/ext/…`, `#/runs/…`) toward what started
  it. The core freezes it in `RunStarted` with the extension's id, serves it as `provenance` on the
  Run and on its entry of `GET /runs`, and a retry keeps it. `POST /runs` takes none; a blank or too
  long label, or a link that is not a deep link, is refused with a `400`.
- A Run an extension created with a Provenance shows it as an "External source": a chip with its
  label after the Run's name in the Runs list (a click follows the link), a row of its Info tab
  (the label, linking, and the extension's id), each with its switch in Settings › Appearance.
  The Trigger mark does not change, and the Triggers tab never sees it.
- The Runs list's "Trigger" filter becomes "Launched by": Anyone, By hand, A trigger (then each
  Trigger), An external source (then each label, with its number of Runs). A Run from an external
  source is no longer "By hand" (formerly "Manual").

## 2.77.0

- New seam, the environment and the end of a Trigger's guard: before a guard runs, `git_env` is
  asked with the new kind `guard`, for the Trigger's last editor in its Project (the dry-run: for
  who runs it, in the Project `POST /triggers/guard/test` now takes as `project_id`), and the
  variables reach the guard's shell, never its argv; `PDO_TARGET_REPO` stays the core's. The new
  hook `guard_ended` tells every extension the guard ended (passed, skipped, failed or timed
  out), so it revokes what it handed it, also when the request of a dry-run or a "Run now" is
  dropped while its guard runs (then `failed`). An extension that answers `git_env` whatever its
  kind now hands its variables to the guards too. Without an extension, the guard runs as before.
- A Trigger's guard runs in its own process group, killed whole when the guard ends, whatever its
  end (passed, skipped, timed out, or its request dropped): what the guard started no longer
  outlives it with its environment. Before, a timeout killed only the guard's `sh`, and a process
  it left in the background kept running.
- A Run lives in the Project of its repository. `pdo run create`, `POST /runs` and a Run an
  extension creates through its host, naming no Project, launch the Run in the one Project holding
  its repository, and ask for `run` × `create` there. **Breaking**: a repository held by several Projects is refused with a `400` naming them by name
  ("This repository is in Payments and Risk: pick its Project.", the Projects also listed in the
  body's `projects`, in the same order), and `pdo run create` adds the `--project` to pass. Before, such a Run was
  launched in no Project.
- A Run launched in no Project works in a repository read from the disk: its creation also asks
  `repository` × `read` in no Project, which an authorization extension can refuse. So does a Run
  naming a secondary repository outside its Project. Refused, no Run and no branch are created.
- A Run created from a node session works in its parent Run's Project: a `--target-repo` outside
  it is refused, and a parent in no Project only targets a repository of no Project.
- New Run, for an actor who may not read the disk: the Repo field searches the repositories of
  their Projects ("Search your Projects' repositories"), grouped by Project, a repository of
  several Projects under each with its `+1`. What is typed only filters the list, and Enter on a
  search that matches nothing does nothing; Escape drops the search. Picking a repository under a Project sets the form's
  Project ("set from the repo"), and choosing another Project empties a repository that is not
  one of its own. The form opens on the last Project chosen, else on none ("Pick a project…"),
  and "No project" is no longer offered to them; it does not open on a recent repository of
  several Projects that Project does not hold.
- New Run with "No project" on a repository of several Projects says "This repository is in …:
  pick its Project." under the field, the same sentence as the `400`, and Launch stays greyed
  with it.
- A mounted page has an owner and a Project. A page mounted from a node is in the Project of its Run and belongs to whoever created that Run; `pdo page mount --project <id>` puts a page in a Project, and without it the page is in none. Pages mounted earlier take the Project and the creator of their Run at the next start.
- Reading a mounted page is judged in its Project: `GET /pages` lists only the pages you may read (`page_mount` × `read`, a new verb of the catalogue), and the page and its files answer the refusal to anyone else. Its owner unmounts it; anyone else needs `page_mount` × `delete` in its Project. **Breaking** for an extension that refuses every Operation whatever its verb: it now hides the mounted pages too.
- `pdo page mount|unmount|list` print the refusal's sentence, as the other commands do; `pdo page unmount` of an unknown page exits `4`; `pdo page list` adds the page's Project.
- Someone who may read a session but not attach to it (`session` × `read` without `session` × `attach`) now opens its terminal read-only instead of being refused: the bar reads "Watching" with "Take control" greyed out and the refusal's sentence in its tooltip, the screen says "Read-only — you can't type in this terminal.", and neither Import nor Detach is offered. Their keystrokes never reach the session and the hand never comes to them, even alone on the terminal. The terminal's `role` frames carry `read_only`, the refusal's sentence.
- **Breaking** for an extension: opening a terminal (`WS /sessions/{id}/pty`) refused `session` × `attach` now asks `session` × `read`, and only both refusals close it with `403`. An extension that refused `attach` to keep someone out of a terminal must refuse `read` too.
- Adding a repository to a Project is judged in that Project, without the disk. A clone by URL or a new empty repository made for a Project asks `repository` × `create` in it (plus `project` × `update`); a new empty one goes in the clones folder. A repository of another Project joins when its reader may read it there (`repository` × `read` on its path, in one of its Projects); a path in no Project, a folder of one's own to clone or create into, ask the disk's read, from the UI and the CLI alike (`pdo project member add`, `pdo project create --member`). **Breaking** for an extension that granted these gestures on the instance-wide `repository` × `create` alone.
- A clone is followed by who asked for it: `GET /repos/clones`, `/repos/clones/{id}` and its cancel answer the clones the caller started or joined, every clone to who may read the disk; another one is not found. A clone started by a member of a Project no longer stops on "Starting the clone…". `GET /repos/clone-target` takes a `project_id`; `POST /repos/create` takes a `project_id`, its `parent` then optional.
- Settings › Projects › "Add repository": "From my Projects" lists the repositories of the caller's other Projects it may read (the Project's name aside); without disk access the menu opens on Clone from a URL… and New empty repository… (a name only), and "Local folder…" stays greyed, its reason in a tooltip. The kit's `Menu` takes `reasons="tooltip"` to say why an entry is greyed in its tooltip rather than at its foot.
- A node fed by the guarded exit of a bounded loop no longer starts on a failed lap: when another branch completed just as the loop's next lap was being set up, the readiness sweep read the loop as idle, started the convergence early and could end the Run before the loop passed.
- A read refused by an extension no longer leaks what lies outside the caller's Projects. Stats (overview, cost, performance, `pdo stats`) count only the Runs and Triggers the caller may read, with the filter of the Runs list: a caller who reads no Run sees zeros and no Project's name. `GET /runs/costs` is no longer mistaken for the read of a Run named `costs`.
- New seam, concealed refusal: an extension marks a refusal `concealed` (`Authorization::concealed`, `Denied::is_concealed`, `"concealed": true` in `POST /authorize`). On the read of one Run (and everything under `/runs/{id}`), Trigger or hosted session, the daemon then answers exactly as for an unknown id, HTTP and CLI alike. Without the mark, the readable `403` stays. **Breaking** for extensions: `Authorization::Deny` and `Denied` gain the field `concealed`; a pattern listing every field needs `..`, a literal `Denied { … }` becomes `Denied::new(…).saying(…)`.
- New seam, reads of the shared configuration: the pipelines (YAML, versions, document, shared draft), the library, the agentic profiles, the skills and their folders, the instance settings and the new Resource `audit` are each read through their Operation `read`, in no Project, declared in the catalogue. Refused, the read answers `403` with the sentence, and the view shows the sentence in its empty list, without its "New …" button.
- Settings: without the right to change the instance settings, every field of the instance categories is greyed, the refusal's sentence in its tooltip, and the Save bar never shows. Your account and This device stay editable.
- New seam `git_env` of the extension API: an extension gives the environment of the network git
  operations the daemon runs for an Actor (the clone of a repository added by its URL, the fetch
  of New Run, the clone of a skills source, and the fetch before a Trigger fires, for its last
  editor), a credential helper through `GIT_CONFIG_*` for instance. The values reach git's
  environment, never an argv; the core's own git variables are never overwritten.
- A refused clone, fetch or skills source says whose credentials were refused: "The credentials
  provided for <Actor> were refused for <host>" or "The daemon's git credentials were refused for
  <host>", which now names the host rather than the URL.
- With an extension installed, adding a URL already cloned reuses the clone only once the remote
  answers to the credentials of whoever adds it, and a clone running into the same folder is joined
  only with the same credentials (otherwise the add is refused until that clone ends).
- A Trigger's row keeps its first line clear on hover: on a two-line row, the hover bar (Run now, Edit, Delete, ⋯) sits on the second line, over the last and next fire, so a button an extension puts at the end of the first line (`trigger/item`) stays visible and clickable. A row the Appearance reduces to one line keeps the bar centred. "Delete trigger" still asks for confirmation.
- Extension API: `TriggerRef` carries `project`, the Projet the Trigger launches its Runs in (`TriggerRef::in_project`); `trigger_suspension` receives it from the Trigger's creation on, before any fire. The `operation_applied` of a Trigger's creation and edits names that Projet.
- `POST /authorize` places a targeted `trigger` Operation (`update`, `delete`, `fire`…) in the Projet of the Trigger, as the gesture itself is: a probe of the interface and the real gesture are judged alike.

## 2.76.1

- The release builds the Apple Silicon macOS archive on `macos-15`: GitHub retired the `macos-14` runner dist used by default, so 2.76.0 published no release.

## 2.76.0

### Upgrading from 1.x

This is the first 2.x release published in this repository: it replaces PDO 1.x in place.

- Your data is kept. 2.x reads the `~/.pdo` folder of 1.x as it is: pipelines, Runs, Projects,
  settings and the database open without a migration step.
- The service is kept. The same unit starts the daemon at boot, now on the 2.x binary.
- To upgrade, run `brew upgrade pdo` (or `brew update && brew upgrade Loulen/tap/pdo`), or re-run
  the install script of the latest release. The Update button of a 1.x install does the same.
- Going back to 1.x afterwards is not guaranteed: 2.x adds tables and columns 1.x does not know.
- From this version on, PDO is licensed under the Apache License 2.0, with a `NOTICE` file. Versions
  up to 1.132.0 stay under the MIT License; their changelog is in `docs/CHANGELOG-v1.md`.

### The Happy Paths describe the core alone

- The three Happy Paths in `docs/test-scenarios/` are rewritten on today's core with no extension:
  the Pipelines tab, the shared draft, the "Save…" window and pipeline versions; the New Run form
  with its Project, Files, Agent and Sandbox rows, Approve, the Info tab's Stats and the
  four-harness choice through the node's Agent control; the full tour as shipped, now an active
  journey. The inventory says how the suite is played on the vanilla core and that no journey
  asserts the product's name or logo.
- *First run*'s "Name the Run" card asks to untick "Auto", the checkbox's actual label, instead of
  "Auto-generated by manager".
- *First pipeline*'s Save step lights the Save window once it opens, instead of leaving it unlit
  over the dimmed screen.
- *Overview*'s terminal step no longer draws a dashed outline across an enlarged terminal.
- *First run*'s recap shows the whole Run name, wrapped, instead of cutting it short.
- The welcome modal's "Later" tooltip and the "Tour closed" notice point at Settings › General ›
  Tutorials, where the tours actually are.
- A `copilot` node launches with the effort chosen in its Agent control (`--effort <level>`, posed
  again on resume). The picker offered copilot's seven stops but the launch dropped them; an unset
  effort still leaves copilot on its own default.
- `docs/reference/harnesses.md` › Prerequisites says that the autonomy flags do not cover a
  harness's "trust this folder" dialog.
- `make demo-daemon-resync PORT=<p>` copies the host's harness logins into a running demo daemon
  again, for when the host refreshed its `claude` login during a journey and the demo's nodes read
  "Login expired".
- The journeys say why `claude` asks to trust a Run's worktree under `/tmp` anyway: in a git
  worktree it checks trust on the repository's root only.

### Fixes found by replaying the Happy Paths

Pipeline editor:

- A pipeline output field typed `boolean`, `integer` or `array` is read as `bool`, `int` or `list`,
  and the lint flags an unknown field type instead of showing it as a string.
- The edge panel names the inputs an edge with several outputs actually lands under on its target.
- Box-selecting cards with Shift and drag no longer selects text on the page.
- Reshaping an edge segment reads "Undo reshape edge", and moving an edge label reads "Undo move
  edge label".
- An output field of an unknown type shows that type, marked "(unknown)", in the schema editor,
  and editing another field no longer rewrites it as `string`. Its closed type selector is outlined
  in red, wide enough to read the type, and names it in its tooltip.
- Undo after drawing an edge reads "Undo add edge", not "Undo reshape edge".
- Deleting the open pipeline no longer leaves its tab's reloads failing with 404s in the console.
- A new output field's placeholder name is selected, so typing its real name replaces it instead
  of giving `fieldverdict`.
- A node added with `+` no longer lands inside a loop region, under its corner counter.
- A collection or loop badge on a card no longer clips "⇉ 2/2 items".
- Saving a pipeline whose edges were drawn by hand leaves its draft at zero changes: an edge's
  sub-pixel anchor offsets are read back exactly, so the saved file and the draft agree.

Runs and nodes:

- A cost that no model price could cover shows "—" instead of an estimated zero.
- A node's cost reported by copilot is marked as an estimate, as the Run's breakdown already did.
- A long cost line in the Run's stats ends with an ellipsis and shows the whole line in its tooltip.
- An edge into End reads fired once the Run reaches End.
- A newly opened Run tab fits its whole graph beside the right pane, End included.
- A node that finishes while its terminal is open shows its saved pane instead of a disconnected
  terminal ending on "[exited]".
- A node's terminal reconnects by itself when the node's session comes back after a restart or a
  recovery.
- Opening a node's terminal no longer counts the terminal's automatic replies as typing.
- Reading the terminal of an interrupted node no longer relaunches the agent: it shows the node's
  last saved screen, or nothing when none was saved.
- A completion refused for missing outputs no longer commits the node's work or records it as
  delivered.
- Approving or marking a node done closes its terminal session, sandboxed nodes included.
- Recovering a node whose conversation was never written restarts it and says why, instead of
  failing on a resume.
- A sandboxed Run whose container cannot reach the daemon fails its preparation with a message
  saying where the daemon must listen, instead of leaving its node running forever.
- The copilot and pi catalogues are read even when their CLI takes several seconds to start, and
  the settings page no longer waits for a harness version check.
- A node whose session dies within 30 seconds of its start says how long it lived and to check
  that its harness is logged in and knows the node's model. The time runs to the moment tmux
  closed the session, not to the liveness check that noticed it, even when the check comes 30
  seconds later. tmux records that moment to the second, so the hint gives a bound rounded up
  ("within N s of its start") and never reads "0 s".
- A sandboxed completion no longer logs a failed targeted kill when the session was already gone.
- An agent that ran `pdo complete` before its interactive node was released no longer waits for
  somebody to type in its terminal: the release writes it a `[pdo-runtime]` line telling it to
  complete now.
- Every `[pdo-runtime]` line PDO writes to an agent (the release above, the frontmatter retry) is
  now pasted, then submitted by a separate Enter. Typed with its Enter in one go, Claude Code took
  the line for a paste and left it unsent in its input.
- A `pdo node` gesture the daemon ignores (`skip` or `done` on a duplicate completion, `restart`
  of a node already running…) prints `<node> not skipped: <the daemon's reason>` instead of
  claiming it was done.
- `+` › Node no longer drops a card under the right pane when the narrowed canvas has no free slot
  on its grid: the card goes flush against a visible edge first.
- *First pipeline*, "Declare the verdict field": the tour lights the "+ field" button alone,
  then the schema editor once the field exists.
- A "Session died" banner gives its reason whole, under its line, so the early-death hint is no
  longer cut. The Run's Stats strip wraps instead of cutting the cost by harness.
- An output field's type select is as wide as its widest option: `string` no longer reads `strin`.
- An open Expected content field folds when the click outside it is released, not when it is
  pressed: the "+ field" button under it no longer moves away before the release, so the first
  click adds the field.
- `+` › Node numbers its card's name when a card of the canvas already wears it (`implementer-2`).
- A wire drawn with its first bend closer to the card than one leg no longer runs out to the leg's
  end and back before it turns: the bend moves out to the leg's end.
- Marking done or skipping a node that is already completed on a finished Run leaves the Run
  Completed. It used to reopen the Run, ignore the duplicate, and leave it running with every node
  done.
- A restart or a recovery refused on a finished Run (the node's iteration is already completed)
  leaves the Run as it was. The refusal used to come after the Run was reopened, which left it
  running with no node live and its duration running on.
- `pdo node kill` on a node that is already finished prints `<node> not killed: <the daemon's
  reason>`: the daemon's answer says it killed nothing.
- A Run's duration reads the same in the Runs list and in its Info tab: both drop the part of a
  second, where the list used to round it up.
- The Info tab gives a failed or interrupted Run's reason whole, under its banner's line, instead
  of cutting it with an ellipsis.
- A node's terminal no longer shows tmux's status line, which took its last row when the home
  directory had no `.tmux.conf`.

New Run, Settings and the folder explorer:

- The folder explorer sorts a whole folder before applying its 1000-folder limit and never drops a
  git repository, so a repository in a crowded `/tmp` is always listed.
- New Run's default sandbox label changes as soon as the setting is saved in Settings.
- A staging profile's hidden Delete button waits at the end of its row, so a click sent to it no
  longer selects the row instead.
- The editor tells the assistant which pipeline is open once per change, not on every view switch.
- Closing a dialog no longer leaves the opening button's tooltip on screen; a focus moved to another
  control right after still opens that control's tooltip.
- Scrolled to the bottom of a Settings page, the section column lights the section that fills the
  view, not a short last one under it.

Tours:

- Moving to the next step closes the folder explorer or skills picker the previous step left open,
  so the skills picker folds back to its count.
- *First run*'s first card tells you to click the Runs tab when that tab is what is lit.
- "Name the Run" lights the whole Auto checkbox, label included, so the card no longer covers it.
- Pressing Next right after pasting into a field is no longer lost.
- A step scrolls its target into view when it is cut off at a side of the window or by its panel.
- With the terminal enlarged, the wait step outlines the enlarged terminal instead of drawing
  across it.
- During *First run*, Reopen on an interrupted node stays clickable on the steps about that node.
- *Open the output* on *First run*, with the terminal still enlarged, first lights its Collapse
  terminal button and says the `out` row is under it, instead of lighting a row nobody can reach.
- Copy on a tour card keeps the focus in the field the step before left open, and an open
  Expected content field stays open on a press of the card's buttons: the card no longer moves
  from under the click.
- A control that shows only on hover, such as a section's "Add output" `+`, is visible while a
  tour step lights it.
- *First pipeline* names the worktree buttons as they read (Shared and Isolated), and wires Start
  to the implementer: without that edge, a Run of the pipeline it builds would never start.

Agentic tests:

- `make demo-daemon BIND_ALL=1` is short for `BIND=0.0.0.0`: the demo daemon listens on all
  interfaces, so a sandboxed Run's container reaches it. The demo daemon also stages copilot's
  logged-in user and trusts `/tmp` for claude and copilot.
- The Happy Paths and the driving playbook say how to answer claude's trust dialog (its cursor
  starts on "No, exit"), which harness logins a journey needs, that the undo history does not
  survive a reload, and where Pipeline info and the Node sessions stat are.
- The Happy Paths say that "You pilot" and one `node_taken_over` on the first attach are
  expected, where to seed pipelines (the instance library, not the target repo), what the library
  assistant's 20-second focus heartbeat looks like, and which input a new edge lands on.
### README: the PDO logo, an Enterprise section and media of today's UI

- The README (English and French) opens on the PDO logo, in light and dark, and ends with a short
  "Enterprise: Acogni Driver" section. Its GIFs and posters are recorded again on the vanilla
  binary, default Theme.
- `docs/features.md` says how the in-app update really goes (the status-bar version, "What's new",
  **Update** › **Update now**) and which node can be Interactive or Orchestrator.
- `make readme-media` films today's UI again: a scene's pane widths apply (the recorder stores the
  window width the layout was saved for), the target pipelines are redrawn for the 208 px cards,
  the canvas gestures aim where the canvas draws a node under a card with several outputs, the
  Save dialog, the "You pilot" terminal, the full-window Stats, the run's read-only Config tab and
  the two-row Review toolbar are followed, and the agents filmed write in English. A mocked-history
  run opens from the rail (its `pipeline.yaml` is written in the fixture repo).

### A pipeline whose Start leads nowhere says so, and its Run fails at once

- The *First pipeline* tour now has you connect **Start to implementer** before wiring the loop. The
  pipeline it used to end on had no edge out of Start, and its Runs stayed `running` forever without
  starting a node.
- A pipeline that nothing starts (Start connected to no node, no node without an incoming edge, no
  on-demand node) shows a warning in the banner above the canvas: "Start is connected to no node,
  and no node starts on its own, so a Run of this pipeline would start nothing". A Run launched on
  it fails at once with that reason, instead of staying `running` with nothing live.
- The banner above the canvas is read again after every Save, so a warning that a save brings
  shows up at once, not only after a reload.

### Sandbox, harnesses, worktrees, multi-repo and live sessions: fixes from the vanilla acceptance tour

- A declared wait is lifted by a person's answer only. What the browser's terminal answers by itself
  when the agent queries it (its colours, its version) no longer counts as typed text, so a bare
  Enter no longer lifts the wait, and a node's log no longer gains a `node_typed` nobody typed.
  Attaching to an iteration that already ended records no `node_taken_over`.
- A node waiting for its user (`pdo wait-user`, an unreleased completion) whose session dies turns
  `Interrupted` with "session died", as a running one does, instead of waiting forever.
- Leaving a finished node for the node of the same id in another Run opens its live terminal,
  instead of keeping it folded and marked "ended".
- The terminal of a node not started yet, and the Run pane before any node is live, say "Not
  started yet".
- Every "Inherit" picker (New Run, node inspector, Project, Settings › Agents) shows what it
  would really inherit: the instance's choice, else its default harness, else the Default profile
  as you edited it, instead of always "claude · — · —". In the node inspector, a node's own
  legacy entries count: a `harnesses: { claude: … }` entry or a `pin_harness` names the model and
  effort the node runs.
- A pending tool call of an iteration that ended reads "no result" in the Transcript tab instead
  of "running" forever.
- Settings › Diagnostics and the model pickers follow a harness probed again by a later read (a
  `copilot` whose `--version` was too slow at boot no longer reads "probe failed" until a reload).
- A node with `harnesses: { claude: { model: … } }` and no pin runs on that model again on the
  Default profile's harness, as it did before agent profiles; the profile fills what the entry
  leaves out.
- The delivery commit of a node no longer carries `.pdo/prompts/` (the prompt and the turn-end hook
  PDO writes beside the session) into the Run branch of a repository whose `.gitignore` does not
  cover `.pdo/`.
- `POST /runs` refuses a `target_repos` whose first entry is not the `target_repo` (400 naming both):
  the list is the primary first, then the secondaries; its first secondary used to be dropped
  without a word. `pdo run create --target-repos` says so in its help.
- A node that changed a tracked file of a read-only secondary repository is told it is still its
  turn (`pdo complete` exits 3, `recoverable: true`): it reverts and completes again. It used to
  read "already ruled" (exit 4) while nothing was recorded, and a `script` node ended "session
  died"; a `script` node now fails with the refusal's cause in its reason, without the
  instructions `pdo complete` prints for an agent ("still your turn", "Do NOT run `pdo fail`").
- `pdo run repos --remove <path>` removes the secondary repository it names; `PATCH /runs/<run>/repos`
  takes a repository's path in `remove` as well as its alias. `--remove <alias>` works from any
  directory, and a repository the Run does not have is refused (exit 4) with the Run's secondaries,
  instead of "repositories updated".
- `make demo-daemon … BIND=0.0.0.0` lets a sandboxed Run's containers reach the demo daemon; the docs
  of `pdo daemon --bind` and of the sandbox say a loopback daemon leaves a sandboxed node unable to
  call `pdo complete`.

### Convergence: a node waits for a loop's exit and reads every lap of a collection

- A node fed by a bounded loop's guarded exit (a `review` edge on `verdict = PASS`) and by other
  branches waits for the loop to exit, on its guard or exhausted. It no longer starts when a
  collection or another branch finishes while the loop is still turning, with its preamble saying
  "not available yet" of the loop's output.
- A collection's barrier starts the node downstream only once its other branches are resolved too;
  the branch that resolves last starts it.
- The node downstream of a collection receives the output of every lap, in the order of the items,
  in its I/O, its preamble and `PDO_INPUT_<PORT>`. It used to receive the last lap only.

### Routing: a branch not taken stays dead downstream

- A run whose only path to End goes through a branch that was not taken stays "awaiting you"
  with the reason "unrouted" until you force a route, instead of finishing green with End
  "reached". The same holds for a bounded loop that runs out of laps while its exit goes through
  a branch not taken: the run stays "exhausted".
- A node where branches converge receives only the branches that fired. An input whose branch was
  not taken is no longer listed in the node's I/O; its preamble says "not taken", and a `script`
  gets an empty `PDO_INPUT_<PORT>` (an input of the same name that did fire keeps its path).
- A node you skip yourself (`pdo node skip`, with or without `--output`) still feeds what comes
  after it, as if it had run. The ▶ of a skipped node is unchanged.
- The run state marks a node skipped because its branch was not taken with `pruned: true`.

### Review: comments never lost on their way to the manager

- "Send to manager" no longer loses comments on a repository the manager's agent never trusted.
  A manager the send starts reads the comments at the end of its launch prompt, instead of having
  them typed into its folder-trust prompt (where the Enter chose "No, exit"). Into a manager
  already running, the comments are typed only once its screen can take them.
- While the manager's agent asks whether to trust the folder, the comment's thread says the
  comments are held and how to go on: answer the prompt in the run's Manager tab. They go out once
  it is answered. PDO never answers it for you nor writes the trust into your home.
- A manager that exits before answering is said on the thread ("The manager exited before
  answering", "Manager exited" in the footer) instead of "Awaiting manager reply" for ever, and
  **Send again** hands every unanswered comment to a new manager, as written. The same holds when
  no manager runs any more after a daemon restart.
- New seams: `POST /runs/<id>/review/comments/resend` (`{"ids": [...]}`, the send's right) and
  `pdo review resend <id>...`; the Run event `review_comment_delivery` (`ids`, `state`: `awaiting`,
  `blocked` or `exited`, `reason`), folded onto each comment's `delivery`.

### Authoring: fixes from the vanilla acceptance tour

- Importing a Claude Code workflow lists what it could not map in English, in the import modal and
  on `pdo pipeline library import`, and the placeholder it writes into a node's prompt is English
  too ("⟨TODO: prompt built at run time — write this node's role⟩").
- Deleting an agent profile something still names says "1 reference moves to the next tier", and
  "2 references move" from two on.
- The Undo tooltip names a note or a loop added or deleted ("Undo add note", "Undo delete loop"),
  as it already did for nodes and edges; "edit note" is left for a note whose text changed. The
  Redo tooltip names the change it replays the same way ("Redo delete note").
- A "changed outside" or library-assistant line above the canvas goes away once you save the draft
  it changed as a version: that version holds the change, and "See v2" no longer points at a
  version older than the one you just saved. A line that arrives while the save is under way stays,
  and so do the lines in the other participants' tabs.
- A node whose agent profile was deleted names the profile as you knew it ("Agent profile Reviewer
  fast no longer exists"), in the warning above the canvas, on the node card's tooltip and in the
  inspector, wherever this browser listed the profile before; elsewhere it still shows the id.
- The import window's second tab reads "Claude Code workflow".
- A double-click on a pipeline in the library opens one tab, not two tabs on the same pipeline that
  each kept their own Undo history. A second open that answers late leaves the open tab and its
  edits alone.
- Add › Note places the new note clear of the notes already on the canvas, as it already did for
  nodes, instead of on top of the last one. A new node keeps clear of the notes too.
- `pdo skill export --skill` takes a skill's name as well as its id, as every other `pdo skill`
  command does.
- `pdo settings agent-profile delete --help` says what the daemon does: it deletes a profile even
  while something names it, and each of those falls back to the next tier.

### Platform: fixes from the vanilla acceptance tour

- Triggers: the Input field of a Trigger no longer suggests a `{{guard.stdout}}` template (the
  guard's output replaces the input, it is never interpolated), and the guard example exits
  non-zero when there is nothing to do (`gh issue list --label ready | grep .`). The guard's
  tooltip points at Settings › General for its timeout instead of saying "60 s".
- Run now is greyed on a disabled Trigger, row and panel, with "Disabled: enable it first":
  the daemon refused it with a 409 the toast showed with the raw id.
- Deleting a Trigger from its row asks first, as the bulk delete does: its schedule and fire
  history go. A refused delete or enable/disable says why in a toast instead of doing nothing.
- A Trigger a missing pipeline or repository put to sleep resumes its schedule when Run now
  fires it once they are back; its row and panel say "Not scheduled" and what wakes it.
- The status icon's tooltip names the last outcome in words, a tick's or a manual fire's, and
  the last fire apart ("Last outcome: Skipped, overlap · Last fired Nov 9, 10:25 UTC"), instead
  of pairing a skip with the time of an older fire. "Next fire in now" reads "Next fire now".
- Stats › Triggers counts in "X of Y enabled triggers fired" only the Triggers still enabled: a
  Trigger disabled since it fired no longer makes "2 of 2" while an enabled one never fired.
- The "Last fired" switch of Settings › Appearance shows the element at every panel width.
- A raw cron reads in mono in the Trigger panel (`* * * * *`, not `*****`), and Run info names
  the Trigger that fired the Run instead of its id.
- Test guard shows the stderr of a guard that passes too. A prompt-required pipeline whose
  guard printed nothing is refused with "the guard printed nothing and there is no input
  template", not "add a guard".
- The pipeline menu of New Run names its hidden section "Test pipelines · not validated", as
  its toggle says.
- `pdo trigger list` says `disabled` for a disabled Trigger ("paused" is the global switch,
  which standard error now mentions); `pdo trigger disable|enable` are aliases of
  `pause|resume`; `pdo trigger fire` exits 1 on an error outcome. `pdo audit` prints what a
  short change changed to (`{"paused":true}`).
- Settings: a search finds the switches of Settings › Appearance ("iteration", "cost"…), not
  only their section title, and names their block ("Runs list · Cost", "Run canvas · Cost"). It
  finds a tour of Settings › Tutorials by its name ("Full tour", "Overview"), shows its row and
  counts the tours it shows. A section named like its category (Appearance, Projects) is named
  once under a search, not "Appearance › Appearance". A page left open follows a change made
  elsewhere (`pdo settings set`, another browser, the harness warm-up) on the fields it is not
  editing, and the status bar's session gauge follows a session cap set from the CLI.
- Settings › Notifications drops its sentences of explanation; the rows' tooltips carry them.
- The default model row reads "Default model · claude": its models are claude's.
- The skill bank says "built in" for a seeded skill and counts the tiers that select a skill
  (it always said 0). Provisioning patterns are not spell-checked; a Project's provisioning
  preview reads its default primary repository. The Edit project dialog has no invisible tab
  stop, and its effort radios are not announced "Effort Effort".
- `pdo settings appearance` says `default` for a choice left at its default.
- `pdo update check` no longer says "can update now" on an install that is up to date, and
  says why there is no latest version when there is none. `pdo update log <id>` names the attempt
  it has no log for.
- Settings › Version & update says "up to date" for a build ahead of the latest release, keeps
  What's new (the changelog of this build) while the check is off or has not answered, and names
  the source before the first check.
- Tours: the conditions read `verdict = pass`, as the canvas draws them; *First pipeline* says
  "Pick Shared, under Worktree" (the button's name) and calls the unsaved work a draft, not
  something "only in this browser tab"; its Save step lights the Save dialog once it opens.
  *First run* says "Open the Runs tab, then click New Run" when it lights the tab, "Untick
  Auto" as the box reads, and tells you to say to an agent waiting for the release that it can
  finish. Settings › Tutorials ticks the full tour once its three tours are done.
- An edge into End reads "fired" once its End port fired, instead of "not fired" always.
- A `script` node keeps its terminal once it ends: its shell exits as soon as `pdo complete` or
  `pdo fail` answers, and the pane was often gone before it was frozen, so the Overview tour's
  "frozen on the lines the script printed" showed "Session no longer available". The frozen
  pane opens on those lines, at its top: the empty rows under them no longer push them into the
  scrollback of a folded terminal, which showed black.
- The training repository of the tours is reused only when it belongs to you: one another user
  left under `/tmp` is refused by name.
- The node inspector no longer says "NodeRun" in its tooltips.
- Settings › Telemetry › "Include the Actor" warns about the law where you work, with France as
  the example, instead of French law alone.
- The CLI help speaks English throughout (Project, hosted session, skill bank, Appearance),
  describes PDO for every harness, not Claude Code alone, and cites no ADR or issue number.

### Updates come from the public repository

- Settings › Version & update checks the latest release of `Loulen/prompt-driven-orchestrator`,
  and the tooltip of "GitHub Releases" next to the check date shows that repository's releases page. The
  Homebrew command is `brew update && brew upgrade Loulen/tap/pdo` (the `pdo` formula, no longer
  `pdo-v2`), and the script command re-runs that repository's installer.

### Review and observation: fixes from the vanilla acceptance tour

- Review: a node that runs in the Run's worktree (not isolated) and commits its own work now has a
  before → after pair that holds those commits. Before, its delivery started where the node stopped,
  so the pair read "No changes". `NodeStarted` of such a node carries `run_head_sha`, the Run
  worktree's HEAD when it started; a node started before this version keeps the old pair.
- Stats › Cost and Run info: a Run that started no Pipeline Manager and no merge resolver no longer
  counts an "Infrastructure" execution of unknown cost. Before, every Run read "without computable
  cost", the Cost headline median stayed "—", and a script-only Run counted a `claude` execution.
- `pdo stats` reads 30 days when `--period` is not given, the period Stats opens on (it read 7).
- `pdo review diff --from/--to` with a revision git does not know answers `unknown ref: <ref>` and
  lists the Run ref spellings, instead of "run branch not found"; `--help` lists them too.
- `pdo complete` refused for a frontmatter mismatch says the agent has one retry left (it said the
  retry was spent). A Run parked by a node's `pdo fail` names the node ("node make failed (awaiting
  your confirmation)") instead of saying "agent pdo fail", which read wrong for a script node.
- Stats › Performance: the wait coverage reads "1 execution of 4" and capitalises its second
  sentence.
### The interface takes the Marque of its binary: PDO, or Acogni Driver

- The vanilla binary now calls itself **PDO** everywhere it names the product: the browser tab
  (title and favicon, written into the page by the daemon so no other name flashes on load), the
  mark at the left of the top bar, the welcome modal ("Welcome to PDO", the PDO lockup), the tours,
  the import of a pipeline ("PDO pipeline"), the notifications, and Settings › Version & update,
  whose Installed row reads `PDO 2.76.0` after the mark. A distribution that declares Acogni
  Driver shows "Acogni Driver" and its logo instead, and `Acogni Driver 1.4.0 (core PDO 2.76.0)`.
- New PDO logo: three steps of a Run (done, running in ruby, to come) joined by two edges. Acogni
  Driver's mark is the A of Acogni, its hollow in ruby. Both keep their ruby under the Classic
  Theme, in dark and light.
- The gear of Acogni is the Settings icon now, in the top bar and in the Settings header; it no
  longer stands for the product, so the top bar never shows two gears. It signs "by Acogni" under
  the PDO lockup of the welcome modal and after the title of Settings › Version & update.
- The Acogni wordmark of the Acogni Driver lockup is no longer clipped under its "g".
- New seam for distributions: `Config::with_brand(pdo::Brand::AcogniDriver)`, next to
  `with_release_channel`; without it a binary is PDO. Neither an environment variable, a setting
  nor an extension changes it. The daemon serves the logos of its Marque under `/shared/brand/`
  (`mark.svg`, `lockup.svg`, `favicon.svg`) for the pages an extension serves outside the
  interface; `/shared/favicon.svg` now answers the Marque's favicon.
### Runs: a pause keeps the work in flight, a reopen relaunches stopped nodes

- A node that finishes while its Run is paused now completes. Before, its completion was refused
  ("resume the run first"): a `script` node, which completes once as its bash exits, lost its work,
  and after Resume it read "session died" and had to run again. What the finished node would launch
  still waits for Resume.
- Reopening a Run (the Play button, `pdo run reopen`) runs again the nodes that were stopped, as it
  already did for interrupted ones. A cancelled Run (`pdo run cancel`) used to park "run_stalled …
  blocked behind" its stopped nodes as soon as it was reopened. A stopped lap of a collection
  fan-out stays stopped, with the laps already done, until its node is retried.
- A `script` lap of a collection fan-out gets its item in `$PDO_ITEM` and the number of laps in
  `$PDO_ITEM_TOTAL`, as an agent lap reads them in its preamble.

## 2.75.0

### Tours: Previous replays the step before, and the arrow keys drive the card

- From step 2 on, a tour card shows "‹ Previous" on the left of its footer, before Skip. It
  replays the step before as an ordinary step: shown again and waiting for Next when what it asked
  for is already done, or live on its target when the gesture has to be made again. When that
  step's screen is gone (a dialog, a menu or a viewer closed since), Previous is greyed out and its
  tooltip says "This step's screen is gone: it can't be replayed"; the tour reopens and undoes
  nothing. There is no Previous on a tour's first step, on its intro, stop and end cards, nor from
  one leg of the full tour back into the one before.
- ← presses Previous and → presses Next, each only when the card shows it live, and only while no
  field, terminal, canvas, list, menu or viewer has the focus or is open. Next's tooltip reads
  "Next (→)".
- *First pipeline*: a condition step replayed while another edge is selected lights its own edge and
  says when its condition is already set; "Create it" says "Already created" however the
  pipeline was created, and Save and Validate replayed say they are done; the last step notices the
  pipeline is deleted even when its tab closed with it. *First run*: Launch replayed after the
  launch says what the click did.
### Cost cap of a loop changed while the run goes on

- "raise cap", on a loop region that reached its cost cap or in Run info's "Budget reached"
  banner, opens Edit › Edit for this run with the region inspector on `max_cost_usd`, focused. The
  inspector takes an amber outline and an "Editing for this run" pill; its header reads the cap the
  run applies. A cap given as a `$variable` shows the amount the run resolved (`$ 5`); the YAML
  keeps the variable until you type another cap.
- A run open in "Edit for this run" follows a cap changed outside it (the CLI, an extension, another
  browser): an untouched cap takes the new value, and Save only sends a cap you changed, so it
  never puts the old one back. A cap you already typed keeps your draft.
- While editing a run, the cap field says "Applies live. Saving resumes the Run at the next lap."
  A cap under what the loop already spent is allowed, with an amber note: the loop stops at its
  next re-entry and the lap in progress always finishes. ✕ removes the cap. On a run waiting
  "budget reached", a note says how to go on, with "end region" at the bottom.
- Save applies each changed cap to the run: raised over the spend, the next lap starts at once.
- New run command `set_region_max_cost` (`max_cost_usd`: dollars, or `null` to remove the cap),
  sister of `set_region_max_iter`: the change is kept by the run (`region_max_cost_overrides` on a
  run read, kept across a reopen) and beats the pipeline's `max_cost_usd`, a `$variable`
  included. Refused with a 400, nothing recorded, on a collection, an unknown region or a value
  at or below 0. Extensions see it as the Run Operation `set_region_max_cost`, granted like
  `set_region_max_iter`; the Pipeline Manager's guide documents both.
- `pdo run region <run> <region> --max-cost <usd|none>` sets or removes the cost cap from a shell.
- The "budget reached" reason now names `set_region_max_cost` as the way to raise the cap.
- The "budget reached" and "exhausted · unrouted" blocks of a loop region stay clickable when an
  exit edge's condition label sits on them. An edge whose `when` is a bare string shows that
  string, no longer "0 and 1 and 2 …", and renaming a port no longer rewrites it.

### Waiting alerts: a notification and a sound when a node starts waiting for you

- Settings has a new Notifications category (after Appearance) with a "Waiting alerts" section,
  kept by this browser and saved at once, outside the Save of the instance settings. "Browser
  notification" and "Sound" are two switches, off by default, each with a Test button. Turning the
  notification on asks the browser for its permission; the line under the switch says where it
  stands, and on http through a local network address it says notifications need https or
  localhost, while the sound still works.
- "Alert me for" chooses which Runs alert this browser: "Runs I launched" (the default, with the
  Runs they launched), "Projects" (the Runs launched in the Projects you check) or "All I can see".
  It only narrows what your rights already show.
- When a node of such a Run starts waiting for you (a question, a completion to approve, a Run
  paused on an incident) and no tab of the app is in view, one tab shows a notification
  paused on an incident) and no tab of the interface is in view, one tab shows a notification
  (the node's name, then "is waiting for you" or "is done, waiting for your go"; "Run paused on an
  incident") and plays a chime of its reason, at most one chime every 10 s. Clicking the
  notification brings the tab back on the Run with the node selected. A wait already there when
  the page loads, or caught up after a reconnection, alerts nothing; neither does a parent node
  waiting on its child runs.
- `GET /runs` gives each child Run its `root_run_id`, the Run at the top of its chain of parents.
- While an alert switch is on, a hidden tab of the app reopens its event stream after a drop (a daemon restart,
- While an alert switch is on, a hidden tab of the interface reopens its event stream after a drop (a daemon restart,
- While an alert switch is on, a hidden interface tab reopens its event stream after a drop (a daemon restart,
  a network change) instead of waiting to be shown; `openProbedSocket` takes a `whileHidden` option.
### Tree cost: what an orchestration really cost

- A Run that launched child runs shows its tree cost in Run info: the "Est. cost" cell reads the
  Run's own cost plus every descendant's (archived ones included), followed by "⑂ N", the number
  of descendants. Its tooltip breaks it into "Parent run" and "Child runs (N)", and into each
  depth when the tree is deeper than one level. A descendant whose cost cannot be computed turns
  the total into "—" and says how many runs are missing, the known parts kept; a lower-bound
  descendant makes the tree a lower bound (†). A Run without child runs shows its cost as before.
- The Orchestration tab shows each child's tree cost, with a "⑂ N" chip on a child that has
  child runs of its own; Σ sums the children's tree costs, and a "Tree cost" line under it gives
  the Run's total, parent run plus child runs.
- `GET /runs/{id}` carries an additive `tree_cost` (total, parent, children, descendants,
  by depth) for a Run that has descendants, and each entry of `GET /runs/{id}/children` its own.
  For extensions, `RunCost` gains `tree` (`RunTreeCost`: total, parent, children, descendants,
  by depth), read by `Host::run_cost`.
### Stats › Cost: roll up child runs under their root's pipeline

- The Cost band has a new "roll up child runs" chip, after a divider, off each time Stats opens;
  its (i) says the rule. Ticked, every child run counts under the pipeline, the project and the
  period of its root run: a pipeline's cost then includes everything it orchestrated, and a child
  pipeline keeps only the runs nobody orchestrated. A child started after the period comes in
  with its root, and "completed runs only" judges the root. The cohort line turns amber and says
  the totals per pipeline and project differ from the default view.
- A root pipeline that orchestrated child runs shows "⑂ N" in the ranking. Opened, it splits into
  "Parent run" (this run's own nodes) and "Child runs" (N runs · K levels), which unfold in place
  by depth, then child pipeline, then nodes; each level also opens in the breadcrumb.
- "By model" does not take the setting: the chip and its divider leave the band, and come back as
  they were on "By pipeline" and "By project".
- `GET /stats/cost` takes `roll_up_children=true`; each root pipeline row then carries an additive
  `roll_up` (`parent`, `children`, `levels`, `depths` with their pipelines). Without the parameter
  the response is unchanged.
### Any node that creates a child run waits for it

- A node that creates a child run (`pdo run create`) waits for it, with or without the
  Orchestrator toggle, agent or script: `pdo complete`, the end-of-turn auto-completion and the end
  of a script are refused (`children_pending`) while a child is still live, and the node completes
  by itself once every child has ended without failing. A failed child parks it awaiting you.
- The refusal tells the agent to wait with `pdo run wait --all`; it no longer says
  "orchestrator", and `pdo complete` never claims the held node failed. A script whose
  `pdo complete` is refused this way is no longer failed by its own tail.
- On the canvas, the card of any node with child runs shows "N runs" and the counters; its panel
  adds the Orchestration tab next to I/O and Transcript as soon as the first child appears, live,
  leaving I/O open. With the toggle, the tab shows from the start, on "No child run yet".
- The "Waiting on child runs" banner gets an "Open Orchestration" button; once a child failed, it
  turns into "N child run(s) failed" with "Open", toward that child (the Orchestration tab no
  longer repeats it).
- The Orchestrator toggle's tooltip says what it still does: it adds the `pdo-orchestrate` skill
  and shows the Orchestration tab from the start. The Stats keep reading the Orchestrator node kind
  on the toggle.
- A node held by its child runs is no longer marked interrupted when the daemon restarts without
  its session: it keeps waiting on its children and completes once they end.
### Finishing touches: Start card, Settings guard, round selection, colour-blind palette

- The Start card of a Run's canvas no longer shows the input images; their thumbnails and the
  lightbox stay in the Start inspector.
- Update and What's new in Settings › Version & update leave Settings through its draft guard:
  with a modified form, "Close settings?" asks first (Keep editing leaves Settings open). Once
  Settings is closed, the update confirmation or the changelog shows alone, and closing it goes
  back to the app, not to Settings.
- The select control of the Runs, Triggers and Pipelines lists is round: hovering a row shows a
  ring in the colour of its status, a ticked row a full accent round with its check. The
  "select all" of a group header is round too.
- "Colour-blind friendly status colours" in Settings › Appearance › Theme, off by default, part
  of your Apparence: saved to your account, found on every device you sign in from and applied
  before the first paint. It swaps the awaiting, done, failed and blocked colours for yellow,
  teal, rose and beige in Acogni and Classic, light and dark; status shapes do not change.
- Seams: the Apparence document takes an optional `colour_blind_status` (`PUT
  /actors/me/appearance`, `pdo settings appearance`); `/shared/theme.js` stamps
  `data-status-palette="colour-blind"` on `<html>`, and `/shared/tokens.css` swaps the
  `--color-st-*` tokens under it, so an extension page follows without a change.
### Loop cost and cost cap of a bounded loop

- The corner of every loop region shows its loop cost after the counter, in the run cost's format
  (`3/5 · ~$1.20`, `2/4 items · ~$0.84`, `~` an estimate, `†` a lower bound, `—` unknown), counted
  since the loop was entered; its tooltip gives each member's share. A one-member loop shows it on
  its card's badge.
- A bounded loop takes a cost cap, `max_cost_usd` (a dollar amount or a `$variable` resolved at
  launch), set in the region inspector: `$` prefix, "no cap" when empty, ✕ to remove it. A value
  at or below 0, a value that is not a number, and a cap on a collection are refused with a
  reason; a `$variable` that does not resolve to a positive amount refuses the launch.
- The corner reads `~$1.20 / $5` on a run (`max 5 · ≤ $5` on a pipeline), and its cost turns
  amber from 80 % of the cap. Once the loop's cost reaches the cap, the lap in progress finishes
  and the next one does not start: the run waits "budget reached" (code `region_budget_exhausted`,
  the region in `awaiting_region_id`), never failed, and the loop's exhaustion exit is not
  followed. `max_iter` wins when both bounds fall on the same lap. The region turns amber with a
  wallet and a "budget reached" block under its cards, with "raise cap" and "end region". Run info
  explains the stop (spend, cap, lap); the region it names, and its "raise cap", open the region
  inspector in place of the panel. A member running on a harness with no cost source is flagged in
  the inspector ("Cap may be overshot").
- An open live run is read again every 30 s, so its node costs and loop costs climb while an agent
  works, not only when a node starts or ends.
- The region inspector shows a "Loop cost" section on a run: the spend against the cap, its share,
  and each member's cost.
- "exhausted · unrouted" no longer shows during a loop's last lap nor after it left by its exit:
  only while the run waits on that region.
- New fields for extensions and the API: `max_cost_usd` on a loop region, `loop_costs` (with
  `cap_usd`) and `awaiting_region_id` on a run, `can_cost` on each harness of `GET /settings`.
### Tours playable by several people on one instance, and the Status icon in the Overview tour

- Each browser draws a tour identity (four characters, `[0-9a-z]`) once and keeps it. The Runs,
  pipelines and Triggers the tours prepare or have you paste carry it as a suffix:
  `tour-overview-k3x9`, `tutorial-example-trigger-k3x9`, `my-first-run-k3x9`,
  `tutorial-implement-test-k3x9`. A tour only points at, advances on and tidies up what carries its
  identity: someone else's Launch or deletion no longer moves your tour on, and Overview never
  reuses another person's Run. The example Trigger left without a suffix is removed; the Overview Run
  left without one stays.
- "Find your Run" names your row ("Your Run, `my-first-run-k3x9`, is lit in the list on the
  left…") instead of calling it the top row, and the First run recap names the Run this browser
  launched. The step cards set the names a tour prepared in bold monospace.
- The Overview step about status is now "The status icon": it explains the shapes (a check, a
  turning circle, a question mark, a cross) and draws the four Status icons instead of coloured dots.
  It moves on when you hover the status icon of your Run, as its footer says, or with Skip.

## 2.74.0

### Approve ▾ beyond the node panel: enlarged terminal, command field, tour

- The enlarged terminal carries the same Approve ▾ as the panel, in the normal size, in place of
  its two compact icons. It shows whenever the node would complete (running too, not only
  awaiting you), waits in a lighter ruby while an output is missing, and its "Auto-approve when
  ready" entry stays checked when you collapse back to the panel. A refusal opens under the bar.
- The terminal bar says who drives the session with a ruby chip instead of capital letters: the
  pilot reads "You pilot" and how many browsers watch ("2 watching"); a spectator reads
  "Watching" and takes control from "Take control" in the chip, which replaces the lone hand icon.
- The command field offers "Approve" (formerly "Mark complete") and "Auto-approve when ready" on
  the selected node, on the same conditions as the button: Approve greyed with the missing
  outputs, the entry checked once armed, a refusal of your rights greyed with its sentence.
- The First run tour points at Approve ▾ and its "Auto-approve when ready" entry. The completion
  verdicts speak the same words ("Approving…", "Arming auto-approve…", "Auto-approve refused").

### One Approve ▾ in the node panel, waiting for the missing outputs

- The node panel has one completion gesture, Approve ▾, at the right of the I/O / Transcript tabs,
  away from Stop. Approve completes the node now; its menu holds "Auto-approve when ready" (the
  former "Mark ready for completion"), offered on an interactive iteration whose session is live.
  The header keeps Review, Retry, Start, Restart and Stop: the "Mark ready for completion" and
  "Mark complete" icons and the "Mark ready" button are gone.
- Approve says what is missing before the click: while a declared output is not written, it is
  inert, in a lighter ruby, and its tooltip lists the missing outputs. It turns clickable within
  seconds once the agent writes them. A refusal of your rights still greys it, with its sentence.
  Each output card the guard still waits for reads "missing" next to its type, at rest (it
  replaces the "not produced yet" shown on hover).
- When the user has not released an interactive node, the refused `pdo complete` tells the agent
  to ask for "Auto-approve when ready" in the Approve menu, or Approve; the seeded
  `pdo-interactive` skill (version 3) says the same.
- Once "Auto-approve when ready" is armed, its entry is checked and a blue dot sits on the chevron.
  No banner says "Completion released" or "Approved" any more; a refusal is still shown.
- "Done, awaiting approval" loses its buttons: its "Show Approve" brings Approve ▾ to the screen
  with an amber ring. The tabs scroll in a narrow panel; Approve ▾ stays pinned and keeps its
  label.
- New seams: `missing` on each output of a node's I/O read (`GET /runs/:id/nodes/:node/io`, the
  `PortIO` type), by the completion guard's own rule (an inherited file counts as present); the
  kit's `SplitButton`.

## 2.73.0

### A refused gesture is greyed, with a sentence that says why

- A gesture you may not make stays on screen, greyed, instead of disappearing: Stop, Retry, Mark
  complete and the other gestures of a Run and its nodes, a row of the Runs list and its menu, the
  bulk bar, the canvas, the command field, the extensions' actions, New Run, Projects, Settings,
  Agent profiles, staging profiles, the Skills bank, Triggers, Review comments, Stats absorptions
  and the Pipelines list. Its tooltip says what you cannot do and whom to ask; in a menu, one line
  at the menu's foot says it, with a lock. Nothing is greyed without an extension that restricts.
- A refusal from the daemon reads as that sentence, never as the extension's technical reason. Without a
  sentence from the extension, it reads "You don't have the rights to do this.". `pdo` prints the
  sentence followed by the technical cause in parentheses.
- New seams (extension API 0.23): `Authorization::deny(reason).saying(sentence)`,
  `Denied::new(reason).saying(sentence)`, `Denied::sentence()`, `Denied::for_an_agent()`,
  `Denied::from_body()` and `GENERIC_REFUSAL`; `POST /authorize` and the `403` `operation_refused`
  body carry `sentence` beside `reason`. In `@pdo/extension-ui`, `disabledReason` on `Button`,
  `IconButton`, a `Menu` entry (the menu shows it at its foot) and a `Segmented` item; a `Segmented`
  item's `title` and `description` show in the kit's `Tooltip`. An action guarded by an Operation
  is greyed when refused, no longer left out.
- **Breaking for extensions** (`pdo-extension-api` 0.23, Rust API): `Authorization::Deny` and
  `Denied` gain the field `sentence`. Match
  `Authorization::Deny { reason, .. }`, build `Denied::new(reason)` and `Authorization::deny(reason)`.

### A session's variables out of the process list

- The variables of a session (a Node's, those an extension adds through `node_env` or
  `session_env`, the core's) no longer sit in the argv of any process, where any local user read
  them with `ps` while the session lived. The session's script reaches `bash` through a `0600`
  file in the user's private folder, deleted before the harness starts; `tmux` only sees its path.
  In a sandbox, the `docker exec` forwards the variables by name (`-e NAME`), their values
  exported on the host just before. Every launch is covered: a Node, its Retry and its resume, a
  hosted session, the Pipeline Manager, the library assistant.

### A Presence falls within seconds, behind a proxy too

- A person who leaves a Run, closes a tab or loses the network no longer stays on the Run's row:
  behind a proxy or a tunnel, a connection the browser lost could stay open on the daemon's side
  and keep the person on the previous Run until a reload. Each tab now names itself on `/ws`
  (`/ws?tab=<id>`): its new connection replaces the old one, whose Presence falls at once. The
  daemon pings every connection of `/ws` and drops one that answered nothing for 10 s.
- Extension API: the life of a `/ws` connection (`tab`, the close code `4000` of a replaced
  connection, Ping and the 10 s delay), see the reference's Presences.

### Who made each gesture on a Run

- The events of a gesture on a Run name the Actor who made it, as `payload.actor` (the shape
  `node_resumed` already used): a command of the operator or the Pipeline Manager (mark done, force
  route, skip…), a retry, a stop, a skip, a completion, a fail, a release, starting or stopping the
  Pipeline Manager, and the events of that Run these cause while they are handled (the stop and
  the respawn of a retry, a downstream node a mark done starts). What the scheduler does on its own
  names nobody. Events written before keep reading as they are.
- Two new events on a node's terminal: `node_taken_over` when an Actor takes the hand (attaches
  first, takes control from the pilot, or an extension answers on its behalf; nothing more when the
  same Actor attaches again), and
  `node_typed` for a turn of speech, the first input after a take-over or a wait, never one per
  keystroke. Answering a wait stays the one `node_resumed` line.
- `pdo run events <run>` adds a last column, who made the event: its display name (`POST
  /actors/display`), else its id; empty when no Actor did. `--json` gives `payload.actor`.

### A page mounted from a node is judged in the Projet of its Run

- New seam (extension API, a minor): when a node session mounts a page (`pdo page mount`,
  `POST /pages`), its `page_mount` Operation is in the Projet of the session's Run; the unmount of a
  page a Run mounted is in the Projet of that Run, whoever asks. An extension that grants writing in
  that Projet now lets an agent publish a page without any instance-wide grant. A mount outside any
  Run still names no Projet. `POST /authorize` places a `page_mount` question the same way.

### A link toward a Node, and an answer typed on someone's behalf

- A deep link toward a Node opens the Run with that Node selected and its detail shown, its
  terminal included, Pipeline info giving way: `#/runs/<run>/nodes/<node>`, and
  `#/runs/<run>/nodes/<node>/iter/<n>` for one of its iterations. A Node the Run does not hold
  opens the Run alone. A page's reading guide (`pdo page mount --guide`) accepts the iteration form.
- New seam (extension API 0.23, a minor): `Host::write_to_node(actor, NodeWrite)` types a text into
  the session of a Node that waits for a person and presses Enter, on behalf of the Actor, who must
  be allowed to take control of that session (`session` × `take_control`). The Node resumes, its
  resumption names the Actor, and the Actor is announced as taking control (`session_taken_over`).
  A Node that no longer waits refuses with the stable reason `not_waiting` ("the node no longer
  waits"), and nothing is written. `node_link` and `run_link` write the deep links;
  `@pdo/extension-ui` writes them too (`nodeLink`, `runLink`).

## 2.72.0

### Settings, Stats and extension pages open under the top bar

- Settings, Stats and the pages of the top bar's extension entries now open under the top bar
  instead of covering it: the command field, the icons and the account stay on screen and usable.
  The icon of the open surface is selected (`aria-pressed`, a 2 px stroke under it); a second click
  on it closes the surface, as do its ✕ and Escape, and another icon switches to its surface. A deep
  link toward a page opens it the same way. Settings with unsaved changes still asks before closing,
  also when another icon replaces it: "Keep editing" keeps Settings on screen.
- Extension pages: the core's command field stays above every page, so a page no longer needs a
  search field of its own in its header.

### New Run, opened prefilled by an extension

- An extension's interface can open the New Run window prefilled: Projet, repositories, name and
  prompt show in the form and stay editable, and only the calling extension's `run/new` section
  receives its own data, to start from (items already checked, say). The Pipeline stays your
  choice. A Projet the form does not offer you is ignored, and the default one applies.
- New seam (extension API 0.22, a minor): `openNewRun(prefill?)` in `@pdo/extension-ui` and
  `CommandHost.openNewRun(prefill?)`, with the type `NewRunPrefill`; `RunNewContext.prefill` hands
  the data to the caller's `run/new` sections, which provide it to the creation as before. Without
  a prefill, the form opens as the core's New Run button opens it.

### Command line

- **`pdo project`** makes every gesture of Settings › Projects: `list` (and `--deleted`), `show`,
  `create` with its member repositories, `update` (name, harness or agentic profile, auto-fail,
  primary repository), `member add|remove`, `skill list|add|remove|set`, `provisioning` (show, or
  replace with `--file`) and `delete`.
- **`pdo trigger`** makes every gesture of the Triggers surface: `list`, `show`, `create`,
  `update`, `fire` (Run now), `pause` and `resume` of one Trigger or of all (`--all`), `fires`,
  `test-guard` (a guard's dry run), `health` and `delete`.
- **`pdo session`** reads the status bar's gauges (`status`) and makes the gestures of a hosted
  session's detail: `show`, `events`, `terminate`, `relaunch`, `configure`. **`pdo audit`**
  reads the journal of the mutations made outside a Run, **`pdo whoami`** the Actor the daemon
  names you.
- A Projet and a Trigger only gain skills of the bank: the daemon refuses another one (400, so
  `pdo project skill add|set` and `pdo trigger create|update --skill` exit 1), as the selectors
  only offer the bank's skills. A skill already selected and since deleted from the bank stays.
- These commands print text by default and the daemon's answer with `--json`. They exit 0 on
  success, 1 when the daemon is unreachable or refuses the call (with its reason), 2 for an
  unreadable command line, 4 when the daemon knows no such Run, node, pipeline, Projet,
  Trigger, session, review comment, profile, skill, folder or update attempt.
- **`pdo run`** makes the gestures of the Runs list and the run view: `show`, `cancel`, `pause`,
  `resume`, `retry` (Retry all), `reopen`, `archive`, `forget`, `rename`, `repos`, `inject`,
  `force-route`, `region`, `manager start|stop`, and reads a Run's `events`, `costs`, `artifact`,
  `file`, `refs`, `source-drift`, `search` and the sweep's `stale-health`. **`pdo run pipeline`**
  shows, exports, saves a Run's own pipeline and copies it over the shared one
  (`overwrite-default`, `--preview`). `run create`, `wait`, `list` and `status` are unchanged.
- **Cancel a Run.** `pdo run cancel` gives up on a live Run: nothing more is launched, every node
  holding a session is stopped, and the Run ends `halted` with the reason `cancelled`, ready to
  be retried or reopened. The daemon's new `cancel_run` command (an Operation `run` ×
  `cancel_run`) does it; the UI does not offer it yet.
- **`pdo node`** makes the gestures of a node: `retry` (and `--preview`), `skip` (with its
  outputs), `restart`, `start`, `stop`, `kill`, `recover`, `done`, `release`, `extend`, `attach`
  files, and reads its `prompt`, `io`, `diff` and `transcript`. Without `--iter`, a gesture
  targets the node's latest iteration, the one the node panel shows.
- **A node the Run does not know is refused.** Every gesture on a node (retry, skip, restart,
  start, kill, recover, done, release, extend, and the Pipeline Manager's node commands) answers
  `404 node_not_found` when neither the Run's pipeline nor its state names the node, before
  anything is written: a mistyped id no longer reopens a finished Run or leaves a ghost node in
  it. **Breaking**: retry, restart and `extend_cycle` answered `400` for an unknown node; `pdo
  node` exits 4.
- **`pdo pipeline`** makes the gestures of the pipelines and the library: `list`, `show`,
  `export`, `import` (a round trip, skills sidecar included), `versions`, `version`, `restore`,
  and the editor's other gestures. `restore` is the daemon's new
  `POST /pipelines/{id}/versions/{n}/restore`: the version saved as the next one, under the
  pipeline's current name, as Restore then Save in the editor. A version the pipeline does not
  have answers `404 pipeline has no version N`.
- **`pdo settings`** reads and changes the instance settings as Settings does: `get [<key>…]`
  (key, effective value, source on every line; the instance's skills and agentic profile as
  stored, source `stored`) and
  `set <key>=<value>…`, validated by the daemon as for the UI (a refused change writes nothing,
  exit 1; an accepted one prints the settings changed); the agentic profiles (`agent-profile`), the staging
  profiles (`sandbox-profile`), the instance's provisioning rules and their preview
  (`provisioning`), your Apparence (`appearance`), the telemetry export (`telemetry`, `--test`),
  a harness's catalogue (`refresh-harness`) and the price table (`sync-prices`).
- **`pdo stats`** reads the tabs of Stats with the figures they show (`runs`, `sessions`,
  `triggers`, `cost`, `performance`), over the surface's periods (`--period 7d|30d|90d|all`, or
  `--from`/`--to`) and filters (`--completed-only`, `--every-run`, `--uncombined`), and manages
  the absorptions (`absorptions`, `combine`, `uncombine`). Performance prints the Pipeline rows
  and the Infrastructure row, and reads the duration the tab's toggle picks (`--duration
  total|active|waiting`, `active` by default as the tab opens). A Performance period with no
  successful execution says so, as the tab does.
- **`pdo skill`** manages the Banque de skills as Settings › Skills: `list`, `show`, `add` from a
  `SKILL.md`, `update` (rename, move, new content), `remove`, `referents`, the reference files
  (`file add|show|write|remove`), the folders (`folder list|add|update|remove`, and `rescan` /
  `sync` with their Source), `scan` and `import` from a Source, `cancel-scan`, `sources`,
  `export` to a zip and `upload` one. A skill an extension or the core provides stays locked:
  changing or removing it is refused, exit 1. A skill is named by its id or by its name.
- **`pdo update`** reads the version section (`status`, `changelog`), checks now (`check`),
  updates (`apply`) and reads an attempt's journal (`log`).
- **`pdo review`** gains the Review page's gestures: `diff` (the patch, `--stat`, `--json`, all
  three read from the diff the page shows, work not committed yet included; this patch is for
  reading, `--git` prints git's own patch of the committed work for `git apply`),
  `comment <path> <line> --text …` (written and sent to the Pipeline Manager, as the page sends
  it; a line the page does not let one comment, past the file or in a file outside the diff, is
  refused, exit 1, nothing sent), `resolve` and `reopen`. `list` and `reply` are unchanged; the
  new gestures exit 4 for a Run or a comment the daemon does not know.
- The instance's skills selection only gains skills of the bank: `PUT /settings` refuses another
  one (400, `not a skill of the bank: <id>`), as for a Projet or a Trigger. A skill already
  selected and since deleted from the bank stays; emptying the selection is never refused.
- Every route of the daemon has its command or an exclusion written with its reason: a
  structural test fails on a route added without either. No route is a provisional exclusion any
  more; the shared draft of the pipeline editor, a WebSocket, is excluded for good.

## 2.71.0

### Settings › Appearance

- Settings has an **Appearance** category, right after General, in three sections. **Theme** holds
  the Theme and Dark mode, which now follow your account, and the UI scale, which stays with this
  device. **Appearance** holds one block per surface, its switches on the left and a preview
  beside them. Its first block, Run canvas, starts with Compact nodes; Reset to defaults in the
  section's title bar shows how many choices differ, and is greyed when none does. **Interface**
  keeps the behaviour settings (Single-tab mode, Child runs, Wiring grid, Wiring grid size). General
  no longer shows any of them.
- Each row shows its scope: "Your account" (new) or "This device". Every choice is saved at once,
  never by the instance form's Save.
- Theme, Dark mode and Compact nodes are kept by the daemon for each Actor: you find them on every
  device you sign in from. The first load of an Actor with nothing saved yet adopts the values this
  browser held. Other tabs follow a change at once; other devices take it at their next load or
  reconnection. Without an identity extension, the local operator has the one Appearance of the
  instance.
- The command field has a "Customize appearance" entry that opens Settings › Appearance; its
  Compact nodes switch writes the Actor's Appearance.
- New seams: `GET` and `PUT /actors/me/appearance`, the caller's Appearance (a versioned document,
  at most 32 KiB; a malformed one is refused with a `400`, a larger one with a `413`), and the
  exported types `AppearanceDocument` and `ActorAppearance`. The browser keeps its copy under the
  same storage keys: `/shared/theme.js`, and the pages extensions serve outside the interface, are
  unchanged.
- The **Runs list** block comes first in Appearance, with "Always shown: Status, name". Its switches
  show or hide, on every row of the Runs list, the Trigger, the child runs, the node progress (first
  line), the pipeline, the parent link, the duration and the cost (second line), and each mark or
  people contribution of an extension, named "Extension · label". The defaults are lighter: child
  runs, node progress, the parent link and the cost are hidden; extension contributions are shown.
- When every element of the second line is hidden, Run rows take one line. The height comes from
  your Appearance alone, so every row of the list keeps the same height.
- The block's preview is drawn with the Runs list's own rows: your most recent Run, plus your
  most recent triggered Run when no other row has a Trigger, plus a parent with its child, or a
  sample Run without extension marks when you see no Run. Hovering or focusing a switch rings its
  element in the preview; a hidden element comes back faded, with a dashed outline. This works on
  rows that take one line too: the second line comes back while you point to one of its elements.
  A switch that differs from its default says "changed", with the default in its tooltip, and
  "Modified only" finds it.
- New seams in the interface: the core's table of default visibilities for each surface, and the
  filtering of the contributions an Appearance hides at the `run/item` and `run/item/people`
  locations. The extension API is unchanged.
- The **Run canvas** block, "Always shown: Type icon, name, status, child runs of an orchestrator",
  starts with Compact nodes, then shows or hides on every card of a Run canvas the model, the
  iteration, the elapsed time, the cost, the isolation flag, the loop badge and the agent profile
  marker. By default a card shows its elapsed time and its cost on one row, so cards are shorter
  (49 px instead of 65); with every cell hidden, a card is its header alone. Compact nodes stays the
  master switch: while it is on, a card takes one line and the card's switches are greyed, with a
  note saying why. The pipeline editor, and a Run edited for itself, keep detailed cards.
- A Run canvas lifts what lies below a shorter card by as much, from the height of each card's
  visible elements, the way Compact nodes did: nothing is written to the pipeline, no wire gains a
  bend, output labels and conditions stay visible.
- The **Run info tab** block, "Always shown: Name, status, alert banners", shows or hides each
  field of the Run and Stats sections, the read-only note, the Graph rows (Nodes, Edges) of the
  Pipeline section and each extension section, named "Extension · label". By default the
  read-only note, the Status row, Node sessions and the Graph rows are hidden. A section whose
  every element is hidden goes away; the failure and awaiting reasons, the "Reached End" banner,
  the source fetch error and the sandbox preparation always show.
- Their previews are live: the Run canvas block draws a few cards of your most recent Run with the
  canvas's own cards, a fork and a join, at 470 px (zoomed out when the column is narrower); the
  Run info tab block draws your most recent Run's Info tab at 360 px. Both use the most recent Run
  that no other Run started, not an orchestrator's child. With no Run, both show a sample without
  extension sections.
- New seams in the interface: the contributions an Appearance hides are filtered at the `run/info`
  location too. The extension API is unchanged.
- A **Triggers list** block, "Always shown: Name, enable switch, last result", shows or hides on
  every Trigger row the pipeline, the last fire, the next fire, the guard, the overlap policy and
  each `trigger/item` contribution, under "Extensions". By default the last fire and the overlap
  are hidden. With the pipeline, the last fire and the next fire all hidden, Trigger rows take one
  line and the last result moves beside the enable switch.
- A **Pipelines list** block, "Always shown: Name, select control", shows or hides on every
  Pipeline row the version, the draft marker (its change count and who has the draft open), the
  edit date, the validation and each `pipeline/item` contribution, all shown by default. With the
  version, the draft marker, the edit date and every contribution hidden, Pipeline rows take one
  line.
- Their previews use the lists' own rows: the Trigger that fired last, plus a guarded one when it
  has no guard; the Pipeline edited last, plus one with a draft when it has none; or a sample
  without extension marks when you see none.
- New seam in the interface: the `trigger/item` and `pipeline/item` locations filter the
  contributions an Appearance hides too.

## 2.70.0

### Pipeline editor

- A node card lists each of its outputs on a line of its own, with an icon of its port type
  (markdown, html, image, image list, files) and its name; the inputs line is gone. A card with
  several outputs is taller, and the canvas moves what lies under it down by as much, without
  writing anything: positions in the pipeline file stay as they were, a card with one output is
  drawn exactly as before, and no wire gains a bend. The Run canvas is unchanged.
- The node inspector's prompt is a bordered field with a focus ring; the line added at launch
  (`/pdo-interactive`, `/pdo-orchestrate`) sits under it, locked, "Added at launch".
- The Agent section's row is named "Model". In Custom, the summary line no longer repeats the
  three pickers; Inherit and Profile keep it. The Skills selector takes the row's whole width.
- The edge inspector's "When" section is now "Conditions". "Add condition" is always shown
  under the last condition (or under "Always"), and says why when nothing is left to add. The
  field dropdown groups its fields by origin (the output, the loop, the pipeline variables), each
  with its type and allowed values. Output, Field, Op and Value share one grid of same-height
  controls. The "Fields" section is gone. The `when:` key of the file is unchanged.
- Fix: a condition keeps the type of its value when another condition is added or edited. A
  bool condition was saved as the string `"true"`, which never matches a frontmatter `true`, so
  the edge never fired; a string that reads as a number (`"42"`) was saved as a number. An enum
  or string field now always writes its value as a string (an allowed value `"2"` is no longer
  saved as `2`).

### Node detail pane

- The Transcript opens on its latest entries: newest first by default, the Prompt at the oldest
  end. A sort icon in the tab's bar switches to oldest first; the choice is remembered on this
  device and follows you from node to node and Run to Run. Older pages load as you scroll, from
  the end of the transcript. While a node is live, new entries land on top; a reader lower down
  stays in place and a "↑ N new" pill brings them back ("↓ N new" oldest first).
- Frontmatter reads the same in the artifact viewer and the I/O tab: click a value to copy it
  ("✓ Copied" or "Copy failed"), an http(s) value opens with ↗, and a chevron unfolds the
  values cut off to read them whole. Verdicts keep their tone.
- In the I/O tab, each output is a card: its edge in its verdict's tone, its name, path, size and
  tools, and its whole frontmatter, the verdict first, a link or a long value on a line of its
  own. An output not produced yet is dashed and says "not produced
  yet" on hover only. A click anywhere on an output card, a live artifact row or an input row
  opens it; its controls keep their own action.
- A Run search hit inside a long transcript entry scrolls to the marked word, not to the middle
  of the entry.

## 2.69.0 · A shorter dev loop: fast, scoped and full gates, `pdo run status`

### Restarting a node

- A node restarted while the liveness sweep was looking at it stays running: the sweep no longer
  takes the restart's own kill of the old session for a death, so it neither marks the node
  interrupted nor kills the new session.

### Development

- Versions, the CHANGELOG and ADR numbers are set once, when a story merges into `main`: changes
  are written under `## Unreleased`, and a new ADR is born as a draft (`docs/adr/draft-<slug>.md`).
- `make release-bump` proposes the semver level from the conventional commits since the last tag
  (`LEVEL=` forces it), bumps the workspace, the extension API, the shared module of the front
  and `Cargo.lock`, turns `## Unreleased` into the version's entry and numbers the draft ADRs,
  rewriting every citation. `DRY_RUN=1` prints the plan only.
- `make e2e` runs the Playwright suite of the frontend, installing Chromium when it is missing.
- `make fast`, a fast gate that answers in under a minute even on a fresh checkout
  (`cargo fmt --check` and the structural checks, now in the std-only `tidy` crate); `make test`
  lists every failure in one pass (`--no-fail-fast`); the Makefile uses sccache when it is
  installed to share compiled dependencies between worktrees.
- `make scoped` runs `make fast`, then only the checks the diff since the merge-base touches,
  after printing its plan: typecheck, lint and vitest for the frontend, nextest and clippy on a
  changed crate and its dependents, `types-check` for a type exported to the front, nothing more
  for doc. `BASE=` changes the base, `DRY_RUN=1` prints the plan only.
- `make gate`, the gate of a ticket: every step the CI declares except the E2E, plus vitest and the
  script tests, without stopping at a failure; every failure is listed at the end.
- `make demo-daemon PORT=<port>` starts a demo daemon for agentic tests: this branch's `pdo`,
  rebuilt incrementally at each start, a fresh `HOME` under `/tmp/pdo-demo-<port>`, no inherited
  `PDO_*`, `TMUX` or `TMUX_PANE`, copied harness credentials, and a pidfile. `TEST_EXT=1` serves
  the test extension instead. `make demo-daemon-stop PORT=<port>` stops only that daemon and its
  tmux socket `pdo-<port>`, and refuses a port without a pidfile.
- `make bench-gates REF="<ref> …"` measures the dev loop at each ref in a throwaway worktree,
  removed even on failure: cold build, build with a warm sccache, time to the first structural
  failure, the scoped gate on a front-only diff and the full suite, with the machine load; a gate
  the ref lacks reads "n/a". `make run-costs RUN=<run-id>` prints the cost and duration per
  ticket of a Run and its child Runs.
- The `grill-with-docs`, `to-spec` and `to-tickets` skills can be invoked by the model, so the
  chain from grilling to tickets runs without a human command.

### Waiting without polling

- `pdo run status <run-id>` prints the state of a Run in one line: its status, its nodes by state,
  its active children and its cost. `--json` prints the same fields as one compact object. Exit 0
  when the Run is found, 4 when the daemon does not know it, 1 when the daemon is unreachable.
- The seeded `pdo-orchestrate` skill (version 4) waits for children with `pdo run wait` and no
  `--timeout`, as a background task of the harness when it offers one, otherwise with a timeout no
  longer than the tool's; the same rule holds for a build or a long test suite. It reads a Run's
  state with `pdo run status`. No more `run wait --timeout` loop, no `sleep`.

## 2.68.0 · Classic Theme, Dark mode and the acceptance fixes

### Theme and Dark mode

- **Breaking for extensions** (token stylesheet and shared module): `data-theme` changes meaning,
  with no alias. It carries the **Theme** (`acogni` by default, `classic`) and is set on `<html>`
  only; the mode moves to **`data-mode`** (`dark` by default, `light`), on `<html>` or on any
  container. An extension UI that paints with the roles has nothing to change; one that read
  `data-theme="light"` or `data-theme="dark"` now reads `data-mode`. The palette is defined per
  Theme and mode; roles, font, density and radii do not change, and no role token is added.
- **Theme script** served at the stable address `/shared/theme.js`: it sets `data-theme` and
  `data-mode` before the first paint. The interface loads it; a page an extension serves outside
  the interface loads it beside `/shared/tokens.css` (`docs/reference/extension-ui.md`
  § *Tokens*) and keeps no copy of it.
- **`pdo-extension-api` 0.20.0** and **`@pdo/extension-ui` 0.20.0**: the new minor carries the
  break of the token stylesheet, the theme script and the removal of a location from the Rust API
  (see *Node cards*).
- Settings › Interface: **Theme** (Acogni, Classic) and the **Dark mode** switch replace "Theme"
  System / Light / Dark. Classic brings back the colors of the interface before 2.65; the logo
  keeps its ruby. The sun/moon of the top bar only toggles Dark mode; the command field offers
  "Theme: Acogni", "Theme: Classic" and "Dark mode".
- Migration per browser: a `light` or `dark` preference becomes the mode, `system` the system's
  mode at the time of the migration; the Theme is Acogni. The mode is stored under `pdo.ui.mode`,
  the Theme under `pdo.ui.theme`.

### Node cards

- **Breaking for extensions** (`pdo-extension-api` 0.20.0, Rust API): the `canvas/node`
  location is removed, with `UiLocation::CanvasNode` and `CanvasNodeContext`. A node card carries
  no extension decoration any more; show what belongs to a node in its detail (`node/detail`,
  `node/toolbar`, `port/item`) or in the card's menu (`canvas/node/menu`).
- Node cards, in the editor and on a Run: a header tinted by the node's status, with the type
  icon first, in the Theme's accent, and the status icon at the end. An orchestrator shows a
  second sheet behind its card and, on a Run, "N runs" with the Orchestration tab's pills; the
  row opens that tab.
- The whole bar over a child run leads back to the parent run, not only its arrow.
- Edges: an automatic edge goes around the cards between its ends, including one leaving a loop
  towards a card beyond the next, and a condition label slides along its edge instead of shrinking.
  An unplaced condition label keeps off the labels placed by hand on other edges, and off the cards.

### Compact nodes

- Settings › Interface: **Compact nodes**, a switch of this browser (`pdo.ui.compactNodes`), off
  by default, right under Dark mode; the command field offers "Compact nodes" too. On, every Run
  canvas, child runs included, draws its cards on one line: the harness icon, the name, the
  status, and on an orchestrator a second line with "N runs" and its pills. The rest of the
  pipeline rises by as much, computed in the browser: nothing is written to the pipeline, no edge
  gains a bend, side ports fold onto the first line, and output and condition labels stay
  visible. The editor, and a Run edited for itself, keep the detailed cards. A Start, an End or a
  note beside a row of cards holds that row where it is.

### One avatar for a person

- **Breaking for extensions** (shared module): the kit's `Avatar` is round, tinted with the
  person's hue, its initials in ink (first and last word), instead of a neutral square. The hue
  is one of 8 fixed hues (`--av-h0` … `--av-h7`, new tokens with `--av-fill-*` and `--av-solid-*`
  per Theme and mode), none a status color, picked from the person's Actor (`actor`, new prop),
  else its name. New props `hollow`, `present`, `title`. The core draws every person with it: the
  presence on a Run and on a shared draft (whose marks on the canvas take the same hue), the
  Actors, the Review's comments and completions, the versions.
- **Breaking** (shared draft socket): the daemon no longer deals a color to each participant of a
  shared draft; `color` leaves `DraftParticipant` and the `welcome` message.
- New in `@pdo/extension-ui`: `AvatarStack` (three overlapping, then "+n" listing the others),
  `personColor(person)`, the person's color for marks outside its avatar, and
  `useActorDisplays(actors)`, the display names of a list of Actors in one hook.
- A search source result may carry `avatar: { name, actor?, avatar_url? }`, drawn by the core in
  its icon column; a completion suggestion's `avatar` takes `actor` too.
- `Select` takes `active` (a filter in force, tinted); its tooltip is the value shown, no longer
  its label.
- The Pipelines list no longer shows the node count of a pipeline.
- Runs list: a Run archived while it ran ends at its archive (`completed_at`), and its row draws
  its live nodes as stopped; a Retry all keeps the original's name; a row's accessible name is its
  name and status.

### Command field

- **Search results with a fixed status shape**: a search source result's `status` takes an
  optional `shape` (`todo`, `doing`, `review`, `done`), drawn in the tone's color and never
  spinning, so an entity that is no Run no longer spins like a running Run. `StatusIcon` of
  `@pdo/extension-ui` takes the same `shape`.
- **Counter on a global Action**: `UiContribution::with_counter` now also applies to an Action of
  `palette`; its row shows the `PageCounter` the path answers, nothing at 0.
- **Group rank**: `UiContribution::with_rank(n)` on a `palette` contribution orders the extensions'
  groups by rank, lowest first, then those without one, each in registration order.
- A long result title ends in an ellipsis and its facts stay visible.
- **Mark complete** is offered in the command field exactly where the node inspector offers it:
  on a running, awaiting or failed node of a Run that is neither paused nor archived. It is no
  longer offered on an interrupted or stale node, nor in a paused Run, which the daemon refused
  to complete.

### Run inspector and pipeline editing

- `GET /runs/{id}` carries **`variables`**: the values the launch gave the pipeline's variables
  (absent when it gave none). The Variables section of a Run's Pipeline info shows the value the
  Run received, the default only for a variable the launch left out.
- The Run inspector names an iteration by the canvas card's iteration icon and its number
  ("⇄ 2", "⇄ 3/3") in the node header and its picker, the Transcript bar, the enlarged terminal
  and the groups of the Run search.
- Back on a tab, the canvas and the inspector show the selection the tab had.
- The conditions of an edge stay in the order they were added, a new one last, even on a field
  another condition already reads.
- The ages of the Versions list follow the clock; an output's or input's name truncated in the
  inspector is whole in its tooltip.

### Top bar, full-window pages and shared module seams

- A `topbar/end` contribution may be a **panel** (`UiContribution::panel`, `type: "panel"`):
  its icon opens the exported component in a panel anchored under it (`PanelProps`, with
  `close()`). Escape, a click outside and the icon close it. A panel and an action of
  `topbar/end` may carry a counter on their icon, like a page (`with_counter`): absent at 0,
  `99+` past 99.
- A click in a toast no longer closes an open anchored panel (a panel of `topbar/end`, a
  `Popover`, a `Menu`, a `Select`): "Undo" works from inside it.
- A full-window page sets the title and the icon of its header for the route on screen:
  `shell.setTitle(title, icon?)`. A route that sets none, and the page once reopened, show
  the page's label and icon.
- `Banner` takes an `icon`, drawn in the tone's color instead of the status icon (a lock on a
  read-only state).
- The import map resolves `yjs` to the front's own copy (`/shared/yjs.js`): a bundle that lists
  `yjs` as external loads no second copy.

### Launch forms and Triggers

- `pipeline_validation_changed` now also goes out on `/ws` when a pipeline is created,
  duplicated, imported or deleted (a new pipeline is born a test pipeline): a client that keeps
  the pipeline list reads it again, and an open New Run offers the new pipeline at once.
- Triggers name the time zone their cron is read in (UTC): beside the expression in New
  Trigger, in the schedule ("daily at 03:00 UTC") and in the next fire of the Trigger's
  detail, whose tooltip gives the same instant in the browser's time zone.
- New Run says why a repository cannot be used once, under the field: a path that does not
  exist, a folder that is not a repository, a repository without a commit, or one outside the
  Projet. Provisioning is previewed only for a repository the field has accepted.
- Settings: the hover actions of a repository or staging profile row take no room while hidden
  (they always show without a hovering pointer), and under a narrow width the Projects list goes
  above the selected Projet. A path cut in its middle shows an ellipsis in its folders.

### Design system and Workbench

- **`Segmented` takes `fill`** (`@pdo/extension-ui` 0.20): the control takes its row's width,
  its items share it equally and a long label ends in an ellipsis. Without it, nothing changes.
- **A tooltip waits for the pointer to move**: a surface that opens under a still pointer no
  longer shows the tooltip of the control that lands there, and a focus given back by code (a
  menu closed with Escape or picked from) no longer reopens one. Tab and the arrows still do.
- The top bar's Dark mode toggle exposes its state (`aria-pressed`) under the stable name
  "Dark mode".
- An unknown value stored under `pdo.ui.theme` or `pdo.ui.mode` is rewritten as the default,
  as a migrated one is.
- A Workbench layout whose side panels were dragged to their maximum is restored as dragged,
  the canvas keeping its pixels instead of growing back to a third of the window. A drag and a
  restore both leave the canvas at least 5 % of the window.

### Stats, Review, What's new and the artifact viewer

- Stats › Cost: the Name column keeps a readable width at 1024 px and 120 %; below that the
  table scrolls sideways, the Name column held in place and the right edge fading while
  columns remain. A median the line cuts short reads whole in its tooltip.
- Review: a folded thread, and a row of the comments list, keep their line number; only the file
  name gives way.
- What's new reads this changelog in English, one entry per version, its latest ten versions. A
  release title is text, no longer a link. "Release notes offline" only shows when the update
  check is on and its source unreachable; otherwise the banner reads "Update check off", or "No
  release source" when the build declares none.
- The artifact viewer's footer names the Run (its id when it has no name, as in the Runs list);
  the frontmatter keeps the file's order and reads a list as its items.
- A mounted page's tab shows its name in mono beside the book in the accent color.
- Overview tour: the archive step points at the archive icon of the row, and Skip goes once the
  Run is archived.

## 2.67.0 · Session detail bricks, `session/detail` location, page counter

- **`pdo-extension-api` 0.19.0** completed: the `session/detail` location (a tab), the counter
  of a page (`UiContribution::counter`, `with_counter`, `PageCounter`). **Breaking**:
  `Host::live_artifacts` answers `Result<Vec<LiveArtifact>, HostedRefusal>`, `404` for a key the
  extension never gave (an empty list before), `503` without a hosted session.
- `@pdo/extension-ui` 0.19.0 exports the bricks of a hosted session's detail, which the
  extension lays out: `SessionHeader`, `SessionActions`, `SessionWaiting`, `SessionTabs`,
  `LiveArtifacts`, `SessionInfo`, `SessionConfig`, `SessionEvents`, and their live state
  (`useHostedSession`). Types in `pdo-extension-ui.d.ts`.
- New routes of a hosted session by its id, each the `session` Operation of its gesture
  (`read`, `terminate`, `relaunch`, `configure`): `GET /sessions/<id>/hosted` (with `driving`,
  who drives its terminal), `POST …/terminate`, `POST …/relaunch`, `PUT …/config`,
  `GET …/events`, `GET …/live[/<path>]`.
- A hosted session keeps its log (its last 50 changes, and who made them) in its record (an
  older record has none).
- A `topbar/end` page that declares a counter shows it on its icon for the current Actor, read
  again on every event of its extension on `/ws`; `/ws` relays `hosted_session_forgotten`,
  `hosted_live_artifacts_changed` and `extension_event` to the front.

## 2.66.0 · Sessions hosted for an extension

### Open, hold and terminate a session outside any Run

- **`pdo-extension-api` 0.19.0**, non-breaking: an extension has the core hold a hosted session,
  agent or shell, outside any Run, through its `Host`: `open_session`, `hosted_session`,
  `hosted_sessions`, `terminate_session`. New `SessionKind::Hosted`, `SessionRef::extension` and
  `SessionRef::key` (absent for the other sessions, the JSON of their events does not change),
  and the `hosted_session_changed` event, published to the extensions and on `/ws` to the
  connections that may read the session.
- Opening and terminating are the Operations `session` × `open` and `session` × `terminate`, in
  the session's Project; the catalog of Resources lists them. Attaching its terminal is
  `session` × `attach` in the Project of its record.
- The cap of concurrent sessions counts the live hosted sessions with the nodes: the `live` gauge
  of `GET /sessions` includes them, a node waits for a slot they hold, and an opening beyond the
  cap is refused at once (`409`).
- Their records and state live under `~/.pdo/hosted/<id>/`; the working directory is never
  modified. The sweep never kills a hosted session recorded as live, and kills any other name with
  the `pdo-hosted-` prefix.
- An extension can no longer set `PDO_SESSION_ID` in a session: it is a core variable.

### Relaunch, configure, type text, live artifacts, declared wait

- `Host::relaunch_session`, `configure_session`, `type_in_session`, `forget_session`,
  `live_artifacts` and `live_artifact`; `HostedSession::wait_message`; `LiveArtifact`; the events
  `hosted_session_forgotten` and `hosted_live_artifacts_changed`, published like
  `hosted_session_changed`.
- New actions of the `session` Operation, listed in the catalog: `relaunch`, `configure`, `type`,
  `forget` and `wait_user`. An input that lifts the wait of a hosted session asks `session` ×
  `resume` of whoever types it.
- Relaunching resumes an agent's conversation through the identity set at its launch, on the same
  harness; otherwise a new conversation reads the extensions' text and the initial prompt again.
  The resume templates of the `claude`, `copilot` and `pi` harnesses gain a `{model}` hole, empty
  when a node resumes: its command does not change.
- `pdo wait-user` targets the hosted session of `PDO_SESSION_ID` when `PDO_RUN_ID` is absent
  (`POST /sessions/<id>/wait-user`); `pdo complete`, `pdo fail` and `pdo skip` are refused there
  (code 3).
- `PDO_LIVE_DIR` is a core variable in a hosted session: an extension cannot set it. At startup,
  the live hosted sessions of a missing extension are terminated, their record kept.

### Session terminal for extensions and terminal zoom

- `Host::zoom_session`, `HostedSession::terminal_zoom` (100 for an older record) and the bounds
  `MIN_TERMINAL_ZOOM`, `MAX_TERMINAL_ZOOM`, `DEFAULT_TERMINAL_ZOOM`.
- `@pdo/extension-ui` 0.19.0 exports the core's session terminal (`SessionTerminal`), for any
  session by its id, with a zoom set by the host, as well as the terminal zoom control
  (`TerminalZoom`) and its hook (`useTerminalZoom`). Types in `pdo-extension-ui.d.ts`.
- New routes `GET` and `PUT /sessions/<id>/terminal-zoom`; the setting is the Operation `session`
  × `zoom`, listed in the catalog with `session` × `read`.
- On `/ws`, an `operation_applied` on the `session` Resource only goes to the connections that
  may read the session, like `hosted_session_changed`.

## 2.65.0 · Welcome, tours and reading in the Acogni style

- The welcome shows the lockup; the tours are shorter, and their archive step reaches the row
  menu of the tour's own Run.
- What's new names no product, keeps its footer on one line and shows the recent changelog only.
  The messages of the daemon the interface shows name no product either.
- A mounted page shows its actions as icons and its reading guide as numbered entries.
- The artifact viewer shows the frontmatter on one line and pages through files and iterations
  from its header.
- The terminal palette and the harnesses' colors come from the tokens; every remaining screen
  uses the type scale and the roles.

## 2.64.0 · Settings in the shared design system

- Settings categories are aligned rows with no help sentence on screen: explanations go to
  tooltips, a setting reads without hovering, and the search keeps its panels.
- Agent profiles in columns; deleting one is confirmed in the kit's dialog.
- A changed setting is discarded or saved (Discard, Save, Ctrl+S); closing with unsaved changes
  asks for confirmation in the kit's modal.
- Worktree provisioning in rows, aligned groups, saved on close even while the preview is
  pending.
- Extensions: their settings sections sit under "Extensions", each page reached from the rail.
- The kit's segmented control answers Home and End.

## 2.63.0 · Stats and Review in the shared design system

- Stats: the sections become a strip of tabs under the header, the period a segmented control,
  Refresh and Pricing details icon buttons. The extensions' tabs follow Performance with a
  generic icon. Each tab opens on a filter bar (its drill path as a breadcrumb), the figures on
  one line; the tables sort by any column, carry an inline share bar and hold at 1024 px and
  120 %, long names in an ellipsis. Absorptions show a count pill, their members and Combine in
  the kit's dialog frame.
- Review: a header (the Run, its branch, the stats of the pair, the comments) and a bar (file
  list, the pair, viewed count, split / unified, collapse all, the extensions' actions). The file
  tree in numeric order; file cards with "Viewed" (per browser and per pair, `v` on the current
  file); comment threads in a box that folds, a draft and a folded thread kept in their card in
  Split.

## 2.62.0 · New Run, Triggers and Projects in the shared design system

- New Run: choosing the Project, a pipeline combobox, the secondary repositories. Ctrl+Enter
  follows the conditions of the Launch button and Tab stays inside the form.
- Triggers: the guard test and the history of fires as tables; a Trigger's detail in collapsible
  sections.
- Settings › Projects: the Project modal no longer overflows, paths are cut in the middle.
- A dialog takes back the focus it lost; the kit's modal only handles the Escape aimed at it.

## 2.61.0 · Editing a pipeline in the retained style

- Node edit, edge, region, Start/End and Pipeline info as label-left rows; the Agent control is a
  segmented control with its pickers; the tabs fold into an overflow menu.
- The files of a diff are source-control rows; Versions and a Run's Version row.
- A narrow pane keeps the agent, the conditions, the pipeline name, the diff's refs and the
  Custom model readable.

## 2.60.0 · Canvas and Run inspector in the retained style

- Node cards with a grid of facts; rounded edges with bounded condition pills, which never cover
  another; loop regions with their counter.
- A child Run opened from Orchestration lands on the node waiting in it, and its back bar
  returns to the parent.
- Run inspector: tabs and sections, banners on one line, a dark terminal outside the interface
  zoom (its font carries the scale), I/O rows with the verdict and a counter of the other keys.
- Transcript as message cards with folded tool calls; live artifacts as rows under the Outputs
  with a live dot; Orchestration in two-level rows, tinted on failure or wait.
- The canvas context menu uses the kit's style.

## 2.59.0 · Lists of the left panel on two lines

- Runs on two lines of 46 px: the status mark that selects, the name, the Trigger, the child
  counts and the node progress; then the pipeline, the extensions' marks and people, duration
  and cost. Archived Runs are dimmed; a hover action and the "⋯" menu sit in a floating bar,
  also on keyboard focus.
- Project groups: a caps header, a count kept while folded, an awaiting dot.
- Triggers: the switch first, mode icons (guard, overlap), the last fire and the next one.
- Pipelines: a mono name, the lint only when invalid, validation per Project, version, draft and
  edit date.
- A floating bar acts on a selection; an empty list shows an icon, two words and one button.
- `GET /runs` carries the progress of each Run's working nodes and `completed_at`;
  `GET /runs/costs?ids=` prices the listed Runs apart; a pipeline that does not parse says why
  (`invalid`).

## 2.58.0 · Command field: palette, Actions and search sources

- **`pdo-extension-api` 0.18.0**, non-breaking: the `palette` location (the command field,
  Ctrl+K) accepts global Actions and the new search source contribution type
  (`UiContribution::search`, `type: "search"`), whose function answers the queries typed (at most
  50 results kept, abandoned after 5 s, isolated in its own group on error). A command can
  declare the Operation it performs (`UiCommand::guarded_by`, `operation` on the wire): the core
  then hides, everywhere, the Action that the Operation authorization denies. The shared module
  `@pdo/extension-ui` moves to 0.18.0 (types `SearchResult`, `SearchFunction`,
  `PaletteContext`). Details in `docs/reference/extension-ui.md`.
- The palette remembers the five most recently opened items (`pdo.palette.recent`, per browser)
  and offers them on an empty query.

## 2.57.0 · Unambiguous pipeline Save

- Saving a pipeline offers three exclusive outcomes: a new version, a new version keeping the old
  one aside as the pipeline `<name> (vN)`, or replacing the latest version (same number). The
  "replace and keep" combination is gone.
- Shared kit: a key (`Kbd`) inside a button takes the button's color.

## 2.56.0 · Run filters in a funnel

- The `runs/filter` and `projects/filter` locations move, without any API change: their
  contributions are rows of the funnel menu in the Runs header, after the core's filters. A set
  attribute counts as an active filter and "Clear all" empties it. `runs/header` is placed
  before the funnel and "New Run". Details in `docs/reference/extension-ui.md`.
- The "Project" button of the Runs header is removed: Projects are managed in Settings.

## 2.55.0 · Shell Workbench

- The shell's extension locations move, without any API change: `topbar/end` goes before the
  core icons (New run, Stats, Settings, the theme), `topbar/account` after the theme, and
  `statusbar` fits on one 22 px line (icon and number, the name in a tooltip). Details in
  `docs/reference/extension-ui.md`.
- The left panel opens at 260 px and the inspector at 400 px, whatever the window size. A layout
  already saved (`pdo.layout.run`) keeps its percentages.
- The "Run now" error becomes a toast, which disappears like the others.

## 2.54.0 · Acogni Driver: shared design system, embedded fonts, UI scale

- **Breaking for extensions**: all style tokens are renamed, with no aliases (the decision
  record explains why). Colors go through roles (`--surface-0/1/2`, `--text`, `--text-2`,
  `--text-3`, `--line*`, `--primary*`, `--hover`, `--selected`...) and an OKLCH palette for both
  themes (`--color-paper*`, `--color-ink*`, `--color-st-*`); `--color-bg-*`, `--color-fg-*`,
  `--color-acc*`, the `--color-st-*-bg` and `--font-sans`/`--font-mono` are removed. The mapping
  table is in `docs/reference/extension-ui.md` § *The design system*. On the core side, the
  Tailwind utilities follow the roles (`bg-surface-1`, `text-text-3`, `bg-st-failed/14`) and the
  type scale replaces Tailwind's (`text-2xs` to `text-xl`, 10 to 16 px).
- **`pdo-extension-api` 0.17.0**, non-breaking for the Rust API: the shared module
  `@pdo/extension-ui` exports the design system primitives (`Button`, `IconButton`, `Select`,
  `Menu`, `Modal`, `ConfirmDialog`, `toast`, `Tabs`, `Section`...), types included. The token
  stylesheet is served at the stable address `/shared/tokens.css`.
- Archivo and Geist Mono are served by the binary (`/shared/fonts/`, SIL OFL 1.1 licenses): the
  interface no longer calls any CDN.
- "UI scale" setting (Settings › Interface: 100, 110 or 120%, 120 by default), per browser
  (`pdo.ui.scale`).

## 2.53.0 · Clone a remote repository from Settings › Projects and New Run

- "Add repository" of a Project offers "Clone from a URL...": the repository is fully cloned into
  the clones folder, with its progress and a Cancel, then joins the Project. The clone continues
  with Settings closed. New Run also accepts a URL: "Clone and launch" clones then launches the
  Run on the clone; a URL already cloned is reused ("Launch").
- New routes `POST`/`GET /repos/clones`, `GET`/`DELETE /repos/clones/{id}` (cancels a running
  clone, forgets a finished one) and `GET /repos/clone-target`. The clone is made in a hidden
  neighboring folder, renamed once complete: a failure or a cancellation leaves nothing behind.
- New instance setting `clones_folder` (default `~/pdo/repos`), "Clones folder" section of
  Settings › Projects.

## 2.52.0 · The library assistant and external writes go through the draft

- The library assistant no longer writes a file: `POST /sessions/libassist/save` applies to the
  shared draft of the focused pipeline, like a participant of its Actor, and answers `draft`,
  `fields` (the changed fields) and `version`. It reads this draft through
  `GET /sessions/libassist/draft`. Only a pipeline whose file cannot be read, and which
  therefore has no draft, is still saved, as a version signed by the Actor.
- A file written outside PDO becomes an "external edit" version (no author) before merging into
  the draft; the `/ws` stream marks its `pipeline_changed` with `outside: true` and the draft
  socket sends a `notice` to the participants.

## 2.51.0 · Settings › Projects

- New "Projects" category in Settings: create, rename and delete a Project, add a repository
  (recent, local folder, new empty repository), remove it, choose the default primary repository
  that New Run preselects. Changes show live in the other browsers.
- `GET /repos/remote?path=` returns the remote of a repository, without its credentials (`null`
  without a remote). `GET /projects/deleted` returns the deleted Projects (id and last name),
  kept in the `deleted_projects` table so that their Runs still name them ("<name> (deleted)").
- `POST /repos/create` accepts an empty folder and makes the first commit even without a file.
- The refusals of `/repos/validate` and of Run creation name the folder rather than the
  `target_repo` field: `<path> is not a git repository`, `<path> does not exist or is not a
  directory`, `repository must be an absolute path: <path>`.

## 2.50.0 · Runs list: date filter, collapsing a Project

- **Run summary v4**: it gains the instant of the last activity and the activity ranges (UTC
  instants; two events less than an hour apart fit in the same range). Summaries are rebuilt when
  the daemon starts. `GET /runs` carries `last_activity_at` and `activity` on each entry.
- Run filters: Date axis, Active (the default, any activity in the range) or Started, with
  presets and a free range; it also applies to archived Runs. The filter does not survive a
  reload.
- A Project group collapses; the collapsed state is kept per browser
  (`pdo.ui.collapsedRunGroups` in the local storage).

## 2.49.0 · Live artifacts

- **Pipeline format**: the intermediate output becomes the live artifact (separate from
  outputs). An `agent` or `script` node gains `live_artifacts` (`name`, `port_type`,
  `instructions`, `frontmatter`) and `free_live_artifacts` (the node may publish undeclared
  artifacts; the editor turns it on for a new node, a silent document leaves it off). Both keys
  are refused on a structural node.
- **Migration on load**: an `intermediate: true` output of an `agent`/`script` node is read as a
  declared live artifact (name, type, expected content, schema); the file is rewritten on save.
  Elsewhere, the key is ignored with a warning. A node library entry is read the same way.
- **Refused at parse**: an edge that carries a live artifact, a live artifact name that is not a
  plain file name or that is declared twice, an output named `live` on a node that publishes live
  artifacts.
- The live artifact is published in `<artifacts>/<node>/iter-<n>/live/`: `<name>.md`,
  `<name>.html`, or the folder `<name>/` of its images or files (type `files`). A `script`
  receives `PDO_LIVE_DIR`.
- `GET /runs/{id}/nodes/{node}/io` loses `intermediate` on the ports and gains `live`: the
  declared then free artifacts, with their files, `schema_warnings` and `updated_at`. The
  `PortBrief` of a Run's `node_defs` loses `intermediate`.

## 2.48.0 · Pipeline versions

- Save freezes the shared draft into a version, numbered and titled (`vN` by default): a "Save..."
  window with "Save as a new version" (unchecked, the latest version is replaced under its
  number) and "Keep old as new pipeline" (the version saved until then becomes the pipeline
  "<name> (vN)"). The registry file remains the latest version: New Run, the Triggers and the
  export read it. Versions live in the SQLite table `pipeline_version`.
- **Migration**: a pipeline without a version becomes v1 on its first read, titled by the free
  `version:` field of its YAML (otherwise `v1`). This field disappears from the Identity of
  Pipeline info; the YAML keeps it.
- **No more silent saving at launch**: New Run no longer writes the modified tabs. A draft that
  differs from the latest version asks "Save as vN and run" (default) or "Run last version";
  creating or editing a Trigger no longer saves anything.
- History: "Versions" tab of Pipeline info (draft, versions, author, date, number of Runs);
  "View" opens a version read-only, "Restore" puts it back into the draft for everyone, in a
  single Undo, without creating a version.
- A Run remembers its version (`pipeline_version` of `RunStarted` and of the Run state); its Info
  shows "vN · title" and "vM is out" when a more recent version exists.
- API: `GET /pipelines/{id}/versions`, `GET /pipelines/{id}/versions/{n}`; `PUT /pipelines/{id}`
  takes `version` (`new_version`, `title`, `keep_old`) and answers `version` and `kept`;
  `GET /pipelines` gains `version`; the `/ws` stream announces `pipeline_version_changed`. Run
  summaries (version 4) are rebuilt at boot.

## 2.47.0 · Launch in a Project; a repository in several Projects

- **Breaking.** A Run's Project is chosen at launch and recorded on the Run, never deduced from
  its repository. `POST /runs` and `POST|PATCH /triggers` accept `project_id`; a named Project
  must exist and contain the primary repository (`400` otherwise). Without `project_id`, a Run is
  **outside any Project**, even on a repository that is a member of a Project; a Run created from
  a node session inherits the Project of its parent Run, a Trigger launches its Runs in its
  Project. The `Operation.projects` of a Run, of its nodes, sessions and Review comments are this
  recorded Project: an extension that read the repository's Project must read this field
  instead.
- A repository can belong to several Projects: no more `409` "already in another Project".
  `DELETE /projects/{id}/members` removes the repository from this Project only. Each Project
  designates a default primary repository (`primary_repo`, `PATCH /projects/{id}`), by default
  its first member.
- **One-time migration at startup.** Each existing Run receives in its `run_started` the Project
  that the old rule assigned to it (`project_id`, `null` if it had none), then the Run summaries
  are rebuilt; each Trigger likewise receives the Project of its target repository. A Run
  already recorded is never revisited: changing the members of a Project moves no Run.
- `GET /runs` and `GET /runs/{id}` carry `project_id`; the Runs and Triggers lists are grouped by
  recorded Project. Stats file a Run's cost under this Project.
- **`pdo-extension-api` 0.16.0**, non-breaking: `NewRun::in_project(id)` launches the Run of a
  `Host::create_run` in a Project. Without it, the Run is outside any Project.
- `pdo run create --project <id>` launches in a Project; from a node session, the child Run stays
  in its parent's Project.
- New Run › Where starts with the Project (the last one chosen is preselected, "No project" only
  if the Rights allow it), preselects its default primary repository and offers its other
  repositories as checkable secondaries, read-only by default.

## 2.46.0 · Files output type, artifact download

- New output type `files` (`PortType::Files`): one or more files, in any format, in
  `<node>/iter-<N>/<port>/`. Completion refuses a folder without a file (`missing_outputs`, a
  subfolder does not count). Downstream receives the port's folder, in the preamble, in the
  `PDO_INPUT_*` of a script and in the I/O panel; an accumulation gives one folder per completed
  iteration.
- `GET /runs/{id}/artifact?path=...&download=true` returns the raw bytes as an attachment, with a
  readable name (`<node>-<port>.md`, suffixed `-iter-<N>` after the first iteration).
  `GET /runs/{id}/artifact/zip?path=...` returns the zip of a port folder (`<node>-<port>.zip`).
  Both routes share the traversal guard and set `nosniff`; never `text/html` (decision record on
  artifact serving).
- Run view: "files" badge, one chip per file that downloads it, "Download all" (zip), a down
  arrow icon on hover of any artifact row and in the header of the markdown modal. The modal of
  a files port paginates its files and displays them according to their format (image, text, or
  download).
- Inspector: "Files" option in the output type selector.

## 2.45.0 · Total or Active duration of a node

- The iteration state exposes `waited_ms` (closed declared waits) and `open_wait_since` (wait in
  progress). Both fields are absent from the wire when empty. The rule for declared waits
  (`pdo_run::domain::declared_wait`) is shared by the projection, Stats › Performance and the
  lifecycle telemetry.
- The meta line of a node's panel shows the iteration duration, which ticks while it runs. A
  click (or Enter, Space) toggles between Total and Active; the choice is remembered
  (`pdo.ui.nodeDurationMode`) and also applies to the iteration menus. Active stays frozen during
  a declared wait and Total = Active + Waiting at the displayed second. The tooltip gives the
  start, the end and the Total / Active / Waiting breakdown.
- The iterations menu puts the most recent first.

## 2.44.0 · Canvas: edge grabbable at any zoom, validated output rename

- A node's edge is grabbable at any zoom: 8 px on screen, of which at most 3 px (and 25% of the
  card) inside. The edge starts from the pressed pixel. Zoom out down to 25%, zoom displayed at
  the bottom left of the canvas.
- Snapping follows the zoom: pipeline step x 2, 4, 8... as long as a cell is less than 16 px on
  screen, "snap x4 · 120px" badge at the cursor. The saved layout does not depend on the zoom.
- Renaming an output applies on Enter or when leaving the field, Escape cancels it. A taken or
  empty name is refused. Edges follow and the downstream emergent input takes the new name.
- An edge to a missing port is shown in dotted red, "<port> · port missing", and can be deleted
  directly. After saving, the lint is read again.
- Outside a Run, the inspector no longer has a "Run" tab.

## 2.43.0 · Shared pipeline draft and presence

- A registry pipeline is edited in a shared draft: one Yjs document per pipeline, held by the
  daemon (SQLite) and synchronized through `WS /pipelines/{id}/draft`. Changes merge at field
  granularity, prompts at character granularity. The draft survives a daemon restart; Save
  writes it to the file and resets it.
- Presence: avatars in the tab bar and on the row of the Pipelines list, other people's selection
  on the canvas (outline and label in their color), typing in a prompt (named caret, "X is
  typing"). `GET /pipelines` gains `draft` (`changes`, `nodes`): the row shows "draft: N
  changes" and counts the draft's nodes.
- Undo only undoes its own changes, and its tooltip names the last one.
- An Operation authorization that denies `pipeline × update` makes the user join the draft
  read-only.
- A file written outside PDO merges into the draft: the conflict window is gone.

## 2.42.0 · Review file tree

- The Review file list is a tree of collapsible folders. A chain of single-child folders fits on
  one line, each folder shows the count of its unresolved comments, and a button next to the
  counter collapses or expands everything.
- The diff cards follow the tree order (folders before files).
- Keyboard: Left/Right arrows collapse and expand the folder of the current file, j/k skip the
  files of a collapsed folder. The "/" filter keeps the tree and opens the branches that contain
  a match.

## 2.41.0 · Pipeline validated for everyone and listed first for Projects

- The `all` validation of a pipeline accepts a list of Projects:
  `{"kind":"all","project_ids":[...]}`. `{"kind":"all"}` remains valid (empty list), with no
  migration. An unknown Project is refused (`400`), a duplicate is collapsed.
- In New Run, these Projects see the pipeline under "Project pipelines", the others under
  "Global pipelines". Deleting a Project removes it from the list and leaves the pipeline offered
  to everyone.
- Validate modal: under "All projects", the Project checkboxes stay active ("Listed first for");
  the verdict fits in one sentence.

## 2.40.0 · Reading guide of a mounted page, Public URL

- `pdo page mount <name> <directory> --guide <file>` attaches a reading guide (YAML or JSON, at
  most 50 entries). The daemon validates it before mounting: a refused guide mounts nothing and
  the command says why. The guide is stored with the mount and leaves with it (`unmount`, archive
  of the Run that mounted the page).
- The guided page opens in a tab of the central panel, the guide in the right panel. A guide link
  leads to a Run, a node, an artifact, a Review file (`/runs/<run>/review?file=`), an extension
  page or an anchor of the page.
- New **Public URL** setting (Settings › General, or `PDO_PUBLIC_URL`; the stored setting wins):
  an origin `http(s)://host[:port]`. `PUT /settings` gains `public_url` (`""` clears it). A node
  session receives it in `PDO_PUBLIC_URL`, `pdo page mount` prints its addresses under it, and
  Settings › Telemetry names the address of `/metrics` with it.
- A Review `?file=` link brings you to the file even below the fold.

## 2.39.0 · Skill completion in prompts, skill export and upload

- `/` at the start of a word in the prompt of a node or of New Run opens the skills list at the
  cursor; choosing a skill that the node (or the Run) does not receive adds it to its tier.
- `POST /settings/skills/export` serves a zip in the sidecar format, named after the folder, the
  skill or `selection` for a mixed selection.
- `POST /settings/skills/upload?name=` imports a zip according to the sidecar's import policy:
  new skills arrive in a folder named after the zip, flat (the archive's hierarchy is not
  kept). The Operation `skill.import` is requested before reading the archive.

## 2.38.0 · Search in the Run transcripts

- `GET /runs/{id}/transcripts/search?q=&client=` searches the transcript of each node iteration
  that PDO reads: message text and the one-line summary of tool calls, never the model's
  thinking. Results by node (pipeline order) then chronologically, capped at 200 excerpts, all
  counted per node. The next search from the same `client` cancels the previous one on the server
  side (response `cancelled: true`), as does closing the connection.
- No persistent index: the 1st search on a very large transcript pays for its in-memory
  indexing, the following ones only reread what the file has gained.
- Matching is case-insensitive and accent-sensitive (a query without the accent does not find the accented word).
- Benchmark: `make bench-transcript-search`.

## 2.37.0 · Prometheus `/metrics` and "include the Actor"

- Settings › Telemetry gains the "Prometheus /metrics" section: `GET /metrics` serves the same
  metrics as the OTLP export in Prometheus text format (no traces), with its own switch, **off by
  default** (`404` while it is). The route requires nothing more than the rest of the daemon:
  whoever reaches the instance reads it. Setting `telemetry_prometheus`, env
  `PDO_TELEMETRY_PROMETHEUS`.
- "Identity" section: "Include the Actor", **off by default** (`telemetry_include_actor`, env
  `PDO_TELEMETRY_INCLUDE_ACTOR`). When on, `pdo.actor` (who launched the Run) is added to the Run
  and node metrics and to the spans, on both paths, and the answer to a declared wait becomes a
  `pdo.wait.answered` event of the node's span. An agent is named `agent`, without its ids. When
  checked, a warning recalls prior information of the people concerned, consultation of the works
  council and the GDPR basis before saving.
- The `NodeResumed` (Enter typed in the terminal) and `NodeCompletionReleased` (node button)
  events now carry the Actor who answered (`payload.actor`). Older events have none and read as
  before.
- `GET /telemetry/status` also says `metrics_endpoint` and `include_actor`; "What is sent" lists
  `with_actor`. All changes take effect without a restart.

## 2.36.0 · Transcript tab of a node

- `GET /runs/{id}/nodes/{node}/transcript?iter=&after=&limit=` serves the normalized transcript
  of an iteration, in pages (Prompt / Agent messages, tool calls collapsed);
  `GET .../transcript/tools/{index}?iter=` serves the input and output of a call. A call that
  replaces text carries a diff (`keep` / `remove` / `add`) and its `+N -M` count.
- The model's thinking is dropped at read time: it appears neither in the pages nor in the detail
  of a call.
- A harness without a transcript reader answers `unavailable`; the capability can be read in the
  support table ("Transcript tab" row).

## 2.35.0 · OTLP export of metrics and traces

- New "Telemetry" category of Settings: the daemon pushes its metrics and traces over OTLP/HTTP
  to a collector. **Off by default**: nothing connects until the switch is turned on.
  `PUT /settings` gains the switch, the address and the headers of the collector; a header's
  value is never returned (`GET /settings` only says it is set). A change reloads the export
  without a restart.
- `GET /telemetry/status` and `POST /telemetry/test-export`, authorized like a change to the
  instance settings.
- Attributes name the repository by its remote without credentials, never by a local path, and
  never carry the Actor. `service.instance.id` is `<host>:<port>`.
- An unreachable collector is logged once, reported in the status, with no effect on Runs; traces
  emitted during the outage are lost.

## 2.34.0 · Text sending reserved to the pilot, refreshing a harness's models

- **`pdo-extension-api` 0.15.0**, non-breaking: the `instance_settings` operation gains the verb
  `refresh_catalogue` (re-probe a harness's models). An extension that answers `authorize` can
  deny it like `update`.
- `POST /runs/<run>/nodes/<node>/terminal-text` accepts `poste` (the sending station). A station
  watching a node's terminal while another one pilots it receives `409 not_pilot` (with the
  pilot's Actor), and nothing is pasted. A send without a station (CLI, extension) goes through
  as before.
- `POST /settings/harnesses/{name}/refresh` re-probes a harness's catalogue even at an equal
  version, and `/ws` announces `harness_catalogue_changed`. The served catalogue carries
  `probed_at`.

## 2.33.0 · Ports without side or `repeated`

- **Pipeline format change.** A port no longer has a side (`side`) or a `repeated`: the inspector
  of an output no longer offers `L/T/R/B` or `rpt`, and its type moves into the name line. Where
  a wire starts belongs to the edge, and so does accumulation. On load, an output's `side`
  becomes a `source_anchor` without `offset` (middle of the side) on its edges, an End's `result`
  one becomes a `target_side`, and a port's `repeated` is ignored; the node-end check no longer
  looks for an output in previous iterations (a running Run whose `repeated` output was only
  written in an earlier iteration must rewrite it to finish the current iteration). The file is
  only rewritten on save: run `pdo migrate` to convert the registry (`~/.pdo/pipelines`) and the
  node library (`~/.pdo/library`); the command says, file by file, what it changed, and a second
  pass changes nothing.
- `EdgeAnchor.offset` becomes optional; `PortDef` loses `side` and `repeated`, `PortBrief` loses
  `side`. The `side` of a `PortBrief` from an earlier event log is ignored on read. Minor bump:
  every file and every Run written before can be read again without error.
- The editor now writes an edge's `repeated`: a save from the canvas used to lose it.

## 2.32.0 · Actor author of Review comments, composer autocomplete sources

- **`pdo-extension-api` 0.14.0**: new UI location `review/composer` (the Review comment composer)
  and new contribution kind `completion` (`UiContribution::completion`, `.rendering`): a trigger
  character, a suggestions function exported by the bundle, the inserted text, and optionally the
  rendering of this text in the comment. Without a contribution, the composer does not change.
  Reference: `docs/reference/extension-ui.md`.
- A Review comment, each of its replies, its resolution and its reopening record the request's
  Actor (`actor`, `resolved_by_actor`, `reopened_by_actor`), in addition to the role (`author`,
  `by`). The `review_comment_*` events carry it, with the text. Comments written before remain
  readable, without an Actor. When an extension identifies the caller of an agent session, the
  role (`manager`, node id) can be read in the session headers.

## 2.31.0 · Agent sessions and the Actor who starts them

- **Extension API 0.13.0**, non-breaking: hooks `session_env` and `session_preamble`, requested
  for any session that makes an agent act (node, Run Manager, library assistant) with the Actor
  who starts it; by default, `node_env` and `node_preamble` for a node and nothing for the
  others. Events `session_started`, `session_taken_over` and `session_ended` (`SessionEvent`), on
  `/ws` for a Run's session, once an extension is loaded.
- **One library assistant per Actor**: `POST /sessions/libassist` opens the caller's; the local
  operator keeps `pdo-libassist-shared`. Focus, save and close are the caller's.
- **Opening the assistant changes Operation**: `pipeline` × `open_assistant` (no target, outside
  any Project) replaces `session` × `create`. A rights extension that denied the assistant
  through `session` × `create` must deny the new Operation.

## 2.30.0 · A Run seen by an extension: people, Presences, cost

- **The core no longer draws a Run's creator**: neither on its row in the Runs list, nor in its
  Info tab (the "Created by" chip is gone). Without an extension, no person appears. `created_by`
  remains on the API and in the `run/info` context.
- **`pdo-extension-api` 0.12.0**, by addition: the `run/item/people` location (a Decoration on a
  Run's row, with its live Presences), `Host::presences` and `Host::run_cost` (the Info tab's
  cost). An extension written for 0.11 compiles unchanged.
- **Presences**: each tab says on `/ws` which Run it shows (`{"type": "show_run", "run_id"}`);
  the core announces `presence_arrived` and `presence_left` (filtered by the Run's read access)
  and serves `GET /runs/presences`.

## 2.29.0 · Intermediate output

- **Intermediate output**: an output port can be checked "intermediate" (the port's field
  `intermediate: true`, omitted when false). The agent fills it and updates it while working, the
  preamble lists it separately with its instruction, and the node panel row follows it during the
  Run. Writing this file emits no event: the row updates on the next refresh, at most 30 s later.
  `pdo complete` never checks it, a skip writes nothing for it.
- **New refusal at parse**: a Pipeline with an edge carrying an intermediate output is refused,
  naming the port and the edge. A Pipeline without the option does not change.
- The response of `GET /runs/{id}/nodes/{node}/io` carries `intermediate` on each port, and the
  `PortBrief` of a Run's `node_defs` carries it when true.

## 2.28.0 · On-demand node, forced skipped node, waiting for started nodes

- **On-demand node**: option `on_demand` of an `agent` or `script` node (refused on a structural
  node), carried by the library, the portable export and the Run snapshot. The runtime neither
  launches nor skips it; its play button (grayed card, node panel) goes through `node` × `start`
  and reopens a finished Run.
- **Pipeline option `wait_for_started_nodes`** (absent when `false`, the default): a Run that
  reaches `End` stays `running` as long as a node is `running`, `waiting` or `awaiting_user`,
  whether it must end or stop there (edge to `End` with `reason:`). The completion or stop of
  the last of these nodes ends the Run. The Run freezes the option at launch (field
  `wait_for_started_nodes` of `GET /runs/{id}`). For a Run that has it, `GET /runs/{id}` and
  `GET /runs` carry `waiting_for_started_nodes` (number of awaited nodes); the Run summary moves
  to version 2 and is rebuilt at startup. Without the option, a Run reopened by a play button
  ends again when its node completes, without a waiting banner.
- **A finished Run marks the untaken branches `Skipped`**, instead of leaving them pending: they
  thus keep their play button (Retry, `node` × `retry`).
- The preamble of a node launched before its upstream says the input is absent, and a script's
  `PDO_INPUT_<PORT>` is empty, instead of giving a path to a file that does not exist.
- A second `RunCompleted` on an already finished Run is no longer written.

## 2.27.0 · Pipelines validated per Project

`pdo-extension-api` stays at **0.11.0**: the `pipeline` Resource gains the verb `validate`.
Detail: `docs/reference/extension-api.md` ("The catalogue of the Resources").

- **Pipelines created, duplicated or imported after the update are test pipelines** as long as
  nobody validates them: New Run and the Trigger form only offer them behind "Show test
  pipelines". Existing Pipelines remain offered everywhere (no recorded validation = all
  Projects). A rename keeps the validation, a deletion forgets it, an export does not carry it.
- Deleting a Project removes it from the validations; a Pipeline validated for that Project only
  becomes a test Pipeline.
- API: `GET /pipelines` exposes `validation` (`{"kind":"all"}`, `{"kind":"none"}` or
  `{"kind":"projects","project_ids":[...]}`); `PUT /pipelines/{id}/validation` replaces it (`404`
  unknown Pipeline, `400` unknown Project) and broadcasts `pipeline_validation_changed`. The
  filter is the forms' one: Run creation accepts any Pipeline.
- **New verb to map** for a Rights extension: `pipeline` × `validate`. An extension that does
  not know it and denies unknown verbs now denies the Validate button.
- Tutorials: "Validate the pipeline" step in *First pipeline*; *First run* creates or reuses the
  "Tutorial" Project, files the tutorial repository in it and validates `tutorial-interactive`
  for it alone.
## 2.26.0 · Interface up to date after an absence

`pdo-extension-api` and `@pdo/extension-ui` stay at **0.11.0**, a version not yet published
on `main`: `openProbedSocket` gets the `silenceMs` option there, an addition only.

- **Reload after an absence**: each time the `/ws` stream (re)opens, when the tab is focused again,
  when the network comes back, and on the `{"type":"resync"}` frame that the daemon sends to a client
  that lost events, the interface reloads Runs, the open Run, sessions, Triggers and their pause,
  Projects, pipelines and the permitted gestures. Nothing is replayed.
- **Node terminal**: the daemon beats every 10 s on its socket (Ping + `heartbeat` frame).
  After 30 s without receiving anything, when offline, or on close, the terminal is veiled
  ("Terminal connection closed", **Reconnect** button) and reattaches by itself in the same xterm.
  Behind a reverse proxy, its read timeout must exceed the beat: see the WebSockets section of
  the guide.
- **Seeded skill `pdo-interactive` v2**: the `pdo wait-user` banner is a notification; the
  full question or result is written in the conversation before the call.

## 2.25.0 · Polish of the Run list

`pdo-extension-api` and `@pdo/extension-ui` stay at **0.11.0**, a version not yet published
on `main`: it gets the `runs/empty` location and `copyToClipboard`, additions only.

- **Empty Run list**: the `runs/empty` UI location (decorations only) is displayed under
  "No runs yet" as long as the list contains no Run. The core text does not change.
- **Copy outside HTTPS**: `copyToClipboard(text)` from `@pdo/extension-ui` is the copy used by all
  the Copy buttons of the core; on an instance served over http, it falls back to
  `execCommand("copy")`. It never rejects and returns a boolean.
- **Archived tree**: the archived section arranges Runs under their parent, like the active
  one; the "Child runs" preference and the global button apply to both. A Run whose
  parent is in the other section is a root there and carries a link to it. Archiving a parent
  always takes its finished children with it and is still refused while a child is alive: this case
  (active child under an archived parent) does not occur from the UI.

## 2.24.0 · Gestures according to Rights, stream guarded by read

`pdo-extension-api` and `@pdo/extension-ui` stay at **0.11.0**, a version not yet published
on `main`: it gets `ExtensionEvent::guarded_by`, an addition only.

- **Guarded stream for extensions**: `ExtensionEvent::guarded_by(read)` attaches to an
  event the read Operation that protects it; `/ws` only sends it to connections whose
  Actor can perform it, and sends it without the guard to no one. An `operation_applied` on an extension Resource is
  guarded by the read of its entity, in the Projects of its Operation: an extension that
  refused every Operation whatever its verb now also hides, on `/ws`, the
  `operation_applied` of its Resources.
- **Gestures according to Rights**: the Run view calls `POST /authorize` once when it opens
  for all the gestures of the Run and its nodes, and hides those that are refused; the
  rows of the Run list, their menu and the bulk actions follow the same rule. Reloaded when
  a Project changes or when an extension signals a change of Triggers. A gesture that the
  daemon refuses anyway (a Right changed in the meantime) now says so in a toast, where it said nothing before.

## 2.23.0 · File imported during a Run

`pdo-extension-api` and `@pdo/extension-ui` stay at **0.11.0**, a version not yet published
on `main`: it gets two more verbs, additions only.

- **File imported during a Run**: two new Operations on the `node` Resource,
  `import_files` and `send_text` (Resource catalogue). A Rights extension that
  enumerates the verbs of a Node must map them; otherwise they follow its default rule.
  The import counts against the same `max_attachments_mb` budget as the files attached at the launch
  of a Run, per import: behind a reverse proxy, `client_max_body_size` must follow it.

## 2.22.0 · Delivery signed by the git identity of the Node

`pdo-extension-api` stays at **0.11.0**: only the documentation of `node_env` changes. Detail:
the decision record and `docs/reference/extension-api.md` ("Git identity").

- The variables `GIT_AUTHOR_NAME`, `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_NAME` and
  `GIT_COMMITTER_EMAIL` that an extension gives to a Node are frozen on its `NodeStarted`
  (`git_identity`, these four only) and sign all its delivery: the commit
  `<node> iter-<N>: completed`, the commit of the sub-worktree of an isolated Node, its merge and the
  resolution commit in favor of the Node.
- A daemon without a git identity now delivers, provided all four are given; a missing or empty
  variable falls back to the daemon identity. Without them, nothing changes.

## 2.21.0 · Read-only driving of a Run

- **"Save" in a Run no longer writes the shared pipeline**:
  `PUT /runs/{id}/pipeline` only modifies the snapshot of the Run, neither the shared pipeline nor the
  other Runs. A Run tab opens read-only; the pencil in the bar offers "Edit
  for this run" and "Edit source pipeline". To make a change permanent: "Save > Overwrite default
  pipeline...", which warns (future Runs, Triggers that reference the pipeline,
  shared pipeline modified since the launch) then copies the whole snapshot, orphan prompts
  removed. API: `GET /runs/{id}/pipeline/overwrite-preview`,
  `POST /runs/{id}/pipeline/overwrite-default`. Overwriting requires `run` × `edit_pipeline`
  **and** `pipeline` × `update`: a Rights extension has no new verb to map.
  A Run launched before the update has no launch fingerprint: the warning says it
  cannot tell whether the shared pipeline has changed.

## 2.20.0

`pdo-extension-api` goes to **0.11.0**, and the `@pdo/extension-ui` module with it: additions
only, an extension 0.1 to 0.10 compiles and runs as is. Detail:
`docs/reference/extension-api.md`.

- **Name of a Project**: `Host::project_name(id)` gives the name of a Project, or nothing
  for an unknown id, synchronously (including from `authorize`). The daemon reads the
  Projects before serving and rereads a Project on each change, before announcing it.
- **Live Triggers**: the interface stream relays `trigger_updated` and
  `project_changed`, which it used to drop; a Trigger modified or a Project renamed elsewhere
  updates without reloading. `Host::triggers_changed()` announces a `trigger_updated` without
  `trigger_id`, and the Trigger list rereads everything.
- **Triggers read in their Project**: the Operations on a Trigger are in the
  Project of its target repository (none without a target repository). `GET /triggers`, `GET /triggers/{id}`,
  its firings and what `/ws` says about a Trigger require `trigger` × `read`. An extension that
  refused every Operation whatever its verb now also hides Triggers.

## 2.19.0 · Probed opening of WebSockets, Run Summary

`pdo-extension-api` goes to **0.10.0**: addition only, an extension 0.1 to 0.9 compiles and
runs as is (`OLDEST_COMPATIBLE_API_VERSION` stays `0.1.0`). Detail: the decision records
and `docs/reference/extension-ui.md` ("WebSockets").

- **Probed opening**: an interface WebSocket opens, or reopens, only after a
  successful HTTP probe (`GET /actors/me`); as long as it fails, the probe repeats (backoff with
  jitter, ~1 s to ~30 s), a hidden tab does not probe. This covers the event stream, the terminals and,
  through `openProbedSocket` of the `@pdo/extension-ui` module (0.10.0), the extension interfaces.
  A tab opens only one event stream, the Review page included. The terminal of a node
  reattaches by itself after a daemon restart (`reconnect: "after-drop"`); closed by the
  daemon (session ended), it stays closed.
- **Clean closes**: `/ws` and the PTY answer the Close frame of the client.
- **Log**: one line per opening, closing and refused upgrade of a WebSocket.
- **Cache-Control**: `assets/` (hashed names) `immutable`, the rest `no-cache`.
- **Run Summary**: new table `run_summaries`, rebuilt from the event log at the first
  start (and after a daemon that did not maintain it); events written in the database of a
  running instance, outside the daemon, are caught up on the next read. `GET /runs`, `GET /runs/{id}/children`
  and the access checks of a Run read it; HTTP contract unchanged. The front groups its
  refreshes (~300 ms) and no longer polls the children of a Run or the I/O of a node as long
  as the stream is open.
- The `performance` marks `ws:ouvert` (opening of the stream) and `terminal:pret` (first byte
  of a PTY) are set by the interface.

## 2.18.0 · Run creation seams and UI locations `stats/tab` and `settings/page`

`pdo-extension-api` goes to **0.9.0**: additions only, an extension 0.1 to 0.8 compiles and
runs as is (`OLDEST_COMPATIBLE_API_VERSION` stays `0.1.0`). Detail: the decision record
(amendments), `docs/reference/extension-api.md` ("The creation of a Run") and
`docs/reference/extension-ui.md`.

- **Extension data of a Run**: `POST /runs` takes `extensions` (extension id -> free
  JSON value, also in multipart). An id that is not installed answers `400` like an unknown field;
  the extension concerned validates its value (`Extension::validate_create`) after authorization and
  before any effect: a refusal answers `400` with its reason, with no Run and no event. The value is
  frozen in `RunStarted` (`extensions`) and a `retry_all` carries it over to the twin.
- **Marking before the first Node**: `Extension::on_create_with_data` receives the value
  (default: `on_create`). The attributes of a Run are now set **before** the launch of
  its first Node, for a gesture as for a Trigger fire; the twin of a `retry_all` is
  marked too (it was not before).
- **`Host::create_run(actor, NewRun)`**: an extension creates a Run on behalf of an Actor, with the
  same authorization and the same hooks as `POST /runs`.
- **CLI**: `pdo run create ... --ext <id>.<key>=<value>` (repeatable).
- **New Run**: a `run/new` section can provide a value (`SectionForm.provide`), sent
  under the id of its extension; the `run/new` context gains `input` and `name`.
- **`stats/tab`**: an extension adds a tab to the Stats rail, after Performance, rendered
  in the Stats frame; its context carries the displayed period and the Refresh counter.
- **`settings/page`**: an extension adds a whole page to Settings, one rail entry
  per contribution after "Extensions" (which still lists the `settings` Sections);
  reachable through `#/ext/<extension>/settings/page/<path>`. The Save footer of Settings is
  hidden on such a page: it saves in its own way.
- The shared module `@pdo/extension-ui` goes to `0.9.0` with the API (same major `0`).
- The test extension of the core refuses a value starting with `refuse`, marks `data.<key>`,
  traces the order marking / launch (`GET /ext/test/creations`), creates a Run through its Host
  (`POST /ext/test/runs`) and its `run/new` section provides `cle`; it also contributes the
  "Test stats" and "Exploding" tabs and the "Test settings" page.

## 2.17.1 · The core names no extension

No contract change: `pdo-extension-api` stays at **0.8.0**. Detail: the decision record.

- Doc comments (and regenerated TypeScript types), Rust and front tests,
  `docs/reference/extension-api.md`, `docs/reference/extension-ui.md` and the past entries of
  this file describe each seam for itself, with the test extensions of the core (`test`,
  `demo`, `a/panneau`, `gate`) and a sample distribution, `acme-pdo`. Same assertions,
  other data.
- A repository created from scratch signs its initial commit with its own identity (`user.name` /
  `user.email`), even when `GIT_AUTHOR_*` / `GIT_COMMITTER_*` variables are inherited.

## 2.17.0 · Identity and rights seams

`pdo-extension-api` goes to **0.8.0**: additions only, an extension 0.1 to 0.7 compiles and
runs as is (`OLDEST_COMPATIBLE_API_VERSION` stays `0.1.0`). Detail: the decision record
(amendments) and `docs/reference/extension-api.md`.

- **Projects of an Operation**: an `Operation` carries `projects` (empty: outside any Project).
  The core fills it in: a Run, its nodes, its sessions and its Review comments are in the
  Project that owns the primary repository of the Run; a Project in itself; a repository in its
  Project; the rest outside any Project. On the wire (`/ws`, `on_event`), an Operation gains
  `"projects": [...]`. An extension fills `projects` for its own Resources. A repository
  written another way (`/repo/`, `/repo/.`, a link to `/repo`) stays in the Project of `/repo`.
- **Resource catalogue**: the `Manifest` declares the Resources of an extension
  (`with_resource(ResourceDeclaration)`); `GET /resources` and `Host::catalogue()` return the
  19 Resources of the core (label, help, verbs) then those of the extensions.
- `Runs::authorize`, `Review::authorize` and the session use cases that authorize become
  `async` (they read the Project of a Run); these workspace-internal APIs are not in the
  contract.
- **Run creator**: `RunStarted` freezes `created_by` (the Actor of `run` × `create`, the Trigger
  for a fire) and, for a triggered Run, `trigger_editor` (the Last editor of the Trigger). Both
  are in `GET /runs/<id>`; `created_by` also in `GET /runs`. The Info tab of a Run
  displays "Created by" (a Trigger by its name). A Trigger stores `last_editor` (column added to `triggers`), updated
  on each creation and `PATCH`, displayed in its detail.
- **Node launch**: new hooks `Extension::node_env` (variables of an agent or a
  script, host and sandbox, resume included; a core variable is never overwritten) and
  `Extension::node_preamble` (text at the head of the preamble of an agent). `NodeLaunch` gives them the
  Run, the Node, the creator, the Trigger and its last editor, the Project.
- **`CLAUDE_CONFIG_DIR`** provided by an extension: frozen on the `NodeStarted`
  (`claude_config_dir`), the cost and the liveness of the NodeRun read its transcripts below it.
- **Suspended Trigger**: hook `Extension::trigger_suspension`. A suspended Trigger no longer fires
  (`skipped-suspended` in its history, `409` on "Run now", which names the Trigger and the reason); `GET /triggers` returns it with
  `suspension: {extension, reason}`, the UI shows it with the switch off, an amber
  "suspended" chip (which moves under the name when the column is narrow, and truncates on hover rather than
  going under the actions), the reason in a tooltip and
  in the detail.
- Extension context: `trigger/item` and `trigger/item/menu` receive `last_editor` and
  `suspension`; `run/info` receives `created_by` and `trigger_editor`.
- The test extension of the core (the demo daemon of the Feature Paths) learns to inject
  variables (`PDO_TEST_NODE_ENV`, `PUT /ext/test/launch`), a preamble
  (`PDO_TEST_NODE_PREAMBLE`) and to suspend a Trigger (`PUT /ext/test/suspensions`).
- **Authorized reads**: new verb `read` (`Verb::Read`). Listing and viewing a Run
  (every `GET /runs/{id}...` read), listing and viewing a Project, browsing the disk
  (`GET /fs/browse`, `repository` × `read`) go through the Operation authorization: when refused, an
  entity disappears from the lists, its detail answers `403`. `/ws` relays to a connection only the
  events of the Runs its Actor can read (creation included; a `trigger_fired` arrives there without
  the `run_id` of an unreadable Run). **Breaking for an extension** that refused every
  Operation without looking at the verb: it now also hides Runs and Projects.
- **Authorization question**: `POST /authorize {"operations": [...]}` returns one decision
  per Operation without executing anything; an `Operation` deserializes. The New Run form uses it
  (magnifier hidden, repositories grouped by permitted Project, "N Project(s) hidden", "New Run" disabled
  when no Project allows it, question asked again every 15 s and when the window regains focus
  as long as it is, prefill limited to the proposed repositories); the `run/new` context gains
  `targetProject`. `GET /repos/recent` now lists only the repositories of readable Runs. Measured:
  500 Runs listed in ~35 ms (optimized build) with an extension that authorizes.
- **Admission of a request** (`Extension::admit`): an extension can refuse (`401`
  `unauthenticated`) or redirect to its login page a request that no extension
  identified, on all routes, `/ws` and PTYs included, never on the interface files.
  The interface follows the redirect before rendering anything (`next=` brings back
  the deep link, or the open Run when the session is lost along the way). Without an extension
  that asks for it, nothing changes.
- **`PDO_TOKEN`**: every CLI command that talks to the daemon sends it as
  `Authorization: Bearer`. New command `pdo run list [--json]`. An admission refusal reads
  in the same words everywhere, `pdo run create` included.
- **Display name of an Actor** (`Extension::display_name`, `Host::display_name`,
  `GET /actors/me`, `POST /actors/display`, `useCurrentActor` / `useActorDisplay` of the shared
  module); the audit log (`GET /audit`) returns `actor` and `actor_display` (column `actor`
  added to `audit_log`, without backfill: old rows have no Actor); the row of a
  Run names its creator when an extension names it.
- New UI location `topbar/account` (Decoration, after Settings) for the avatar menu.
- New top-level routes `/actors/*`: a reverse proxy that filters by prefix must
  let them through.

## 2.16.0 · Deep link to a Run, core factory out of GitHub issues

No crate change: `pdo-extension-api` stays at **0.7.0**. No daemon change.

- `#/runs/<run_id>` is a core deep link: following it closes the open extension page,
  selects the Run in the list and opens its detail. It works from the address bar, a markdown
  link, a page that writes `location.hash`, and `CommandHost.open`, which accepts it in addition
  to `#/ext/...`. An unknown Run shows an error toast and changes nothing. Reference:
  `docs/reference/extension-ui.md`, "Toward a Run".
- The core factory leaves GitHub issues: its business and technical tracking moves into a
  tool of the instance (dev tooling, `docs/agents/`), no more `gh issue` or `Closes` references
  for new work. GitHub issues still open stay there until they are closed.

## 2.15.0 · Overview tour, on a real Run of script nodes

No API change: `pdo-extension-api` stays at **0.7.0**. No daemon change.

- New *Overview* tour, first in the welcome modal and in Settings > Tutorials;
  the full tour chains *Overview* -> *First run* -> *First pipeline*. It works without a harness.
- The intro card prepares the training repository, the `tutorial-overview` pipeline (layout
  of `implement-review`, `script` nodes), a sample Trigger whose guard always refuses,
  and a Run awaited until `completed`; replaying reuses the last finished, non-archived Run. *Start*
  stays inactive until then.
- A 17-step visit, including 7 gestures that only advance on the observed state: Run, implementer
  (outputs, frozen terminal), edge reviewer -> End, Start, real archiving (skippable), Triggers,
  Pipelines. Settings and Stats are highlighted without being opened. The canvas is read-only
  during the tour.
- The sample Trigger is deleted on any exit from the tour (end, abandon, chaining of the full
  tour); a cleanup failure is reported on the displayed card. The pipeline and the Run stay.
- The third Happy Path now starts with *Overview*.

## 2.14.0 · Pipeline info as the only metadata surface, right panel collapsed

No API change: `pdo-extension-api` stays at **0.7.0**.

- Pipeline info (`i` in the toolbar) becomes the only surface for the metadata of a pipeline.
  On a template, the Info tab shows Identity (Name, Version, Prompt required), Variables,
  Canvas (Global / S / M / L grid) and Stats; each change marks the tab unsaved, can be
  undone, appears in the YAML and is written on Save. On a Run, active or archived,
  the same values are read-only. The fake "Description" block disappears.
- Removed: the Pipeline Inspector. An empty selection on a template shows nothing on the right.
- The right panel collapses when it has nothing to show (template with no selection and
  Pipeline info closed, home with no tab): the canvas takes the full width and the handle is
  hidden. It reopens at once at the last chosen width as soon as some content asks for it; the
  collapse never overwrites the persisted width. No manual collapse. A Run with no selection keeps
  its panel, an archived Run its "Run archived" state.

## 2.13.0 · Provisioning block collapsed, explained and diagnosable

No API change: `pdo-extension-api` stays at **0.7.0**.

- The Provisioning block is collapsed by default where it is secondary (New Run, project
  edit, inspector of an isolated node, detail of a running node). It stays expanded in
  Settings > Sandbox & worktrees. Collapsed, its header summarizes the rules
  (`N inherited · M at this level`, or `none`) and a line explains what provisioning is.
- Each mode (Copy, Hardlink, Symlink) and the level bar carry a tooltip.
- A mode conflict or a preview error reopens the block by itself, and it no longer collapses as long
  as the problem remains. In New Run, the disabled Launch button explains why.
- Removed: the "Configure worktree provisioning..." button of project edit and the
  "Configure / Hide provisioning" toggle of the node inspector, replaced by the collapsible block.

## 2.12.0 · Merge node removed, convergence is carried by any node

No API change: `pdo-extension-api` stays at **0.7.0**. The Merge node is removed.

- The `merge` node type disappears from the editor, the model and the runtime. Convergence is
  carried by **any node**: connect several edges to an `agent`, it waits until each branch
  has fired or is dead, receives only the branches that fired and finds their code on the branch of the
  Run. The toolbar no longer has a Merge button.
- A YAML that still contains `type: merge` loads: the node becomes an isolated `agent`, with the
  ordinary "unknown node type" warning, and keeps its `branches` / `merged` ports. No alias, no
  `pdo migrate` rule.
- Only behavior difference: a convergence node whose branches are all dead is
  now skipped (the old Merge was excluded from auto-skip).
- The automatic merge resolver, dead in production since an earlier decision, is removed (`merge-resolver`
  prompt, `merge_resolution_failed` / `merge_resolver_*` refusals, "fan-out without
  Merge" lint, Merge advice of the importer). The TypeScript contract loses `MergeResolverInfo` and the
  `merge_resolver` field of `RunState`. The `MergeResolver*` events of old Runs stay
  readable: these Runs reopen, are costed and keep their Infrastructure row in Stats.
- A merge-back conflict puts the node in Interrupted; its banner now says "Merge-back
  conflict" instead of "Session died".
- Canvas: an auto edge that leaves on the right toward a target located behind (typically the
  output without `side` of an old Merge, above its End) no longer crosses its source card.
  It leaves through a leg on the output side and goes around the card.

## 2.11.0 · Leaving a terminal writes nothing to it, node terminal enlarged in an overlay

No API change: `pdo-extension-api` stays at **0.7.0**. Closing a terminal (switching
node, closing the run Shell) no longer writes anything into the tmux session: the Claude Code input
in progress stays intact on one line and a detached shell survives.
"Expand terminal" opens the enlarged terminal: the same session, without remounting, in an overlay
16 px from the edges on a darkened background, with a name · iteration · status bar, a frame in the color of
the status and the compact completion gestures in `awaiting_user`. You leave it with Minimize, Esc
outside the terminal or a click on the background; the enlarged state is never persisted.

## 2.10.1 · Closable secondary panel, modals bounded to the window

No API change: `pdo-extension-api` stays at **0.7.0**. The secondary panel of the
full-window shell (Stats > Cost > Pricing details, Settings > Skills bank) opens
under the header, which stays visible, with a title, the Esc hint and a ✕. "Pricing details"
becomes a toggle. The Edit project, agent profile, loops destruction and
tab closing modals are bounded to 85% of the window height: title and actions stay
visible, only the body scrolls.

## 2.10.0 · One-click copy of the raw content of an output

No API change: `pdo-extension-api` stays at **0.7.0**. In the detail of a node, a
"Copy raw file" button appears on the port row of an output (hover or keyboard focus) and
in the header of the artifact modal. It copies the raw file of the displayed iteration
(frontmatter included, markdown not rendered, source for an html output), including on an
archived Run, and displays "Copied!" or "Copy failed" with the reason in a tooltip. No button on
image outputs (ported from core 1.114.0).

## 2.9.0 · Editor: edge by drag only, Assistant and Info exclusive

No API change: `pdo-extension-api` stays at **0.7.0**. Gesture change on the editing
canvas: an edge is now born only from a drag from the border of a
node, now 4.5 px thick. Clicking a border then another node no longer connects anything: the
click selects the node. On a template, the "agent" glyph and `i` of the toolbar are
exclusive and follow the displayed tab of the Pipeline info panel.

## 2.8.0 · README media configurable by a config

No API change: `pdo-extension-api` stays at **0.7.0**. The README media tooling
is set by a config (binary of the demo instance, Scenes, fixture,
seeding, selection, destination, Playwright resolution): another repo calls it from
a checkout of the core, `make readme-media CONFIG=<file>` then
`make readme-media-publish CONFIG=<file>` (reference: `scripts/readme-media/README.md`).
The core goes through its own config: its commands and its published media do not change.
`make readme-media-export` / `-import` stay specific to the core and refuse a third-party config.

## 2.7.0 · Location catalogue: tabs, sections, decorations and filters

`pdo-extension-api` goes to **0.7.0**, by addition: an extension written for 0.1 to 0.6 compiles
and runs unchanged (see the amended decision record; reference: `docs/reference/extension-ui.md`).

- **Tabs**: `node/detail`, `trigger/detail`, `skill/detail`.
- **Sections**: `project/edit` (at creation as at editing of a Project), `run/new`,
  `node/config`, `pipeline/config`, `run/info`. A Section of `project/edit` or of `run/new`
  receives `form` (`SectionForm`): it keeps a draft and applies it in `onSave`, called
  after the host Save with the saved entity (its id and its Attributes included);
  `onCancel` on cancel.
- **Decorations**: `run/item` (line 2 of the right column), `trigger/item` (line 3,
  under the pipeline name), `pipeline/item`, `canvas/node`, `port/item`, `review/file` (which also accepts the Actions of 2.6.0), `statusbar`.
  Without a contribution, nothing is rendered.
- **List filters**: `triggers/filter`, `pipelines/filter`, `projects/filter` (above the
  Run and Trigger lists, grouped by Project, behind a "Project" label). A
  filter receives `label`, the declared label of its contribution.
- **0.1 slots**: `ListFilter` of Triggers, pipelines and Projects, `DetailTab` of a node, a
  Trigger, a skill and a Project are now rendered (converted to these locations).
- The tab bar of the info panel of a Run scrolls instead of overflowing.

## 2.6.0 · Action locations, "⋯" row menus, core menus on the shared `DropdownMenu`

`pdo-extension-api` goes to **0.6.0**, by addition: an extension written for 0.1 to 0.5 compiles
and runs unchanged (see the amended decision record; reference: `docs/reference/extension-ui.md`).

- **Fourteen Action locations**: `runs/header`, `run/item/menu`, `runs/bulk`, `run/toolbar`,
  `canvas/node/menu`, `canvas/edge/menu`, `node/toolbar`, `trigger/item/menu`,
  `pipeline/item/menu`, `pipelines/header`, `tab/menu`, `review/toolbar`, `review/file`,
  `skill/menu`. Each passes on, in addition to the selected Run and its Project, what is at stake
  there (`entity`, `selection`, `pipeline`, `review`).
- **"⋯" menu** on Run, Trigger and Pipeline rows: the verbs of the row, one
  group per extension, then the destructive entry.
- **Context menus** of the canvas, the tab bar and the skills tree on the
  shared `DropdownMenu`, same entries and same behavior; a disabled entry there is
  `aria-disabled` (keyboard focusable) instead of a native `disabled`.

## 2.5.1 · Fix: the v2.5.0 tag does not compile

The merge of a change into `main` (v2.5.0) called `self.registered` instead of
`self.registry.registered` in `Extensions::skills` (`pdo-kernel`): the crate did not
compile, so neither did any consumer of the tag. No API change:
`pdo-extension-api` stays at **0.5.0**. Pin `v2.5.1`, never `v2.5.0`.

## 2.5.0 · Agent surface: `pdo ext <id>` and extension skills

`pdo-extension-api` goes to **0.5.0**, by addition: an extension written for 0.1 to 0.4
compiles and runs unchanged if it does not use the new hooks
(see the amended decision record).

- **`pdo ext <id> <args...>`**: the CLI of an extension, relayed by the daemon (`POST
  /ext-cli/<id>`). Arguments and flags as is, standard input (pipe or file only),
  working directory, and identity of the node session: the extension sees `Actor::Agent{run, node}`
  from a session, the local Operator otherwise. Stdout and stderr come back byte for byte.
  Codes: those of the extension; `1` daemon unreachable or extension failing; `127` no
  extension `<id>`, or no CLI. `pdo ext` alone lists the extensions that have one.
- **Hooks `cli()` / `run_cli()`** (`CliSpec`, `CliInvocation`, `CliOutput`, `EXIT_NO_CLI`) and
  **`skills()`** (`ExtensionSkill`, `SkillFile`), neutral by default. `GET /ext` carries a `cli`
  field (`{summary}`) for each extension that declares one.
- **Extension skills**: seeded at each start in the Skills bank, in a folder
  named after the extension, under the id `ext-<extension>-<name>`, locked and marked
  `extension: {id, version}` (badge "Extension `<id>`" and version in the detail). Rewritten
  when the version of the extension or their content changes, removed when it no longer provides them,
  delivered to worktrees like any selected skill. Two additive columns on
  `skills` (`extension`, `extension_version`): an existing database opens as is.
- `pdo complete`, `pdo ext` and the whole agent CLI still do not build the extensions.

## 2.4.0 · UI locations hosted by an extension

`pdo-extension-api` goes to **0.4.0**, by addition: an extension written for 0.1, 0.2 or 0.3
compiles and runs unchanged (see the amended decision record; reference: `docs/reference/extension-ui.md`
§ *Hosted locations*).

- **Hosted locations** (`HostedLocation`, `UiContributions::host`): an extension declares
  its own locations, `<id>/<name>`, with the accepted contribution type (`UiElementKind`)
  and the shape of their context. Others contribute to them through `UiLocation::Hosted("<id>/<name>")`.
  A contribution to the location of an absent extension is ignored.
- **Shared module `@pdo/extension-ui`**, in the import map of the front next to React:
  `useHostedContributions`, `HostedContribution`, `HostedContributions`, `runHostedCommand`. A
  bundle that imports it declares so (`UiContributions::importing_ui_module`); another major
  is not loaded, with a banner.
- **Wire of `GET /ext`**: `ui.locations` and `ui.ui_module_major` are added.
## 2.3.0 · Interoperability: extension resource and Host

`pdo-extension-api` moves to **0.3.0**. An extension routes its own mutations through the core's
mechanisms, so that two extensions installed together interoperate without naming each other.

- **`ResourceKind::Extension { extension, kind }`** (`ResourceKind::extension("test", "note")`),
  named `test/note` on the wire. Core resources keep their names (`agent_profile`...).
- **`Host`**, in `ExtensionContext::host` at `start`: `authorize` (all extensions, the emitting
  one included; a panic denies), `publish(ExtensionEvent)` (on `/ws` and to the other
  extensions, envelope `{"type": "extension_event", "extension", "name", "payload"}`),
  `applied(OperationApplied)` after a successful mutation, `on_create` (the Attributes of the other
  extensions, prefixed, to be stored by the extension). `NeutralHost` for an extension's tests.
- **`Denied`** and `OPERATION_REFUSED` move into the API (`Authorization::into_result`): an
  extension answers its denials with the core's `403`.
- **`OperationApplied` is broadcast on `/ws`** as soon as an extension is loaded. Without an
  extension, `/ws` does not change.

### Breaking for an extension (0.2 -> 0.3)

- `ResourceKind` is no longer `Copy`: clone where a copy used to be enough (`.clone()`, `.cloned()`).
  Its serialization is now written by hand; the names of the core resources do not change.
- `ExtensionContext` carries a `host` field and no longer implements its traits through `derive`
  (same behavior, equality included). `ExtensionContext::new(data_dir)` remains valid.
- An extension that did not rely on `Copy` compiles unchanged and
  is still accepted: `OLDEST_COMPATIBLE_API_VERSION` stays at `0.1.0`, since the breakage only
  affects compilation.

## 2.2.0 · UI location catalog, Commands, `when`, `topbar/end`, deep links

`pdo-extension-api` moves to **0.2.0**, by addition: an extension written for 0.1 compiles and
runs unchanged (reference: `docs/reference/extension-ui.md`).

- **Catalog of named locations** (`UiLocation`): `topbar/start`, `topbar/end`, `settings`,
  `runs/filter`, `run/detail`. An extension declares `UiContribution`s there (Page, Action,
  Tab, Section, Decoration, list filter) through `UiContributions::contribute`. The four
  0.1 slots (`UiSlot`) are still accepted and are converted to their location.
- **Commands** (`UiCommand`, `UiContributions::command`) and **`when` clauses** (`When`).
- **Context**: every component receives `context`, with the selected Run and its Project.
- **`topbar/end`**: icons before Stats, full-screen Page without a rail; `FullWindowShell` has an
  optional rail.
- **Deep links** `#/ext/<id>/<location>/<path>`, clickable in all markdown renderings of the
  core.
- **API compatibility**: the API declares `OLDEST_COMPATIBLE_API_VERSION`; the daemon accepts an
  extension that requires a version between this one (0.1.0) and its own, instead of only the same
  minor in 0.x.
- **Wire format of `GET /ext`**: `ui.slots` becomes `ui.contributions` (the 0.1 slots already
  converted) and `ui.commands`. Only the front end of the same binary read it.

## 2.1.0 · Third-party distributions: `main_with`, prebuilt frontend, update channel, 404 under `/ext`

Seams for third-party distributions. Backward-compatible addition
to the contract of `crates/pdo`: the CLI, its exit codes and the daemon do not
change (`--help` output identical for every subcommand). `pdo-extension-api` stays
at 0.1.1.

### `pdo::main_with(extensions)`

- **`pdo::main_with(extensions)`**, covered by semver alongside `serve`, `Config` and
  `Daemon`: command-line parsing, dispatch, exit code. The vanilla binary is now just
  `pdo::main_with(Vec::new)`. A distribution writes the same `main` with its extension factory
  and depends only on `pdo-daemon` and `pdo-extension-api`: no more copied dispatch, no more
  crates outside semver to pin.
- **`pdo::main_with_config(extensions, configure)`**: same, with `configure` applied to the
  `Config` of `pdo daemon` before `serve`. This is how a distribution declares its
  `ReleaseChannel`.
- The factory (`impl FnOnce() -> Vec<Box<dyn Extension>>`) is called only by `pdo daemon` and
  `pdo service`, once. The agent CLI (`complete`, `fail`, `wait-user`, `run create`...) never
  builds the extensions.
- **`pdo service` goes through the binary's extensions**: `install` and
  `uninstall` are subject to their Operation authorization. Without an extension, nothing changes.
- The exit codes of `pdo wait-user` (`3`) and `pdo run wait` (`2`) now have their tests
  at the binary level, like those of `pdo complete`.

### Embedded frontend without Node on the distribution side

- `crates/pdo/build.rs` builds the frontend into `$OUT_DIR/frontend-dist`, never again into
  `frontend/dist` nor into the cargo checkout. **`PDO_FRONTEND_DIST=<absolute path>`** embeds an
  already built `dist/`, without Node or pnpm: this is the path for a git tag dependency.
- Without `frontend/node_modules` or `PDO_FRONTEND_DIST`, the build fails with a message that names
  both remedies, instead of relying on pnpm's auto-install.
- **Breaking for core development**: `PDO_SKIP_FRONTEND_BUILD` (non-empty value) no longer embeds
  `frontend/dist`, but what `OUT_DIR` already contains. To embed `frontend/dist`, use
  `PDO_FRONTEND_DIST=$PWD/frontend/dist`. A release build refuses an empty frontend.

### `/ext/<id>` of an absent extension answers 404

- The whole `/ext/` prefix answers a JSON `404` when the extension is not loaded or does not serve
  a route (`{"error":"extension_not_found","message":...,"id":...}`), whatever the method,
  instead of the SPA's HTML with `200`. A path that a loaded extension does not serve answers
  `{"error":"not_found",...}` (the old body `{"error":"not found"}` is gone).

### Configurable update channel

- **`Config::with_release_channel(ReleaseChannel { name, installed_version, source_url,
  upgrade_command })`**, covered by semver: a distribution declares its source, its version and
  its upgrade command. Without a command, Update is refused (`409`); without a source, no
  check is made.
- Vanilla v2 no longer pointed to itself: the source and the installer targeted the v1 repository,
  and Update ran the v1 formula. The Homebrew command becomes `brew update && brew upgrade
  Loulen/pdo-v2/pdo-v2`, and **no check is made by default** as long as `PDO-v2` does not
  publish releases (`PDO_UPDATE_SOURCE_URL` remains the override).
- `GET /update` adds `channel_name` and `core_version`; `source`, `source_url` and
  `manual_command` can be `null`. The Update button is offered only if a newer version is known
  and the daemon would accept it.

## 2.0.0 · PDO v2: extensible architecture

First number of the **PDO v2** line, which lives in the private repository `Loulen/PDO-v2` and
is installed with the `pdo-v2` formula (tap `Loulen/homebrew-pdo-v2`), next to PDO v1 which stays
on the 1.x line of the public repository. No code change compared to 1.112.1: this major bump
marks the split of the two lines and the whole story, whose entries 1.109.1 to
1.112.1 below give the detail.

- The daemon is a hexagonal modular monolith: twelve context crates, `pdo-kernel`,
  `pdo-extension-api` (extension API 0.1, its own semver) and the composition root `crates/pdo`.
- The story's issues were recreated in `Loulen/PDO-v2` under new numbers. Commit messages and the
  entries below keep the old numbers.
- Only breaking point for the operator, already noted in 1.112.1: `RUST_LOG` targets in
  `pdo_daemon...` no longer match anything (see `docs/reference/runbook.md`).

## 1.112.1 · Contract: legacy crate, snapshot suite and ratchet removed

Refactor with no change visible to the operator: the HTTP/WS contract does not change. The
temporary snapshot suite was run one last time, green, on the final tree before being
removed. Only change to note: **`RUST_LOG` targets in `pdo_daemon...` no longer match
anything.** The old target -> new target table is in
[`docs/reference/runbook.md`](docs/reference/runbook.md). The default filter goes from
`pdo_daemon=info,info` to `info`, which comes to the same thing.

- The legacy crate (`crates/pdo-daemon`, package `pdo-legacy`) no longer exists. Only the
  twelve context crates, `pdo-kernel`, `pdo-extension-api` and the composition root
  `crates/pdo` remain. The remainder was distributed as follows:
  - into the composition root: daemon startup (`src/daemon/`: base, fix-ups, background loops,
    handle and its test seams), the wiring of each context (`src/contexts/`, one
    file per context), the CLI (`src/cli/`), the embedded SPA (`src/spa.rs`, and the `build.rs`
    that builds the front end), and the ports that read several contexts (`src/ports/`: the
    Run facts of the session context, the mounts that an archiving releases, the Runs seen by the
    platform, the Trigger fires counted by Stats). The cyclic global state (`AppState`)
    is gone: a context wired after the port that reads it is reached through a `Late` handle;
  - into `pdo-run`: the Runs that use a pipeline (`adapters/pipeline_runs.rs`);
  - into `pdo-settings`: who names a skill, who names a staging profile, and the real type of
    what a Project carries (`adapters/contexts/`).
- The `crates/pdo/tests/snapshots_temporary/` suite (8 scenarios and the test of its masks),
  `scripts/layout-ratchet.sh` and its CI step are removed, as is the `insta` dependency.
- Tests: no tier 4 test lost. The internal tests of the legacy crate move into the
  composition root, against the contexts wired the way the daemon wires them on an in-memory
  database (`contexts::testing`): declared wait, pane, `/sessions` gauges, reaper doctrine,
  historical `stale` Run (`ports/session/`), CLI (`cli/`), nested posture and relaunch command
  (`daemon/env.rs`), announced URL (`daemon/origins.rs`), SPA (`spa.rs`), Trigger fires
  (`ports/trigger_fires.rs`); the type of the Project settings moves into `pdo-settings`. The two
  service health tests no longer force the supervisor (the probe reads it from the
  environment): they check that the relayed value is the platform's. The architecture test
  now checks that it covers exactly the twelve contexts.
- The baseline of the 400-line test is empty. These were split: `App.tsx` (state hooks and
  panels of `app/`), `NodeInspector` (sections under `pipeline/components/nodeInspector/`),
  `EdgeDetailPanel`, `OrthogonalEdge`, `editNodeDerivation`, `anchorSide`, `serializePipeline`,
  and the tours (`lib/tour.ts`, `lib/tours/*`, `TourCards`, `useTour`); the `lib.rs` of the
  legacy crate was dissolved.
- Front end: the old flat folder `frontend/src/components/` is gone. The pipeline editor
  joins `pipeline/components/`, the tours `app/tour/`, the left panel `app/`, the generic
  components `shared/ui/` (`FullWindowShell`, `SelectControl`, `ConfirmDeleteModal`,
  `ImageLightbox`, `MermaidDiagram`, `ThemeSelect`), `ServiceHealthIndicator` `platform/` and
  `AgentControl` `settings/`.
- Docs: `docs/agents/module-layout.md` describes the final tree (the "during the migration"
  section is removed), `CONTRIBUTING.md` says where the code lives, the runbook is new
  (`docs/reference/runbook.md`), and the Vite proxy says where the router lives.
- Playwright specs: 45 of them were already failing on the integration branch (same
  list before and after this ticket). They pass again, with no product change except one
  fix:
  - the harness: the "Library" tab of the left panel has been called "Pipelines" for a while,
    and the welcome modal of the guided tour, which any database without a Run displays, is marked
    as already offered (`storageState` of `playwright.config.ts`);
  - specs that followed an old UI: the header of a branch group carries its
    counter, the attachments field no longer has an `accept` attribute, the Pipeline Manager
    starts on demand, the YAML tab shows the saved document, the control line of the
    review is chosen in the README as it is;
  - a fix: an automatic edge between two cards in a column left through the
    right side and went back through its source card; drawn above the nodes, it
    captured the click on the node name. It now goes around its source card through the shortest
    corridor (automatic routes only, nothing is persisted).

## 1.112.0 · Extension API 0.1.1: entity Attributes, events, `/ext/` routes and UI locations

Feature addition, backward-compatible: without an extension, the HTTP/WS contract does not change
(identical temporary snapshots, no UI element added). The only additions are those
opened by the extension API.

- **Entity attributes.** When a Run, a Project, an agent profile, a Trigger or a library
  pipeline is created, extensions set their attributes
  (`on_create`), prefixed by their id (`<id>/<key>`) and stored outside the event log (table
  `entity_attributes`). They are returned with the entity (`attributes`, absent when empty), and
  `GET /runs`, `/projects`, `/settings/agent-profiles`, `/triggers` and `/pipelines` accept
  `?attr.<id>/<key>=<value>`.
- **Events.** `on_event` receives the exact JSON of `/ws`, plus `operation_applied`
  (`{actor, operation, entity}`) after every authorized and successful mutation. Delivery is
  asynchronous and isolated: one thread and one bounded queue per extension, so that a
  slow or panicking extension never delays or blocks the core.
- **Routes and data.** An extension's routes are mounted under `/ext/<id>/` (prefix
  added to the Vite proxy); `GET /ext` lists the extensions and their UI contributions. Each
  extension receives its data folder `~/.pdo/extensions/<id>/` (new `start` hook).
- **UI locations** (`frontend/src/shared/extensions/`): navigation entry (top bar),
  settings panel ("Extensions" entry of Settings), Run list filter,
  Run detail tab. The front end imports the extension's ES bundle at runtime and shares
  its React with it through an import map; a bundle of another React major is not loaded and
  a banner reports it.
- `pdo-extension-api` moves to 0.1.1 (backward-compatible additions: `start`/`ExtensionContext`,
  `UiContributions` and its `UiSlot`s, `OperationApplied`).

## 1.111.15 · `settings` context: instance configuration hub dissolved, agent profiles

Refactor with no change visible to the operator: the HTTP/WS contract does not change (HTTP
and WS snapshots identical; `GET/PUT /settings` and `/settings/agent-profiles*` answer as
before, byte for byte, without an extension).

- The `instance_config` hub is dissolved: each context owns its instance defaults (environment
  variable, built-in value, `stored -> env -> default` resolver and disclosure on the
  page) in its own `adapters/instance_defaults.rs`: `pdo-run` (session cap,
  auto-completion, naming, `auto_fail`, manager, attachment budget), `pdo-session` (reaper and
  assistant TTL, default model and harness), `pdo-trigger` (guard timeout),
  `pdo-review`, `pdo-platform`, `pdo-sandbox` (default sandbox, staging profiles, Docker).
  The kernel gains the common shape of this disclosure (`instance_default::Disclosed`).
- The context leaves `pdo-legacy` for `crates/pdo-settings`: it keeps the stored tier (the
  singleton row) and assembles the page from the contexts' sections. It depends on the other
  contexts, never the reverse; it implements the ports through which the upstream contexts read
  their settings (`InstanceSettings`, `ReviewSettings`, `TriggerSettings`,
  `UpdateCheckSetting`), wired by the composition root.
- Each mutation is a use case that receives the Actor and first consults the Operation
  authorization: editing the settings (`instance_settings` x `update`), creating, editing
  and deleting an agent profile (`agent_profile` x `create` / `update` / `delete`).
  The startup warning about removed sandbox settings and the preheating of the harness
  catalogs are daemon transitions and ask for nothing.
- Tests: use cases against in-memory ports (tier 2) replace the `oneshot` tests of the
  legacy crate (`/settings`); the store tests (`instance_config`, `agent_profile`) and the
  page tests through the context's router move to tier 3 (`crates/pdo-settings/tests/adapters/`).
  The coverage of extension denials extends to the four mutation routes of the context. The
  legacy crate's router no longer declares any route.
- The `RUST_LOG` targets change with the code: `pdo_daemon` (settings handlers,
  startup warning) becomes `pdo_settings::application` (`::boot`,
  `::agent_profiles::read`...).
- Front end: the Settings surface (split by section under 400 lines), the agent profiles panel and modal,
  their stores, models and API move into `frontend/src/settings/`.

## 1.111.14 · `trigger` context: cron, guard, fires

Refactor with no change visible to the operator: the HTTP/WS contract does not change (HTTP
and WS snapshots identical; `/triggers*` answers as before, byte for byte, without an extension).

- Triggers leave `pdo-legacy` for `pdo-trigger`: the Trigger and its history, the cron,
  the next fire, the fire decision and the plan of a tick, the guard bounds in
  `domain/`; one use case per gesture in `application/`; SQLite, `sh`, the heartbeat, the routes
  and what the context reads from the others in `adapters/`.
- Each mutation first consults the Operation authorization: creation, editing, deletion
  (`trigger` x `create` / `update` / `delete`), global pause (`trigger` x `pause`), guard
  dry run (`trigger` x `test_guard`). A fire is an Operation (`trigger` x `fire`): "Run now"
  requests it with the request's Actor (denial: `403 operation_refused` before any effect), a
  tick with the `Trigger` Actor (denial: no Run, the slot is consumed, an `error` row in the
  history carries the reason). Deciding that a Trigger is due asks for nothing.
- `GET /stale/health` is the Runs liveness sweep and stays in `pdo-run`.
- Tests: use cases against in-memory ports (tier 2) replace the `oneshot` tests of the
  legacy crate (`/triggers*` routes: creation and audit, repoint, `target_repo` refused, pause,
  deletion, guard dry run); the store tests (`trigger_store`) and the pre-cut fetch
  move to tier 3 (`crates/pdo-trigger/tests/adapters/`); the guard timeout precedence
  becomes a pure test, without environment mutation. The coverage of extension denials
  extends to the six Trigger mutation routes, and a tier 4 test proves that a cron fire
  asks for authorization as the `Trigger` Actor.
- The `RUST_LOG` targets change with the code: `pdo_daemon` (Trigger handlers and tick)
  becomes `pdo_trigger::application` (`::fire`, `::fire::tick`...), `pdo_daemon::guard_runner`
  becomes `pdo_trigger::adapters::guard_shell`.
- Front end: the Triggers tab, the detail panel, the guard verdict and output, the cron presets
  and their API move into `frontend/src/trigger/`, split under 400 lines per file.

## 1.111.13 · `stats` context: Overview, Cost, Performance, absorptions and price sync

Refactor with no change visible to the operator: the HTTP/WS contract does not change (HTTP
and WS snapshots identical; `/stats/overview`, `/stats/cost`, `/stats/performance`,
`/stats/absorptions`, `/stats/absorptions/member` and `/settings/cost-prices/sync` answer
as before, byte for byte, without an extension).

- The context leaves `pdo-legacy` for `crates/pdo-stats`: the three folds and their
  accumulators, the R-7 median and Tukey fences, the absorption rules (keys, resolution
  order, frozen scope, cascade of a removal) and the normalization of the price source
  are pure domain. The absorption rules of the decision records do not change.
- The aggregations read the event journal through the ports of the `run` context (`EventStore`
  and the new `EventWindows`, whose SQLite adapter carries the indexed queries), never
  the table directly. The absorptions store no longer reads the `events` table: a Pipeline's
  history is supplied to it by these ports before the write, which remains a transaction.
- Each mutation is a use case that receives the Actor and first consults the Operation
  authorization: Combine (`stats_absorption` x `create`), Uncombine (`stats_absorption` x
  `delete` on the member), price sync (`price_table` x `sync`). The extension
  API gains these two resources (`ResourceKind::StatsAbsorption`,
  `ResourceKind::PriceTable`, minor addition). The price refresh at startup and
  the absorption born from a rename are daemon transitions and ask for nothing.
- The Performance memo and the sync lock belong to the context's instance,
  no longer to a global state.
- Tests: use cases against in-memory ports (tier 2), the context on its real
  adapters (SQLite, files, transcripts) driven by its router (tier 3, the internal
  tests of the legacy crate moved), the coverage of extension denials extended to the three
  mutation routes.
- The `RUST_LOG` targets change with the code: `pdo_daemon` (price sync and
  refresh) becomes `pdo_stats::application::prices`, and the rename
  `pdo_stats::application::absorptions::record_rename`.
- Front end: `StatsCharts` (3.8k lines) is split by tab (Overview, Cost, Performance)
  in `frontend/src/stats/components/charts/`, with `StatsModal`, `StatsAbsorption`,
  `StatsAbsorptionsPanel`, their hooks, their models and their API (`frontend/src/stats/`).

## 1.111.12 · `review` context: diff, structured diff, review comments

Refactor with no change visible to the operator: the HTTP/WS contract does not change (HTTP
and WS snapshots identical; `GET /runs/{id}/diff`, `.../diff/structured` and `.../review/comments*`
answer as before, byte for byte, without an extension).

- A Run's review leaves `pdo-legacy` for its own crate, `crates/pdo-review`: the diff as data
  and its parser, the comment rules (ids, excerpt, author of a reply, filter, anchor re-map,
  effect of a reply or a decision, single message to the manager)
  in `domain/`; one use case per gesture and per read in `application/`, behind three
  ports (`ReviewRuns` on the `run` context, `ReviewGit` on the git adapter of the `workspace`
  context, `ReviewSettings` for `review_agent_can_resolve`, still implemented on the legacy side);
  the routes, the CLI (`pdo review list`, `pdo review reply`) and the adapters in
  `adapters/`. The composition root wires the context and merges its `router()`.
- Each gesture first consults the Operation authorization, even before reading the Run: sending
  (`review_comment` x `create`), reply, resolution, reopening (`review_comment` x `reply`,
  `resolve`, `reopen` on `<run>/<comment>`). The author of a reply comes from the Actor set
  by `identify` (the Agent of the manager's or a node's session). A denial answers
  `403 operation_refused` without writing anything.
- Front end: the review lives in `frontend/src/review/` (`api/`, `model/`, `store/`,
  `components/`): the Review page split into stores (Run and pair, diff and re-map, live,
  layout, state, comment list and gestures) and components (top bar,
  banners, body), the Diff tab, the cards and the file header, all under 400 lines.
- Tests: use cases against in-memory ports (`crates/pdo-review/tests/use_cases/`,
  tier 2), the context on its real adapters (git in a temporary repository, the real journal
  of the `run` context, `tests/lifecycle/`, tier 3), the coverage of extension denials extended
  to the four review mutation routes. Moves and removals:
  - the 16 internal tests of the legacy crate (`run_diff_*`, `structured_diff_*`,
    `run_refs_lists_deliveries_...`, `default_review_diff_...`, `send_review_comments_*`,
    `review_reply_*`) are moved as is into `crates/pdo-review/tests/lifecycle/`
    (`diff.rs`, `comments.rs`);
  - the unit tests of `structured_diff.rs` (parser) and `review_comments.rs`
    (ids, excerpt, message, author, filter, re-map) are moved next to their code in
    `domain/`; those that touched git (`compute_over_a_real_repo`, `compute_worktree_...`,
    `snapshot_worktree_...`, `ref_and_path_safety`) into `adapters/git.rs`;
  - `review_agent_can_resolve_stored_beats_env_and_defaults_off` is converted into a pure test of
    the `stored -> env -> default` resolution (`domain/comments/decision.rs`): it no longer depends
    on the process environment;
  - no test is removed.
- The `RUST_LOG` targets change with the code: the review handlers of `pdo_daemon`
  become `pdo_review::application::{run_diff, structured_diff, list_comments,
  send_comments, reply, decide, comment_events}`, the glue to the manager
  `pdo_review::adapters::runs`.

## 1.111.11 · `run` context, 3/3: Run surfaces and front-end Run views

Refactor with no change visible to the operator: the HTTP/WS contract does not change (HTTP
and WS snapshots identical; `POST/GET /runs`, `DELETE /runs/{id}`, `reapable`, `children`,
`artifact`, `file`, `refs`, `source-drift`, the run-scope pipeline, `PATCH repos` and the Pipeline
Manager answer as before, byte for byte, without an extension).

- The Run surfaces leave `pdo-legacy` for `pdo-run`: `lib.rs` no longer contains any Run
  handler (a Run's review, its diffs and its comments, waits for the `review` context). Creation
  is split by step (repositories, pipeline, frozen provisioning and isolation, `RunStarted`
  payload, the Run on disk, its start).
- Each mutation is a use case that receives the Actor and first consults the Operation
  authorization: creation (`run` x `create`), forgetting (`run` x `delete`), repositories
  (`run` x `edit_repos`), run-scope pipeline (`run` x `edit_pipeline`), Pipeline Manager
  (`run` x `start_manager` / `stop_manager`). A denial answers `403 operation_refused` before
  any write. Archiving and `retry_all` remain the consequence of an already authorized command;
  the `RunSurfaces` port is gone.
- The cost of a Run (`run_cost`), the price table (its tiers and their reading) and the Run
  refs join the context; price sync stays with the instance settings. The git reads shared by
  refs and review move into the `workspace` context (`adapters/git/revisions.rs`).
- `pdo run create` and `pdo reap` join the context's CLI.
- Tests: the surfaces' use cases against in-memory ports (tier 2), the internal tests
  of the legacy crate that covered this code moved into `crates/pdo-run/tests/lifecycle/surfaces/`
  (tier 3), the coverage of extension denials extended to the six new mutation routes.
- The `RUST_LOG` targets change with the code (`pdo_daemon` for creation, archiving,
  forgetting, repositories, the run-scope pipeline and the manager becomes
  `pdo_run::application::{create_run, archive, forget_run, edit_repos, run_pipeline, manager}`,
  `pdo_daemon::price_table` becomes `pdo_run::domain::prices`).
- Front end: the Run list, the launch modal, the node detail, the artifacts, the child
  Runs, a Run's repositories and their API move into `frontend/src/run/`, split under 400
  lines per file.

## 1.111.10 · `run` context, 2/3: node scheduler and lifecycle, agent commands

Refactor with no change visible to the operator: the HTTP/WS contract does not change (HTTP
and WS snapshots identical; the node routes, `/runs/{id}/commands` and `/stale/health` answer
as before, byte for byte, without an extension).

- The scheduler and the node lifecycle leave `pdo-legacy` for `pdo-run`: the pure
  scheduler evaluators (`domain/scheduler/`, with the dispatcher, stuck Run detection,
  the resume choice and the verdict of a Merge), the interpreter and its drivers
  (`application/scheduler/`), the spawn, the primitives, the prompt, the inputs and outputs, the
  reap and the reattach of a node (`application/node/`), the resume at startup, the
  liveness sweep and the preparation of a Run's sandbox. The functions of more than 400 lines
  (`spawn_node`, the command dispatch, the start primitive, the preamble) are split
  by step.
- Each gesture is a use case that receives the Actor set by `identify` (`Agent{run, node}` for
  the agent CLI) and first consults the Operation authorization: `CompleteNode`,
  `ReleaseCompletion`, `FailNode`, `SkipNode`, `StartNode`, `StopNode`, `RetryNode` (Operation
  `node` x action, target `<run>/<node>`) and `RunCommand` (a node command targets its node,
  the others the Run, after the `410` denial of a forgotten Run and the validation). A denial answers
  `403 operation_refused` before any write. The scheduler transitions never build any:
  an extension that refuses everything blocks no Run.
- The context reads the others through narrow ports (tmux and the declared wait, the Projects, the
  skill bank, the staging profiles); what remains legacy (the instance settings and
  the agent profiles, archiving and `retry_all`) is implemented in `run_ports.rs`.
- The node routes, `/runs/{id}/commands` and `/stale/health` move into the context's
  `router()`; the agent CLI (`pdo complete`, `fail`, `skip`, `wait-user`, `run wait`) into
  `adapters/cli/`. The constants `DEFAULT_PORT` / `DEFAULT_DAEMON_URL` move into the kernel,
  `DEFAULT_PROFILE_ID` into the `harness` context.
- Tests: use cases against in-memory ports (tier 2), the context on its real
  adapters driven by its router (`tests/lifecycle/`, the internal tests of the legacy crate
  that covered this code, moved), unit tests next to their code.
- The `RUST_LOG` targets change with the code (`pdo_daemon::node_spawn` becomes
  `pdo_run::application::node::spawn`, etc.; the table is in `docs/agents/module-layout.md`).
- Front end: the node API (prompt, inputs and outputs, Start / Stop / Retry), completion
  (`markNodeDone`, `releaseNodeCompletion`), the Pipeline Manager commands and the
  `useNodeRun` store move into `frontend/src/run/`.

## 1.111.9 · `run` context, 1/3: domain and event store

Refactor with no visible change: the HTTP/WS contract does not change (HTTP and WS snapshots
identical; `/ws`, `GET /runs/{id}` and `GET /runs/{id}/events` answer as before).

- New crate `pdo-run` (domain / application / adapters), foundation of the context's next two
  tickets: a Run's events, its state and the projection (pure function, split by
  event family) leave `pdo-legacy` (`event_log`), with the Run rules
  (`graph_resolver`, `loop_region`, `edge_router`, `switch_router`, `condition`,
  `variable_resolver`, `transition_guard`, `admission`, `blackboard`, `input_resolution`,
  `retry_verdict`, `restart_verdict`, `reap_policy`, `auto_fail`, `completion_refusal`,
  `child_awaiting`) and the folded part of the review comments.
- The event log goes behind the `EventStore` port (SQLite adapter). A single use case,
  `AppendEvent`, lets an event in: transition guard, write, then publication
  on the kernel bus. It is a transition: it does not consult authorization.
- The kernel bus carries exactly the JSON of `/ws`; `/ws` reads only from it. The two internal
  channels (Run events, announcements) become one, sized for both.
- The HTTP projection of the verdicts (completion, retry, restart) moves into
  `adapters/http/verdicts/`, and the reading of `PDO_SESSION_CAP` into `adapters/env.rs`: the
  domain no longer reads HTTP or the environment.
- What a Run's detail reads from disk (LOC, cost, the Run's pipeline) is a port that the legacy
  crate implements as long as these contexts live there (`run_ports.rs`).
- The `RUST_LOG` targets change: `pdo_daemon` (append, `/ws`) becomes
  `pdo_run::application::append_event` and `pdo_run::adapters::http::ws`, `pdo_daemon::event_log`
  becomes `pdo_run::domain::projection`.
- Front end: a Run's API (`fetchRun`, `fetchRunEvents`), the `/ws` stream (`useDaemonSocket`, its
  frames), the Run selection, the live node choice and the session counter move into
  `frontend/src/run/`.
## 1.111.8 · `pipeline` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots; the
`/pipelines*`, `/library*` and `/nodes/parse` routes answer as before).

- New `pdo-pipeline` crate (domain / application / adapters): the pipeline model and its parsing,
  the references it makes to itself, loop regions and cycles, the migrator, the portable
  document, the import of a Claude Code workflow, the node library, the identity of a pipeline
  (name ⇄ file) and the rules for an edit during a Run leave `pdo-legacy` (`pipeline`,
  `pipeline_migrator`, `portable_pipeline`, `workflow_importer`, `library_store`,
  `mutation_validator`, `frontmatter_parser`, `pipeline_watcher`). The instance registry, the
  library and the watcher are adapters.
- Every mutation (create, save, rename, duplicate, delete, import a document or a workflow, pin
  or remove a node from the library) goes through a use case that builds an Operation
  (`pipeline` or `library_entry`) and calls authorization.
- A pipeline's active Runs and the Stats absorption of a rename are ports that the legacy crate
  implements as long as those contexts live there (`pipeline_ports.rs`).
- `pipeline_semantics` and the `library_store::pipelines` module, which only served tests (the
  former pipeline library, removed earlier), are deleted along with their tests.
- The `RUST_LOG` targets change: `pdo_daemon::pipeline_watcher` becomes
  `pdo_pipeline::adapters::watcher`, `pdo_daemon::pipeline_migrator` becomes
  `pdo_pipeline::adapters::fs_migration`, `pdo_daemon` (pipeline handlers) becomes
  `pdo_pipeline::application`.
- Front end: the API, the editor store, the canvas, the info panel and the Pipelines tab move to
  `frontend/src/pipeline/`, split into files of at most 400 lines.

## 1.111.7 · Extension API: identity and Operation authorization

Without an extension, nothing changes: the HTTP/WS contract is identical (unchanged snapshots).

- `serve(config, extensions)` registers extensions after checking their manifest: a valid and
  unique id, and a compatible extension API version (`Manifest::api_version`, by default the one
  the extension is compiled against). Otherwise, the daemon refuses to start and says why.
- `identify` sets the Actor chosen by an extension; `authorize` is consulted by every mutation
  use case of the extracted contexts, never by the transitions the daemon performs on its own.
- A refused Operation answers `403` with `{"error": "operation_refused", "message", "reason"}`
  (the convention of the decision record). The `403` refusal responses of `platform`,
  `workspace`, `session`, `sandbox` and `skill` change from `{"error": "operation refused: …"}`
  to this body; the `skill` refusal loses its `"code": "denied"` field along the way (the
  `403` `locked` of the bundled skill keeps its own). The UI shows the reason in the gesture's
  existing error. A panic in `authorize` counts as a refusal and leaves a log line that names
  the Actor (for an identified Actor: `<namespace>:<id>`).
- Naming a group is **a single** `Create` Operation: `POST /projects` accepts an optional
  `members` field (the group's paths), attached at creation; a path that is already a member of
  another Project refuses the whole creation (`409` naming the owner, nothing is written).
  Without `members`, the request and the response are unchanged. The group pencil no longer
  sends an empty `PATCH` after creation, and if a later step fails, it keeps the created Project
  (a new attempt edits it, with no duplicate).

## 1.111.6 · `skill` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots; the
`/settings/skills*` and `/settings/skill-folders*` routes answer as before).

- New `pdo-skill` crate (domain / application / adapters): skill bank, folders, import from a
  Source, selection by tier, portable document sidecar and delivery into the worktree leave
  `pdo-legacy` (`skill_bank`, `skill_import`, `skill_selection`, `skill_sidecar`,
  `skill_delivery`). Every mutation goes through a use case that builds an Operation and calls
  authorization; the startup seed and the delivery (daemon and scheduler transitions) do not go
  through it.
- Delivery goes through a port (`SkillDelivery`); its adapter reads the index, `info/exclude`
  and the provisioning manifest through the git adapter of the `workspace` context, which also
  gains the shallow clone of a Source.
- A skill's referents (instance, Projects, Triggers, pipelines, Runs not started yet) are read
  through a port that the legacy crate implements as long as those contexts live there.
- Front end: bank, import, paste, Files tab, selector and tree move to `frontend/src/skill/`,
  split into files of at most 400 lines.
- Fix: `useDaemonSocket` no longer schedules a reconnection when the `close` event arrives after
  unmounting (second socket after a remount, timer firing after the end of a test).

## 1.111.5 · `sandbox` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots; the
staging profile routes and those of their referents answer as before).

- New `pdo-sandbox` crate (domain / application / adapters): staging profiles, image,
  container, home staging and Run preparation leave `pdo-legacy`. `run_sandbox.rs` keeps the Run
  side (a Run's sandbox context from its state) until the run context is extracted.
- Docker goes behind the `DockerCli` port (`ProcessDocker` adapter). Creating, editing and
  deleting a profile are use cases that build an Operation and go through authorization, with
  the Actor from the `identify` middleware and the same extension host as the other contexts.
  The session context ports (`SandboxExec`, `ContainerExec`) now rely on `pdo-sandbox`.
- Still to do: like workspace, the sandbox router is still mounted in `pdo-legacy`
  (`run_sandbox::router`) rather than through `contexts.rs`.
- Front end: the staging profile editor moves to `frontend/src/sandbox/`.

## 1.111.4 · `session` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots).

- New `pdo-session` crate (domain / application / adapters): tmux manager, PTY bridge, shared
  terminal, declared wait and library assistant leave `pdo-legacy`, along with the `/sessions*`,
  `…/nodes/{id}/pane` and `…/wait-user` routes.
- tmux goes behind a single port (`Tmux`): the legacy crate, the PTY bridge and the two shared
  terminal calls (`list-clients`, `refresh-client`) go through it. The manager (5.4k lines) is
  split by responsibility: session lifecycle, text sending, reaper, terminal driver.
- Every mutation of the context (wait, resume on Enter, shell, assistant, focus, save, take
  control, pop-out, pane resurrection) goes through a use case that asks for Operation
  authorization; the reaper and the wait set by the daemon on a refused completion remain
  internal transitions.
- `RUST_LOG` targets: `pdo_daemon::tmux_session_manager` becomes `pdo_session::adapters::tmux`
  (and `pdo_session::application::launch`), `pdo_daemon::pty_bridge` becomes
  `pdo_session::adapters::pty`.
- Front end: the terminal, the Run shell modal and the assistant panel move to
  `frontend/src/session/`.

## 1.111.3 · `workspace` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots; the
`/projects*`, `/repos*`, `/fs/browse` and `/settings/provisioning` routes answer as before).

- New `pdo-workspace` crate (domain / application / adapters): projects, provisioning,
  worktrees and repository creation leave `pdo-legacy` (`project_store`, `provisioning`,
  `worktree_ops`, `repo_scaffold`). Every mutation goes through a use case that builds an
  Operation and calls authorization.
- Git goes behind a port: a single adapter (`adapters/git`), tested against a real temporary
  repository, that the other contexts will call when they migrate.
- The legacy crate mounts the context's router and passes it the extension host through
  `DaemonConfig::extension_host`; going through `contexts.rs`, like `platform`, is still to do.
- Front end: project editing, `SourceBranchField`, provisioning editors, folder explorer and
  repository combobox move to `frontend/src/workspace/`.

## 1.111.2 · `platform` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots; the
`/pages*`, `/update*` and `/audit` routes answer as before).

- New `pdo-platform` crate (domain / application / adapters), the first extracted context and
  the template for the following ones: page mounting, update checking and applying, changelog,
  service unit and audit log leave `pdo-legacy`. Every mutation goes through a use case that
  builds an Operation and calls authorization.
- The `pdo page` and `pdo service` CLI moves to the context's `adapters/cli`. The legacy crate
  wires the extracted contexts through `contexts.rs`, the only seam the composition root uses.
- Front end: mounted pages, update, changelog and audit log move to `frontend/src/platform/`.

## 1.111.1 · `harness` context extracted

Refactor with no visible change: the HTTP/WS contract does not move (identical snapshots, the
`harness_descriptors` block of `GET /settings` identical to the previous version's).

- New `pdo-harness` crate (domain / application / adapters): registry, argv, per-harness
  capabilities, catalog, resolution and agent choice leave `pdo-legacy`.
- The probes ↔ cost / stale / staging / tmux / stats cycle is broken: the parsers for
  transcripts, reported cost and context peak live in the harness domain. On-disk transcript
  resolution and the binary probe become adapters; the catalog cache becomes a use case behind
  the `BinaryProbe` port.
- Front end: the harness, model and effort selectors move to `frontend/src/harness/`.

## 1.111.0 · Typed contract and hexagonal skeleton

Second ticket of the spec (three decision records). The HTTP/WS contract does not change
(identical snapshots); the only additions are the session headers sent by the agent CLI.

- Cargo workspace: `pdo-extension-api` 0.1 (`Extension` trait, neutral hooks, re-exports axum),
  `pdo-kernel` (clock, Actor, Operation, neutral authorization, event bus, extension host),
  `pdo` becomes the composition root (`serve(config, extensions)`). The legacy crate is now
  called `pdo-legacy`; its lib remains `pdo_daemon` (the `RUST_LOG` targets do not change).
- `identify` middleware at the head of the router: local Operator by default, Agent for
  `pdo complete` / `fail` / `skip` / `wait-user`.
- TS types generated by ts-rs in `frontend/src/shared/generated/` (`make types`);
  `frontend/src/types.ts` goes away and `make check` fails if the types drift.
- Discrepancies revealed by the generated types, fixed: a `waiting` Node (waiting for a session
  slot) is finally displayed ("Waiting") without looping polling, and the editor keeps
  `required` / `auto_fail` on save.
- Structure tests: an architecture test on a fixture, a ceiling of 400 lines per production file
  with a baseline that can only go down.

## 1.109.1 · Refactor safety net: covered routes and temporary snapshots

No production code touched. First ticket of the spec (three decision records): it lays the net
before the migration to a modular monolith.

- Integration tests for the 23 routes not covered until now (`crates/pdo-daemon/tests/routes_*`).
- `route_coverage`: every route of the router must be called by at least one test.
- Temporary snapshots (`tests/snapshots_temporary/`, insta) of the HTTP and WS journeys, with
  volatile values masked; they freeze the contract during the migration and will go away with
  a later ticket.

## 1.109.0 · Stats: absorption of Pipelines, Nodes, Models, efforts and pairs

The four tickets of the story, delivered together.

**Stats: absorb a model's efforts and a Node's pairs.**

- On the "By model" axis of Cost and Performance, select efforts of the same model
  (`not set` + `high`) then "Combine": one effort row, a `[⧉ N]` badge and a modal listing the
  members. A selection across two models is refused, in the UI and by the API (400).
- Global absorptions (Models, efforts) also merge each Node's model × effort pairs, in the
  Pipeline and Project trees. The affected pair carries a greyed "Global absorption" badge:
  read-only modal, link to the "By model" axis.
- In a Node's detail, any two pairs combine into one row. The absorption is local to the Node,
  never appears on "By model", and applies after the global one.
- Frozen scope: an absorption of efforts or pairs covers the raw keys present when it is set; a
  member absorbed later is not covered.
- Settings › Stats absorptions lists the "Effort · <model>" and "Pair · <Node>" entries.

**Stats: absorb Nodes and Models.**

- Under a single Pipeline, select two Node rows (Ctrl/Shift-click in the detail) then
  "Combine": a Node renamed from one version to another (`review` -> `code-review`) reads as a
  single row in Sessions, Cost (Pipeline, Project and Model trees) and Performance. The
  selection visibly refuses to mix Pipelines and Nodes, or Nodes of two Pipelines; the API also
  refuses the latter case.
- Removing an absorbed Pipeline takes its Nodes out of the Node absorption of its former
  absorber: they get their row back under their Pipeline.
- On the "By model" axis of Cost and Performance, two Model rows (a pinned alias and its
  observed id) combine; the absorber keeps its verbatim id, their efforts merge by effort, and
  the member list says whether each id was observed or requested. The Pipeline axis is not
  touched.
- Settings › Stats absorptions lists the Nodes (with their Pipeline) and the Models.
- Fix: the "Combine" bar and its modals were missing from the Performance tab.

**Stats: absorption on rename, absorptions list, Uncombined switch.**

- Renaming a Pipeline in the library (id changed) creates the old -> new absorption, with
  origin `rename`. A chain A -> B -> C gives C absorbing A and B; a display rename that keeps
  the id creates nothing.
- Settings › General › *Stats absorptions* (`saves as you go`) lists all absorptions, their
  absorber, their absorbed members and their origin; the cross removes an absorbed member at
  once.
- An *Uncombined* switch on Sessions, Cost, Performance and Triggers shows the raw figures
  (`uncombined=true`); it goes back to its default each time Stats is opened.

**Stats: absorb Pipelines.**

- In Stats › Sessions, select several Pipelines (Ctrl/Shift-click) then "Combine": a single
  row, named after the absorber, accumulates their Runs in Sessions, Cost, Performance and
  Triggers. The `[⧉ N]` badge opens the member list, from which an absorbed member can be
  removed.
- The absorption is stored in `pdo.db` and applied on read: the event log is never rewritten,
  and `uncombined=true` on the Stats routes returns the raw figures.


## 1.108.0
**Compact skill selector, "active skills" everywhere.**

- Collapsed, the selector fits on one line: icon, "Skills", sub-line "No skill" /
  "n active skills". The list of names under the button and the red warning paragraph are gone;
  a selected skill that no longer exists in the bank is flagged by an alert icon (message in a
  tooltip) and is not counted.
- Expanded: inherited skills checked, greyed out, origin tier on the right; missing skills
  listed struck through at the top, uncheckable; the popover stays open after each check and
  also opens in read-only mode, checkboxes frozen.
- The *First run* tour (step "Add the two PDO skills") reads the checked state in the popover.
- Vocabulary: "effective" becomes "active" on the skills side (front resolver types, frozen
  skill type on the daemon side, test identifiers, HP scenarios, documentation). Stored pipeline
  format unchanged.

## 1.107.1 · Showcase README: published media are those of the target pipelines

The README finally shows the scenes replayed on the target pipelines drawn by the maintainer.
Versions 1.104.0 to 1.107.0 had recorded them without publishing them: the hero, Visual
pipelines, Routing & loops, Triggers, Agent profiles, Skill bank and Stats GIFs still dated
from v1.

- **`docs/assets/readme/` republished**: the hero runs `implement-review` with its loop, the
  trigger launches `prod-check`, the displayed paths are `~/code/...`. The Routing & loops line
  describes `verdict = fail` / `verdict = pass`, like the target.
- **The hero passes the screen guard**: the `~/.claude/CLAUDE.md` of the demo instance forbids
  the live agent from typing an absolute path, which showed the throwaway root
  `/tmp/pdo-readme-media-*` in its terminal.
- **Agent profiles scene**: it opens the profile through its `Edit` pencil, in the modal of
  1.103.2.

## 1.97.4 · Showcase README, reference in `docs/reference/`

The README becomes a showcase (French translation: `docs/readme/README.fr.md`). The reference
it carried moves out with no loss: CLI commands, installation and update in
`docs/reference/cli.md`, reverse proxy and attachments in `docs/reference/reverse-proxy.md`,
copy-paste in `docs/reference/terminal.md`, development in `CONTRIBUTING.md`.

- **The harness support table lives in `docs/reference/harnesses.md`**, with the
  prerequisites. `make check` and `make support-table` target this file, and it is now the
  default `--file` of `pdo docs support-table` (before: `README.md`, which no longer carries a
  generated block).

## License · MIT, explicitly

The repository had no `LICENSE` file since its creation; only the Cargo metadata declared MIT.
The file now exists and confirms these terms; the contribution rules are in `CONTRIBUTING.md`.

## 1.103.2
**Agent profiles: only the Edit button opens the editor, in a modal shared with New
profile.**

- The pencil on each row of Settings › Agents › Agent profiles is a real `Edit <name>` button.
  Clicking the rest of the row no longer opens anything.
- The editor (Name, Harness, Model, Effort) leaves the form under the list for a modal. **New
  profile** opens the same modal, empty, with `Create`. The rules and REST calls do not change;
  Cancel, Esc or a click on the backdrop close it without saving anything.

## 1.103.1
**Saving a pipeline without changing its name no longer renames it.**

- A save only counts as a rename if `name:` really changes. Before, a file whose name contains
  an uppercase letter (`Mixed-Case.yaml`) was moved on every save, or refused with a 409 while
  a run was using it.
- A new pipeline takes the slug of its name as file name (`Bugfix-auto-clean` ->
  `bugfix-auto-clean.yaml`), like duplicate, import and rename. Its visible name does not
  change. An empty name is refused (400), and so is a name already taken (409).

## 1.103.0
**Wiring grid: 30px by default, adjustable S/M/L size.**

- The wiring grid step is no longer fixed at 40px: `S` = 20px, `M` = 30px (default),
  `L` = 40px. The decision record supersedes the previous one for the step.
- Global setting in Settings › General › Interface (per browser). A pipeline's Inspector panel
  can override it; this choice is saved in the pipeline file (`grid_size`) and travels with its
  `waypoints`.
- Changing the size never rewrites the waypoints already saved: old 40px routes keep their
  bends until they are touched again.

## 1.102.1
**The terminal no longer cuts off its last columns.**

- On a wide pane, the last 1 or 2 columns disappeared behind a black band on the right. The
  page's letter spacing, inherited by xterm, skewed the glyph width. The terminal container
  resets it to zero: tmux's last column is whole, whatever the pane width.
- The tmux status bar remains truncated by tmux itself (`status-right-length 40`,
  `status-left-length 10`): this is not a pane crop.

## 1.102.0
**Shared terminal: a single driver, read-only spectators, take control.**

- When two browsers open the same terminal (node or Manager), the first is the **driver**: only
  it weighs on the tmux window size. The following ones are **spectators** (tmux client
  `ignore-size`): they see the driver's whole screen, with a reduced font (6 px floor, scrolling
  beyond), and their keystrokes never reach the session.
- The driver sees an eye and the number of spectators; the spectator reads a read-only tooltip.
  When the driver leaves, the spectator is alone again: normal size, font and input.
- Two tabs on the **same** machine remain without a role, as before.
- A spectator sees a hand icon ("Take control") in the terminal bar. One click gives them
  control right away, with no confirmation: their window gets its normal size and font back,
  their keystrokes reach the session. The switch happens live (`refresh-client -f`), without
  reattaching a tmux client.
- The former driver becomes a spectator, briefly reads "Another browser took control" and keeps
  the hand icon to take control back. When the driver leaves, control goes to the machine that
  arrived earliest.
- During a declared wait, a spectator's banner says "take control to reply, then press Enter
  to resume".
- Known earlier issue: closing a terminal socket injects `\n^D` into the pane
  (`portable-pty`), to be handled in a separate ticket.

## 1.101.1
**The End node accepts an edge on all four of its sides.**

- End lands where the wire is dropped, like an agent or script node: top, right, bottom or
  left, with preview, saved anchor and a route perpendicular to the side. The edge still
  carries the `result` port.
- An edge to End saved without an anchor keeps the declared side of `result`: existing
  pipelines reopen identically. The merge node stays fixed on its `branches` badge.

## 1.101.0
**"First pipeline" tour: gesture from the edge, port fix in the Outputs section.**

- The edge steps no longer talk about a dot or a handle: they teach the card's edge.
- The tester's two edges advance on the output carried. If the edge does not carry `out`, the
  card re-aims at the edge then at the panel's Outputs section, and advances when `out` is
  checked; the selection step that follows is then already satisfied.
- `when` conditions are accepted on a multi-port edge (`out.verdict`) like on a single-port edge
  (`verdict`); a wrong value holds the step with a precise hint.

## 1.100.0
**Wiring edges from the side, grid-based routing, snapped segment drag.**

- Creation: output dots disappear. An edge starts from any point on the side of the source node
  and is routed by cells of the wiring grid. `Shift` frees the route; releasing it re-origins
  the grid on the current point. The created edge is `mode: manual` and carries the first
  declared output.
- YAML: two layout fields, `source_anchor` and `target_anchor` (`{ side, offset }`), say where
  the wire leaves and touches the cards. When absent, the wire starts from the middle of the
  side as before; they are ignored by the semantic diff.
- Segment drag: snaps to the grid, `Shift` frees it, the other waypoints do not move, two
  aligned segments merge. "Re-route automatically" gives an automatic route aligned on the grid.
- Right-clicking a segment handle no longer deletes a waypoint; the "Delete edge" menu stays on
  the edge.

## 1.99.0
**Movable edge labels, output labels toggle, edge/node drawing order.**

- Output labels: a small tag per carried port, placed alternately at the foot of the edge,
  movable (`output_label_pos`). Per-edge toggle (`show_output_labels`), on by default if the
  source node declares at least 2 outputs.
- Condition label: the `when` pill is movable (`condition_label_pos`) and is placed by default
  next to the line, no longer on the segment handle.
- Drawing order: edges go above nodes by default; the "Draw under nodes" switch (`below_nodes`)
  puts them back underneath, handles and pill included.
- These 4 fields are layout: written only when not at their default value, ignored by the
  semantic diff.

## 1.98.0
**Multi-port edge: a single edge carries several outputs of the same node.**

- YAML: `source: { node, ports: [a, b] }` for a multi-port edge; the single-port `port:` form
  is unchanged and existing pipelines are not rewritten.
- Runtime: a multi-port edge fires once and the downstream node receives one input per port,
  named after the port (`PDO_INPUT_<PORT>`, "Inputs" preamble listed per port).
- Edge panel: **Outputs** section at the top (the last checked port cannot be unchecked); a
  `when` condition chooses the port read and its schema resolves per row.
- The semantic diff ignores the order of the carried ports.

## 1.97.3
**Attachment upload failure on a remote instance: the error names the layer.**

- A 413 **without a JSON body** (HTML page of a reverse proxy, nginx `client_max_body_size` at
  1 MB by default) is attributed to the intermediary, with the size sent and the two limits to
  check, never again `POST /runs failed: 413`. A 413 from the daemon keeps its sentence.
- `Failed to fetch` on a `POST /runs` with attachments becomes "Upload interrupted after
  Ns while sending X MB to <host> …", and an upload that stops progressing **times out** (UI
  and CLI: one minute plus ten seconds per MB) instead of staying hung.
- On the daemon side, a multipart cut off mid-stream answers 400 "upload interrupted … while
  reading attachment `<name>`" (or "after field `<field>`") instead of the misleading "missing
  field: input". A test now covers the 413 on `POST /runs`.
- README: "Attachments through a proxy" section.

## 1.97.2
**Guided tour: scroll outside the spotlight, skills dropdown, "Create" at step 3.**

- The wheel in the darkened area of the spotlight scrolls the modal instead of being swallowed.
- Checking a skill closes the skill selector.
- Step 3 of the "first pipeline" tour: "Create" stays unreachable under a blocker until the step
  has lit it; the Enter key makes the text of step 4 branch instead of losing the pipeline.

## 1.97.1
**The default diff of the review pane shows the run's working tree.**

- For a running run, `/runs/<id>/review` and `GET /runs/<id>/diff/structured` without
  parameters compare the fork point to a snapshot of the working tree (uncommitted changes and
  untracked files included, `.pdo/` excluded) instead of `fork → tip`. The ref selectors offer
  "Working tree"; `?from=fork&to=tip` is unchanged. For a finished run, the default coincides
  with `fork → tip`.
- The snapshot also works when the target repository ignores `.pdo/` (`.gitignore` or
  `.git/info/exclude`), and `/refs` and `/diff` fail consistently if the snapshot fails.
  Reading never touches the node's index, status or HEAD.

## 1.97.0
**Tutorial mode shipped on `main`.**

- Integration release: brings together on `main` the `integration/816-tutorial-mode` branch
  (1.94.0 to 1.96.0: home pipeline menu and stable targets, Spotlight and tour engine, *First
  pipeline* and *First run* tours, practice repository, full tour) and the 1.92.0 / 1.93.0
  releases already on `main`. No functional change specific to this version.
- The CHANGELOG recovers the 1.92.0 and 1.93.0 entries, lost during a reconciliation.

## 1.96.0
**The *First run* tour goes all the way to the output, and the full tour chains together.**

- The **First run** tour no longer stops at launch: six reading steps teach the life of an
  interactive node: find the Run in the list, open the node, talk to the agent in its own
  terminal (copy-ready block), release the completion, wait for the node to finish, open the
  output. Each advance is observed on the real Run state that the inspector already loads; the
  daemon still knows nothing about tours.
- **Waiting for a node to finish has no time limit**: an agent takes the time it takes. The
  popover says so, ticks "completion released" / "node finished" live, and lights up the whole
  inspector as a **soft zone**: dotted lines, lighter greying, terminal readable and clickable
  during the wait. A node that fails is an end too: the step names it and asks for a Next so
  that the sentence is read.
- **Full tour**: between two tours, an intermediate card says where the chain stands and offers
  the choice: *Finish here* or *Continue*. A tour that **stops cleanly** (target missing, launch
  refused) still offers the next tour, without being marked done.
- The popover now carries its exit in small print (`✕ quit`) instead of a button, and says in
  one grey line what it is waiting for ("advances once released") when there is nothing to
  click. **Esc belongs to the node's terminal** while it has focus: the tour no longer steals
  the agent's keys.
- New stable targets: a node's port rows (`out` under Outputs) and the artifact modal, which
  becomes an Esc owner (`role="dialog"`).
- A third Happy Path scenario in `docs/test-scenarios/`: the full tour is **proposed** as the 3rd
  Happy Path (human curation at the integration -> develop MR).

Fixes from running the Feature Path on a real instance:

- **A tour starts on a clear scene.** The artifact modal that *First run* has you open at its
  last step stayed mounted while *First pipeline* was starting: its full-screen backdrop
  swallowed every click, the app frozen behind a modal the tour no longer talked about.
  Floating surfaces now declare themselves dismissable (`lib/overlays.ts`) and starting a tour
  closes them, without any of them knowing what a tour is.
- **"Find your Run" is finally displayed.** Start opens the Run's tab itself, so the step's
  condition was true one tick after its entry and the tour jumped from 9 to 11 without showing
  anything. The step now asks for an explicit `Next` and says what has just happened.
- **The end card no longer covers the output.** The last step recenters on the open artifact
  (soft zone to read, popover beside it) and waits for `Next`: the recap only arrives once the
  page has been read.
- **A new node no longer lands on another** (outside this ticket, revealed by the FP): the
  avoidance now compares the cards' footprint, not 30 pixels. Two cards placed 40 pixels apart
  buried the edge that links them, which *First pipeline* precisely asks to click.

Second pass of the Feature Path:

- **A new node stays on screen.** The avoidance grid reasoned in canvas units and ignored the
  viewport: on a new pipeline, which the canvas frames at zoom 2, one step to the right is 440
  pixels and the second card of *First pipeline* was born **outside the canvas**, unreachable,
  with a tour that asked for it. The search now knows the visible area and only answers with a
  place that can be seen; and auto-framing **no longer zooms in beyond 1:1**, so a card has the
  size it was designed for.
- **A tour can show a canvas node.** A card lives in a transformed viewport: scrolling it does
  not move it. The canvas declares itself able to bring it to the center (`lib/canvasReveal.ts`,
  same pattern as `lib/overlays.ts`) and the tour asks it to, once per aim, and only if the
  card is not already in frame.
- **The two edge steps of *First pipeline* name the output** to drag. The tester has two
  handles at that point; an edge starting from `image_list` carries no `verdict`, and the
  condition requested two steps later became impossible to write. The gesture now only counts
  from `out`, and the grey line names the other handle.
- **A refused `Create` says so.** The New Pipeline modal swallowed the daemon's error: button
  with no effect, no message. It now shows the daemon's sentence and, for a name already taken,
  says so in the reader's terms. The *First pipeline* tour then stops on its refusal card
  instead of waiting for a dead button.
- **The `tutorial-interactive` pipeline no longer overlaps**: its three nodes carry a position,
  instead of letting the canvas stack Start under the agent.
## 1.95.0
**Tour *First run* and practice repository.**

- New daemon verb `POST /repos/create`: creates a minimal git repository in a parent folder
  (one commit on `main`, `README.md` and `notes.txt`), returns the same path without a new commit
  if it already exists, and refuses with a named message an existing folder that is not a repository.
  The created repository does not enter the recents.
- The **First run** tour (Settings › Tutorials) is live: on entry it creates (or reuses)
  `/tmp/pdo-tutorial` and the `tutorial-interactive` pipeline, then guides up to Start: Run
  name, explorer open on `/tmp` with the entry pointed at and scrolled into view, pipeline, Default
  profile, the two PDO skills, the prompt, then the launch. A gesture off target does not advance.
- A closing card names the created Run, warns about the harness trust question in
  `/tmp/pdo-tutorial`, and chains into *First pipeline*. A refused Start stops cleanly,
  quoting the daemon's reason, form intact, no Run created.
- Tour engine: a target that disappears transiently (collapsed folder, filter) no longer
  abandons the tour; the Spotlight falls back to the container until it returns.
- Skill picker: clicking a row's name toggles the skill, not only its checkbox.

## 1.94.0
**Tutorial mode: Spotlight, tour engine and *First pipeline* tour.**

- On first launch (browser key absent **and** instance with no Run at all), a **welcome modal**
  offers the full tour, a specific tour or "later". Any of the three
  choices sets the key: nobody is prompted twice.
- During a tour, the **Spotlight** dims the whole screen except the step's target (above
  modals and portaled menus) and absorbs clicks elsewhere. A popover anchored to the hole gives
  the instruction, the `Step n of N` progress, the copyable block for free-form input, `Skip` when
  the step allows it and `Quit tour` always. Esc too, except when a menu or a dialog
  claims it first.
- A step advances on the **actually observed state**, never on a delay; a target missing for more
  than a few seconds stops the tour cleanly ("This step could not be completed") instead of
  waiting. Tour definitions are plain data: adding a tour does not touch the
  engine.
- The **First pipeline** tour builds `tutorial-implement-test` end to end: two interactive
  nodes (implementer in the Run's worktree, isolated tester), their prompts and
  outputs, a `verdict` schema as a `pass`/`fail` enumeration, an `image_list` port, then the three
  edges, two of them conditional.
- New **Settings › General › Tutorials** section: full tour, one button per tour with its estimated
  duration, a check mark on completed tours and a "Reset tutorial memory" link. Check marks and
  the welcome offer live in the browser, like the theme, never on the daemon side.
- The *First run* tour is announced and greyed out: it arrives next.

## 1.93.0
**Per-tab filters, Total/Active/Waiting duration mode, coverage, ephemeral settings.**

- The Stats title bar keeps only the period (and Pricing details on Cost). Each tab
  carries its own **filter band** with its "completed runs only" cohort and its own default:
  on for Performance, off for Overview / Sessions / Triggers and for Cost. Toggling the cohort
  refetches only the tab concerned.
- On Performance, the "exclude user wait" toggle becomes a three-position control
  **Total / Active / Waiting** (default Active). Cards, column header, box plots, labels and
  sort follow the mode, client side, without refetch. In Active and Waiting, an "i" gives
  "n executions out of N declared at least one wait".
- **Breaking on the browser side**: Stats settings are **ephemeral**. No `pdo.stats.*` key is
  read or written any more (the old ones stay inert in `localStorage`); the state lives
  as long as Stats is mounted, reopening resets it. Independent scales are on by default.
  No more deviation badge on the rail.
- Daemon, additive: `GET /stats/performance` carries `wait_duration` next to `duration` and
  `active_duration` at every level (Total = Active + Waiting per execution), plus
  `waited_executions` and `executions` for coverage.

## 1.92.0
**Archiving a parent Run takes its finished child Runs with it.**

- `cleanup_run` archives the Run **and its finished descendants** (children, grandchildren,
  resolved through `parent_run_id`), grandchildren first, through the same teardown path: the
  children's worktrees and run folders are reclaimed along with the parent. Descendants already archived
  are skipped without error; the `200` response lists the `archived_children`.
- A **live** descendant (running, awaiting-user, paused) is never archived in cascade: the
  request is refused with `409` and the `live_children` list, and nothing is touched. Stop
  the child first.
- In the UI, the Cleanup confirmation box counts the finished children that will leave with the
  parent and warns when a still-live child will make the daemon refuse the request.
- `pdo reap`: a reaped parent takes its finished children with it even when younger than their TTL;
  a parent whose subtree is still running stays listed until it settles.

## 1.91.0
**Active duration excluding declared wait, filter by node kind, finished runs only.**

- In Performance, an **exclude user wait** toggle replaces the wall-clock duration with the **active
  duration**: the declared wait (`pdo wait-user`, unreleased completion) is subtracted, for
  nodes as well as for the Infrastructure row, without refetch. Amber `−Xm wait` badge and ghost box
  of the wall-clock duration on the box plots. A `children_pending` wait subtracts nothing.
- Multi-select filter by **node kind** (Standard / Interactive / Orchestrator) on the Node
  rows of the Pipeline and Model axes; a node that is both interactive and orchestrator matches
  both. Under a partial filter, the Pipeline totals and the headline cards read "filtered",
  never a recomputed value; an emptied level shows "No node of the selected kinds at this
  level · show all kinds".
- In the Stats shell, a **completed runs only** toggle (ON by default in the browser)
  restricts the cohort of the three sections to Runs that reached `completed`; Overview shows
  "Errors: 0 (completed only)" with an amber cohort line. The three settings are
  remembered per browser (`localStorage`, `pdo.stats.*` keys).
- A freshly launched interactive node is `running`: the start primitive no longer emits
  a wait at spawn, only the declaration turns it orange.
- Daemon, additive: `active_duration` everywhere `duration` exists in `GET /stats/performance`;
  `orchestrator` frozen in the `NodeStarted` payload next to `interactive` (falling back to the
  pipeline snapshot for history); `completed_only` parameter on `/stats/overview`, `/stats/cost`
  and `/stats/performance`, included in the memo keys.

## 1.90.0
**Median everywhere, zoom levels and independent box plot axes.**

- Everywhere Stats summarizes a distribution, the central value is the **median**: sort and
  labels of the master list, tick of the Performance box plots, cards and cost per execution
  in Cost ("median" replaces "avg"). The mean remains only in the tooltip, as the
  sixth value. Totals do not change.
- The Performance box plots gain a **three-level zoom** (Full, Fenced, Box: axis
  set on the max, the Tukey upper fence or Q3) and an **"independent scales"** toggle
  (each row on its own axis). A "›" / "‹" mark flags an out-of-frame observation
  without drawing it. Zoom and axis are remembered per browser (`localStorage`).
- Daemon, additive: `GET /stats/cost` exposes `median_usd` next to `average_usd`;
  `GET /stats/performance` adds `fence_low` / `fence_high` (observed Tukey fences) to the
  six stats, computed on the daemon side.

## 1.89.0
**Fetch before the cut and warning on the source branch.**

- A Trigger that fires on `origin/<branch>` **fetches first** (bounded to 20 s) then cuts on the
  real upstream tip: a commit pushed and never fetched is still picked up. A
  `skipped-overlap` tick does not touch the network.
- A failed fetch **does not block** the firing: the Run starts on the last locally known state,
  and the `run_started` event carries `source_fetch_error` (`kind` + git's stderr). The Run view
  says so without painting it as a failure: "Started on local state · fetch failed" callout in Info,
  `CloudOff` marker on the primary repository's `branch · sha` line in Repositories.
- In the Trigger form (creation and edition), a **local** branch carries a
  warning: each firing cuts from its local state, which the fetch does not move;
  prefer `origin/<branch>`. The Trigger list and detail do not change.

## 1.88.0
**Lossless fast-forward from the sync popover and source drift shown on the Run.**

- The New Run sync popover offers a **fast-forward** of the local branch when it is
  strictly behind its tracking branch. The daemon verb (`POST /repos/fast-forward`)
  advances the reference *and* the working tree; it refuses without touching anything, with a named cause
  (`dirty_tree`, `diverged`, `checked_out_elsewhere`, `no_upstream`, `up_to_date`), and each
  refusal offers the shortcut "Run from `origin/<branch>`". PDO never merges, rebases or
  pushes.
- The popover rereads the ahead/behind gap on each opening (no implicit fetch) and the
  result card clears on "Fetch again".
- A Run's view shows the **drift of its source** as an `n↑ m↓` chip (Info and Repositories
  tab): commits on the Run's branch since the cut, and commits that arrived on the source
  (`main +x · origin/main +y`); a fetch button updates the remote part. An archived Run turns
  the chip into `unavailable`.

## 1.87.0
**Branch quick pick, fetch on open and sync button.**

- The New Run "source branch" field becomes a VS Code style quick pick: search by
  fragment, local and remote branches grouped, age and subject of the last commit, `n↑ m↓` gap
  chip on each row.
- Opening the modal or changing the target repository triggers a `git fetch` (bounded to 20 s);
  freshness (`fetched N ago`) is read from `.git/FETCH_HEAD`, with no state stored on the PDO side.
- A sync button exposes five states (`behind`, `diverged`, `up to date`, `fetching`,
  `unknown`); a failed fetch does not overwrite the date of the last success and does not block
  the launch. The shortcut switches the selection to `origin/<branch>`, and the Run then cuts
  on the real upstream tip.
- Each secondary repository carries its own freshness (same component).

## 1.86.2
**Effort levels per model.**

- The harness catalog gains a fifth source (RPC): a `--mode rpc` session lists
  the models then queries **the thinking levels offered by each model**
  (`get_available_thinking_levels`). The catalog now exposes `model_efforts`:
  key absent = unknown (fall back to the global axis), key present (even empty) = known.
- The effort pickers (agent profile, instance custom agent, Node Inspector,
  Merge Inspector) only offer the levels the selected model supports; an explicit value
  that became unsupported stays visible but disabled, with a warning.

## 1.86.1
**Outputs inherited from a previous execution.**

- A node's completion commit **no longer embeds `.pdo/artifacts/`**, even if the target
  repository does not ignore `.pdo/` (amendment to an earlier decision record). The rest of `.pdo/` still follows the
  target repository's `.gitignore`.
- `GET /runs/{run}/nodes/{node}/io` marks `inherited: true` an output file older than the
  iteration's `started_at` (or the Run's if the node never started), **or tracked by
  git in the worktree and unmodified** (arrived with the checkout, whatever its mtime;
  a tracked file that the current execution rewrote becomes its own output again); the panel
  badges it "inherited" and **does not show its frontmatter verdict**. A mixed image
  list shows "k inherited" and greys out the thumbnails concerned. The file stays listed
  (the restarted agent builds on it).
- `GET /runs/{run}/artifact` answers `Cache-Control: no-store`.
- The preamble no longer presents as "partial output of the interrupted attempt" a file
  older than the Run itself, nor a file **tracked by git and unmodified**: the
  worktree checkout happening a few ms *after* the Run starts, only the git signal
  keeps out another ticket's report inherited through the source branch. A tracked file that the
  interrupted attempt rewrote is still passed to the restarted agent.

## 1.86.0
**Declared wait, base preamble, children wait.**

- **Declared wait.** A freshly spawned `interactive` node is no longer `awaiting_user`:
  it has the color of a working node. The agent declares its wait with
  `pdo wait-user [--message "<question>"]` (accepted on any node with a live session,
  interactive or not; named refusal `node_is_script` / `node_session_not_live`: tmux is the
  authority, not the projection alone: a pane dead before the sweep ran is refused, exit 3;
  idempotent): node and run turn `awaiting_user`, the message (≤ 100 characters) is the
  reason in the banner and in `awaiting_reason`, **without** `awaiting_reason_code`. The
  `completion_not_released` refusal of a `pdo complete` also declares the wait. Back to `running`
  on a human's **Enter key** crossing the UI's PTY bridge (after at least one
  byte typed since the declaration; arrows, wheel, mouse and `paste_text` do not count)
  (new `node_resumed` event) or on the release of the completion.
- **Breaking: preamble.** The preamble is identical for all agentic nodes: no more
  interactive Completion block nor "Orchestration: creating child Runs" section. The
  toggles only add the `/pdo-interactive` and/or `/pdo-orchestrate` invocation lines
  after the role prompt (byte-for-byte mirror in the inspector). The seeded skill
  **`pdo-interactive`** (locked, `skill_version: 1`) carries the conduct; the `interactive`
  toggle seeds its reference as `orchestrator` seeds `pdo-orchestrate`.
  **`pdo-orchestrate`** moves to `skill_version: 3`: "Waiting for your children" section
  around `pdo run wait`, binding contract moved from the amendment, no more periodic
  polling. The seed mechanism carries a list.
- **Children wait.** `pdo run wait [--all] [--timeout <s>]` from a node session: blocking
  long-poll on `GET /runs/{run}/nodes/{node}/children/wait` (held on the daemon side at most
  25 s, the CLI loops). Exit 0 + one JSON line per child that became terminal
  (`run_id`, `name`, `status`, `reason`, `children_active`); exit **2** on timeout
  (nothing on stdout); exit 1 daemon unreachable or outside a session (`not_in_node_session`);
  no active child: `{"noop":true,…}`. An `awaiting_user` child does not wake the call
  but makes the parent node and its run `awaiting_user` **by derivation at read time**
  (list, detail, children; nothing written to the parent's log; recursive on the tree),
  reason "child run <name> is awaiting you", parent node `awaiting.cause = child_awaiting`
  (its last iteration too, so that the node detail banner shows).
- **Wire.** `nodes.<id>.awaiting` (`cause`, `message`, `since`, `child_run_id`) on
  `GET /runs/{id}`; a run's `awaiting_reason` can now be a declared wait (the
  `awaiting_reason_code` slug remains the only incident marker).

## 1.85.0
**Steering messages in Stats › Performance.**
Third metric `Steering` (messages typed by a human per execution) on the pipeline and model
axes, plus a `Steered executions` card (share of successful executions with ≥ 1 message).
The counter is derived from transcripts (claude, copilot, pi), never persisted: launch prompt
excluded, messages pasted by the daemon excluded via the `[pdo-runtime]` prefix now
set at the tmux chokepoint (`send_message` / `paste_message`). opencode and Infrastructure show `—`
with a reason, never `0`. Eighth "Steering" capability in the harness support table.

## 1.84.1
**Terminal text selection cleared on the first mouse movement.**
With tmux mouse mode (tracking every movement, DECSET 1003), xterm.js reported each
buttonless pointer move to the pty and cleared its own selection on that "input",
making copying nearly impossible. These moves are now stopped in the capture phase as long
as a selection exists; drag, click and wheel still pass.

## 1.84.0
**Run list as a tree.**
Child runs (created via `pdo run create` from a node session) collapse under their
parent: only roots are at level 0, a chevron expands each parent, and a row of
counters aggregates the subtree (finished / failed / stale / running). A global button expands or
collapses everything; the Settings "Child runs" preference (local to the device) sets the default
state. The pipeline filter keeps the parent of a filtered child; an archived parent becomes a
leaf again and its children move up as roots. The orchestrator node and its Orchestration tab
show an orange badge for "stale" children.

## 1.83.0
**Files and images passed to the child run.**
`POST /runs` multipart accepts a repeatable `files` field next to `images`: any file lands in
`_input/` of the child worktree, the input node sees it under `## Input Files` in its preamble and on its
input port. A duplicate name is **refused** (named 400) instead of silently overwriting. `pdo run create`
gains `--input-file`, `--image` and `--file` and switches to multipart as soon as an attachment is present.
The "New run" modal replaces the "Images" field with "Attachments" (thumbnails + chips, counter, budget).
**New setting** `max_attachments_mb` (default 50, env `PDO_MAX_ATTACHMENTS_MB`): a single budget per run,
shared between the `POST /runs` body limit and the client-side guard. The seeded `pdo-orchestrate` skill moves
to `skill_version: 2` and fixes its examples (`--pipeline`/`--project`/`--variable` did not exist).

## 1.81.0
**Deployment behind a reverse proxy.**
`pdo daemon` and `pdo service install` now accept `--bind <ip>` or `PDO_BIND`.
The explicit address survives updates, the service units deduplicate their `PATH` and
state that harnesses use the interactive shell's `PATH`. The README groups
the `pdo` commands in a table and documents the persistent systemd drop-in.

## 1.80.0
**Interactive node: "Mark ready for completion" hands completion back to the agent.**
On an `interactive` node, `pdo complete` run by the agent is now **refused** (exit 3, guard
`completion_not_released`) until the user has released completion: the agent is invited to ask for the click.
The node panel offers two buttons side by side: **Mark complete** (takes the artifacts as they are, completes
immediately: behavior unchanged) and **Mark ready for completion** (`POST /runs/{id}/nodes/{node}/release`,
command `release_node_completion`, event `node_completion_released`, idempotent). Once released, the node goes back to
`running`, the Run is no longer `awaiting_user`, and the agent completes when it is done. Release is
refused (409 `run_not_live`) without a live session.
## 1.79.0
**Review page: comment carry-over / outdated, Review quick access, Repositories tab.**
When the displayed pair has moved since a comment was written (node redelivery, merge-back), the daemon
**maps the anchor at read time** (`GET /runs/{id}/review/comments?from=&to=` adds `outdated` / `mapped_line` / `moved`
and returns `from_sha` / `to_sha`): unchanged line -> comment **carried over** to its new position (chip `↳ from R…`
when the number differs); edited or deleted line -> **outdated**, collapsed at the top of the file with its original hunk,
still replyable / resolvable. Nothing is written to the event log: the original anchor remains the truth, and
`pdo review list` (fork -> tip) exposes `outdated` to the manager. `Show outdated` toggle (remembered per browser).
Canvas toolbar: the "Run repositories" button goes away, replaced by a **Review** link with a badge for pending
comments (outlined blue = sent unresolved, solid blue = unread reply, amber = resolution
proposed), on every non-archived Run. The `RunInfoSidebar` sidebar is removed: **Repositories** becomes a tab
of the Run panel (`Info | Diff | Repositories | Manager | YAML`), the Info header carries the failure / wait reason
and the edit note. Covers the second half of an earlier ticket (left open).
## 1.78.0
**Review page: conversation with the agent.**
A sent comment becomes a **thread**: the agent replies with `pdo review list [--state open|resolved|all]`
and `pdo review reply <rc-id> --text "…" [--resolved]` (author inferred from the session: `manager` or the
node id). The `review_comment_replied` / `resolved` / `reopened` events are now emitted and projected
(`proposal_pending`, `resolved_by`, `reopened_by`, `proposal_declined`). By default, an agent's `--resolved` is only a
**proposal**: the card turns amber and the human decides with **Resolve** /
**Reopen** (Reopen on a proposal = refusal, the comment stays open). New instance setting
`review_agent_can_resolve` (`PUT /settings`, env `PDO_REVIEW_AGENT_CAN_RESOLVE`, default `false`, checkbox
Settings › Runs "Let the agent resolve review comments directly"): when active, the agent resolves
directly and the human can reopen. Endpoints `POST /runs/{id}/review/comments/{rc}/reply|resolve|reopen`
(idempotent, `changed: false` without event), `GET …/review/comments?state=`. UI side: state icons
(open / proposed / resolved) and author icons, resolved cards collapsed to one line, bell badge for
unread replies (remembered per browser), eye toggle to hide resolved, blue badge on the Run's
Diff tab as long as a reply is unread. The manager's builtin prompt documents the CLI.
## 1.77.0

**Review page: inline comments, drafts and send to the manager.**
The `+` widget on a diff line opens an editor under the line (Write/Preview markdown, ⌘/Ctrl+Enter,
Esc, Cancel · Send now · Save draft). A **draft** lives in the browser (`localStorage` per Run,
in-progress text in `sessionStorage`), editable and deletable, marked with an amber dot on the line.
Sending (per card, via the toolbar badge or the "Send all" footer bar)
writes one `review_comment_sent` event per comment (ids `rc-001…`, shared `batch_id`, ref pair
and SHAs), projected into `RunState.review_comments` (absent when empty: historical payloads
unchanged), and pastes **a single message** into the manager's pane (started on demand) via
`load-buffer` + `paste-buffer`. A sent comment becomes immutable and shows `rc-NNN · pair ·
Awaiting manager reply`. New endpoints `GET /runs/{id}/review/comments` and
`POST /runs/{id}/review/comments/send`; Run branch gone or Run archived -> `409 run_branch_gone`,
sending disabled with the reason, nothing is written. The `review_comment_replied` /
`resolved` / `reopened` events are defined but not emitted yet. The manager's builtin prompt gains
a "Review comments" section. Navigation between comments: `c` / `C`.

## 1.76.0

**Review page: GitHub-like diff review.** From the Diff tab,
"Expand and comment" opens `/runs/<id>/review`, a full page (new tab, reloadable,
ref pair in the URL). It lists the files on the left with their +/−, renders the diff **side-by-side**
by default (unified toggle remembered locally) via a third-party component (`@git-diff-view/react`), and
lets you **expand the context** hidden between hunks from the file's content at a ref. A
**source -> destination** picker offers the Run's refs exposed by the new `GET /runs/{id}/refs`:
fork point, tip, and for each delivered node its `before`/`after` labeled by name and iteration;
default fork -> tip, unknown ref -> fall back to the default with a notice. The panel of a delivered or running node
gains the "Review this node's delivery" shortcut. No "node diff" surface; comments
will come in a later ticket.

## 1.75.0

**Run-level Diff tab that works.** A Run's diff is
now computed in the Run's **effective repository** (the worktree's target repo), no longer in
`state.repo_root`: on a target repo distinct from the daemon's cwd it rendered "No changes". The daemon
exposes `GET /runs/{id}/diff/structured` (files, hunks, +/− counters, fork -> tip refs) and
`GET /runs/{id}/file?path=…` (guards: path outside the repository -> 400, ref/option -> 400, unknown -> 404).
UI side, the Diff section of the Info tab becomes a dedicated **Diff tab** (`Info | Diff | Manager | YAML`):
sticky summary, file ledger, flat transcript with per-file collapse persisted across tabs,
intra-line highlighting. An **archived** Run shows "Diff not preserved for archived runs" (404 on the API side).
The node picker and the Diff section of the Info tab are removed; the *Changes* stat opens the Diff tab.

## 1.74.0

**Page mounts: `pdo page mount|unmount|list` and read-only serving under `/pages/<name>/`.**
An agent or an operator binds a name to a
directory on disk and opens it right away in the browser as real HTML (MIME type guessed, scripts
executed); the content served is the disk's at request time, with no remount or rebuild. The same three
operations over HTTP (`GET|POST /pages`, `DELETE /pages/{name}`), mounts persistent across restarts.
A mount made from a node session carries the Run's id and disappears when it is archived; outside a Run
it lives until unmounted and goes into the `audit_log`. Missing file under `/pages/` = real 404
(never the SPA shell); paths canonicalized and confined to the mounted directory; `.pdo/artifacts/` cannot be
mounted. Storage lives in a new `page_mount.rs` file of the daemon crate (standalone module:
table + queries), hence the layout ratchet.
## 1.73.2

**The daemon startup banner announces a browsable URL.** `pdo daemon` always listens
on `0.0.0.0:<port>`, but a browser opened on `http://0.0.0.0:<port>` sends an
`Origin` that the WebSocket guard refuses: half-loaded UI, "reconnecting…" footer.
The log line keeps the bind address for the operator and adds `— open http://localhost:<port>`
(unspecified bind `0.0.0.0`/`::` -> `localhost`; concrete bind announced as is).

## 1.73.1

**Stats › Cost: a pipeline's headline no longer aggregates Infrastructure/Unassigned cost.**
Only `Node` contributions feed the pipeline/project headline and the pipeline level of the
model axis; the Infrastructure/Unassigned rows stay listed and drillable, and the instance
total still counts every contribution (the earlier decision unchanged): the sum of the rows can
now exceed the headline, which is intended.

## 1.73.0

**Stats › Performance "By model": context peak and duration per model.** The second grouping select ("By pipeline" / "By model") is independent
of the sort ("By context" / "By duration"). In "By model", the Model -> effort -> Pipeline ->
Node tree carries the median context peak and the median duration with the same six-statistic boxes,
`measured` / `expected` / `missing_reasons` unchanged: each session file's peak
is attributed to **that file's model** (a sub-agent has its own), same split as Cost: source
first (`claude` per message, `pi` model + provider + thinking level, `copilot` model + effort at
usage points), falling back to the requested one marked "?" otherwise, nothing
invented when neither speaks. In "By pipeline", a Node's drill ends with
its model × effort pairs (distinct peaks and durations side by side); the Infrastructure row stays
kept on this axis and out of the model axis. Provenance in a tooltip as in Cost. Additive wire
(`by_model`, `models` on Node leaves); Performance memo invalidated by the same
fingerprints (events, mtimes): nothing materialized.

## 1.72.0

**pi and copilot sources: observed model and effort, cross-harness merge by verbatim id.** The harness capability
extends the observed identity source beyond `claude`: `pi` carries model and provider on each message and reads the thinking level
from the level-change event; `copilot` (verified in 1.0.83) logs the
chosen model and reasoning effort at session opening, then the model on each usage point.
Observed effort takes precedence over requested effort, provenance stated in a tooltip ("?" mark
reserved for requested/mixed); the same model id launched through two harnesses makes **one row** with two
harness columns, totals added up; the provider only appears in a tooltip, never
in the identity. A pinned alias and a dated observed id stay two rows. `opencode`, with no cost source,
stays absent from the "By model" axis and `—` on the other axes.

## 1.71.0

**Stats › Cost "By model" for claude.** The
"Cost grouping" select gains the "By model" option: master/detail drill Model -> effort -> Pipeline ->
Node reusing the existing one, verbatim model ids (a pinned alias and the observed id stay two
rows, never falling back to a family). On the backend, the harness capability
gains an observed identity source: `claude` reads the per-message model from transcripts
(cost split per message, a two-model session costing and counting in each bucket),
while `pi`/`copilot`/`opencode` fall back to the model requested at `node_started`; the cost fold
carries model × effort slices (effort "not set" in italics when neither requested nor observed)
and the memo stays intact. The `/stats/cost` wire grows additively: `by_model`,
model × effort pairs as Node leaves on the By pipeline/By project axes, provenance
`observed | requested | mixed` per bucket ("?" mark, the words living in tooltips,
never the word "real"), per-bucket coverage and `by_period` at every level. Title
"per execution" on the model axis and at the Node level, "per Run" elsewhere.

## 1.70.0

**"Orchestrator" toggle + Orchestration tab + badges.** An agent node gains an "Orchestrator" toggle in its edit detail (under
"Interactive", frozen at spawn, immutable during the run) that does four things: it
sets the `pdo-orchestrate` skill reference on the node (visible in the picker, counted in the
semantic diff, removable with the existing "skill missing" warning); it makes the
NodeRun prompt amended at spawn with a `/pdo-orchestrate` invocation line and the
Orchestration contract block, rendered after the role prompt, never in the textarea (toggle and
text cannot diverge), toggle off being byte-identical to before this change; the runtime preamble
documents `pdo run create` among the CLI capabilities (universal, predating the toggle). In a run, the
orchestrator node's detail panel splits into two tabs "I/O" (default, content
unchanged) and "Orchestration": the node's children list via `GET /runs/{id}/children`
(status, started, ticking duration, cost), a click on the title opening the child run with a
"← Back to Orchestrator" bar that returns to the parent on the Orchestration tab, and
green/red/blue badges with counters (finished/failed/in progress; an `awaiting_user` child counts
as blue) in the tab header and on the card in the canvas, hidden while there are no children.
Nodes without the toggle stay strictly identical.
## 1.69.0

**The Pipeline Manager becomes opt-in.** There is no longer a systematic `pdo-mgr-*` session: a run is born
without a manager, and the Manager tab appears on every live run with an empty state ("No manager
on this run", a "Start manager" button, a link to Settings). The session starts on demand
(`POST /runs/{id}/manager/start`, idempotent) and stops with a two-step confirmation
(`POST /runs/{id}/manager/stop`). Two instance settings join Settings > Agents >
Pipeline Manager: `manager_enabled` (auto-spawn when a run is created, using the stored -> env -> default
machinery of the decision record, seam `PDO_MANAGER_ENABLED`) and `manager_profile`, which pins the
manager to an agent profile (harness, model, effort, overriding the run's tier) with a warned fallback
to "Follow the Run" if the named profile has disappeared. The stored value is never
rewritten, and a PUT naming an unknown profile is a 400. `has_manager` is an observed fact
(a `tmux has-session` probe on every `GET /runs/{id}`), never a projected state: a manual stop,
the orphan sweep and a daemon restart cannot desynchronize the UI. Name reservation
now goes through `ManagerStarted` / `ManagerStopped` events (see the decision record), emitted before the tmux
spawn on every path, automatic or manual.

## 1.68.0

**Strong link between orchestrator and children.** A node
carrying the "Orchestrator" toggle (set by an earlier change, frozen in the `node_defs` snapshot of
`RunStarted`) can no longer complete while its child runs (`parent_run_id` +
`parent_node_id`) are non-terminal: `pdo complete` is refused with a 409
`children_pending` and a counter (active/failed; exit 3 recoverable as long as no child has
failed, exit 4 as soon as a child is `failed`). On refusal, a `NodeAwaitingUser` marker
(`reason: children_pending`, idempotent) parks the node and arms a detached watcher that, as soon as
all children are terminal without failure, completes the node through the common path (source
`children_settled`: delivery, validation, terminal event and advance identical to a `pdo complete`).
A child that is `awaiting_user` or `paused` also holds the node; user arbitration (retry,
`Mark complete`) or the `mark_node_done` override, deliberately not gated, resolves it. No
death propagates downward: the link only reads. Stopping, archiving or forgetting the
parent does not touch the children, a restart re-adopts the live children, and a node without the
toggle is never held.

## 1.66.0

**`pdo run create <pipeline>`: create a child run from a node session.** A new CLI subcommand, a thin client of
`POST /runs`: every creation field becomes a flag (input, variables, skills, agent_choice, harness, sandbox,
target_repo(s), source_branch, name, auto_name, auto_fail, provisioning). Identity travels with the session,
never in the body: launched from a node session (`PDO_RUN_ID` / `PDO_NODE_ID`), the
subcommand creates a run mechanically linked to that run and node; outside a session, the run is a root and
`--target-repo` becomes mandatory (readable refusal from the daemon). The child's Project
defaults to the parent's. Daemon refusals come back as is on stderr with a non-zero exit code.

## 1.67.0

**The run list makes the "orchestrated" provenance visible and navigable.**
Every child run carries a neutral badge (GitFork) next to the trigger badge: accent/Zap for a
trigger, grey/GitFork for an orchestrated child, and both coexist. An orphan (forgotten parent)
stays visible but dimmed and inert. The badge is clickable: it opens the parent run
in the view and highlights it (`stopPropagation`, scroll-into-view). A fourth
"roots only" filter axis (icon-only GitFork chip, ON by default, offered only if at least one
orchestrated run exists): children disappear, the filter applies before the active/archived
split, and the "Clear filters" cross resets the toggle. All of it is view computation on
`parent_run_id`: no new endpoint, symbols only in the list, words in the
`title` attributes (tooltips counted: trigger name, total number of children).

## 1.65.0

**A run created from a node session carries its provenance mechanically.**
`POST /runs` reads the session identity (headers `X-PDO-Session-Run-Id` /
`X-PDO-Session-Node-Id`, fed by `PDO_RUN_ID` / `PDO_NODE_ID` in the sandbox) and, after
checking that the node session is **live**, freezes `parent_run_id` + `parent_node_id` in
`RunStarted`. Provenance is never declared: any parent key supplied in the body
gets a 400 as an unknown field, and an invalid claim (unknown run, unknown node, node without a
live session) gets a 403 before any effect. Without a claim, the run is a root; the child's Project
defaults to the parent's, explicitly overridable, with no special sandbox/harness inheritance.
`RunState` and the run list project both fields, and the new endpoint
`GET /runs/{id}/children` groups children by parent node with status, `started_at`,
`completed_at` and cost **derived at read time** through the existing cache (never persisted;
unavailable means the key is absent, never `$0`). A child remains an ordinary run: it opens in the
editor with its own graph.

## 1.64.0

**The `pdo-orchestrate` skill is seeded in the Skill bank.** First seeding mechanism of the product:
at every daemon start, the skill is written into a "PDO" folder, created if absent,
content rewritten if the copy versioned with the binary differs, re-seeded if the
disk folder is deleted or corrupted. It is locked: any write through the bank
(edit, rename, delete, files) answers 403 `locked`, the surface shows a
"Managed by PDO" badge and hides the editing gestures. It remains selectable and deliverable like
any skill. The layout ratchet is realigned on main (drift present since an earlier
change, no new root file added here).

## 1.63.1

**The Settings page closes again.** `SettingsSurface` and `StatsModal`, two
siblings always mounted in `App`, shared the same React key (`0`). React 19
(`mapRemainingChildren`) indexes its remaining children by `fiber.key` alone, so the second
overwrote the first and the opening update landed on the wrong fiber: the
surface became permanently impossible to close (cross / Cancel / Escape dead, DOM frozen). Namespaced
keys (`settings-N` / `stats-N`) plus a regression test `App.settingsClose.test.tsx`
that mounts the real `App` and covers the three closing paths (cross after a Stats
cycle, Cancel, Escape).

## 1.63.0

**Story delivered:** `pi` becomes the third first-party harness. Merge of
the integration branch (four sub-tickets) into `main`. The four sub-tickets below
had been numbered 1.58.2 -> 1.62.0 on the integration branch while `main` published the
1.59 to 1.61 line (in-app update): they ship together in 1.63.0.

### `pi` staging set

**`pi` staging set filled at node spawn.** The sandbox container is born with the first-party
harness homes mounted **empty** (`~/.pi/agent`). A harness's set
(auth, settings, catalog, extensions, skills, never `sessions/`) is copied **once per (Run,
harness)**, at the spawn of the first node that resolves it, behind a marker `<staging>/sets/<harness>`. A
claude-only Run therefore never ships the `pi` auth. The set's env (`PI_SKIP_VERSION_CHECK`, `PI_TELEMETRY`) travels
in the `docker exec`; `pi` sessions are brought back to the host at merge-back under the same
encoded folder, and cost/context reads the staged sink while the Run lives. At a sandboxed spawn, PDO runs a `which`
of the binary in the container: if absent, one WARN per Run and the node goes **Interrupted** with the reason
`harness_binary_missing` (PDO does not provide the image, add `pi` to the profile).

### Instrumented `pi` harness

**Instrumented `pi` harness.** The embedded `pi` descriptor fills the
capabilities left as `None` by the first-party descriptor change: **transcript by identity** (JSONL `*_<session_id>.jsonl` in the
folder `~/.pi/agent/sessions/<encoded cwd>/`), **reported cost** in dollars (sum of assistant `usage.cost.total`,
constant 1.0, shown without `~`, `—` if a message cannot be priced), **context** (peak of
`usage.totalTokens` read against the catalog window) and **turn end** through an `agent_settled` extension
injected into the `{settings}` hole (`-e <file>`), which runs `pdo complete --auto` when
`autocomplete_turn_end` is checked, with no forced exit of the TUI so resuming stays possible. The sweep keeps the
session tail as a fallback. The cost of a mixed Run is broken down by harness (`by_harness`, slices
`derived`/`reported`). Support table and README prerequisites (reachable `pi` model catalog) updated.

### First-party `pi` descriptor

**`pi` harness, first-party descriptor** (the decision records on the harness tiers are amended).
`pi` joins the embedded tier (`claude`, `opencode`, `copilot`, `pi`): a resident TUI in its pane
(`exec pi -a … --session-id <id>`), pre-approved project files, session identity imposed by PDO,
resume **by identity** only (no blind resume). The catalog reads `--list-models`
(`provider/model` models with a context window, served in `GET /settings.model_contexts`) and the
`--thinking` line of `--help` (efforts). The probes declare `None` for cost, transcript, turn end,
limit anchor, staging and context: the support table gains the `pi` 0.85.1 column. The `{settings}` hole
carries `-e` and stays empty until the instrumentation change; the `Stop` hook JSON is now only written for a
harness whose turn-end substrate is the claude transcript. README prerequisites: `pi` auth done
on the host, binary in the user PATH.

### `StagingSet` prefactor

**Sandbox prefactor: `StagingFloor` becomes `StagingSet`.**
The staging capability now returns, per harness, a set (`$HOME`-relative entries, exclusions, env,
*transcripts* entries) plus autonomy fixups; merge-back walks the *transcripts* entries of all
sets. `claude` is re-expressed in this form, byte for byte (the five staging guarantees intact);
`copilot` and `opencode` declare `None`. No observable change; the "Sandbox staging set" row
of the support table replaces "staging floor".

## 1.61.1

**Story delivered:** the in-app update integration branch (three sub-tickets)
joins `main`. The HP suite was not replayed for this merge (human decision); the systemd check of the
stable path (`systemctl --user cat pdo` points to `bin/pdo`) remains manual.

## 1.61.0

**In-app update: detached executor.**
An **Update** button appears in the "What's new" modal and in Settings > Version & update
when a newer version exists (Homebrew or script install method; disabled with a
reason if it is unknown). After confirmation (command shown, restart mode, active Runs,
survival of tmux sessions), `POST /update/apply` launches a detached executor that updates, stops
then restarts the daemon with its current arguments (or through the systemd/launchd supervisor, stable
path of the unit). The UI waits, reconnects and reloads on the new version; the attempt
(status, versions, log) can be viewed in Settings through `GET /update/attempts/{id}/log`.

## 1.60.0

**"What's new" modal on clicking the version.**
Clicking the version in the status bar opens a markdown modal listing the notes of the
missed versions (most recent first, pre-releases excluded, links to the GitHub releases),
served by `GET /update/changelog`. If the check is disabled or the source unreachable, the modal
reports the fallback and shows the `CHANGELOG.md` embedded in the binary; when up to date, it says so and
shows that same changelog. The footer reminds the manual update command (one-click copy).

## 1.59.0

**Version check by the daemon and a read-only "Version & update" section.**
The daemon queries the latest published release (configurable source, cache, check can be disabled)
and exposes `GET /update` / `POST /update/check`. The footer carries a "-> x.y.z" badge when a
newer version exists; it opens Settings > General > "Version & update", which shows the
installed version, the latest published one, the date of the last check, the install method and the manual
update command. No automatic update: read-only.

## 1.58.1

**Delivery of the Settings revamp story:** merge of its integration branch
(two sub-tickets) into `main`. No functional change compared to 1.58.0.

## 1.58.0

**Settings: Agents and Sandbox & worktrees categories as inline sections.**
Agents exposes Harness & models, Agent profiles and Skills; Sandbox & worktrees exposes Default sandbox,
Staging profiles and Worktree provisioning. The former "Manage…" panels are mounted inline and keep
their own persistence ("saves as you go"), outside the Save of the instance form. The former centered dialog
and the drill-down (back chevron) are removed. "Manage staging profiles" in New Run
opens Settings directly on Sandbox & worktrees > Staging profiles; New Run sees a created profile or
a modified default without a reload. Deliberate exception: the Skill bank stays a wide drawer opened
over the Settings (Esc returns to it). Happy path 2, step 13, updated.

## 1.57.0

**Full-window Settings.** Settings open on the same shell as Stats: a rail of four categories (General, Agents, Sandbox & worktrees, Diagnostics), a column of
subcategories by anchor, a single Save with a draft indicator per category and a confirmation on
close if changes are not saved. No setting disappears; the single-tab mode stays
persisted per device under General > Interface. Agents and Sandbox keep their existing panels
("Manage…") pending the second ticket.

## 1.56.0

**Skills travel with the document.** Exporting a pipeline whose
nodes select product skills produces, next to the YAML, a **sidecar** `<pipeline>.skills.zip`
(entries `<pipeline>.skills/<id>/SKILL.md` + reference files): a *Skills (N)* button in the bar
of the portable document, endpoints `GET /pipelines/{id}/document/skills` and
`GET /runs/{run_id}/pipeline/document/skills` (204 without skills). Import (*load files…* accepts YAML +
zip; `POST /pipelines/import` takes a base64 `skills_sidecar`) recreates in the bank the skills whose
id is unknown, **with the same id**, in a root folder *imported with <pipeline>*; a known id stays
intact; a name already taken is suffixed `-2`, `-3`… with a warning; an id absent from the bank
and the sidecar produces a warning, never a failure. The response carries a `skills` report
(`created`, `kept`, `renamed`, `missing`, `folder`). The document's YAML does not change.

## 1.55.0

**Delivery of effective skills in the worktree.** When
PDO creates a worktree (the Run's or the sub-worktree of an isolated node), it copies the node's
effective skills into `.agents/skills/<name>/` and puts a relative link `.claude/skills/<name>` per
skill. The content is **frozen at the Run**: an additive snapshot under `.pdo/runs/<run>/skills/`, outside the
worktree; editing the bank after launch changes nothing for the following nodes. Delivered
paths are excluded from versioning at skill granularity (`# pdo <run>` lines in the target repo's `info/exclude`,
removed at Run cleanup) and filtered out of the completion commit even after `git add -A`.
A versioned `.agents/skills/<name>` stays intact and tracked; the PDO skill of the same name is ignored and
reported (`skipped_skills` on `RunStarted` / `NodeStarted`, visible in the node inspector).

## 1.54.0

**Skill import from a Source.** From the bank, *+ Add ▾ >
Import from a source…* accepts a GitHub repo URL (root, branch, `/tree/<branch>/<path>`),
an SSH URL or a local folder: PDO does a shallow clone with the git credentials of the daemon's user,
recursively scans for `SKILL.md`, validates each frontmatter and presents a checkable list
(invalid ones greyed out with the reason, name collisions to resolve explicitly: replace / rename /
ignore, nothing is written while a choice is missing). Checked skills land in a **Source
folder** named after the Source, which carries its provenance (URL, ref, commit, path); each imported
skill keeps its own, even when moved. *Update from source…* rescans, shows the diff (updated,
unchanged, new at the source, moved out of the folder, gone) and updates after confirmation. Reference
files are copied in full. Endpoints: `POST /settings/skills/scan`,
`/import`, `/settings/skill-folders/{id}/rescan`, `/update`. Schema: skill provenance moves
from `(source, source_commit)` to an object `{url, ref, commit, path}` (additive columns, a 1.51 database
is readable as is).

Touch-ups after the Feature Path: *Update from source* only touches the skills of the targeted
folder (two folders imported from the same repo no longer overwrite each other; a skill from the same
source filed elsewhere is reported as `already in <folder>`); a scan's clone is isolated per
daemon process; a checked "same commit" skill offers replace / rename / ignore instead of
failing at import; the modal warns when a folder of the same name already exists at the destination and
offers to import into it; `Esc` closes the modal after a partial import; the update diff labels
"N reference files changed".

## 1.53.0

**Skills: per-tier selection and effective skills with origin.** A skill is checked at three levels: Instance (settings), Project (project sheet) and Node
(pipeline inspector). A Run launch inherits the first two, with RUN skills
added on the fly (checking a folder checks its skills). A node's inspector shows the list of
*effective skills* with the origin of each (INSTANCE / PROJECT / NODE / RUN) and the list frozen at
spawn (`NodeStarted.skills`). Deleting a skill from the bank lists its referents (projects, nodes);
orphan references keep the id, are shown struck through with a warning (inspector, pipeline lint
banner, New Run modal) and the Run still launches, the skill being ignored
(`missing_skills`). API: `GET /settings/skills/{id}/referents`.

## 1.52.0

**Skill reference files.** A skill can
embed files next to its `SKILL.md`: drag and drop into the paste modal
(files staged before creation, "Create skill + N files") or into the detail's *Files* tab,
multi-select explorer (host path), deletion with inline confirmation, plain-text editing
with explicit save (`⌘S`). A dropped `SKILL.md` replaces the current text (undoable). Limit
10 MB per file, subfolders kept, traversing paths refused. REST API under
`/settings/skills/{id}/files`.

## 1.51.0

**Skill bank.** The instance manages a skill bank from *Instance settings > Manage skills…*: creation by pasting a `SKILL.md`
(frontmatter validated live: kebab-case name, mandatory description; refused without any
disk write), filing into folders by drag and drop, inline rename (case-insensitive uniqueness) and
deletion preceded by an inventory of referents (instance, projects, pipelines, runs).
Each skill lives under `<repo>/.pdo/skills/<id>/SKILL.md`, next to `pdo.db`. REST API under
`/settings/skills`.

## 1.50.0

**Declarative worktree provisioning.** An isolated Run or Node worktree
receives the primary repo's resources that a fresh Git checkout does not contain
(`.env`, `node_modules`, models, fixtures…), declared as `.gitignore` patterns on three lists
(copy, hard link, symbolic link) at the Instance, Project, Run and isolated Node levels. Rules
compose additively; the most specific mode wins; a mode conflict at the same level is refused before
launch. The recipe is **frozen per Run**: a Node restarted on the same iteration keeps its sub-worktree and
its edits. A provisioning error interrupts the Run before any spawn and names the path, the mode and the cause.

## 1.49.0

**A single delivery contract for Agents and Scripts.** *Breaking.*
A Node no longer receives any Git instruction: it modifies files, and the runtime delivers
what it leaves. On completion, PDO keeps the commits the Node made itself, stages the
rest with the semantics of `git add -A` and creates **one** commit `<node-id> iter-<N>: completed`
under the configured Git identity, with no trailer. An isolated Node then has its sub-worktree
merged into the Run's branch; a non-isolated Node has already committed in place. No remaining
change means no commit, so never an empty commit.

This delivery is **a single operation** that the four completion paths go through:
automatic completion (`Stop` hook and turn-end watch), `pdo complete`, manual completion
(`mark_node_done`) and the end of a Script. It runs **before** the terminal event,
so before any downstream start: an isolated Node forked afterwards sees the work of an upstream
non-isolated Node. Manual completion used to do neither merge nor commit, and the asymmetry that
the earlier decision record listed as an accepted limit disappears.

**The `doc_violated_code_immutability` refusal is removed, with all its surfaces.** A non-isolated Node that modifies tracked files is no longer refused: its work is delivered. The slug disappears
from the refusal body, from `awaiting_reason_code`, from the `pdo complete` message and from the client. The
`merge_failed` refusal is replaced by **`delivery_failed`** (`500`), which now covers
staging, commit and merge: it appends a `NodeInterrupted`, parks the Run `awaiting_user`
and **keeps the work on disk**, without undoing or cleaning anything.

**Staging excludes nothing.** PDO removes none of its own runtime paths: the target repo's
`.gitignore` is the only exclusion policy. A repo that only ignores `.pdo/runs/` will
therefore see the blackboard (`.pdo/artifacts/`, `.pdo/prompts/`) enter the delivery commits of
its non-isolated Nodes: ignore `.pdo/` as this repo does.

**New `node_delivered` event** (`before` / `after`, the two heads of the Run's branch),
projected onto `nodes.<id>.delivery`. The **per-NodeRun diff** relies on it: it now exists for
any Agent or Script that delivered changes, isolated or not, and is no longer reserved for Nodes
that owned a `pdo/sub-*` branch. The UI diff selector lists what the NodeRuns
delivered, in addition to what they are. Like the Run diff, it excludes `.pdo/`.

**Sharp-tool stance kept.** Several non-isolated Nodes can run at the same time:
the runtime adds no serialization. The first to complete commits all the non-ignored state
then visible, under its own message: isolation remains the way to get reliable
attribution.

## 1.48.0

**Isolation travels through the library and through import.** A library entry of type `agent` or
`script` now carries `isolated_worktree`, instantiation restores it
as is, and the library preview names the workspace of each entry. Without this, a starred entry
fell back to its type's default on every drop on the canvas: an Agent parked in the Run's
worktree silently forked one of its own.

Isolation also enters the entry's identity. **Consequence on upgrade**: an
entry written before this version says nothing about its workspace; it reads as its type's default
(isolated Agent, shared Script). So nothing moves for most entries, but a Node that
you had taken out of isolation will read `out of sync` against its entry until you
update it. That is the real divergence, not a false positive.

Workflow import: any imported role, annotated placeholder included, becomes an **isolated** `agent` and the
draft writes the line. Import never infers isolation from the prompt, the role name, its
outputs or its membership in a `collection` region.

## 1.47.0

**`agent` replaces `doc-only` and `code-mutating`; isolation becomes explicit.**
*Breaking.* The two former types named an *effect* while the runtime only read a working
directory from them. A single agentic type remains, `agent`, and where the NodeRun
works is written on the Node: `isolated_worktree: true|false`.

The break is clean: **no alias, no migrator, no dedicated diagnostic**. `doc-only` and
`code-mutating` take the path of any invalid value: coercion to `agent`
with the generic unknown-type warning, so a Node that loses its sub-worktree without
saying so. **Existing Pipelines are converted by hand**: a former `doc-only` becomes an
`agent` with `isolated_worktree: false`, a former `code-mutating` an `agent` with
`isolated_worktree: true`. The Pipelines shipped in this repo are rewritten; **those of the
instance (`~/.pdo/pipelines/`) are not**, as they are outside the repo.

The Document always writes the choice for an `agent` and a `script`, even at the default value
(isolated Agent, shared Script): you read where the Node works instead of remembering a default.
`merge` stays isolated by design and exposes no setting; `start` and `end` carry none.
Isolation is **frozen at NodeRun spawn**: an edit moves the next launch, never
a live run, and a resume finds the directory it had left.

On the editor side, the inspector replaces the type selector with a fixed type and a
"Workspace" section that names the two places and shows the resolved directory; the canvas replaces the two
markers `doc-only` / `code-mutating` with a branch glyph on the Nodes that fork a
worktree (the isolated `agent` and the `merge`). Workflow import no longer guesses: an imported role
becomes an isolated `agent`, with no prompt, name or output heuristic.

## 1.46.0

**Pipelines belong to the instance and travel by document.** *Breaking.*
The `repo` / `user` / `library` distinction disappears from all surfaces (list, edit,
save, delete, launch) and `GET /library/pipelines` no longer exists. Pipelines from the
former locations (a repo's `.pdo/pipelines`, user pipelines, `.pdo/library/pipelines`)
are migrated once at boot to the instance registry, collisions renamed, prompts included;
nothing reads the old files afterwards.

Sharing becomes explicit: the YAML tab of a Pipeline, and of a Run, exposes a **portable
pipeline Document** (`pdo_pipeline: 1`) with copy and download, which the import modal
rebuilds into an independent pipeline. The document embeds the graph, positions, notes,
variables and prompts, expands shared nodes into ordinary nodes, and carries no secret,
no environment, no runtime value, no instance configuration: a named agent profile goes back to
**Inherit**. An invalid document or one of unknown version is refused without creating anything.

## 1.45.0

**A single attributed cost fold for the Run, its Nodes and Stats.** The costs of
Claude and Copilot subagents belong to the parent Node and each Claude message is deduplicated
at Run scale. `GET /runs/:id` now exposes a cost derived at read time on every agentic
Node; an unknown value stays `null` and is shown as `—`, never zero.

## 1.37.0

**Library assistant: a single assistant, focus per message, reap on inactivity.** (The decision record
amends the previous one on the assistant's lifetime, spawn and sweep.) No data migration; the SQLite column
`libassist_idle_ttl_secs` is added by an idempotent `ADD COLUMN` at boot, like its neighbors.

The assistant's lifetime unit was the wrong one: one `claude` per pipeline, alive as long as
the **Assistant** tab was displayed. It becomes **the human**: one assistant for the whole
daemon, which learns with every message which template is open, and which dies when nobody
is editing anymore.

Breaking changes on the HTTP API:

- **`POST` / `DELETE /sessions/{pipeline_id}/libassist` -> `POST` / `DELETE /sessions/libassist`.**
  The pipeline id disappears from the path, and the `?scope=` parameter with it: there is only one
  session, `pdo-libassist-shared` instead of `pdo-libassist-<id>`. A client calling the old
  route gets a 404.
- **New `PUT` / `GET /sessions/libassist/focus`.** The UI declares `{pipeline_id, scope}` there, never
  a path, which the daemon resolves itself, and repeats it every 20 s while an edit view
  is open. `GET` serves the same thing as JSON, or as one sentence with `?format=text` (the form the assistant's
  `UserPromptSubmit` hook injects into its context at every message).
- **New `POST /sessions/libassist/save`.** Body `{yaml, prompts}`, **no id, no scope**: the
  daemon writes into the file the focus designates, then broadcasts the `pipeline_changed` that makes the canvas
  reload. It is now the assistant's **only** write path; `POST
  /library/pipelines` remains the UI Library's and is no longer documented to the assistant.
- **`GET` / `PUT /settings` expose `libassist_idle_ttl_secs`** (stored -> env
  `PDO_LIBASSIST_IDLE_TTL_SECS` -> 120 s), the delay after which the sweep reaps an assistant with no
  attached terminal and no edit in progress.
- **`DELETE /sessions/libassist` also clears the focus.** A client that sent `PUT focus: null` then
  `DELETE` can make do with the `DELETE`.

Visible behavior changes:

- **A single conversation, shared by all templates.** Switching from one pipeline to another no longer
  throws away the history. That is the gain; in return there is no more isolation between two
  templates edited alternately, and the assistant relocates itself via the focus at every message.
- **The sweep can now kill the assistant** (`LibAssistIdle`), which the earlier decision record forbade it to do.
  Three verdicts in order: session attached, kept; fresh focus, kept; otherwise killed after
  the idle TTL. This safety net finally bounds the truly broken case: a reload or a
  tab close sends no `DELETE` (React does not run its cleanups on unload), so the
  session survived without bound.
- **The assistant's cwd becomes `<repo>/.pdo/pipelines`** instead of the *library store*. That was a
  bug: a tab of scope `repo` or `user` edits a file of `.pdo/pipelines/`, where the `<id>.yaml`
  announced by the primer did not exist. The real path of the edited file now arrives through the
  focus, absolute.
- **The assistant's save writes into the open file, period.** The word *scope* designates two different
  trees, `.pdo/pipelines/` for an edit tab, `.pdo/library/pipelines/` for the library
  store, and having the assistant carry that word made it write a duplicate in the wrong one, leave
  the edited file untouched and announce "Saved". The argument disappears, and the class of bug with it.
- **Going to look at a Run no longer reaps the assistant** as long as a template tab stays open. "Leaving
  every edit view" is read on the open tabs, not on the active tab.

Accepted degradation: the `UserPromptSubmit` hook only exists on a harness whose launch template
exposes `--settings` (the registry's `claude`; neither `opencode` nor `pi`). Elsewhere, the primer's
equivalent instruction, to go read the focus before acting, is the only mechanism, and the daemon
says so with a `warn!` at spawn.
## 1.35.0

**Run resilience: observability and truthful state** (batch 4/4 of the run resilience spec; related
decision records). No migration: the new state field is additive (`skip_serializing_if`), and
historical logs stay readable (the machine code is derived from the prose prefix when it is missing).

A run's state becomes **self-diagnosing**: the reason for any lack of progress lives in the state,
stall detection is exhaustive by construction, and API inputs tell the truth.

Behavior changes (non-breaking for readers of historical payloads, but visible to API clients):

- **Machine reason plus prose on every lack of progress.** A park / give-up / `Interrupted` / `unrouted`
  now carries an **`awaiting_reason_code`** (stable slug: `session_died`, `spawn_aborted`,
  `boot_recovery`, `run_stalled`, `unrouted`, `region_exhausted`, `region_ended_unrouted`,
  `merge_conflict`, `merge_resolution_failed`, `merge_resolver_spawn_failed`,
  `script_validation_failed`, `frontmatter_retry_exhausted`, `doc_violated_code_immutability`,
  `agent_fail_awaiting`) **alongside** the `awaiting_reason` prose, the same slug+prose contract as a
  refusal. Exposed on `GET /runs/:id` **and** `GET /runs` (the list entry finally carries
  `awaiting_reason`), read by the manager (preamble) and the UI. No more need for `journalctl`.
- **`run_stall_reason` exhaustive by construction.** Waiting on an open region goes through a
  `match` with no wildcard on `RegionStateKind` (loop / foreach / collection): a future region type
  can no longer reopen a run frozen with `stalled=false` (end of that class of bug).
- **Unambiguous `loop_states`.** A bounded region has an entry from **lap 1** (like the legacy `Loop`
  node): "no entry" means "no loop", no longer "first lap" (amends the earlier decision record's
  caveat, carried over into the manager preamble).
- **`POST /runs`: unknown field -> `400` naming the field**, before any effect (JSON *and* multipart).
  No more silent success that discarded a misspelled field (e.g. `target_repos`). Follows the
  validate-on-write doctrine, deliberately narrower than the ignoring of *config* fields (explicit
  validation, no `deny_unknown_fields`).
- **`/commands` error bodies normalized to JSON**: no more `text/plain` swallowed by the front end's
  `.catch(() => null)` (`load_projected`, append failures, `restart_node` probes,
  `cleanup_run`). `{ "error": … }` everywhere.
- **Valid command with no effect -> honest `200 {noop, reason}`** (already carried by the foundation
  through the shared completion gate; covers `skip` of an already terminal node).

## 1.34.0

**Run resilience, batch 3/4: unblock a stuck run without defusing it** (related spec and decision
records, Sharp tool). No migration, historical data readable: the new projection fields
(`region_max_iter_overrides`, `forced_routes`) are derived from the append-only log and are **absent
from the wire** until a command sets them (existing runs serialize identically); the `required:` port
and the `skipped:` marker are also backward compatible.

New steering primitives, all exposed on `POST /runs/:id/commands` (the human forces, PDO obeys, Sharp
tool):

- **`set_region_max_iter(region_id, max_iter)`**: raises the cap of a bounded region **in flight**,
  **absolute** value (unlike the delta of `bump_region`), **uniform** for a literal cap and a `$var`
  cap. The scheduler reads the override (folded from the log) in place of the declared `max_iter`, so
  the region restarts for N laps without editing the YAML or restarting, and the effect holds after a
  reopen.
- **`force_route(from, target)`**: explicit exit from a **node** or a **region** to a target, which
  **bypasses the `when:`** of the edges. The way to lift a run stuck `unrouted` (non-`PASS` verdict,
  green CI, mergeable MR): `force_route <reviewer> -> End` makes it reach Finalize without hand-editing
  the verdict on every iteration. Folded from the log, so **not re-decided** by the `when:` on the next
  lap or after a reopen.
- **`skip_node(node_id, [iter], [overrides])`**: **local skip**: marks a node satisfied with an
  **empty output by default** (overridable per port through `overrides`), and the run **continues**
  (never a `RunSkipped` that would kill everything, unlike `pdo skip`). Counted as satisfied for
  re-projection: a reopen does not re-spawn it.
- **`overrides` on `start_node`**: launches a node with a **dummy input** per port (inline content,
  written as an artifact), without waiting for the upstream. Also covers **emergent** ports
  (`doc-only`/`code-mutating`/`script` nodes with no declared `inputs:`).

And two engine behaviors:

- **Reachability and auto-skip**: a `required:` input (new port field) that is **structurally
  unreachable** (either/or branch not taken) **auto-skips** the node with a **reason** in the event,
  instead of leaving it hanging; downstream advances on the empty output. Bounded sweep
  (`advance_run`) that cascades cleanly (skipping a node -> re-evaluation of a downstream either/or).
- **Richer `unrouted` diagnostic**: the reason carried in `awaiting_reason` **lists the candidate
  edges**, their guard (`when:`/`else`), whether they fired, and **the value actually read** for each
  tested field (`verdict=minor_changes` …). Readable from the run state, without `journalctl`.

## 1.33.0

**Run resilience: recover an `Interrupted` node and a sub-worktree resilient to the environment**
(batch 2/4 of the run resilience spec, related decision records). No migration, historical data
readable (append-only log; a Run from before this change re-attaches or restarts as before).

Recovery of an `Interrupted` node through two mechanisms, triggered by hand:

- **Session re-attach** (optimal): new **`recover_node`** command: resumes the **same** session in the
  existing sub-worktree (`claude --continue`), without restarting the run. **Conditional on a
  declared harness capability** (`HarnessDescriptor::can_resume()`). The resume mechanics (`script`
  exclusion, admission reservation, `NodeStarted` trace) are now shared with `GET …/pane`
  (`reattach_node_session`).
- **Automatic fallback**: if the harness cannot resume, `recover_node` falls back **on its own** to
  **restart-with-artifacts** (pure decision `recovery::choose_recovery`): a fresh agent receives the
  node's partial artifacts as **input**, never overwritten. The spawn preamble exposes the surviving
  partial output (`## Partial output from an interrupted attempt`); it is never wiped on a re-spawn
  of the same iteration.

Sub-worktree resilient to what the agent did to its git (Sharp tool):

- **`classify_sub_worktree`**: a worktree at **our own path** on a branch named other than
  `pdo/sub-*` (the agent ran `git checkout -b feature/…`) is now **`Reusable`**, no longer
  `Occupied`. `Occupied` stays reserved for "the branch is checked out in another **live** worktree".
- **Merge-back follows the real HEAD** of the sub-worktree (`node_tip`), no longer the **name**
  `pdo/sub-*` (earlier decision amended): work committed on `feature/…` enters the pipeline branch
  instead of being lost to a silent "Already up to date".

Already covered by the earlier foundation work, confirmed here: the reap of a surviving `pdo/sub-*`
branch before recreation (end of that bug), and the **inventory** of an interrupted git operation
(`index.lock`, `MERGE_HEAD`, `rebase-merge/`) in the restart response **and** the re-spawn preamble,
never deleted blindly.

## 1.32.0

**Run resilience: the "land on your feet" foundation** (related decision records, several amended).
No migration, historical data readable (append-only log, `resume_run` stays projected).

Behavior change, non-breaking on the wire: **the runtime never forfeits on its own anymore**. An
infra incident (session death, boot recovery, spawn abort) puts the node in `Interrupted` (new node
status, **non-terminal**, distinct from `Failed`) and the run in `AwaitingUser` with a **reason**
(`awaiting_reason`), never `RunFailed`. Runtime give-ups (run-level stall, output validation refusal,
merge conflict, `unrouted`) park the same way in `AwaitingUser`. `Failed` now only comes from a
**deliberate** agent `pdo fail` (opt-in `auto_fail`) or a human abandon.

Notes that cannot be deduced from the title:

- **`auto_fail`**: opt-in resolved `node < Run < Project < instance` (default unchecked): unchecked,
  an agent `pdo fail` parks the run for human confirmation; checked, it ends directly in `Failed`.
  Concerns ONLY an agent `pdo fail`; any runtime give-up parks regardless. `auto_fail` columns added
  (idempotent) to `instance_config` and `projects`; key frozen in `RunStarted` and readable per node
  (`auto_fail:` YAML). Env `PDO_AUTO_FAIL`.
- **Reopen**: `terminal ≠ locked`. `reopen_run` (the **Play** button of the Run-level toolbar)
  re-projects any terminal run (`Completed`/`Skipped`/`Failed`/`Halted`) to `Running`: satisfied
  `(node, iter)` pairs stay frozen (never re-spawned), only unsatisfied work restarts. Targeted
  commands (retry/restart/start/mark-complete/inject) **embed** their own reopen: no more "resume the
  run first", no more re-fail race. The previous terminal label stays in the event log.
- **Idempotent spawn**: a `SpawnOutcome::Failed`/abort on the scheduler path now appends a
  `NodeInterrupted` event naming the node and the cause (end of the run frozen in `running`); the
  reap of a surviving worktree/branch stays handled by `ensure_sub_worktree`.
- Front end: `interrupted` node status (amber), interruption reason in the run sidebar, "run
  finished" action group (Reopen · Retry-all · Open shell) in the canvas toolbar (Variant A).

## 1.31.0

Nothing breaking, no migration. **AI authoring assistant for library templates**
(related decision record). A "Pipeline assistant" Bot glyph appears in the canvas toolbar
**only on a library template** (never on a Run); it opens an **Assistant** tab that attaches a primed
`claude` session, streamed in the embedded terminal.

Release notes that cannot be deduced from the title: the session opens with the **templates folder**
as its cwd (`.pdo/library/pipelines`), not the current pipeline. This is deliberate: neighboring
templates serve as few-shot examples, and canvas<->file is reconciled by the disk-first store on save.
Accepted consequence: opened on a working pipeline with no twin in the library, the assistant
describes an empty folder (an authoring-*from scratch* job). **Create-on-open / reap-on-leave**
lifecycle: the session is created the first time the tab is displayed and **reaped as soon as you
leave it** (tab change or panel close); reopening re-attaches the same session (create-if-absent).

## 1.30.0

**Observable behavior change (security hardening).** The WebSocket `Origin` check extends to the
second endpoint: `/ws` (the dashboard event stream) now **checks the `Origin`** as the PTY terminal
already does. Until now `/ws` had no guard: any page open in the operator's browser could subscribe
to it and passively exfiltrate every event (repos, prompts, verdicts). An `Origin` outside the
allowlist now receives a `403`.

The allowlist is **configurable** through `PDO_ALLOWED_WS_ORIGINS` (comma-separated list of exact
origins), **additive** to the localhost defaults, which is needed behind a reverse proxy / ALB on a
public domain (see the README, *Behind a reverse proxy*). Env-only and never settable from the UI
(the daemon's HTTP is unauthenticated).

Development escape hatch: the Vite proxy already rewrites the `Origin` (`rewriteWsOrigin` in
`vite.config.ts`), so `make dev` works without configuration. For a dev front end served on a
non-standard port, set `PDO_ALLOWED_WS_ORIGINS=http://localhost:<port>`. Bonus: this same fix repairs
the PTY terminal, which had always been broken in Vite dev (same `Origin` cause).

## 1.29.0

Nothing breaking, no migration. **Remote branches enter the source branch selection** of the new Run
form. `list_branches` now lists tracking refs (`git for-each-ref refs/remotes`) in addition to local
ones; the `GET /repos/branches` endpoint returns an array of `{name, kind}` (`local` | `remote`),
local ones first. The release note that cannot be deduced from the title: the chosen source branch is
**stored verbatim** (a remote stays `origin/xxx`), the worktree is **cut directly from the tracking
ref with no `git fetch`** and no materialization of a local branch, the **local twin of a remote is
deduplicated**, the `origin/HEAD` symref is filtered out, and the proposed default is **never a
remote** as long as a local one exists. An unknown source ref is rejected with a 400 (naming branch
and repo), never a half-born Run.

## 1.28.0

Nothing breaking, no migration (schemaless event payload, JSON trigger blob: the field travels as
is). The **secondary repos of a multi-repo Run are writable by default**; `read-only` becomes an
**opt-in per-repo checkbox** (related decision record revising the earlier one). A flag
`read_only: bool` (default `false`) on `RepoPin`/`TargetRepoInput` (`#[serde(default)]` +
`skip_serializing_if`, so a historical pin reads back as *writable*, byte-identical on the wire). The
`secondary_repo_dirtied` guard (409) now only fires on a secondary **checked read-only**; a writable
secondary has its `.git` mounted **rw** in the sandbox (`-v <g>:<g>:rw`, identical path) so that `git`
works there, and its preamble invites the agent to write/commit/ship (env
`PDO_WRITABLE_SECONDARY_REPOS`). **PDO still ships nothing itself**: shipping stays the agent's job
(`Ship It`, `gh pr create` / `git merge`), per repo and independently, and no multi-repo merge-back is
reintroduced. Accepted limit: a secondary made writable **mid-run** only has its `.git` mounted after
the container is recreated (mount frozen at creation, consistent with visibility at spawn).

## 1.27.0

**Breaking, automatic migration.** The **agent harness** (product requirements doc, four slices): the
program that runs a node's agent (`claude`, `opencode`) becomes a four-tier axis (`node -> Run ->
Project -> instance -> claude floor`), resolved **once at spawn** and **frozen** in the start event.
Resume re-applies what was launched, never what the YAML says now. The whole axis ships here: the node
pins, the Run chooses, the Project carries the middle tier, and capabilities are dispatched per
harness.

The tail is no longer composed of hard-coded flags: a **descriptor** carries two argv templates
(launch, resume) and an env block, and a **pure** module (`harness_argv`) renders the string with a
single rule: *a token with an empty hole disappears entirely*. The `claude` tail stays
**byte-identical** when nothing new is set (goldens). `claude` and `opencode` are in the **embedded
floor**; nothing is written to disk.

**Node schema migration**: the flat `model:` / `effort:` fields become a per-harness map
`harnesses.<name>.{model, effort}` (model and effort are read in the winning harness's entry, with no
axis of their own). The pipeline migrator folds them under `harnesses.claude` at startup; a scalar
`pin_harness:` pins a node's harness. The map is **semantic** (diff + `content_hash`). A harness
default **and** a model default **per harness** join the instance configuration (`stored -> env ->
default`, earlier decision amended). A harness binary not found at spawn fails **loudly** (never a
2xx), naming the harness.

**The Run is a tier**: the harness chosen at creation is **frozen in the creation event** (same
immutability posture as the sandbox mode), offered by the launch dialog, and carried by a Trigger
**by construction** (a Trigger's template *is* the payload of a Run creation, so there is no separate
Trigger tier). A node that has **pinned** resists the Run's choice. **Infra sessions** (Pipeline
Manager, merge resolver) follow the Run's harness: "this Run runs on X" becomes true without
exception, including for the unblocking tool, which an A/B test on a new harness therefore also puts
to the test.

**The Project is an entity**: a **named** grouping of repos that are worked on together, and the
middle tier of the precedence. **Nothing is seeded**: as long as nobody has named a group, there is
no Project row and lists are grouped **by the same paths as before**, derived client-side; it is the
pencil on a group header that **creates** the entity, same posture as the price table. A path belongs
to **at most one** Project, compared **verbatim** (no canonicalization), and a conflicting add is a
**refusal naming** the owning Project. A Run's Project is that of its **primary repo**: adding or
removing a secondary changes neither the Project nor the resolved harness. The "only group from 2
on" threshold now applies to **projects**.

**Visible change: the order of group headers.** Groups are now sorted on the **displayed label**
(ties broken by the key), where the previous version sorted on the repo's **full path**. This lets a
Project, whose name has no path, take its place in the same order as the path groups. Consequence to
know: with identical content, a list may appear in a different order than in the previous version,
without any Project having been created.

**Capabilities are per-harness code, and their absence is stated.** The five (cost source, transcript
resolution, end-of-turn substrate, limit-menu anchor, staging floor) go behind a factory
(`harness_probes`) whose **methods all have an "absent" default**: a harness declared as data gets no
capability unless one is explicitly provided, so none can be forgotten. `claude` keeps all five
unchanged. Visible consequences: a Run whose harness has no cost source shows **"-" and a reason**,
never `$0` or a mute `partial` (same vein as `unpriced_models`); the end-of-turn and limit-menu
probes **do not run** without the capability, so no node is auto-completed on an invented heuristic;
a sandboxed Run on a harness with no staging floor **says so once**. This slice also ships the
**disk tier** of descriptors: you declare an unknown harness and launch it without recompiling, by
merging **by name** with the embedded floor, and an unreadable descriptor stays **inert and
diagnosed**: its key falls back to the next tier, never partially applied.

**Out of scope, deliberately**: the sandbox (the staging floor stays specific to `claude`),
`opencode` capabilities (it launches, attaches, resumes and completes through `pdo complete`: no
cost, no automatic end of turn), effort on `opencode` (no effort axis at launch), and the model
catalog (the model stays free text).

## 1.26.0

### Breaking: a failed tmux spawn fails the node and the Run, never `Spawned` anymore

`spawn_node` swallowed the `Err` of `tmux_session_manager::spawn` and returned `Spawned` while
`NodeStarted` was already durable: the node projected as `Running` **with no session**, then the
liveness watch rewrote it `Failed` about 30 s later with a **wrong cause** (`session_died`), and
`restart_node` answered a lying `200 {"spawned":[…]}`. Now the `Err` arm appends `NodeFailed` (legal:
the iteration is `Running`) **then** a gated reap (only the sub-worktree that *this* spawn created,
never a reused one) **then** `RunFailed`, and returns `SpawnOutcome::Failed`. Wire effects (truthful
state): `restart_node` answers **`500 {"error":"spawn_failed","recoverable":false,"run_failed":true}`**
instead of `200 {"spawned":[…]}`; the `resume`/`pause` routes count the node as **`noop`** (with its
reason) instead of declaring it `spawned`. Closes the same-named "accepted limit" of the related
decision record.

## 1.25.0

Nothing breaking, no migration (`CREATE TABLE IF NOT EXISTS`, no backfill). PDO gains a **third
journal**: `audit_log`, the home of **out-of-Run configuration mutations** (Trigger create/patch/delete
and global pause), until now invisible to the `event_log` (whose `Event.run_id` is mandatory). A
dedicated table with no `run_id` in `pdo.db`, written in the **HTTP handler** after commit
(best-effort: under-reporting possible, over-reporting never), read by `GET /audit` (global feed,
descending, filterable by target and `[from, to)` window). The origin is a **declarative and forgeable**
hint (`actor_hint` through the `X-PDO-Actor` header, never a gate: bind 0.0.0.0 with no auth). Closes
the cause of a false alarm: a Trigger turned off by hand now leaves a trace. The *live* `overdue`
signal is deferred beyond v1.

## 1.24.0

Nothing breaking, no migration. **Completion on end of turn gains a primary, event-driven,
agent-side substrate**: a Claude Code `Stop` hook (`pdo complete --auto; exit 0`), injected at
spawn/resume through `claude --settings`, completes the node as soon as the agent finishes its turn;
the daemon sweep becomes the fallback (related decision record amending an earlier one). Opt-in,
**unchecked by default** (`autocomplete_turn_end`), reuses the `NodeAutoCompleted` event with a
distinct label, safe by construction (`; exit 0` swallows refusal 3 for missing outputs, so there is
never a loop), immune on the `script` side (bash, never `claude`). Version bump **re-set to next-free**
(1.24.0 against `origin/main` 1.23.0) after a collision with another change.

## 1.23.0

Nothing breaking, no migration. **A node's transcript is resolved by pinned session identity**
(`<uuid>.jsonl`) instead of the most recent file of a shared project folder: a non-code-mutating node
no longer collides with the transcript of the `__manager__` session. The spawn of an agent node pins a
UUID v4 `--session-id` (never for a `script`), the watch and the resume resolve by that exact name,
and infra sessions stay without an id (so never probed or resumed). Earlier decision amended (tail
byte-identity invariant lifted for an agent node, kept for `None`). Version bump **re-set to
next-free** (1.23.0 against `origin/main` 1.22.1) after a collision with other changes.


Nothing breaking. **A Run's repo list becomes editable mid-Run**: adding/removing read-only secondary
repos, primary locked (slice 2). Version bump **re-set to next-free** (1.22.0 against `origin/main`
1.21.0) after a collision with another change, as planned at the initial bump.

### Mid-run editing of the repo list

Slice 1 froze the secondary list at Run creation. This slice delivers the last explicit need: "the
repo list must stay editable at any time". Purely additive: we stay in the read-only snapshot model
(no merge-back, no `base_sha`, no `commit-tree`).

- `PATCH /runs/{run_id}/repos` (`{ add, remove }`) adds/removes secondaries on a **live** Run, from the
  Run detail panel (primary locked). Typed refusals (`RepoEditRefusal`): `run_not_editable`,
  `secondary_is_primary`, `secondary_already_pinned`, `bad_secondary_repo`, …
- New event `run_repos_edited` carrying the **complete re-frozen active list**; `RunState.target_repos`
  is no longer frozen at `RunStarted`. The reducer overwrites the list and **no-ops on a terminal Run**
  (a doubled guard, together with the handler's 409 refusal).
- **Visibility at spawn**: an edit affects nodes launched **after** it; nodes already alive keep their
  frozen context. An add materializes the snapshot (0 new mounts); a removal leaves it on disk until
  cleanup, now **disk-driven** (sweeps `repos/*`, covers removed-but-persistent and orphaned snapshots).
- The "Repositories" panel stays reachable **while a node is running**: a dedicated canvas toolbar
  button opens the Run detail without the auto-selection of the live node immediately taking it back
  (otherwise "at any time" editing was impossible in the browser).
- Still deferred: the per-node `repo:` selector, in-sandbox `git` on a secondary, and writing / MR in a
  secondary.

## 1.21.0

Nothing breaking. A **purely additive, read-only field**: `GET /stats/cost` now carries a **`resolved`**
array, one entry per family key, with the **winning tier** (`manual` / `fetched` / `embedded`) and the
`$/MTok` actually applied. Rendered in the **Stats -> Cost** tab, next to the **"Sync costs"** button:
you sync prices and read what PDO knows how to price in the same place, and the refetch triggered by
the sync refreshes the table. It is the same `PriceTable` that the cost fold prices with, so the view
can never diverge from what actually prices. **Within the scope of the pricing decision record**: this
slice **amends its out-of-scope section** (which declined a `GET /prices` as redundant with
`manual_keys` + `fetched_rows`): **no new decision record**, **no dedicated route** (additive field on
an endpoint already consumed by the Cost tab, backward compatible, zero Vite dev proxy tax, see
*Versioning*). Bump re-set against `origin/main` (1.20.0) after a bump collision: the `resolved` view
now also reflects the gen-5 floor introduced in 1.20.0 (fourteen embedded families instead of eleven).

## 1.20.0

Nothing breaking. The **embedded price floor** now seeds the current generation
(`claude-opus-5` / `claude-sonnet-5` / `claude-fable-5`), so an **offline, never-synced** instance
prices its default model instead of showing `~$0.00 †` (amends the pricing decision record). The
floor stays a **floor, not a mirror**: a sync still overrides every key (e.g. `sonnet-5` at its live
introduction). Bump set against `origin/main` (1.19.0); to be re-set to next-free if another Run ships
in the meantime.

## 1.18.0

Nothing breaking. A **purely additive** capability: a Run can now read several repos. Bump set
against `origin/main` (1.17.0); to be re-set to next-free if another Run ships in the meantime.

### Multi-repo per Run: read-only secondary repos

A Run could only target **one** repo (`target_repo`). This slice opens **multi-repo per Run** in its
narrowest increment: **multi-repo reading, single-repo writing**.

- At Run creation you select N **secondary repos** in addition to the **primary** (`target_repos[0]` =
  the primary, semantics of `target_repo` unchanged). Each secondary carries a *target branch*
  (default: the **local** ref, not `origin/main`; there is no `git fetch`).
- Each secondary is frozen at a **SHA at start** (`git worktree add --detach`), under
  `<primary>/.pdo/runs/<id>/repos/<alias>/`. Reproducible: mutating the secondary's local checkout no
  longer moves the Run.
- Nodes **read** the secondaries by **absolute path** (injected in the preamble + env
  `PDO_SECONDARY_REPOS`); sub-worktrees do not inherit the snapshot's files.
- **409 `secondary_repo_dirtied`** guard if a node dirties a **tracked** file of a secondary
  (*untracked* files are tolerated); non-terminal (revert + re-completion pass).
- Cleanup: `git worktree remove --force` **+ `prune`** in **each** secondary at teardown (without the
  prune, a phantom `--detach` registration remains).
- Triggers carry the list (`target_repos` column, forwarded at fire).

Deferred (later slices): writing/MR in a secondary, mid-run editing of the list, in-sandbox `git` on a
secondary, multi-repo merge-back (permanently rejected), per-node `repo:` selector, multi-bucket
list/cost grouping.

## 1.14.0

Nothing breaking. A **purely additive** field on the cost estimate (within the scope of the pricing
decision record, no new decision record).

### The cost estimate now names the unpriced model

Until now, a Run (or a bucket of the Stats modal) in which a session had run on a model that no tier
prices showed `~$0 †`, or worse, a plausible but falsely low number, with a generic tooltip "an
unpriced model was excluded". The `†` alone **never said which** model, so `claude-fable-5` (the most
expensive) could stay invisible for weeks in `/stats/cost`.

Now `CostStat` carries `unpriced_models: Vec<String>` (**undated** family keys, sorted, unique);
`partial` is **derived** from it (`partial ⟺ !unpriced_models.is_empty()`). The field travels on
`GET /runs/:id` and, unioned per bucket, on `GET /stats/cost`; the UI names the model(s) in the `†`
tooltip. The cost memo key is **unchanged** (the information travels in the value), so there is no
regression of the `/stats/cost` path.

What is **not** in this version: seeding the embedded floor with gen-5 (opus-5, sonnet-5, fable-5),
which would revise the membership principle of the pricing decision record and is a decision for the
owner. On a non-synced instance, the account's default model therefore keeps contributing $0; the
difference is that it is now **named**, hence actionable (one "Sync costs" click or a line in
`~/.pdo/prices/models.yaml`).

## 1.13.0

**Breaking** (`feat(…)!`): the `stale_git_lock` response field disappears, replaced by
`interrupted_git_ops`. Amends an earlier decision record, no new one.

### `stale_git_lock` (`string|null`) -> `interrupted_git_ops` (`array`, `[]` if nothing)

When `restart_node` reuses the sub-worktree of a `code-mutating`/`merge` node, a session killed
**in the middle of a git operation** leaves markers there in the private gitdir (`index.lock`,
`MERGE_HEAD`, `rebase-merge/`, `rebase-apply/`). The daemon **detected** them, but only reported
**one**, the first of the scan. Chain measured on the 1.12.0 code: an `index.lock` **masked** a
coexisting `MERGE_HEAD`, the agent removed the lock it had been warned about, ran `pdo complete`, and
the merge-back did a `git commit` with the `MERGE_HEAD` still in place -> **a two-parent merge commit
that nobody wanted, silently** (`MergeResult::Success`, zero events). The safety net of the earlier
decision record sits downstream of the commit; it does not catch this.

Three changes:

- **Full inventory.** The scanner now reports **all** markers present, in scan order (`index.lock`
  first), instead of the first alone.
- **Breaking wire migration.** The success body of `restart_node` replaces
  `"stale_git_lock":"index.lock"|null` with `"interrupted_git_ops":["index.lock",…]|[]`: **always** an
  array, never `null` nor absent (a client reads `body.interrupted_git_ops.length` without a guard).
  "Stale git lock" was wrong for three markers out of four: a `MERGE_HEAD` or an interrupted rebase is
  not a lock, and naming it that way hid the second marker behind the first. The field, internal as
  well as wire, propagates from the scanner (`SubWorktreeState::Reusable`) up to the HTTP response.
- **Routing to the preamble.** The differentiated instruction (remove `index.lock` first; inspect then
  finish **or** abort a `MERGE_HEAD`/rebase, at the agent's judgment) now arrives **in the preamble of
  the re-spawned node itself**, no longer only in the body the manager sees. The fresh agent no longer
  waits for it to be relayed, and the daemon **never** deletes a marker (it cannot prove the writer is
  dead, and an earlier incident shows how costly that is).

No frontend work: the UI already discards the response body (`responseMode:"void"`), and the
observability gap remains tracked separately.
## 1.12.0

Nothing breaking. A new **purely additive** instance setting (a direct application of the existing instance-settings decision record, no new decision record).

### Automatic Run naming by the manager is now configurable

Until now, a Run created without a name was **always** named by the Pipeline Manager (from its input, or through a placeholder renamed on a best-effort basis), and Triggers were named with no way to configure it. This release delivers three things, without breaking anything:

- an instance default `default_auto_name` (boolean, resolved `stored -> env PDO_DEFAULT_AUTO_NAME -> default **true**`), exposed in `SettingsModal` with the usual source disclosure. The column `instance_config.default_auto_name` is NULLABLE, with a PRAGMA-guarded `ALTER ... ADD COLUMN` migration;
- a per-Run override: optional `auto_name` field on `POST /runs` (JSON **and** multipart). **Compatibility is preserved**: a caller that passes a `name` without the flag keeps its name exactly as before (the flag only resolves to the instance default when it is absent AND no name is provided);
- a per-Trigger override: column `triggers.auto_name` (`NOT NULL DEFAULT 1`, so existing Triggers keep auto-naming), frozen at creation from the instance default and read at fire time. When disabled, every Run born from the Trigger carries a stable *placeholder name* (`Untitled run <id>`) and the manager is not instructed to rename it.

## 1.9.0

Nothing breaking. One note, because it changes **retroactively** what an operator may believe about past incidents.

### The orphan sweep killed the sessions it had just spawned

The reaper took its two observations in the wrong order: a snapshot of **all** Runs (N+1, 21 s measured on 437 Runs in production) **then** an enumeration of the tmux sessions. A session born in between was alive in tmux and absent from the snapshot, so it was classified as an orphan and killed. In one occurrence, **150 ms after its own spawn**. Nine occurrences in eight days, two Runs lost on the night of 2026-07-30; the probability grew with the number of retained Runs, which made it a defect that worsens on its own.

**What to re-read in your past incidents**: the liveness watch blamed these deaths on tmux, under a perfectly credible `session_died: tmux session pdo-... no longer exists`, followed by a `run_stalled` and a `Failed` Run. Any `session_died` verdict prior to this version on a node that had just started is therefore suspect: the named cause blamed tmux, RAM or the API for a bug in the ordering of observations. The only witness of the kill was `journalctl`.

The order is now carried by the types rather than by the discipline of callers: `decide_sweep` is pure and receives the tmux inventory as an **input** keyed by session, so the reverse order can no longer be expressed; the log is read afterwards, and the proof is by contraposition (the log only grows, so an absence observed *after* the inventory guarantees the absence *at the time of* the inventory). The N+1 disappears by construction: only the Runs that hold a live session are projected. On the spawn side, `start_node` no longer spawns: it returns an intent that the caller executes **after** appending `NodeStarted`, so no session exists before its reservation.

No change to the reap policy: the three orphaning reasons, the shell without TTL, the Manager without TTL and the blindness to `iter` are unchanged, and the eight kill messages are byte-identical. Two observability additions: kills for **absence** and for **unrecognized name** now log at `warn!` (nominal housekeeping, archived or TTL, stays at `info!`), so `journalctl -p warning` finds them without a full grep; and `GET /sessions` carries `reaper: { last_sweep_at, killed, killed_for_absent_run }`. Both counters are **cumulative since the daemon started** (not persisted: a restart resets them to zero), because a kill is an *event*: a per-pass gauge answered "did the *last* sweep kill?", hence `0` however fast you looked, since the killing pass is followed within seconds by an empty pass. `killed_for_absent_run` must stay **flat**: after this fix, an absence observed on a live session is a "can no longer happen", and the cumulative count is what makes that claim verifiable. The per-session detail remains in `journalctl`.

This does not fully close the related leftover problem: the sub-worktree and the branch of a killed session survive and doom the node to respawn; this fix only removes its main producer.

> **Numbering note**: this decision record is **0038**. It was written and reviewed under number 0037, which the 1.8.0 change took in the meantime; the renumbering is purely editorial.

## 1.8.0

A breaking change shipped under a **minor** bump, in line with the previous ones set in 1.2.0, 1.3.0 and 1.6.0: the daily surface is identical (`restart_node` is called in the same place with the same arguments), and the removed behavior was a **lie**: the command answered `200 {"ok":true}` on all five possible outcomes of its spawn, including failure, and on `code-mutating`/`merge` nodes it failed **100%** of the time while claiming to have succeeded. No live configuration can depend on it without already being broken. **If the maintainer prefers the letter of the preamble above ("breakage is announced here and by a major bump"), it is `2.0.0`: one word to change in `Cargo.toml`.**

### Breaking: a `restart_node` that did not spawn is never a `200` again

The arm killed the tmux session, appended its `CommandIssued`, then discovered the Run, the pipeline and the node, and **dropped** the `SpawnOutcome` of `spawn_node`, not even with a `let _ =`. See the decision record on restart outcomes.

| Cause | Status before | Status after | Slug (`error`) | `recoverable` |
|---|---|---|---|---|
| Transition guard rejects (3 reachable reasons) | `409`, prose in `error`, no `recoverable` | `409` | `restart_refused` | `true` |
| `node_id` absent from the pipeline **of the Run** | **`200 {"ok":true}`** | `400` | `node_not_found` | `true` |
| Sandbox container not ready yet | **`200 {"ok":true}`** | `409` | `sandbox_prep_not_ready` | `true` |
| Sub-worktree held by another live worktree | **`200 {"ok":true}`** | `409` | `sub_worktree_occupied` | `true` |
| The spawn failed (`SpawnOutcome::Failed`) | **`200 {"ok":true}`** | `500` | `spawn_failed` | `!run_failed` |
| Session cap throttle | `200 {"ok":true}` | `200 {"ok":true,"waiting":true,"reason":...}` | n/a | n/a |
| Spawn succeeded | `200 {"ok":true}` | `200 {"ok":true,"spawned":[...],"reused_sub_worktree":...,"base_sha":...,"stale_git_lock":...}` | n/a | n/a |

- **Clients discriminate on `error`, never on the status.** Same rule as in 1.6.0, same type pattern (`RestartVerdict` carries no status; its projection is the only owner of it, with an exhaustive `match` and no wildcard).
- **Every knowable refusal is returned BEFORE the session is killed.** An earlier decision record said "validate before writing"; this release extends it to the kill. A `4xx` returned after a session has been destroyed is not a validation, it is a finding.
- **`session_killed` is the new field, and the only one that carries a useful bit on a refusal.** `false` = nothing was touched, fix the cause and call again. `true` = the session is dead and **nothing replaced it** (only two post-kill races): this node needs another lever, not a retry of this one. `recoverable` is uniformly `true` on refusals: its definition (from an earlier decision record) is "has the daemon already recorded the terminal outcome?", and no restart refusal records anything.
- **`Throttled` stays a `2xx`, and is not a `noop`.** A `NodeWaiting` **was** appended, it flipped the node to `waiting`, and the admission sweep really does pick it up again. Calling it a "no-op" would be the small symmetric lie of the one this batch fixes, hence the `waiting` vocabulary, which amends an earlier decision record for this class of commands.
- **`spawn_failed` is a `500`, not a `409`**: it is not a verdict, it is a failure. `run_failed` is **re-projected** after the spawn rather than guessed, because the four producers of `Failed` diverge, and a `500` routes the CLI to `pdo fail`, which is catastrophic advice if `RunFailed` is already in the log.

### Uncommitted work in a sub-worktree now survives a `restart_node`

This is a **new guarantee**, and it cannot be deduced from the title. A node's sub-worktree is named purely from `(run, node, iter)` and `restart_node` re-spawns on the same `iter`: the re-spawn therefore replayed `git worktree add -b <already existing branch>`, which git refuses (exit 255). On `code-mutating` and `merge` nodes the lever failed 100% of the time, silently, and the liveness watch invented a `session_died` 30 s later, a false cause that sent the operator down the tmux trail for a git bug.

The sub-worktree is now **reused in place** when it is there and on the right branch: no mutating git call, the in-flight work of the dead session stays intact, and this is what distinguishes `restart_node` from `node_retry` on disk (`node_retry` remains the clean-slate tool, and the only one that gives a fresh base). A worthless leftover (prunable record, orphan branch) is recycled; a sub-worktree **held elsewhere** is refused, naming what holds it, and never reaped. The success body carries `reused_sub_worktree`, and `stale_git_lock` when a git lock lingers in the worktree (reported, never deleted: PDO cannot prove the writer is dead).

Two fixes that this reuse makes mandatory, because it promotes two latent bugs into systematic ones: `reap_orphan_sub_worktree` now prunes before deleting the branch (otherwise it left both locks in place when the directory had already disappeared; this is also lever 2 of the leftover sub-worktree problem); and `commit_and_merge_sub_worktree_inner` finally checks the **status** of its `git add -A`. The latter held, with a residual `index.lock`: `add` fails (128) -> `diff --cached --quiet` answers 0 -> no commit -> `git merge` says "Already up to date" -> `MergeResult::Success` on **100% of the work lost**, with no conflict, no event, no trace. It now calls `bail!`, and comes out as `merge_failed`.

### End of a restart's self-throttle

At `live == cap`, a `restart_node` on a live iteration throttled **against itself**: the arm kills the session but appends no lifecycle event, so the node still projected `Running` when the count was taken. The freeze was **permanent**: `retry_waiting_nodes` has no timer, `resume_run` is a no-op on a throttled node, boot recovery only looks at `Running`/`AwaitingUser`, and the Stop button answers `409`. The admission count now excludes the slot that the spawn is taking back, on the key `(run_id, node_id, iter)`, never `(node_id, iter)`, which would discard the live session of **another** Run of the same pipeline and **exceed** the cap. And `kill_node` wakes the `waiting` nodes, which nothing did from the commands surface.

### What does not change

- **`GET /sessions` and the status bar gauge** still report the **true** count: only the admission gate applies the exclusion.
- **The liveness watch**: unaffected by construction, since it reads events, never an HTTP status. It simply stops inventing a `session_died` where a `worktree add` had failed.
- **The merge-back adoption rule**: unchanged. Only the way a re-spawn obtains its `base_sha` changes: a reuse **carries over** the original base instead of deriving one, without which the escape hatch would be silently dead (or worse, wrongly armed) for any restarted node.
- **The contract of `node_retry`** and that of the four loop commands.
- **The `text/plain` bodies** of "run not found" and "cannot read/parse pipeline": same bodies, same content-type, only their **position** changes (they now come before the kill). Normalizing them is planned separately.
- **The kill stays bare**, and is not `reap_node_session`: the pane snapshot would never be served on a non-terminal iteration.

### Migration

- **Direct callers of `restart_node`** (`curl`, Pipeline Manager, scripts): replace any test of the form `if resp.ok` with a read of `body.error`, then `body.recoverable` and `body.session_killed`. A `409`/`400`/`500` is no longer a transport anomaly, it is a **verdict**.
- **Treat `waiting:true` as a deferred success**, not as a failure: the node is reserved, it will spawn when a slot frees up. Do not re-issue the command.
- **Read `reused_sub_worktree`** before telling the fresh agent to start from scratch: when it is `true`, the directory already contains the uncommitted work of the previous session.
- **Nothing to do on the data side**: no event payload changes shape. The `base_sha` of a re-spawn `node_started` is now that of the original cut instead of being absent.

### Known gap, stated so that it is not filed again as a regression

This wire truth is **not observable by any human through the UI**. `api.ts` calls `restartNode` with `responseMode:"void"` and a `catch {}`: both the body *and* the error are dropped. The only wired button lives in a banner gated on `node.status === "stale"`, which nothing produces anymore. The live consumer of this route is the Pipeline Manager through `curl`, whose preamble is updated here. The UI part is tracked separately. Zero frontend work in this batch.

## 1.7.0

Nothing breaking. One note, because it cannot be deduced from the commit title and it changes what an operator may assume about their branches.

### The runtime can now move the ref of a pipeline branch

Until now the runtime never touched an existing ref: it created branches and worktrees, deleted none, rewrote none (per an earlier branch-handling decision record). The merge-back of a sub-worktree can now **move** the tip of the pipeline branch to adopt the node's tree, when the divergence is the Run history that this node itself rewrote by rebasing. The move goes through a two-parent `commit-tree` that keeps the **old tip as first parent**: no commit becomes unreachable, `git log` of the old tip stays intact, and the non-deletion rule of that decision record is unchanged. The guard is structural: the pipeline tip must still be exactly the `base_sha` from which this sub-worktree was cut, so it cannot adopt on top of another node's work.

Two side effects of the same defect are fixed along the way: `merge_conflict_detected.payload.detail` is finally filled in (it read `stderr`, which `git merge` leaves empty on conflict: the report is on stdout), and a merge-back that fails appends `NodeFailed` then reaps the node's session instead of leaving it alive under a `running` projection.

## 1.6.0

A breaking change shipped under a **minor** bump, in line with the previous ones set in 1.2.0 and 1.3.0: the daily surface is identical (the *Mark complete* button and `pdo complete` are in the same place and take the same arguments), and the removed behavior was a **lie**: eight exits that described a refusal answered `200`, four of them after having already killed the Run. No live configuration can depend on it without already being broken: a client that read "success" on these responses was wrong by construction. **If the maintainer prefers the letter of the preamble above ("breakage is announced here and by a major bump"), it is `2.0.0`: one word to change in `Cargo.toml`.**

### Breaking: a completion refusal is never a `200` again

The path through which **every** node ends, `pdo complete` (`POST .../nodes/<id>/done`) and *Mark complete* (`POST .../commands` `kind=mark_node_done`), answered `200` on eight bodies that described a refusal. An agent read `Node <id> marked complete.`, exited with `0`, and believed it had delivered a Run that the daemon had just killed. See the decision record on completion refusals.

The exits that go from `200` to **`409`**, with their new slug:

| Slug (`error`) | `recoverable` | Events already appended |
|---|---|---|
| `frontmatter_retry_pending` | `true` | `FrontmatterRetryPending` |
| `frontmatter_retry_exhausted` | `false` | `NodeFailed` + `RunFailed` |
| `script_validation_failed` | `false` | `NodeFailed` + `RunFailed` |
| `doc_violated_code_immutability` | `false` | `NodeFailed` + `RunFailed` |
| `merge_conflict` | `false` | `MergeConflictDetected` + `RunFailed` |
| `merge_resolution_failed` | `false` | `MergeResolverFailed` + `RunFailed` |
| `merge_resolver_spawned` / `merge_resolver_failed` | `false` | dead branches since an earlier decision record |

Two refusals **change body without changing status**: `completion_rejected` (the transition guard, already a `409`) sees its prose move from `error` to **`message`**, with `error` now carrying the slug; and `missing_outputs` simply gains `recoverable: true`.

- **Clients discriminate on `error`, never on the status.** A status does not have enough bits for nine causes, and the UI client was the demonstration: it re-read *every* `409` of this path as `missing_outputs` with an empty list, gated on `length > 0`, so the most frequent refusal of all, any click on a node of an already failed Run, displayed **nothing**. An unknown slug is rendered as is.
- **`recoverable` answers a single question**: *is it still your turn?* `true` means the node is still `running`, nothing terminal is recorded. `false` means the daemon has **already** recorded the terminal outcome; never follow up with `pdo fail`.
- **The detail is verbatim the same as before** (`missing`, `violations`, `detail`, `reason`): this batch moves a status and adds two keys, it renames no detail field. The `detail` of a `script` node's fail-fast stays **nested**: flattening it would make its audit trail indistinguishable from a failure after retry, and it is the **projector** that learns to read both forms.

### Breaking: `pdo complete` has an exit code contract

| Code | Meaning | Expected action |
|---|---|---|
| `0` | granted, or **legal duplicate** (`noop`) | nothing |
| `3` | refused, **still your turn** | fix, call `pdo complete` again. **Not** `pdo fail` |
| `4` | refused, **the runtime has already ruled** | stop and report. **Not** `pdo fail` |
| `1` | failure, transport, unreadable body, `5xx` | only here, `pdo fail` is the right advice |

**Why a `4` distinct from `1`.** The bash tail of a `script` node does `pdo complete || pdo fail`. That `||` was **dead code** as long as its trigger answered `200`; the switch to `409` wakes it up. Without discriminating the `4`, every terminal refusal of a `script` node would produce **two** `NodeFailed` and **two** `RunFailed`, the second with a wrong reason (`NodeFailed` is absorbed by the guard, `RunFailed` is not). The tail therefore tests for `4`, and a layer 3 test in real tmux + real bash counts exactly one `run_failed`.

**The `0` on a legal duplicate is non-negotiable**: a puzzled agent that calls `pdo complete` again must not read "refused" and then follow up with `pdo fail`: it would kill a Run that has just succeeded, and on a `script` node the tail would do it without asking.

### What does not change

- **The `2xx` semantics** (from an earlier decision record): "your terminal event is durably recorded and the advance is scheduled". It only gains a corollary: "and your completion was not refused".
- **The detached advance queue** and the **fail-fast** of a `script` node: intact.
- **`410`, `404`, `500`**: "never `2xx`" is **not** "always `409`". The tombstone of a forgotten Run keeps its `410`, an unknown target its `404`, a failure its `500`. On the `POST .../nodes/<id>/done` route, these three now carry the JSON body of the contract (`{error, recoverable, message}`) instead of plain text; their status is unchanged.
- **The success body of `POST .../done` stays the plain text `ok`**, asymmetric with the `{"ok":true}` of `POST .../commands`. Making them symmetric is planned separately.
- **The liveness watch**: unaffected by construction, since it reads the variant of the result, never the HTTP status.

### Migration

- **Direct callers** (`curl`, scripts, test harnesses): replace any test of the form `if resp.ok` or `if body.status == "..."` on this path with a read of `body.error` + `body.recoverable`. A `409` is no longer a transport anomaly, it is a **verdict**.
- **Hand-written bash of a `script` node**: if the body chains `pdo complete || pdo fail`, add the guard on exit code `4`, otherwise every terminal refusal produces a second `RunFailed` with a wrong reason. The tail generated by PDO already does it.
- **Nothing to do on the data side**: no event payload changes, `NodeState` gains a `missing_outputs` omitted when empty, and archived Runs project byte-identically, with one fix for a pre-existing bug: a node that turned green again no longer drags along the violations of the attempt it recovered from.

## 1.3.0

A breaking change shipped under a **minor** bump, in line with the previous one set in 1.2.0: the UI surface is identical (the "Target repository" field of New Run was already required on the client side, and its `repoValid` gate is tightened here), and no live configuration depends on the removed behavior: the 9 production Triggers all name their repository. **If the maintainer prefers the letter of the preamble above ("breakage is announced here and by a major bump"), it is `2.0.0`: one word to change in `Cargo.toml`.**

### Breaking: the daemon's cwd is no longer an implicit Run target

`target_repo` becomes a **required field** at the four write boundaries. A call without it, with an empty string or with whitespace answers **400 naming the field**, instead of silently creating its worktree in the repository from which the daemon was launched (`~/.pdo/app` in production). On 2026-07-29, two Runs had written code there, recoverable only through a `git fetch ~/.pdo/app`. See the decision record on the target repository.

- `POST /runs` (JSON **and** multipart): 400, before any effect: no `run_id`, no `run_started`, no worktree, no session;
- `POST /triggers`: 400, no row persisted;
- `PATCH /triggers/:id`: stays a **partial merge**. An **absent** `target_repo` leaves the stored value intact (this is what keeps the list toggle's `{"enabled": true}` legal); an explicit `null` or a blank string answers 400. Intended side effect: before, an explicit `null` was a **silent no-op** on the serde side, so clearing the repository field in the UI seemed to work and did nothing;
- `POST /triggers/guard/test`: 400. The dry-run executes an arbitrary `sh -c`; its "zero side effect" invariant was about not creating a Run, not about what the command does;
- a **Trigger whose target repository is null becomes dormant** instead of firing: the refusal comes up before the guard, so the guard is **never** launched (5 of the 9 live Triggers do `git pull` / `gh issue list`), `next_fire_at` goes to `NULL`, and "Run now" answers **409** with the reason instead of a `200 {fired:false}`;
- `retry_all` now copies the **resolved** repository and not the raw field. Without this, retrying a Run from before this change would return 400 **after** the original was archived: archived, with no replacement.

**What does not change, and never will**: the **read** fallback. An archived Run whose payload carries `target_repo: null` (about 46 of the 101 dev runs) stays readable, priceable and filed under the daemon's root repository, with no "Unassigned" bucket. The asymmetry is the design: mandatory where there is a caller to answer 400 to, resolved where there is only a past record to interpret.

**Migration.** No action required on an existing instance: the live Triggers all name their repository, and the UI already sent the field. **Direct callers** of the API (scripts, agents, `curl`, test harnesses) must name `target_repo`; the error message says what to pass. Archived Runs stay readable without intervention.

## 1.2.0

Two breaking changes shipped under a **minor** bump, by explicit decision of the maintainer: the v2.0.0 that the two slices had chosen was never tagged or published (the latest release is v1.0.0), and neither of the two breaks changes the surface that a user drives daily.

### Breaking: `session_died` is the only liveness verdict, the `Stale` state disappears

A node is no longer declared dead on an absence of activity: only the death of its session counts, and completion on an observed end of turn is opt-in (see the liveness and completion decision records). The `Stale` node state is removed: a client that expected it will no longer see it. New setting `autocomplete_turn_end` (`PDO_AUTOCOMPLETE_TURN_END`), off by default.

### Breaking: `GET`/`PUT /settings` lose `image_source` and `dockerfile_path`

The image source of a sandboxed Run is no longer an instance setting. It belongs to the **staging profile**, like the home content and the env (per the staging profile decision record): one axis per screen, the settings screen only answering "which profile does a Run take by default".

- `GET /settings` no longer contains `image_source`, `dockerfile_path`, or the `sandbox_image` disclosure (the tag that the resolved Dockerfile produced);
- `PUT /settings` carrying one of these fields answers **400 naming it**, instead of 200 silently ignoring it. A merely unknown field is still ignored, as before;
- the columns `instance_config.image_source` / `.dockerfile_path` become **inert**. They are not dropped, and a value lingering there triggers **one** `warn!` at boot that names it and points to the profile to edit. No Run is affected;
- `PDO_SANDBOX_IMAGE_SOURCE` and `PDO_SANDBOX_DOCKERFILE` are **kept** and repointed to the new profile default: a headless instance only has virtual profiles and no UI, so the env remains its only way to change image without POSTing a profile.

**Migration.** No action required if the two settings were never touched (their default value is now the constant `DEFAULT_PROFILE_IMAGE`: a hash-derived registry on the seeded Dockerfile, so a profile that sets no image produces exactly the same ref as before). If either carried a value, the boot says so: carry the choice over to the relevant profile via **Settings -> Manage staging profiles...**, or to the daemon's environment variable.
