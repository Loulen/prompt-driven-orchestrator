---
level: minor
api: minor
---

- **A session an extension left open gives its place back, then resumes.** On a Runner an extension provides, a session
  that waits for you can be set aside like a Run (`pdo run set-aside`, its route, or the provider itself): a waiting Run
  takes its place. Your answer or Resume brings it back where it was, on the same Runner if it has a place, else on
  another, with its conversation and the uncommitted work of its copy. An answer given while every Runner is full is kept
  and read first when it resumes. Before, a session kept its place until someone ended it.
- **A session whose turn is over waits for you**, even when its agent does not say so. So does a session relaunched into
  its conversation. An agent at work is never set aside, a command it left running in the background included. A session
  that waits rings no alert of the browser: what opened it shows it.
- A turn that ends just after you answered a dialog of the harness ("Trust this repository?") is no longer lost: the
  session, or the interactive node, waits for you instead of showing as running.
- A Run that comes back to a Runner seconds after it left it, a session or a Pipeline's, keeps its agent and its
  uncommitted work: the Runner no longer clears it as a Run that is gone.
- A Runner that a Run set aside left no longer keeps its copy, nor sends its transcript again and again, once the Run
  resumed on another Runner: it is told so at once.
- **A Run cancelled while it was set aside starts again where it can.** Retry, Reopen, Resume, Start and its Pipeline
  Manager ask for a Runner first and bring its uncommitted work there; with no Runner for it, they are refused and the
  Run stays ended. Before, it started again on the machine of the daemon, without that work. A session ended while set
  aside does the same. The work is kept until the Run is archived.
- **Archiving a Run or a session set aside no longer loses its work without a word.** Its uncommitted files and unpushed
  commits are named and the archive is refused (`409 work_not_retained`, reason `set_aside`) unless you archive it
  anyway; so it is when its remote cannot be read. Before, the archive said that nothing was lost and deleted them.
- An agent that resumes at once on the busy Runner it had just left is no longer taken for dead and stopped.
- A session without a repository starts again from an empty folder on another Runner: its agent is told so, and told at
  its launch to keep what matters in its live artifacts.
- A session whose harness does not resume a conversation by its identity keeps its place, with the reason. On the machine
  of the daemon, nothing changes: no session is set aside there.
- A pilot guard is asked too when someone answers a session by its Run.
- Extension API: contract 1.17. `HostedSession::set_aside` says since when, from which Runner and how far the resume
  went; `Host::resume_session` resumes it, with an answer or without; `Host::set_aside_run` takes the Run of a session.
