---
level: minor
api: minor
---

- An extension can refuse writing the guard of a Trigger (setting, changing, removing or trying it)
  and still allow editing the rest of the Trigger. The guard then shows locked, with the reason and
  a ready-made script that makes the same check from the pipeline. The audit journal says who wrote,
  changed, removed or tried a guard, and `pdo audit` names them.
- Changing the repository of a Trigger that has a guard counts as writing its guard, which runs in
  that repository: who may not write guards sees the repository locked too, with the reason.
- An extension can refuse opening the shell of a Run that runs on the machine and allow it for a
  sandboxed Run. "Open shell" is then greyed with the reason, and an opened shell says where it runs.
- Emptying the guard of a Trigger in its form now removes it.
- `pdo trigger test-guard --project <id>` tries a guard in the Project of its Trigger.
- The detail of a Trigger shows again when an extension adds a tab to it.
- The shell of a Run takes the keyboard as it opens.
- The help of `pdo trigger create` and `update` says what `--input` and `--var` do: the output of the
  guard replaces the whole prompt, and no `{{...}}` is filled in it.
- `make demo-daemon TEST_EXT=1` listens where `BIND` says and gives its containers a real `pdo`, so a
  sandboxed Run can complete on it.
- Extension API: the Operation `write_guard` on a Trigger, asked to set, change, remove or try its
  guard and to change the repository of a Trigger that has one, and `Operation::place` (`Place`), which
  says whether a run shell opens in the container of its Run or on the machine (contract 1.10).
