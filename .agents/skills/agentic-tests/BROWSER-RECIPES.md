# Browser recipes — driving a web UI with `playwright-cli`

Recipes that hold when an agentic test drives a web UI with **Playwright CLI** (see the driver
table in [SKILL.md](./SKILL.md)). Each one answers a failure seen in real runs: a click lost
without an error, a command that blocks for tens of minutes, a driver mistake reported as a
product defect. Checked against `playwright-cli` 0.1.21; re-check with `playwright-cli --help`
when the version moves.

The commands themselves are documented by the `playwright-cli` skill (and
`playwright-cli --help`); this page only says **which** gestures to use and how to make them
safe.

## 1. Refs expire

A ref (`e42`) from a `snapshot` is valid until the next re-render: a panel that opens, a list that
refreshes, a route change, a `resize`. After that, the old ref either fails
(`Ref e42 not found in the current page snapshot`) or, worse, points at whatever element now
carries it, and the click lands somewhere else without an error.

- Take a fresh `snapshot` (or `find <text>`) **right before** every click or fill that follows an
  action. Never chain two ref-based actions across a re-render.
- After a `resize`, a canvas zoom or a scroll, coordinates read earlier are invalid too.
- Prefer locators (section 2) whenever the step does more than one action.

## 2. Forms, ref-less controls, canvas: `run-code` with locators

Role, label and text locators are resolved at the moment of the action, so they do not expire.
Act **and** assert the effect in the **same** `run-code`:

```bash
timeout 60 playwright-cli run-code "async page => {
  page.setDefaultTimeout(10_000);
  await page.getByLabel('Name').fill('demo');
  await page.getByRole('button', { name: 'Save' }).click();
  await page.getByText('demo', { exact: true }).waitFor({ state: 'visible' });
  return 'saved and visible';
}"
```

- Use `getByRole` (`button`, `textbox`, `checkbox`, `link`, `tab`…), `getByLabel`, `getByText`.
  A checkbox or a control that has no ref in the snapshot is still reachable this way.
- **Canvas**: locate it (`page.locator('canvas')`), read `await canvas.boundingBox()` and compute
  the positions to click or drag **in the same `run-code`**, never from coordinates read in an
  earlier snapshot or before a `resize`.
- Return a short string describing what was checked: it is the step's evidence in the report.

## 3. Check every action before the next one

An action that returned without error is not an action that took effect. Before the next step,
check its effect: the button turned active or disabled, the sent text is visible, the URL or the
title changed, the item appears in the list.

- **Enter does not submit every input.** After typing and pressing Enter, check that the text left
  the field (or appeared where it should); otherwise click the send button.
- Inside `run-code`, assert with `waitFor({ state: 'visible' })`, or read the state
  (`textContent()`, `isEnabled()`, `page.url()`) and throw if it is wrong: `expect` from the test
  runner is not available there. Outside it, a fresh `snapshot` or `find`.

## 4. Bound every command in time, handle dialogs

`playwright-cli` has no global timeout option: a command waiting on something that never comes
(a pending dialog, a locator that never matches) waits indefinitely. Two bounds:

- **Outer bound, on every command**: `timeout 60 playwright-cli …` (60 s). A kill exits with
  `124`; treat it as "the driver is stuck", not as a product verdict.
- **Inner bound, in every `run-code`**: `page.setDefaultTimeout(10_000)` first, and an explicit
  `{ timeout }` on any `waitFor` that may legitimately take longer. The locator times out first,
  with a readable cause (`TimeoutError: locator.waitFor: Timeout 10000ms exceeded`, and the
  locator it waited for), before the shell kills the client.
  A `{ timeout }` longer than about 50 s needs a matching outer bound (`timeout 120 …`), or the
  shell kills the client first.

**`beforeunload` and other dialogs.** A page that guards unsaved input opens a `beforeunload`
dialog when you navigate or reload.

- The CLI's `goto` and `reload` **block** on that dialog until killed. Navigate inside `run-code`
  instead (`await page.goto(url)`): the command returns at once and its output shows
  `### Modal state` with the pending dialog.
- Answer it explicitly with `playwright-cli dialog-accept` (or `dialog-dismiss`), then
  `snapshot` to confirm the page you expected.
- Do **not** register your own `page.on('dialog')` / `page.once('dialog')` handler: the CLI
  already tracks the modal state, and a second handler races with it and with `dialog-accept`.

**Recovery after a kill.** `timeout` kills the client only; the browser session stays up, with
any dialog still open. Next command: `snapshot`. If it reports a `Modal state`, run
`dialog-accept`, then `snapshot` again, and replay the step. Do not `close-all`: it can close a
browser that another session is using.

## 5. Known limits and workarounds

- **File `drop` rejected by a `dragover` check**: build the event in `run-code` and dispatch it
  on the target:

  ```bash
  timeout 60 playwright-cli run-code "async page => {
    page.setDefaultTimeout(10_000);
    const dt = await page.evaluateHandle(() => {
      const d = new DataTransfer();
      d.items.add(new File(['hello'], 'hello.txt', { type: 'text/plain' }));
      return d;
    });
    const zone = page.getByText('Drop files here');
    for (const type of ['dragenter', 'dragover', 'drop'])
      await zone.dispatchEvent(type, { dataTransfer: dt });
    return 'dropped';
  }"
  ```

- **Text selection by drag** is unreliable: double-click the word first, then extend the
  selection with `Shift+ArrowRight` / `Shift+ArrowLeft`.
- **Timers, `page.clock`, `page.route` interceptions**: install them and run the steps that depend
  on them in a **single** `run-code`; they do not reliably survive across calls.
- **Redo**: send `press Control+Shift+Z` as one chord, not `Control+Z` with a separate Shift.

## 6. When in doubt, suspect the driver first

Before raising a finding about a lost click, an input that did not go through or a state that
did not change, replay the step with a fresh snapshot or with a `run-code` that asserts its
effect (section 2). Raise the finding only if it still fails; say in the report which recipe
you used to rule out the driver. This complements the « Retry on different data » rule (§5) of
[SKILL.md](./SKILL.md).
