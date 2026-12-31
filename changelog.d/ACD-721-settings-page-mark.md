---
level: minor
api: minor
---

- **An extension can mark its page in Settings**: a Settings page may declare a counter, as the icons of the top bar do.
  While it is above 0, the page's entry shows a warning triangle with its reason, and the Settings icon of the top bar
  shows the count.
- **A Run that asks for a Sandbox nobody gives is refused with whose choice it is**: a provider of Runners can say that
  no Runner gives a Sandbox (`RunnerProvider::no_sandbox`). The refusal names the Run, its Trigger or the default of the
  instance, and what to change. New Run says it under its Sandbox before launching, with "Remove the Sandbox".
- **A provider of Runners can say that the embedded Runner takes no Run** (`RunnerProvider::embedded_takes_runs`): a Run
  without a repository, or whose repository has no `origin` remote a Runner can clone, is then refused with its reason
  instead of falling back to the machine of the daemon.
- **A waiting Run says why it waits on its own page**, in the words of the provider of Runners, with a button toward
  where to act (`WaitReason::link_label` names it). Before, only its creation said it.
- **"Edit the Trigger"** in the banner of a Trigger whose last fire was refused.
- Extension API: contract 1.10.
