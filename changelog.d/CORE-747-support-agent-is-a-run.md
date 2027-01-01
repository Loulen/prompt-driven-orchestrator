---
level: minor
api: minor
---

- **The support agent runs on a Runner.** When an extension provides Runners, your support agent no longer runs on the
  machine of the daemon: it opens on a Runner, with your rights, the skills PDO manages and its instructions, and reads
  the core's code there. It takes no place: it opens when every Runner is full, or when the session cap is reached.
- **Its window opens at once**, and says on which Runner it is prepared and the question it answers first. You can
  minimize or end it meanwhile; its entry in the status bar shows a ring until it answers.
- **Left idle on a Runner, it is set aside instead of closing**: its last screen stays readable, a moon marks its entry,
  and a question (from its window or from Ctrl+K) or Resume brings it back with its conversation. On the machine of the
  daemon, "Still there?" is asked and it closes as before.
- **It says why it cannot open before you write a question**: no Runner to run on, with the cause, or no Runner that
  carries the harness, which another choice lifts. With Runners provided, every harness is offered, installed on the
  machine of the daemon or not.
- It is a Run of its own, without a Project: the Runs list hides it, its "Sessions" filter shows it, and the Stats count
  its cost with the sessions.
- **A question asked while the agent starts or resumes reaches it**: it is sent once the agent reads its input, and
  refused, with nothing sent, when it does not (the code `support_agent_not_reading`).
  Two questions asked at once both reach it, or are refused.
- **Asking shows its window at once**, which says that a question waits to be read, and keeps one that was not sent with
  the whole reason, to ask it again.
- `pdo support resume` resumes the one set aside without a question; `pdo support status` also says `preparing`,
  `set aside` and `resuming`; `pdo support source`, run on a Runner, clones the core's code there.
- A support agent opened by an earlier version is closed when the daemon starts; your last choice is kept.
- Extension API: contract 1.18. `AssignmentRequest::holds_no_place` says that a Run takes no place: count it nowhere, and
  refuse it with a reason instead of having it wait. `RunnerProvider::would_assign` is asked where a Run would go without
  reserving anything (by default, `assign` then `forget`), and the code `AssignmentRefusal::HARNESS_NOT_CARRIED` tells
  that only the harness is missing.
