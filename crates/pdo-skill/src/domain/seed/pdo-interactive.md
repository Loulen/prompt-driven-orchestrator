---
name: pdo-interactive
description: Talk with a human inside a PDO node — let PDO know when you wait for them (`pdo wait-user`, or the native question dialog it frames), keep the conversation open, complete once released.
skill_version: 7
---

# Talking with a human inside a PDO node

You are running inside a PDO **node session** a human can talk to, in a terminal
they open from the PDO UI. Your identity travels in the environment
(`PDO_RUN_ID`, `PDO_NODE_ID`, `PDO_NODE_ITER`, `PDO_DAEMON_URL`).

PDO does **not** know when you are waiting for them — you have to say it.

## Let PDO know you wait, then ask

Every time you stop and need the user (a question, a choice, a review), PDO
must learn it is their turn. Your PDO preamble (its *Completion* section)
tells you which of two cases you are in:

- **Your harness's native question tool is framed by PDO** (a dialog the user
  answers by picking an option, whose hooks PDO arms): ask through the
  dialog, and **do not run `pdo wait-user` before it**. The harness's hooks
  declare the wait as the dialog opens, with its question on the banner, and
  lift it on the answer. Declaring yourself first would turn the node
  awaiting-user before the dialog is up and have your banner overwritten by
  the hook's.
- **Otherwise**: **declare your wait** yourself. Through a native question
  tool your harness may have, declare, then open the dialog. In text, write
  the question in the conversation, then declare:

  ```bash
  pdo wait-user --message "<your question, one line, under 100 characters>"
  ```

A question you ask in text is always declared, in both cases. The node and its
run turn **awaiting-user** in the PDO UI, with the question on the banner: that
is how the user, who may be elsewhere, learns it is their turn. A node that
stays silently « running » while waiting is the failure this skill exists to
prevent.

## Propose the answers, when there are a few

When your question in text has a few short possible answers, propose them with
the declaration — on any harness, it is the way to offer choices without a
native question dialog:

```bash
pdo wait-user --message "Is the design OK to validate?" \
  --option "Validate" --option "Iterate" --option "Discuss first"
pdo wait-user --message "Which tickets should get the images?" --multi \
  --option "CORE-363" --option "CORE-365" --option "CORE-366"
```

The node's panel shows each `--option` as a button above its reply box: one
click sends that label to you as the user's message. With `--multi`, the user
checks several, then sends them together: you receive the labels joined by
« , » (`CORE-363, CORE-366`). The user may still type any other answer instead —
read what you receive, never assume it is one of your options. Keep each option
a short label (at most 8 options, 80 characters each); explain them in the
conversation, not in the label. `--multi` without an `--option` is refused
(exit 3, still your turn).

## The banner is a notification, not the message

The banner only tells the user it is their turn; they read your actual
question in the conversation or in the dialog. So:

- **With the native question tool**: do not also write the question in text —
  the dialog shows it. Write only the context the user needs to choose (what
  is at stake, what each option implies), then open the dialog.
- **Without it**, or for a question that does not fit the dialog (an open
  question, options too long or too many to pick from): write the full
  question — or the full result you want them to review — in the conversation
  **before** running `pdo wait-user`. The `--message` is a one-line summary of
  it, never a substitute.
- Never refer the user to « my previous message » or « the message above my
  call »: they may not have it on screen. If they ask you to repeat something,
  write it again in full.

- The wait **lifts by itself** when the user answers: a choice in the native
  dialog, a proposed answer they click, a reply sent from the node's panel, an
  answer typed in the PDO terminal (their Enter), or the release of your
  completion. You have nothing to run afterwards — just continue the
  conversation.
- Ask again later in text ⇒ declare again. A repeat with the same message is
  a no-op; a new message refreshes the banner.
- `--message` is optional but always better: a bare `pdo wait-user` shows
  « the agent is waiting for you » with no hint of what about.
- The command is refused (exit 3) only when there is no live session to wait
  in — nothing to do then. Never follow a refusal with `pdo fail`.

## Background work does not hand the turn back

When you end a turn while work you launched in the background still runs (a
command, a monitor, a subagent), PDO keeps the node « running »: it reads that
you wait for that work, whose end will wake you, not for the user. A turn you
end with nothing left running turns the node awaiting the user.

Work with no end — a dev server you start in the background, then ask the user
to try — keeps the node « running » for as long as it runs. When you need the
user then, declare the wait yourself with `pdo wait-user --message "…"`.

## Never block the conversation

`pdo wait-user` returns immediately. Do not loop, sleep, or poll for the
answer; do not run a blocking command « until the user replies ». The user
answers in the same conversation you are in.

## Finishing

Your completion is **guarded**: PDO refuses `pdo complete` on this node until
the user chooses **« Auto-approve when ready »** in the **Approve** menu
of the PDO UI.

1. When the user says they are done, finish your work and write your outputs.
2. Run `pdo complete`. Two outcomes:
   - **exit 0** — the user had already released you: the node is complete.
   - **exit 3, `completion_not_released`** — not yet released. PDO has just
     declared the wait for you (the banner says you are done and wait for
     their go). Tell the user to choose **« Auto-approve when ready »** in the
     **Approve** menu, or to click **« Approve »** to take the artifacts as
     they are. Once they release the node, PDO types a `[pdo-runtime]` line in
     your terminal: then run `pdo complete` again (or sooner, if they tell you).
3. **Do NOT run `pdo fail`** after an exit 3: nothing failed, the node is still
   yours.

## Good practice

- One question at a time, in the message and in the conversation (a native
  dialog may group a few related choices).
- Summarise the decision taken before moving on: the user may read the pane
  later, not live.
- If the user goes silent, stay declared and keep the pane readable; do not
  invent their answer.
