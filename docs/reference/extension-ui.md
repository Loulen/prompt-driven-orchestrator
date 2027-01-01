# Extension UI reference

How an extension adds to PDO's interface (ADR-0081, amendments #29, #30, #31 and #32): a
catalogue of **named locations**, a few **kinds of contribution**, **commands**, **`when`
clauses**, the locations an extension **hosts** in its own interface, and the **design
system** it draws with (ADR-0091). The locations,
what each accepts and the context each hands over are part of the semver of
`pdo-extension-api`.

The Rust types are in `pdo-extension-api` (`UiLocation`, `UiContribution`, `UiElement`,
`UiCommand`, `When`, `UiContributions`). Their TypeScript is generated into
`frontend/src/shared/generated/` (`UiLocation.ts`, `UiContribution.ts`…); the props and contexts
below are `frontend/src/shared/extensions/contract.ts` (`runPeople.ts` for `run/item/people`, `pageContract.ts` for the pages and the panels, `markerContract.ts` for `marker/item` and `marker/detail`).

## Declaring contributions

An extension returns its contributions from `Extension::ui`:

```rust
use pdo_extension_api::{UiCommand, UiContribution, UiContributions, UiLocation, When};

fn ui(&self) -> Option<UiContributions> {
    let new_note = UiCommand::new("test.new-note", "New note", "newNote")
        .with_icon("/ext/test/new-note.svg");
    Some(
        UiContributions::bundle("/ext/test/ui.js", 19)
            .contribute(
                UiContribution::page(UiLocation::TopbarEnd, "home", "Notes", "NotesPage")
                    .with_icon("/ext/test/icon.svg"),
            )
            .contribute(
                UiContribution::action(UiLocation::TopbarEnd, "new-note", &new_note)
                    .when(When::has("run")),
            )
            .command(new_note),
    )
}
```

An action goes to any Action location the same way, with a `when` on what that location hands
over:

```rust
let link = UiCommand::new("test.link-note", "Link to a note…", "linkNote");
UiContributions::bundle("/ext/test/ui.js", 19)
    .contribute(
        UiContribution::action(UiLocation::RunItemMenu, "link-note", &link)
            .when(When::not(When::eq("entity.status", "archived"))),
    )
    .command(link)
```

- The bundle (`bundle_url`) is one ES module. It imports `react`, `react/jsx-runtime` and
  `react-dom` as bare specifiers: the front shares its own React through an import map. A bundle
  built for another React major (`react_major`) is never loaded, and a banner says so.
- A component-backed contribution names the component the bundle exports (`NotesPage`); an action
  names one of the extension's commands.
- Contribution ids are unique within the extension; the front keys each element
  `<extension id>:<contribution id>`.
- The daemon leaves out, with a warning in its log, a contribution its location does not accept,
  an action whose command is not declared, and an id already taken.
- **The extension's own icon** (since 0.54): `UiContributions::with_icon(url)` declares the SVG it
  serves as its icon (`icon` on the wire, absent without one). The front shows the extension's icon
  wherever it shows the extension itself rather than one of its contributions: the label of its
  sections in [`project/edit`](#projectedit) and [`run/new`](#runnew), the « Added by » mark of its
  [`settings`](#settings) sections. It resolves it in this order: the declared icon, then its first
  page's icon (its first [`settings/page`](#settingspage) page's in the Settings), then the first
  letter of its name, boxed. An extension without a page declares it to get an icon there.

```rust
UiContributions::bundle("/ext/test2/ui.js", 19)
    .with_icon("/ext/test2/icon.svg")
    .contribute(UiContribution::section(UiLocation::RunNew, "options", "Options", "Options"))
```

**A location is a list.** Every extension's contributions add up there: extensions in
registration order, then each extension's contributions in declaration order (the command field
orders its groups by rank first, since 0.20: [`palette`](#palette)). No contribution is exclusive.

**Hidden by default (since 0.40).** A contribution at a masquable location ([`run/item`](#runitem),
[`run/item/people`](#runitempeople), [`run/info`](#runinfo), [`marker/item`](#markeritem),
[`trigger/item`](#triggeritem), [`pipeline/item`](#pipelineitem)) is an Élément masquable: Settings
› Appearance lists it in the block of its surface as « Extension · label », with a switch that
hides it. It is shown by default. `.hidden_by_default()` declares it hidden until the user shows
it, for a secondary piece of information, available but discreet:

```rust
UiContribution::decoration(UiLocation::RunItem, "quiet", "Quiet", "QuietBadge")
    .hidden_by_default()
```

Its switch is then off by default, like the core's elements hidden by default. Showing it is a
deviation from that default (« changed », « Default: Hidden »), « Reset to defaults » hides it
again, and a row or a card counts it in its height only once shown. On the wire,
`hidden_by_default: true`, absent when false. The declaration is ignored at any other location
(`statusbar` included), like `counter` and `rank` where they make no sense. Only the user's
deviations are stored: a contribution that changes its default from one version to the next
changes what everyone who never touched its switch sees.

## Kinds of contribution

| Kind (`type`) | Constructor | Rendered by |
| --- | --- | --- |
| Page (`page`) | `UiContribution::page(location, id, label, component)`, `.with_icon(url)` | the exported component, full-window |
| Action (`action`) | `UiContribution::action(location, id, &command)` | the core: an entry that calls the command; its label is the command's title |
| Panel (`panel`, 0.20) | `UiContribution::panel(location, id, label, component)`, `.with_icon(url)` | the exported component, in a panel anchored under its icon |
| Tab (`tab`) | `UiContribution::tab(…)` | the exported component, in a detail's tab |
| Section (`section`) | `UiContribution::section(…)` | the exported component, under a heading |
| Decoration (`decoration`) | `UiContribution::decoration(…)` | the exported component, a small mark on an item (a row, a card, the status bar) |
| List filter (`list_filter`) | `UiContribution::list_filter(…)` | the exported component, above a list |
| Source of completion (`completion`, 0.14) | `UiContribution::completion(location, id, label, trigger, suggest)`, `.rendering(pattern, component)` | the core: a list of the exported function's suggestions, opened by `trigger` in a text field; the exported component draws each match of `pattern` in the rendered text |
| Source de recherche (`search`, 0.18) | `UiContribution::search(location, id, label, search)`, `.with_icon(url)` | the core: the exported function's results for the query of the command field, in the extension's group ([Sources de recherche](#sources-de-recherche)) |

Every contribution may carry a `when` clause (`.when(When::…)`): the core renders it only while
the clause holds.

## The catalogue

Every component receives `extension` (`{ id, name }`) and `context`. Every context holds at least
the **selected Run** and **its Projet**, plus `location`:

```ts
interface RunContext { id: string; name: string | null; pipeline: string; status: string; attributes: Attributes }
interface ProjectContext { id: string; name: string; attributes: Attributes }
interface LocationContext { location: UiLocation; run: RunContext | null; project: ProjectContext | null }
```

The Projet is the one the Runs list groups the Run under: the Projet whose members hold the
repository of the Run's root, compared verbatim (a child Run follows its root). `null` without a
selected Run, or when its repository belongs to no Projet.

### `topbar/start`

- **Accepts**: page.
- **Renders**: a text entry per page, after the Acogni mark, before the command field. The page
  opens full-window under the top bar, with every page of the location on its rail. A long label
  ends in an ellipsis. The entry of the page on screen is selected (`aria-pressed`); a second click
  on it closes the page.
- **Context**: `PageContext` (below).
- **0.1**: the `Navigation` slot.

### `topbar/end`

- **Accepts**: page, panel (since 0.20), action.
- **Renders**: a 24 px icon button per element in the top bar's right-hand group, **before the
  core's icons** (New run, Stats, the Dark mode, Settings), a hairline after them, the label as
  tooltip. With many, the group keeps its icons aligned and is clipped before it overlaps the
  command field. A page's button opens it full-window under the top bar, **without rail**: the
  page brings its own navigation. The button of the page on screen is selected (`aria-pressed`); a
  second click on it closes the page. A panel's button opens the panel under it (below). An action's button calls its
  command.
- **Icon**: a page's or a panel's `icon`, or an action's command `icon`, is an SVG the extension
  serves. It is drawn as a mask in the colour of the text around it (hover and accent states
  apply). Without one, or while it loads, the button shows the label's first letter, boxed.
- **Panel** (since 0.20): the panel opens under its icon, right-aligned on it, 400 px wide (less
  in a narrow window), at most 640 px high; the component fills it and scrolls inside it. It
  flips above the icon when there is no room below. Escape (the focus goes back to the icon), a
  click outside, a scroll that moves the icon, a resize and the icon itself close it; **a click
  in a toast does not**, so the « Undo » of a toast the panel showed acts while the panel stays
  open. It stops above the toasts' corner, so that « Undo » stays clickable. Opening focuses its
  first control, or the panel itself while its content loads. The icon is `aria-expanded` while
  it is open. The component receives `PanelProps`:

  ```ts
  interface PanelProps { extension: ExtensionRef; context: LocationContext; close(): void }
  ```

  `close()` closes it, before following a link it offers, say. A deep link never opens a panel:
  `#/ext/<id>/topbar/end/<path>` opens the extension's first page there, whatever the order of
  its contributions, and toward an extension with only a panel or actions at `topbar/end` it shows
  the « no page » error toast ([Deep links](#deep-links)). `openPanel` does open one, by code
  (since 0.61, [Opening Settings and a panel](#opening-settings-and-a-panel)).
- **Counter** (since 0.19, on a panel and an action since 0.20): a page, a panel or an action
  may declare where the counter of its icon is read
  (`UiContribution::with_counter("/ext/<id>/counter")`, on the wire `counter`). The core reads it
  for the current Actor when it shows the icon, again at each event of the extension on `/ws` (its
  `extension_event`s, the events of its Sessions hébergées) and at each resync, a burst of events
  read once. The path answers a `PageCounter`: `{"count": 3, "accent": true, "detail": "1
  waiting"}`. A count above 0 shows as a 14 px pill at the top right of the icon, neutral, or in
  the accent colour when `accent` is set; past 99, an 8 px solid dot instead of a number, so the
  icon stays readable, and the exact count leads the tooltip's line. `detail` joins the label in
  the tooltip, the exact count its accessible name (« Inbox, 3 », « Inbox, 150 »). A count of 0, an element without counter, or a
  read that fails, shows nothing.
- **Context**: `PageContext` for a page, `LocationContext` for a panel and an action.

### `topbar/account`

- **Accepts**: decoration.
- **Renders**: the component as is, at the far right of the top bar, **after the Dark mode**: an avatar
  opening the menu of the signed-in person (Profile, Administration, Sign out), say. The component
  draws its own button and menu (the `DropdownMenu` of its bundle). Nothing without a
  contribution.
- **Context**: `DecorationContext`, `entity` = `null`. Who is signed in: `useCurrentActor()` of
  `@pdo/extension-ui` ([below](#the-actors-names)).
- **Since**: 0.8.

### `app/banner`

- **Accepts**: decoration.
- **Renders**: the application banner, a full-width line **under the top bar**, above every screen
  of the interface (the Runs, a Run's detail, Settings, Stats, an extension's page: a full-window
  surface opens under the banner, not over it). One line per contribution, in the catalogue's
  order, each behind its extension's error boundary (a failing one becomes a `Banner` in the failed
  tone naming the extension). The component draws itself with the kit's `Banner` of
  `@pdo/extension-ui` (a status icon, a short fact, the detail, one action) and **decides alone
  whether to show**: when it renders nothing, its line takes no room and the layout is the one
  without contribution. The person cannot dismiss it: keep it for a notice about the whole
  instance, and show it only while it holds.
- **Context**: `DecorationContext`, `entity` = `null`.
- **Since**: 0.31.

### `settings`

- **Accepts**: section.
- **Renders**: the Extensions page of the Settings, one section per contribution, titled with its
  label, marked « Added by » its extension with the extension's icon (the one it declares, else
  its first `settings/page` page's, else its first letter). A section saves the way its extension
  decides, never with the instance form.
- **Context**: `LocationContext`.
- **0.1**: the `SettingsPanel` slot.

### `settings/page`

- **Accepts**: page.
- **Renders**: a rail entry of the Settings per page, labelled with its label, after the core's
  categories and the Extensions entry (which keeps listing the `settings` sections). The entry
  opens the page in the Settings' content pane, behind its error boundary; the Settings header
  shows its breadcrumb and its actions (`shell.setBreadcrumb`, `shell.setActions`), `shell.close()`
  closes the Settings. Its close guard (`shell.setCloseGuard`, [Pages](#pages)) is asked before
  the Settings close and before another rail entry shows. The page saves the way its extension decides, never with the instance
  form: the Settings' Save footer is hidden while the page is on screen. Nothing without a
  contribution.
- **Context**: `PageContext` ([Pages](#pages)); `navigate(path)` changes `context.path`.
- **Mark** (contract 1.10): a page that declares a `counter` (`UiContribution::with_counter`, read as
  the [counter of an icon](#topbarend), for the current Actor and again at each event of the
  extension) marks its rail entry with a warning triangle while its count is above 0, `detail` as
  the mark's tooltip. The Settings' icon of the top bar then shows the sum of the counts of these
  pages, their `detail`s in its tooltip. For what an Actor should see without opening the
  Settings: answer 0 to who has nothing to do about it.
- **Deep link**: `#/ext/<extension>/settings/page/<path>` opens the Settings on the page. As
  for the other page locations, the link names the extension's **first** page there: an
  extension with two Settings pages reaches the second from its rail entry, not by link.
- **Since**: 0.9.

### `stats/tab`

- **Accepts**: tab.
- **Renders**: a tab of the Stats strip per tab, labelled with its label and a generic icon,
  **after Performance**. The tab renders in the Stats frame: its header (period presets,
  « Computed », Refresh, ✕) stays the core's, the component fills the content pane (padded, no
  filter bar of the core), behind its error boundary (a component that
  throws shows « This element of the extension … failed » in its tab, the other tabs, the
  extension's included, still open).
  Nothing without a contribution.
- **Context**: `StatsTabContext`:

  ```ts
  interface StatsPeriod { preset: "7d" | "30d" | "90d" | "all"; from: string; to: string; bucket: "day" | "week" | "month" }
  interface StatsTabContext extends LocationContext { period: StatsPeriod; refresh: number; path?: string }
  interface StatsTabProps { extension: ExtensionRef; context: StatsTabContext }
  ```

  `period` is the window the header shows (ISO instants, `to` excluded, whole UTC days) and the
  bucket the core's charts fold by; `refresh` grows by one at each click on Refresh: a tab reloads
  what it shows when it changes. Like every Stats setting, the period is back to 30 days at each
  open. `path` (since 0.45) is the `<path>` of the deep link that opened Stats on the tab (`""` for
  a link without one); it is absent when Stats opened otherwise (its icon, the palette, a click on
  the tab), and once the person moved to another tab.
- **Deep link** (since 0.45): `#/ext/<extension>/stats/tab/<path>` opens Stats on its defaults
  (30 days) on the extension's **first** tab, in declaration order, whatever its `when`, and hands
  it `<path>`. Stats replaces the full-window surface on screen (an extension's page, Settings
  through its draft guard), and the link leaves the address bar, as a Run's does: Stats keeps
  nothing in the URL. A link toward an extension that is not installed, whose interface is not
  loaded, or that has no tab there shows the error toast of the deep links and opens nothing. Follow
  it as any deep link: `CommandHost.open`, `window.location.hash`, a markdown link; encode the path
  (`encodeURI`), the core decodes it.
- **Since**: 0.9.

### `runs/filter`

- **Accepts**: list filter.
- **Renders**: a row of the Runs list's filter menu (the funnel of its header), after the core's
  filters: the contribution's control, captioned by its `label`; the row's tooltip names the
  extension. The funnel counts an attribute set as one filter in force, and « Clear all » empties
  the filter. The menu stays open over the kit's floating panels (`Select`, `Menu`, `Popover`); a
  click in a panel drawn otherwise closes it.
- **Context**: `ListFilterContext` = `LocationContext` + `resource` (`"run"`) + `filter`. The
  component also receives `resource`, `filter` (prefixed key → value) and `setFilter(next)`; the
  list keeps the Runs carrying every attribute of the filter, as `?attr.<id>/<key>=<value>` does.
- **0.1**: the `ListFilter { resource: Run }` slot.

### `run/detail`

- **Accepts**: tab.
- **Renders**: a tab of the Run's detail panel, after the core's tabs.
- **Context**: `TabContext` = `LocationContext` + `entity` (`{ kind: "run", id, attributes }`).
  The component also receives `entity`.
- **0.1**: the `DetailTab { resource: Run }` slot.

### Tabs

A tab location renders one tab per contribution after the core's tabs, titled with its label.
Without a contribution the detail shows no extra tab (and no tab bar where the core has a single
view). The component receives `entity` and `context`: `TabContext` = `LocationContext` + `entity`
(`{ kind, id, attributes, name? }`).

### `node/detail`

- **Accepts**: tab.
- **Renders**: a tab of the lower pane of a node's detail (the node of a Run), after I/O and,
  for an orchestrator node, Orchestration.
- **Context**: `TabContext`, `entity` = `{ kind: "node", id: <node id>, attributes: {}, name? }`.
  `context.run` is the Run the node belongs to.
- **0.1**: the `DetailTab { resource: Node }` slot.

### `trigger/detail`

- **Accepts**: tab.
- **Renders**: a tab of a Trigger's detail, after the core's « Details ».
- **Context**: `TabContext`, `entity` = `{ kind: "trigger", id, name, attributes }`.
- **0.1**: the `DetailTab { resource: Trigger }` slot.

### `skill/detail`

- **Accepts**: tab.
- **Renders**: a tab of a skill of the bank, after « SKILL.md » and « Files ».
- **Context**: `TabContext`, `entity` = `{ kind: "skill", id, name, attributes: {} }`.
- **0.1**: the `DetailTab { resource: Skill }` slot.

### `session/detail`

- **Accepts**: tab.
- **Renders**: a tab of the detail of a Session hébergée, after « Details » and « Events », in
  the `SessionTabs` brick the extension holding the session composes ([The detail of a Session
  hébergée](#the-detail-of-a-session-hébergée)). No tab without a contribution, and none while the
  session cannot be read.
- **Context**: `SessionTabContext` = `TabContext` + `session` (`{ id, extension, key, kind,
  state }`), `entity` = `{ kind: "session", id: <its id>, name: <its key>, attributes: {} }`.
  Since 0.19.

### Sections

A section location renders one section per contribution, after the core's own content, headed
the way its host heads its sections (the contribution's label). The component receives
`context`, `entity` (the entity the host shows or edits, as in `context.entity`) and, where the
host has a Save and a Cancel, `form`:

```ts
interface SectionForm {
  onSave(handler: (saved: EntityContext) => unknown): () => void; // returns its unregistration
  onCancel(handler: () => unknown): () => void;
  provide?(handler: () => unknown): () => void; // 0.9, `run/new` only
}
interface SectionProps { extension: ExtensionRef; context: LocationContext; entity?: EditedEntity | EntityContext; form?: SectionForm }
```

**A section keeps its changes as a draft and applies them in its `onSave` handler**: nothing is
applied before the host's Save. The host saves its own fields first, then calls every handler in
registration order, each awaited, with the entity it saved, whose id is known by then (a Projet
created by the editor has no id before). A throw or a rejection keeps the form open and shows the
message; what the core saved stays saved. `onCancel` handlers run when the form is cancelled or
closed without saving. A section's handlers are dropped when it unmounts: register them in an
effect and return the unregistration.

**A section may provide a value to the creation** (0.9, `provide`): the host calls every
`provide` handler just before it submits, in the sections' order, each awaited, and sends what it
answers under the id of the section's extension (`POST /runs` `extensions.<id>`); `undefined`
provides nothing, and the objects two sections of one extension provide are merged key by key.
The daemon hands the value to that extension's `validate_create`, then to its
`on_create_with_data` before the Run's first Node ([extension-api.md](extension-api.md#the-creation-of-a-run-09)).
A throw or a rejection of the handler, like the extension's refusal of the value (`400` with its
reason), keeps the form open and shows the message; nothing is created. Only `run/new` calls it,
and only when it launches a Run (not a Trigger); without a providing section, the request is
unchanged.

### `project/edit`

- **Accepts**: section.
- **Renders**: the Projet editor (the group-header pencil of the Runs and Triggers lists), under
  the core's fields, one section per contribution, a rule above, titled with its label and the
  extension's icon, its name in the tooltip (the icon it declares, else its first page's, else
  its first letter: [Declaring contributions](#declaring-contributions)). At creation as at
  edition.
- **Context**: `ProjectEditContext` = `LocationContext` + `entity` (`{ kind: "project", id: string
  | null, name, attributes }`, `id` is `null` at creation; `name` follows the Name field) +
  `creating`. `form` is present: see *Sections*.
- **0.1**: the `DetailTab { resource: Project }` slot (a Projet has no detail panel: its tab is a
  section of its editor, and its component receives the Projet as `entity`).

### `run/new`

- **Accepts**: section.
- **Renders**: the New Run form, after the variable overrides, one section per contribution, in
  both of its modes (a Run, a Trigger), titled as in [`project/edit`](#projectedit).
- **Context**: `RunNewContext` = `LocationContext` + `mode` (`"run"` or `"trigger"`) + `pipeline`
  (the id picked, or `null`) + `repository` (the target repository, as typed) + `repositories`
  (contract 1.9: every repository chosen for the Run, see below) + `targetProject`
  (the Projet owning that repository, compared verbatim, or `null`; CORE-5) + `input` (the
  prompt, as typed; 0.9) + `name` (the Run's name as typed, the Trigger's in `trigger` mode, `""`
  for none; 0.9) + `trigger` (the id of the Trigger being edited, or `null`) + `agent` (0.46: the
  harness the Run runs on, as the field Agent names it: the harness of the profile or combination
  it names, « Inherit » resolved through the Projet, the caller's default and the instance, as the
  daemon resolves it; `null` when it cannot be told, a profile the form does not know or an
  « Inherit » before the form read the profiles and the settings; the section receives a new
  context at each change of the field) + `prefill` (0.22:
  the `data` the section's own extension opened the form with, see
  [Opening New Run prefilled](#opening-new-run-prefilled); absent otherwise, and always absent from
  another extension's sections). `form` is present;
  `provide` (0.9) sends a value with the Run being launched, see *Sections*; `onSave` receives the Run launched
  (`{ kind: "run", id, name?, attributes }`, read back so it carries the Attributes the
  extensions stamped on the create) or the Trigger saved (`{ kind: "trigger", id, name, attributes }`). The
  Run or the Trigger exists whatever the handlers answer: a failure is an error toast, and the form
  closes.
- **Repositories** (contract 1.9): `context.repositories` lists the main repository, then the
  others in the order they were added, whether ticked in the Projet, checked by its defaults or
  typed by hand. Each path is as typed, trimmed; a blank row is left out and a path appears once.
  It is `[]` for a Run without repository. The first entry is the main repository only when
  `context.repository` is not blank: with the main field empty, the list holds the others alone.
  Like `repository`, it does not wait for a path to be validated, and the main one may be a URL to
  clone: it is listed as the URL, then as its path once cloned. The section receives a new
  context at each change, in both modes; the array may be a new one with the same content (a row
  being validated), so compare the content before an expensive call.
- **Opened by an extension** (0.22): a section receives `context.prefill` from the first render
  of the form; it starts its draft from it (the items it lists already checked, say) and provides
  the value at Launch through `provide`, as at any other open. The core sends nothing on the
  section's behalf: an extension with no `run/new` section receives nothing.
- **Rights** (CORE-5): the form asks the question of authorization (`POST /authorize`) at each
  open. When the disk may not be browsed (`repository` × `read`), the loupe is gone; when a Run
  may not be created somewhere, the field offers the repositories of the Projets that allow it,
  grouped by Projet, and says how many Projets it hides. « New Run » is greyed, with its reason,
  when no Projet allows a Run (0.23: the loupe is greyed too, with the refusal's sentence, rather
  than gone).

### `node/config`

- **Accepts**: section.
- **Renders**: the inspector of a node of the pipeline editor, after Outputs.
- **Context**: `NodeConfigContext` = `LocationContext` + `entity` (`{ kind: "node", id, name?,
  attributes: {} }`) + `pipeline` (`{ id, name }`) + `readOnly` (the canvas shows a Run) +
  `skills` (since 0.45). No `form`: the inspector saves as it edits, and so does a section, the way
  its extension decides.

  ```ts
  interface NodeConfigSkill { id: string; name: string }
  interface NodeConfigContext extends LocationContext {
    entity: EntityContext;
    pipeline: { id: string; name: string };
    readOnly: boolean;
    skills: NodeConfigSkill[];
  }
  ```

  `skills` lists the skills of the node's **Node tier** (id and name, in the order of its
  selection), `[]` when it selects none; the instance, Projet and Run tiers are never in it. On a
  template, they are the node's skills as edited: the section re-renders when the inspector adds or
  removes one. On a node of a Run (`readOnly` true, in the read-only Config as in « Edit for this
  run »), they are the skills its NodeRun was frozen with at spawn, under their name at spawn, once
  it spawned; the node's own before. An extension recognises a node by them (a skill it delivers in
  the Bank, say), the graph staying the only source.

### `pipeline/config`

- **Accepts**: section.
- **Renders**: the Info tab of Pipeline info (the toolbar's `i`) on a template, after Stats. A Run's
  Info tab shows `run/info` instead. Pipeline info is the only surface of a pipeline's settings: an
  empty canvas selection shows nothing on the right.
- **Context**: `PipelineConfigContext` = `LocationContext` + `entity` (`{ kind: "pipeline", id,
  name, attributes }`). No `form`.

### `run/info`

- **Accepts**: section.
- **Renders**: the Info tab of a Run's panel, after its stats, before the description.
- **Context**: `RunInfoContext` = `LocationContext` + `entity` (`{ kind: "run", id, name?,
  attributes, created_by, trigger_editor }`): the Actor that created the Run and, for a fired
  Run, the Trigger's last editor, `null` when unknown (API 0.8). No `form`.

### `marker/detail`

- **Accepts**: section.
- **Renders**: the inspector of the Start or End marker of a Run (its Nœuds structurels), after
  the core's sections: on End after « Termination reasons », on Start after Input, Images and
  Files. Headed like them, the extension's name at the right of the head. A work node's detail
  takes none: `node/detail` is its location.
- **Context**: `MarkerContext`, the one of [`marker/item`](#markeritem). No `form`. `when: { eq:
  ["marker.type", "end"] }` (`When::eq("marker.type", "end")`) keeps a section to End.
- **Since**: 0.32.

### Decorations

A decoration location renders the marks the extensions put on one item, side by side, each behind
its own error boundary (a failing one becomes a small « ! » whose tooltip names the extension).
`app/banner` differs: it stacks full-width lines, and a failing one becomes a failed `Banner`
([above](#appbanner)).
**Without a contribution nothing is rendered at all**: the item keeps its layout (`marker/item`
differs: the marker takes its card form as soon as a contribution applies, [below](#markeritem)). Several wrap
rather than push the item's own text out, except on the rows of the left panel's lists, which
keep one line and end in an ellipsis. The component receives `entity` and `context`:
`DecorationContext` = `LocationContext` + `entity` (`EntityContext`, `null` on the status bar and
the application banner).
Its `when` clause sees the entity: `When::has("entity.attributes.test/note")` marks only the items
that carry the attribute.

A decoration sits inside its item, often a button: keep it small (a badge of one line), and call
`event.stopPropagation()` in a clickable one, or the click also selects the item.

### `run/item`

- **Accepts**: decoration.
- **Renders**: a row of the Runs list (two lines of 46 px), at the end of line 2, after the
  pipeline's name and before the duration and the cost, on one line: the pipeline's name gives way
  first, then the marks end in an ellipsis. Keep a mark 14 px high (a mono reference chip, an icon).
- **Context**: `DecorationContext`, `entity` = `{ kind: "run", id, name?, attributes }`.

### `run/item/people`

- **Accepts**: decoration.
- **Renders**: a row of the Runs list, at the end of line 2, after the `run/item` marks and
  before the duration and the cost: the people of the Run (16 px avatars fit the row: draw them
  with `AvatarStack`, [People](#people)). **The core draws no person there**: nothing without a contribution, neither the creator nor anyone else.
- **Context**: `RunPeopleContext` = `DecorationContext` + `presences`, `entity` = `{ kind: "run",
  id, name?, attributes, created_by }`:

  ```ts
  interface Presence { actor: Actor; since: string } // since: the arrival of the Actor's first tab
  interface RunPeopleEntity extends EntityContext { kind: "run"; created_by: Actor | null }
  interface RunPeopleContext extends DecorationContext { entity: RunPeopleEntity; presences: Presence[] }
  ```

  `presences` are the Actors who have the Run open in a browser, by order of arrival, one per
  Actor whatever its count of tabs, **live**: the context changes at each arrival and each
  departure ([extension-api.md](extension-api.md#presences-012)). Name them with
  `useActorDisplay(actor)`.
- **Since**: 0.12.

### `trigger/item`

- **Accepts**: decoration.
- **Renders**: a row of the Triggers list (two lines of 46 px), at the end of line 1, after the
  name and before the mode icons, on one line: the name gives way first.
- **Context**: `DecorationContext`, `entity` = a `TriggerEntity` (`{ kind: "trigger", id, name,
  pipeline, enabled, attributes, last_editor, suspension }`): its last editor and, when an
  extension suspends it, `{ extension, reason }` (API 0.8).

### `pipeline/item`

- **Accepts**: decoration.
- **Renders**: a row of the Pipelines list (two lines of 46 px), at the end of its second line,
  after the node count and the version, before the edit date, on one line.
- **Context**: `DecorationContext`, `entity` = `{ kind: "pipeline", id, name, attributes }`.

### `port/item`

- **Accepts**: decoration.
- **Renders**: a port row of a node's detail (Inputs and Outputs), after the port's name and
  badges.
- **Context**: `PortItemContext` = `DecorationContext` + `port` (`{ run, node, name, direction:
  "input" | "output", type }`), `entity` = `{ kind: "port", id: "<node>/<port>", name, attributes:
  {} }`.

### `marker/item`

- **Accepts**: decoration.
- **Renders**: the Start and End markers (Nœuds structurels) on the canvas of a Run being read,
  **neither in the pipeline editor nor in a Run edited for itself**; the work nodes' cards take
  none. As soon as one contribution applies (its `when` holds on the marker), the marker takes a
  card's width (208 px): its header (icon, name, the check of a reached End), a rule, then **one
  row of 20 px**, the marks side by side, on one line, **cut** when wider (say « +n » yourself).
  The row is **reserved even when the component renders nothing**: the canvas lays the marker out
  before rendering it, at a fixed 47 px, and the rest of the graph goes down by as much; render
  nothing until you have something to show (End before the Run reaches it), the graph does not
  move. The row is not a target: a click selects the marker and opens its inspector, the place for
  links ([`marker/detail`](#markerdetail)). « Compact nodes » does not hide the row; Settings ›
  Appearance › Run canvas has a switch per contribution (« Extension · label »), and a hidden one
  frees the row.
- **Context**: `MarkerContext` = `LocationContext` + `entity` + `marker`:

  ```ts
  interface MarkerEntity extends EntityContext { kind: "node"; type: "start" | "end"; name: string | null }
  interface MarkerContext extends LocationContext {
    entity: MarkerEntity;
    marker: { run: string; node: string; type: "start" | "end"; reached: boolean };
  }
  ```

  `reached` is true on Start in any Run, on End once the Run has reached it (it ended, or waits at
  End for its started nodes). A marker has no iteration. The context follows the Run: read your
  data again when `marker.reached` or `run.status` changes.
- **Since**: 0.32.

### `review/file`

Accepts decorations as well as actions: see [`review/file`](#reviewfile) among the Action
locations.

### `review/composer`

- **Accepts**: source of completion (0.14), the one location that takes it
  ([Sources of completion](#sources-of-completion)).
- **Renders**: the comment editor of the Review page. Typing a source's trigger opens a list
  under it, in the style of the ref picker, without header nor keyboard hint; the render draws
  what was inserted in the editor's Preview, the comment cards (draft and sent) and the replies.
  Without a contribution, the editor and the comments are unchanged.
- **Context**: `ReviewComposerContext` = `ReviewContext` + `anchor` (`{ path, side, line }`, the
  line the comment is written on); `run` is the Run under review (and `project` its Projet). A
  render receives the location's context without `review` nor `anchor` (a comment card does not
  know which pair the editor had).
- **Since**: 0.14.

### `statusbar`

- **Accepts**: decoration.
- **Renders**: the 22 px status bar, right-hand group, before the service health and the version,
  on one line (clipped, never wrapped). The bar shows icons and numbers: draw an icon and a short
  number, the name in a tooltip (`Tooltip` of `@pdo/extension-ui`).
- **Context**: `DecorationContext`, `entity` = `null`.

### `runs/empty`

- **Accepts**: decoration.
- **Renders**: the empty state of the Runs list, shown while the list holds no Run at all (not
  while a filter hides every Run), under the core's « No runs yet », which stays. The decorations
  stack one under the other, each behind its error boundary: say why the list is empty (« No
  Project yet », and whom to ask). Nothing without a contribution.
- **Context**: `DecorationContext`, `entity` = `null`.
- **Since**: 0.11.

### List filters

A list-filter location renders a row under the list's own filters, one control per contribution;
the Runs list puts them in its filter menu instead.
The component receives `resource`, `label` (the contribution's declared label, its caption),
`filter` (prefixed key → value) and `setFilter(next)`, and
`context` = `ListFilterContext` (`LocationContext` + `resource` + `filter`). The list keeps what
carries every attribute of the filter, as `?attr.<id>/<key>=<value>` does on the list endpoint.

### `triggers/filter`

- **Accepts**: list filter.
- **Renders**: above the Triggers list; `resource` is `"trigger"`. The list keeps the Triggers
  carrying every attribute of the filter (`GET /triggers?attr.…`).
- **0.1**: the `ListFilter { resource: Trigger }` slot.

### `pipelines/filter`

- **Accepts**: list filter.
- **Renders**: above the Pipelines list; `resource` is `"pipeline"`. The list keeps the pipelines
  carrying every attribute of the filter (`GET /pipelines?attr.…`).
- **0.1**: the `ListFilter { resource: Pipeline }` slot.

### `projects/filter`

- **Accepts**: list filter.
- **Renders**: in the Runs list's filter menu, after the `runs/filter` rows (the label's tooltip
  says « Project »), and above the Triggers list; both lists group by Projet and each keeps its own
  filter. `resource` is `"project"`. A list keeps the items whose Projet
  carries every attribute of the filter (`GET /projects?attr.…`), by the grouping's rule: the
  Projet whose members hold the repository (of the Run's root, of the Trigger). An item outside
  any Projet is left out while the filter is active. Above the Triggers, the row opens on a
  « Project » tag, so its controls never read as the list's own.
- **0.1**: the `ListFilter { resource: Project }` slot.
### The Action locations

Every location below accepts **actions only** (amendment #30), except `review/file`, which
also takes decorations (amendment #31), and `palette`, which also takes Sources de recherche
(0.18). The core renders each action and
calls its command with the location's context; the `when` clause reads that same context.

- **In a bar**: an icon button per action, before the core's buttons: the command's `icon`, or the
  label's first letter, boxed; the label as tooltip and accessible name.
- **In a menu**: a group per extension, titled with the extension's name, after the core's entries
  and **before the destructive entry** (Delete, Cleanup…). Each entry shows the command's icon and
  the label.
- **Without a contribution**, a bar or a menu looks exactly as it did: no button, no group, no
  separator.
- **A command that fails** (a throw, a rejection) shows an error toast; the bar or the menu keeps
  working. Every element sits in its own error boundary.
- **A refused action is greyed** (0.18; greyed instead of absent since 0.23): when its command
  declares the Operation it makes ([Commands](#commands)), the core asks the question of
  authorization before rendering the action. Refused, the action stays, greyed and inert: in a bar
  its tooltip says the refusal's sentence, in a menu the sentence shows once at the menu's foot,
  in the command field it shows on the row.

The contexts they hand over, on top of `LocationContext`:

```ts
interface EntityContext { kind: string; id: string; attributes: Attributes; name?: string | null }
// The Actor of the extension API, as the daemon serializes it (API 0.8).
type Actor = { kind: "local_operator" } | { kind: "agent"; run_id: string; node_id: string }
  | { kind: "trigger"; trigger_id: string } | { kind: "identified"; namespace: string; id: string };
interface RunEntity extends EntityContext { kind: "run"; name: string | null; pipeline: string; status: string }
interface TriggerEntity extends EntityContext {
  kind: "trigger"; name: string; pipeline: string; enabled: boolean;
  last_editor: Actor | null;                                  // API 0.8
  suspension: { extension: string; reason: string } | null;   // API 0.8
}
interface PipelineEntity extends EntityContext { kind: "pipeline"; name: string }
interface NodeEntity extends EntityContext { kind: "node"; name: string | null; type: string | null; status: string | null }
interface EdgeEntity extends EntityContext { kind: "edge"; from: string; to: string }   // id: "<from>.<port>-><to>.<port>"
interface FileEntity extends EntityContext { kind: "file"; path: string; status: string } // id: the path
interface SkillEntity extends EntityContext { kind: "skill" | "skill_folder"; name: string }

interface ItemContext<E> extends LocationContext { entity: E }
interface SelectionContext extends LocationContext { selection: { kind: "run"; ids: string[] } }
interface CanvasItemContext<E> extends ItemContext<E> { pipeline: { id: string; name: string; run: string | null } }
interface ReviewContext extends LocationContext { review: { from: string; to: string } }
interface ReviewFileContext extends ReviewContext { entity: FileEntity; file: { run: string; path: string; status: string } }
```

`attributes` is `{}` for an entity that carries none. A command receives this context plus
`extension` and `contribution` (see *Commands*).

### `runs/header`

- **Accepts**: action.
- **Renders**: an icon button per action in the Runs tab's title bar, before the filters'
  funnel and « New Run ».
- **Context**: `LocationContext`.

### `run/item/menu`

- **Accepts**: action.
- **Renders**: the « ⋯ » menu of a Run's row (a `MoreHorizontal` trigger after the row's hover
  icons): Rename, Pause / Resume, Retry all, Open shell, Copy run id as the Run allows, the
  extensions' groups, then Cleanup (Stop and archive) or Forget.
- **Context**: `ItemContext<RunEntity>`: the row's Run, whatever the selection. Hide an action
  on an archived Run with `When::not(When::eq("entity.status", "archived"))`.

### `runs/bulk`

- **Accepts**: action.
- **Renders**: an entry per action in the bar of the Runs multi-selection, after Cleanup, Retry
  and Pause.
- **Context**: `SelectionContext`: the ids of the selected Runs.

### `run/toolbar`

- **Accepts**: action.
- **Renders**: an icon button per action in the toolbar of a Run's canvas, at the head of the
  group of Review and Pipeline info: after the separator that follows the view group (Fit, Zoom in,
  Zoom out), right before Review, with no separator of its own. Not on a pipeline template's
  canvas.
- **Context**: `LocationContext`, whose `run` is the Run on the canvas.

### `run/failure`

- **Accepts**: action.
- **Renders**: a button per action in the banner of a failed Run, in its Info tab, before the
  core's « Start again » (shown when the Run's preparation on its Runner failed). Only on a Run
  whose status is `failed` and that says why.
- **Context**: `RunFailureContext`, whose `run` is the failed Run:

  ```ts
  interface RunFailure {
    reason: string;                                  // the Run's failure_reason
    phase: "cloning" | "provisioning" | null;        // set when its preparation failed
    cause: string | null;                            // that failure, without its remedy
    remedy: string | null;                           // what to do, when the failure says
    code: string | null;                             // a named refusal: git_credentials_refused
  }
  interface RunFailureContext extends LocationContext { failure: RunFailure }
  ```

  An action shows for the failure it remedies with its `when` clause:
  `{"eq": ["failure.code", "git_credentials_refused"]}`.
- **Since**: 0.49.

### `canvas/node/menu`

- **Accepts**: action.
- **Renders**: the right-click menu of a node of the canvas (template or Run, not archived):
  Duplicate, Fan out, Export as YAML…, the extensions' groups, then Delete.
- **Context**: `CanvasItemContext<NodeEntity>`: the node (`status` on a Run's canvas, else
  `null`) and the pipeline of the tab.

### `canvas/edge/menu`

- **Accepts**: action.
- **Renders**: the right-click menu of an edge of the canvas: the extensions' groups, then
  Delete edge.
- **Context**: `CanvasItemContext<EdgeEntity>`.

### `node/toolbar`

- **Accepts**: action.
- **Renders**: an icon button per action at the right of the header of a node's detail, in a
  Run.
- **Context**: `ItemContext<NodeEntity>`: the node (`type` is `null` there) and, as `run`, the
  selected Run.

### `trigger/item/menu`

- **Accepts**: action.
- **Renders**: the « ⋯ » menu of a Trigger's row: Run now, Edit, Enable / Disable, Copy trigger
  id, the extensions' groups, then Delete.
- **Context**: `ItemContext<TriggerEntity>`.

### `pipeline/item/menu`

- **Accepts**: action.
- **Renders**: the « ⋯ » menu of a row of the Pipelines tab: Open, Rename, Duplicate, the
  extensions' groups, then Delete pipeline.
- **Context**: `ItemContext<PipelineEntity>`.

### `pipelines/header`

- **Accepts**: action.
- **Renders**: an icon button per action in the Pipelines tab's title bar, before « Import a
  workflow » and « New pipeline ».
- **Context**: `LocationContext`.

### `tab/menu`

- **Accepts**: action.
- **Renders**: the right-click menu of an editor tab: Close, Close others, Close to the right,
  Close all, then the extensions' groups.
- **Context**: `ItemContext<PipelineEntity>`: the tab's pipeline.

### `review/toolbar`

- **Accepts**: action.
- **Renders**: an icon button per action in the Review page's top bar, before « open in a new
  tab ».
- **Context**: `ReviewContext`, whose `run` is the Run under review (and `project` its Projet).

### `review/file`

- **Accepts**: action and decoration (amendments #30 and #31), the one Action location that takes
  something else.
- **Renders**: in the header of a file of the Review page, an icon button per action before
  « Copy path » (clicking it does not fold the file), and the decorations before its comment
  counts.
- **Context**: `ReviewFileContext`, for both: `entity` = `{ kind: "file", id: <path>, name:
  <basename>, path, status, attributes: {} }`, `file` = `{ run, path, status }`, `review` the
  compared pair; `run` is the Run under review (and `project` its Projet).

### `skill/menu`

- **Accepts**: action.
- **Renders**: the « ⋮ » menu of a skill or a folder of the skill bank: its verbs, the
  extensions' groups, then its delete (or « Managed by PDO » on a locked skill).
- **Context**: `ItemContext<SkillEntity>`.

### `palette`

- **Accepts**: action, Source de recherche. Since 0.18.
- **Renders**: the command field of the top bar (Ctrl+K, or a click on the field). An action of
  `palette` is a **global Action**: a row in a group per extension, titled with the extension's
  name in caps after the core's groups, its icon the command's. Under `>` (the commands only),
  the extensions' Actions join the core's commands. A Source de recherche's results join the
  same group ([Sources de recherche](#sources-de-recherche)).
- **Order of the groups** (since 0.20): a contribution of `palette` may carry a rank
  (`UiContribution::with_rank(n)`, on the wire `rank`, ignored at any other location). An
  extension's group takes the lowest rank of its `palette` contributions; the groups follow their
  rank, lowest first, then the groups without a rank, each in registration order.
- **Counter** (since 0.20): a global Action of `palette` may declare where its counter is read
  (`UiContribution::with_counter("/ext/<id>/inbox")`, on the wire `counter`), as a page of
  `topbar/end` does: the same `PageCounter`, read when the palette shows the row, again at each
  event of the extension on `/ws` and at each resync. A count above 0 shows as a mono chip at the
  end of the row, before its shortcut, tinted in the awaiting colour when `accent` is set;
  `detail` is its tooltip. A count of 0, or a read that fails, shows nothing.
- **The selection's Actions**: for the item selected when the palette opens, the core also lists,
  in its « Selection » group, the actions of the location that acts on it, with that location's
  context: a Run, `run/item/menu`; a node of the Run on screen, `node/toolbar`; a Trigger,
  `trigger/item/menu`; the Pipeline of the editor tab, `pipeline/item/menu`. Their rows show the
  item they act on.
- **Context**: `PaletteContext`.

```ts
interface PaletteContext extends LocationContext {
  selected: EntityContext | null; // a RunEntity, NodeEntity, TriggerEntity or PipelineEntity
}
```

## Sources de recherche

A Source de recherche (0.18) answers the query typed in the command field with the extension's
own entities (its notes, say). The extension filters by the Actor's rights:
the core shows what it answers.

```rust
use pdo_extension_api::{UiContribution, UiContributions, UiLocation};

UiContributions::bundle("/ext/test/ui.js", 19).contribute(
    UiContribution::search(UiLocation::Palette, "notes", "Notes", "searchNotes")
        .with_icon("/ext/test/icon.svg"),
)
```

```ts
interface SearchResult {
  id: string;                    // unique within the answer
  title: string;                 // the row's main text
  ref?: string | null;           // before the title, in mono (N-12)
  meta?: string | null;          // facts at the right of the row
  avatar?: RowAvatar | null;     // a person, in place of the status or the icon (0.20)
  icon?: string | null;          // an SVG the extension serves, when there is no status
  status?: { tone: StatusTone; label: string; shape?: StatusShape | null } | null;
  // the tone's icon, or the fixed shape (0.20), in the tone's colour; the label as tooltip
  link: string;                  // #/ext/<extension>/<location>/<path> or #/runs/<id>
  highlights?: [number, number][] | null; // ranges of title the query matched
}
type SearchFunction = (query: string, context: PaletteContext, signal: AbortSignal)
  => SearchResult[] | Promise<SearchResult[]>;
```

- **`search`**: the function the bundle exports under that name. The core calls it 120 ms after
  the last keystroke, never with an empty query nor under `>`. `signal` aborts when the query
  changes or the palette closes.
- **Group**: the results join the extension's group, after its Actions; its header shows the
  icon of the extension's first source (`.with_icon`), else its name's first letter. Several
  sources of one extension share the group.
- **Cap**: the core keeps the first **50** results of a source; the group shows 5 of them, then
  « Show all n ».
- **Delay**: the core never waits for a source. Its results join the group when they arrive; a
  source late by 300 ms shows « Searching » in its group; after **5 s** it is given up on.
- **Errors**: a source that throws, rejects or is given up on shows « Search failed », its
  message and Retry in its own group; the other groups are untouched. An answer to an older
  query is dropped.
- **Choosing a result** follows its `link`. The core remembers it among the recent picks shown
  on an empty query.
- **Status** (shape since 0.20): without `shape`, the tone's icon, which spins while `running`,
  as a Run's. With `shape` (`todo`, `doing`, `review`, `done`: an empty circle, a dotted one, an
  ellipsis, a check), that fixed shape in the tone's colour, which never spins: the status of an
  entity that is no Run (an item to do, in progress, in review, done).
- **A long title** ends in an ellipsis; the facts (`meta`) stay whole at the right of the row, up
  to 45 % of its width.
- **Without `highlights`**, the core highlights each occurrence of the query in the title.
- **`avatar`** (0.20): a person result shows the kit's avatar in its icon column, in place of its
  status or icon, the same as the core draws that person ([People](#people)): give its `actor` for
  its hue. An avatar without a `name` is left out, the result kept.
- A source whose bundle does not export `search` is left out.

## Sources of completion

A source of completion (0.14) lets an extension complete what a person types in a text field
of the core, today the Review comment editor (`review/composer`). The core never interprets
what is inserted: it is text of the comment, sent and stored as typed.

```rust
use pdo_extension_api::{UiContribution, UiContributions, UiLocation};

UiContributions::bundle("/ext/test/ui.js", 19).contribute(
    UiContribution::completion(UiLocation::ReviewComposer, "tags", "Tags", '#', "suggestTags")
        .rendering("#[a-z][a-z0-9-]*", "TagChip"),
)
```

```ts
interface CompletionSuggestion {
  id: string;            // unique within the answer
  label: string;         // the row's main text
  insert: string;        // what replaces the trigger and the query
  hint?: string | null;  // after the label, monospace (an id)
  detail?: string | null; // at the right of the row (a role)
  avatar?: RowAvatar | null; // an image, or the initials of name in its hue
}
interface RowAvatar { name: string; actor?: Actor | null; avatar_url?: string | null } // actor: since 0.20
type CompletionFunction = (query: string, context: ReviewComposerContext)
  => CompletionSuggestion[] | Promise<CompletionSuggestion[]>;
interface CompletionRenderProps { extension: ExtensionRef; context: LocationContext; text: string }
```

- **Trigger**: one character. The list opens when the word under the caret starts with it, at the
  start of the text or after a whitespace (`a#b` opens nothing), and closes at the first
  whitespace.
- **`suggest`**: the function the bundle exports under that name, called at each keystroke with
  the text typed after the trigger (`""` right after it) and the location's context. An answer
  that arrives after a newer one is dropped; a throw or a rejection shows no suggestion. The
  sources of the same trigger add up in the list, in contribution order. An empty answer closes
  the list.
- **Pick**: ↑ and ↓ move, Enter or Tab picks, Escape closes the list (a second Escape cancels the
  editor as before), a click picks. The trigger and the query are replaced by `insert`, followed
  by a space.
- **Render** (optional): each match of `pattern`, a JavaScript regular expression, in the plain
  text of a rendered comment (not in code nor in a link) is drawn by the exported `component`,
  which receives the match as `text`. A component that throws shows the plain text. Without a
  render, the inserted text shows as markdown.
- A source whose bundle does not export `suggest` is left out; a render whose component is not
  exported, or whose pattern is not a valid regular expression, draws nothing.

## Pages

```ts
interface PageContext extends LocationContext { path: string }
type PageIcon = string | Icon;           // an SVG URL the extension serves, or an icon component
interface PageShell {
  setBreadcrumb(items: string[]): void; // crumbs after the page's title, in the shell's header
  setActions(node: ReactNode): void;    // right-aligned header content, before ✕
  setTitle(title: string | null, icon?: PageIcon): void; // the header's title and icon (0.20)
  close(): void;                        // closes at once, without asking the close guard
  setCloseGuard(guard: CloseGuard | null): void; // the page's close guard (0.39)
}
type CloseGuard = () => boolean | Promise<boolean>; // true: close, false: keep the page open
interface PageProps { extension: ExtensionRef; context: PageContext; navigate(path: string): void; shell: PageShell }
```

A page of `topbar/start` or `topbar/end` shows in the full-window shell Settings and Stats use
(a page of `settings/page` shows inside the Settings, [above](#settingspage)): its header (icon, title, breadcrumb,
actions, ✕) and its Escape handling. The shell opens **under the top bar**, which stays on screen:
the core's command field sits above every page, so a page needs no search field of its own in its
header. One surface is open at a time: opening a page closes Settings or Stats, and the other way
round. `shell` keeps its identity for the page's lifetime, so it can
sit in an effect's dependencies.

**Title and icon per route** (since 0.20): a page that serves several screens (a profile and an
administration, say) names the header after the route on screen with `shell.setTitle(title,
icon?)`, typically in an effect on `context.path`. The title replaces the page's label (✕ reads
« Close <title> »); `icon` replaces the page's icon, an SVG URL drawn as a contribution's icon or
an icon component (a `lucide-react` icon) drawn at 14 px in the accent; without `icon`, the page's
own. It holds for the path it was set on: a route that sets none shows the page's label and icon,
and so does the page once closed and reopened. `setTitle(null)` restores them at once. In the
Settings (`settings/page`) the header keeps the Settings' title: `setTitle` does nothing there.

**Escape** closes the page. A page that handles Escape itself (a dialog, a drawer) listens on
`document` or on its own elements and calls `event.preventDefault()`: the shell listens on
`window`, so it sees the event last and leaves the page open.

**Close guard** (since 0.39, ADR-0081 amendment IIP-11): a page holding unsaved work poses a
guard with `shell.setCloseGuard(guard)`, and removes it with `setCloseGuard(null)` once nothing
is left to lose. The core asks the guard, and waits for its answer, before any gesture of the
user that leaves the page:

- a page of `topbar/start` or `topbar/end`: ✕, Escape, a second click on its entry in the top
  bar, opening Settings, Stats or another page (another entry, the rail of `topbar/start`), and
  going back to the Workbench (a Run picked in the command field, a waiting alert);
- a page of `settings/page`: leaving the Settings (✕, Escape, the gear, Stats) and another rail
  entry.

`true` lets the gesture go on where it stopped (Settings opens, the entry toggles), `false`
changes nothing. The core shows no dialog: the guard opens the page's own confirmation and
resolves with the user's answer (on Escape too: the shell consumes the key it handles, so a kit
`ConfirmDialog` the guard opens on it stays up). A gesture made while the guard waits is ignored. A guard that
throws or rejects lets the page close, its error in the console: a faulty guard never makes a
page impossible to leave. `shell.close()` closes without asking (the page decided), and the guard
falls when the page unmounts; an answer that comes after (the Back below took the page away)
changes nothing. Not guarded: the browser's Back (a `popstate` cannot be cancelled
without rewriting the history), the reload and the closing of the tab (the page's own
`beforeunload` handles them).

```ts
useEffect(() => {
  shell.setCloseGuard(dirty.size > 0 ? () => confirmLeaving() : null); // confirmLeaving: Promise<boolean>
}, [shell, dirty]);
```

## Deep links

`#/ext/<extension>/<location>/<path>` opens the extension's first **page** at `<location>` (in
declaration order, whatever its `when`; a panel or an action declared there, even before the page,
is never opened by a link) and hands `<path>` to it as `context.path`.

- Opening a page from its entry writes its deep link to the address bar; `navigate(path)` writes
  the new one; closing the page leaves it. « Back » and « Forward » follow.
- A deep link is clickable in every markdown render of the core: artifacts, Review comments,
  `SKILL.md`, the changelog. Written as a markdown link whose target is the deep link, or as
  plain text (`#/ext/test/topbar/end/note/note-12`); text in code is left alone. From the Review page,
  the link loads the app on the page.
- A link toward an extension that is not installed, whose interface is not loaded, or that has no
  page at that location shows an error toast and opens nothing.
- `#/ext/<extension>/stats/tab/<path>` is not a page's link: it opens Stats on the extension's tab
  (since 0.45, [`stats/tab`](#statstab)).

- The **External source** of a Run an extension created (its Provenance,
  [extension-api.md](extension-api.md#the-provenance-of-a-run-an-extension-creates)) is a deep link
  the core follows: a click on its chip in the Runs list, or on its row of the Info tab, opens it.

### Toward a Run

`#/runs/<run_id>` is the core's own deep link toward a Run. Following it closes the open
extension page (and any artifact viewer), selects the Run in the list and shows its detail, as a
click on its row would, on its landing node (the node waiting for someone, else a failed one,
else a running one; else the Run's panel). The link then stays in the address bar, which follows
the Selection: each opening is a history entry, and "Back" reopens the previous one.

- It works however it is followed: `CommandHost.open("#/runs/<id>")`, a page setting
  `window.location.hash`, a markdown link whose target is `#/runs/<id>`, or the address bar on load.
  From the Review page, the link loads the app on the Run.
- A Run the daemon does not know shows an error toast; the selection, the open page and its deep
  link stay as they were.
- Only the written form is recognised as a link: plain text `#/runs/<id>` in a markdown render is
  left as text.
- `#/runs/<run_id>/nodes/<node_id>` also selects the Node once the Run is shown, and shows its
  detail with its terminal (Pipeline info, if open, gives way); `…/nodes/<node_id>/iter/<n>` shows
  its iteration `n` (an iteration the Node never ran leaves its current one);
  `…/nodes/<node_id>/artifacts/<port>` lands on its I/O. A Node the Run does not hold opens the Run
  alone.
- `#/pipelines/<scope>/<id>` is the core's deep link toward a Pipeline, followed the same ways: it
  opens the Pipeline of that scope in its tab (the scope tells apart two Pipelines of the same id);
  an unknown one opens the home with an error toast.
- Since 0.23 `@pdo/extension-ui` writes these links: `runLink(runId)` and `nodeLink(runId, nodeId,
  iter?)`, each segment percent-encoded, as the daemon's `run_link` and `node_link` write them.
  Prefix one with `location.origin` to copy it (`copyToClipboard`).

### Toward a Pipeline

`#/pipelines/<name>` is the core's deep link toward a Pipeline of the library (since 0.45). Following
it closes the open extension page, Stats and the Settings (through their draft guard), and any
artifact viewer, opens the Pipeline's template (its latest version) and shows Pipeline info; the
Pipeline's own address, `#/pipelines/<scope>/<id>` (the address follows the Sélection), then takes
the link's place in the same history entry.

- `<name>` is one segment, percent-encoded (spaces, `/`, accents): the Pipeline's id in the
  library, else its name. `pipelineLink(name)` of `@pdo/extension-ui` writes it.
- It works however it is followed: a click on an `<a href={pipelineLink(name)}>` (a real link:
  Ctrl/⌘-click and the middle button open a new tab), `CommandHost.open`, `window.location.hash`, a
  markdown link whose target is the link, or the address bar on load.
- Followed from a screen of the app, « Back to <screen> » leads the editor's toolbar over the template while
  it is the active tab: it goes back one entry in the history, as the browser's Back does. The screen
  is an extension's Stats tab on show, the first of its extension, the one its deep link names
  (« Back to Panel »), else « Back ». Back on an entry without a link of its own, the core shows
  again what was on show when the link was followed: that Stats tab, through its deep link and the
  path it was handed; else the Run or the template. To come back to a precise place, rewrite the current entry
  before following the link (`history.replaceState`, with a `#/ext/<extension>/stats/tab/<path>`
  say): « Back » then follows that link.
- A name the library does not hold (deleted, renamed) shows the warning toast « Pipeline not
  found »; the screen on show and its address (an extension page's deep link, else the Sélection's,
  `#/runs/<run>` say) stay as they were.
- `#/pipelines/<scope>/<id>`, two segments, is the Sélection's address of a Pipeline: a link
  toward it opens that Pipeline of that scope. `pipelineLink(name)` never writes it. `usePipelineKnown(name)` says
  beforehand whether the library holds it (`false`: deleted or renamed; `null`: the library is not
  read, the Review page say): show such a name as text rather than as a link.

## Opening New Run prefilled

Since 0.22 an extension's UI opens the core's New Run form, prefilled, instead of copying it: a
page, a panel, a section or any component calls `openNewRun` of `@pdo/extension-ui`, a command
calls `host.openNewRun` (see [Commands](#commands)).

```ts
interface NewRunPrefill {
  project?: string;        // the id of the Projet to launch in
  repositories?: string[]; // the target repositories, the primary first
  name?: string;           // the Run's name (auto-naming is turned off)
  input?: string;          // the prompt of the entry node
  origin?: string;         // where the prefill comes from, shown beside the Projet
  extension?: string;      // the caller's id: only its `run/new` sections receive `data`
  data?: unknown;          // handed to those sections as `context.prefill`
}
function openNewRun(prefill?: NewRunPrefill): boolean;
```

- **Partial**: every field is optional, and each one given shows in the form, left editable. A
  field left out keeps what the core's own New Run would show.
- **Marked**: each field given (Name, Project, Repo, Prompt) wears a ruby edge on its left from
  the moment it shows the value until its first modification; given back its value, it stays
  unmarked. A field the form did not take (a Projet it does not offer) is not marked. The focus
  goes to the first required field left empty, the Pipeline. Without a prefill, nothing is marked
  and the focus does not move. Without a prefill (or with an empty
  one), the form opens exactly as the core's New Run button opens it.
- **Projet**: one the form does not offer (unknown, or where the operator may not create a Run) is
  ignored. Without one, the form takes the first Projet offered that holds `repositories[0]`, else
  its default (the last Projet chosen in this browser, else the first one offered). Without
  `repositories`, the repository field follows the Projet as at any open of the form.
- **Repositories**: `repositories[0]` is the primary repository, the others are writable
  secondaries. The form validates them as if typed. Given, they replace the Projet's launch
  defaults: none of the repositories the Projet includes by default is checked beside them.
  Without them, the Projet's primary leads and its included repositories are checked, in their
  mode, as at any open of the form.
- **Pipeline**: never prefilled, and left empty (« Choose a pipeline »): the form picks no default
  Pipeline, and Run waits for the operator's choice, the menu ordered as usual.
- **Origin**: a short text (« From Project · T-12 Fix the login »), shown in a chip beside the
  Projet, cut to its width, whole in its tooltip. Shown only: the Run does not record it, it is no
  Provenance (only an extension, server side, stamps one).
- **Data**: `data` goes to the `run/new` sections of the extension `extension` names, as
  `context.prefill`, and to no other extension's. The section provides it to the creation
  (`form.provide`), and the daemon hands it to the extension's `validate_create`, whose refusal
  keeps the form open with its reason: nothing is created. `data` without `extension` is dropped.
  `extension` is declared by the caller, not checked: the boundary is the extension's own
  `validate_create`, which checks the value whoever passed it. A command's `host.openNewRun` names
  its own extension.
- **Answer**: `true` once the form opens; `false` where no New Run can open (the Review page), and
  while New Run is already open (its draft is left whole).

The test extension demonstrates it on its page at the path `new-run`
(`#/ext/test/topbar/end/new-run`).

## Opening Settings and a panel

Since 0.61 an extension's UI sends the operator to the core's Settings, or opens its own
`topbar/end` panel, by code, never by clicking the core's DOM: a page, a panel, a section, a menu
entry or any component calls `openSettings` or `openPanel` of `@pdo/extension-ui`, a command (a
`palette` Action, say) calls `host.openSettings` or `host.openPanel` (see [Commands](#commands)).
Neither writes a deep link: the address does not change for a panel nor for Settings.

```ts
type ExtensionSettingsCategory =
  | "general" | "appearance" | "notifications" | "agents" | "sandbox"
  | "projects" | "telemetry" | "system" | "diagnostics" | "extensions";
interface OpenSettingsTarget {
  category: ExtensionSettingsCategory;
  section?: string; // a section of that category
}
function openSettings(target: OpenSettingsTarget): boolean;
function openPanel(key: string): boolean; // "<extension>:<id>" of a `topbar/end` panel or page
```

- **Categories**: the rail of Settings, in its order, then `extensions`, the entry where the
  `settings` sections of the extensions live. The list is a **public contract**: renaming or
  removing a category is a breaking change of `@pdo/extension-ui`, announced as such.
- **Section**: under a core category, the id of one of its sections (`general`: `public-url`,
  `runtime-limits`, `runs`, `environment-variables`, `version-update`, `tutorials`,
  `stats-absorptions`; `agents`: `my-default`, `harness-models`, `agent-profiles`, …), as the
  section column lists them. Under `extensions`: `installed`, `sources`, or the key
  `<extension>:<id>` of a `settings` contribution, such as `test:settings`. Settings scrolls to it
  and pulses its title once. Without a section, Settings lands on the category's top. An unknown
  section is no error: Settings opens on the category, where it stands.
  Section ids are not a contract: one that disappears lands on the top.
- **Settings already open**: it stays open and moves to the category and section, its unsaved
  draft kept (Save bar included). An extension's Settings page on screen is left through its close
  guard; a page of the top bar too. The `topbar/end` panel that called `openSettings` closes.
- **A panel**: `openPanel` opens it under its icon, as a click on the icon does, the focus inside.
  It opens on the next frame, once the surface that called it (the command palette, a menu of the
  top bar) has closed and given the focus back. Already open, it stays open and takes the focus
  again: `openPanel` never toggles a panel shut.
- **A page** of `topbar/end`: `openPanel` opens it full-window, as its icon does, through the close
  guard of the page of the top bar on screen; already on screen, it stays (no toggle).
- **Scope**: `openPanel` of the module takes the whole key, as the caller names itself in
  `openNewRun`; opening another extension's panel is not supported. `host.openPanel(id)` takes the
  contribution's id alone and opens a panel or page of the command's own extension.
- **Answer**: `true` once the opening is asked. `openSettings` answers `false` on an unknown
  category, and where no Settings can open (the Review page); `openPanel` answers `false` when no
  ready extension has a `topbar/end` panel or page under that key (an action, a typo, an extension
  whose bundle did not load), and when its icon is not on screen (its `when` does not hold, the
  Review page): nothing opens later either.

The test extension demonstrates both: its messages panel's footer link « Open settings » opens
Settings › Extensions on its section, its `palette` Action « Open messages » and its
`topbar/account` entry « Messages » open the panel.

## Commands

```ts
interface CommandContext extends LocationContext { extension: ExtensionRef; contribution: string }
interface CommandHost {
  notify(message: string, kind?: "info" | "error"): void; // a toast
  open(link: string): void;                               // follow a deep link: #/ext/…, #/runs/<id> or #/pipelines/<name>
  openNewRun(prefill?: Omit<NewRunPrefill, "extension">): boolean; // 0.22, its `data` for this command's extension
  openSettings(target: OpenSettingsTarget): boolean;      // 0.61, Settings on a category and a section
  openPanel(id: string): boolean;                         // 0.61, a `topbar/end` panel or page of this command's extension
}
type CommandFunction = (context: CommandContext, host: CommandHost) => unknown;
```

`UiCommand::new(id, title, export)` declares a command the bundle exports under `export`. The
core calls it with the context of the location of the action that was clicked (`contribution` is
that action's id). It may return a promise. A throw or a rejection reaches the operator in an
error toast. An action whose command the bundle does not export is not rendered.

`.guarded_by(resource, verb)` (0.18) declares the Operation the command makes. Before rendering
an action that calls it, wherever it sits, the core asks `POST /authorize` about that Operation,
aimed at the `entity` of the action's location when it hands one over (placed in its Projets as
the daemon places its own); it leaves the action out until it is answered, then shows it active,
or greyed with the refusal's sentence when it is refused (0.23). A command without one always
shows; the extension's route still refuses what it must.

```rust
let archive = UiCommand::new("test.archive", "Archive", "archive")
    .guarded_by(ResourceKind::extension("test", "note"), Verb::Action("archive".into()));
```

On the wire: `"operation": { "resource": "test/note", "verb": { "action": "archive" } }`.

## `when` clauses

A declarative condition on the location's context, evaluated by the core. A key is a dotted path:
`run`, `run.status`, `project.name`, `run.attributes.<extension>/<key>`, `entity.kind`,
`entity.status`, `selection.ids`, `review.to`, `path`. An absent key reads as nothing.

| Rust | Wire | Holds when |
| --- | --- | --- |
| `When::has(key)` | `{"has": "run"}` | the key holds something: not absent, `null`, `false` nor `""` |
| `When::eq(key, value)` | `{"eq": ["run.status", "running"]}` | the key's value, as text, equals `value` |
| `When::not(c)` | `{"not": …}` | `c` is false |
| `When::all([…])` | `{"all": […]}` | every clause holds (true when empty) |
| `When::any([…])` | `{"any": […]}` | one clause holds (false when empty) |

An operator the front does not know is false: the element stays hidden.

## Hosted locations

An extension may host locations in its own interface (amendment #32): the other extensions
contribute there exactly as to the core's catalogue, and the host renders their elements with the
shared module `@pdo/extension-ui`. The core's test extension `a` hosts `a/panneau` (sections, under
each item of its page) and `a/actions` (actions, in its page's header); a host's own documentation
lists what each of its locations hands over.

### Declaring one

```rust
use pdo_extension_api::{HostedLocation, UiContributions, UiElementKind};

pub const PANEL: &str = "a/panneau";

fn ui(&self) -> Option<UiContributions> {
    Some(
        UiContributions::bundle("/ext/a/ui.js", 19)
            .importing_ui_module()
            .host(
                HostedLocation::new(PANEL, UiElementKind::Section)
                    .describe("Under each item of A's page, one section per contribution.")
                    .context_key("item", "The item the section sits under: { id, title }"),
            ),
    )
}
```

- The id is `<extension id>/<name>`, the name in lowercase ASCII letters, digits and `-`. It is a
  `&'static str`: a constant of the host's API.
- A hosted location accepts **one** kind of element (`UiElementKind`): action, tab, section,
  decoration or list filter. Never a page, which belongs to the core's shell.
- `context_key` documents what the location adds to the context every location hands over.
- The daemon leaves out, with a warning in its log, a declaration whose id does not start with
  the host's id and `/`, that takes the id of a location of the core or one already declared, or
  that accepts pages.
- `GET /ext` lists the declarations in `ui.locations`: `{ id, accepts, description, context: [{
  key, description }] }`.

### Contributing to one

```rust
use pdo_extension_api::{UiContribution, UiLocation};

UiContributions::bundle("/ext/audit/ui.js", 19)
    .contribute(UiContribution::section(UiLocation::Hosted("a/panneau"), "audit", "Audit", "AuditSection"))
```

- The element's kind must be the one the host accepts; the daemon leaves out, with a warning,
  any other.
- A contribution to the location of an extension that is not loaded, or that does not declare
  it, is **ignored without error**: the host is not installed, nothing shows.
- The rule of the list holds: every contribution adds up, in registration order, then in
  declaration order.

### Rendering one: `@pdo/extension-ui`

The front declares the shared module in its import map next to React (`/shared/pdo-extension-ui.js`).
A bundle imports it as a bare specifier and never embeds it: with Vite, list it in
`build.rollupOptions.external` with `react`, `react/jsx-runtime` and `react-dom`, and `yjs` when
the bundle uses it (below). Its types are
`frontend/public/shared/pdo-extension-ui.d.ts` (served as `/shared/pdo-extension-ui.d.ts`).

```ts
import { HostedContribution, HostedContributions, useHostedContributions } from "@pdo/extension-ui";

// Every element, in order; nothing at all without contribution.
<HostedContributions location="a/panneau" context={context} />

// Or the list, to lay it out yourself (tab headers, then the selected tab's body).
const tabs = useHostedContributions("a/tabs", context);
tabs.map((tab) => <button key={tab.key} onClick={() => select(tab.key)}>{tab.label}</button>);
<HostedContribution element={selected} />
```

| Export | What it does |
| --- | --- |
| `useHostedContributions(location, context?)` | The elements at `location` (`{ key, extension, id, label, type, context }`), `when` clauses applied on `context`. Empty without contribution, and for a location no loaded extension hosts |
| `HostedContribution({ element, props? })` | One element: its component with `extension`, `context` and `props`, inside an error boundary; an action as a button (its command's icon and title) that calls it |
| `HostedContributions({ location, context?, props?, wrap? })` | Every element through `HostedContribution`, each wrapped by `wrap(element, rendered)` when given; `null` without element |
| `runHostedCommand(element)` | Call an action's command, as its button does |
| `useCurrentActor()`, `useActorDisplay(actor)` | The Actors' names, since 0.8 ([The Actors' names](#the-actors-names)) |
| `openProbedSocket(path, options?)` | A WebSocket to the daemon, opened through the probe, since 0.10; its delay of silence since 0.11 ([WebSockets](#websockets)) |
| `copyToClipboard(text)` | Put `text` on the clipboard from a user gesture, as every Copy button of the core does: the Clipboard API, or outside a secure context (an instance served over plain http) `execCommand("copy")` on a hidden textarea. Resolves to whether the text was written, never rejects. Since 0.11 |
| `openNewRun(prefill?)` | Open the core's New Run form, prefilled; `false` where none can open. Since 0.22 ([Opening New Run prefilled](#opening-new-run-prefilled)) |
| `openSettings(target)`, `openPanel(key)` | Open the core's Settings on a category and a section, or a `topbar/end` panel or page by its key; already open, each stays. Since 0.61 ([Opening Settings and a panel](#opening-settings-and-a-panel)) |
| `runLink(runId)`, `nodeLink(runId, nodeId, iter?)` | The deep link toward a Run, or a Node at an iteration, as the daemon writes it. Since 0.23 ([Toward a Run](#toward-a-run)) |
| `pipelineLink(name)`, `usePipelineKnown(name)` | The deep link toward a Pipeline of the library, `#/pipelines/<name>`, and whether the library holds it. Since 0.45 ([Toward a Pipeline](#toward-a-pipeline)) |
| `Button`, `IconButton`, `Select`, `Menu`, `Modal`, `toast`… | The primitives of the design system, since 0.17 ([The design system](#the-design-system)) |
| `SessionTerminal`, `TerminalZoom`, `useTerminalZoom(session)` | The core's session terminal and the Zoom du terminal, since 0.19 ([The session terminal](#the-session-terminal)) |
| `SessionHeader`, `SessionActions`, `SessionWaiting`, `SessionTabs`, `LiveArtifacts`, `SessionInfo`, `SessionConfig`, `SessionEvents`, `useHostedSession(session)` | The bricks of a Session hébergée's detail and its live state, since 0.19 ([The detail of a Session hébergée](#the-detail-of-a-session-hébergée)) |
| `version`, `major` | The version of `pdo-extension-api` the module comes with, and its major |

- **Context**: an element receives the host's `context`, merged over the context every location
  hands over (the selected Run, its Projet) and `location` (the hosted id). Pass a stable object
  (`useMemo`): the list is recomputed when it changes. A `when` clause reads it by dotted keys
  (`page.kind`).
- **Errors**: a component that throws takes down its own element only; a command that throws or
  rejects shows an error toast.
- **No layout shift**: without an element, nothing is rendered, no wrapper box either.
- **Version**: a bundle that imports the module declares it (`importing_ui_module()`, on the wire
  `ui.ui_module_major`). A bundle built against another major than the front's is never loaded,
  and a banner says so, as for React. The module's version is `pdo-extension-api`'s.

### yjs, shared

Since 0.20 the import map also resolves `yjs` to the front's own copy (`/shared/yjs.js`, every
export of yjs, no default export). A bundle that edits a shared document lists `yjs` in
`build.rollupOptions.external` and keeps the package in its dependencies for its types only:
the page then loads one yjs, whose documents and types the front and every extension share. A
bundle that embeds its own copy makes yjs warn « Yjs was already imported » and breaks the
`instanceof` checks between the copies. The front's yjs is the one its `frontend/package.json`
pins (13.6).

## The design system

Since 0.17 the core serves its design system to the extensions' interfaces (ADR-0091): its tokens
and the primitives it draws its own controls with. An extension's interface draws with them and
ships no copy of either: a change of style of the core reaches it without a rebuild. They are
part of the semver of `@pdo/extension-ui`: removing or breaking a primitive, or a token, is a
new major.

### Tokens

The tokens are custom properties, defined by `/shared/tokens.css`, a stylesheet at a stable
address served by the binary. The interface loads it; a page an extension serves outside the
interface (a sign-in page) links it, with the **theme script** `/shared/theme.js` (since 0.20), a
classic script in the `<head>`, without `defer` or `async`:

```html
<html>
  <head>
    <link rel="stylesheet" href="/shared/tokens.css" />
    <script src="/shared/theme.js"></script>
  </head>
  <body style="margin: 0; background: var(--surface-0); color: var(--text); font-family: var(--font-ui)">
```

The script stamps on `<html>`, before the first paint, the Theme and the mode the browser chose in
the interface (ADR-0093), so the page opens in the same look, without a flash, and repaints when
the interface changes them in another tab. It is the one the interface itself loads: a page never
copies it.

| Tokens | What they are |
| --- | --- |
| `--surface-0`, `--surface-1`, `--surface-2` | The editor and dialogs, the side bars and panels, the top bar and the popovers |
| `--hover`, `--active`, `--selected` | Translucent fills of a hovered, pressed and selected row or control |
| `--text`, `--text-2`, `--text-3` | Primary, secondary and muted ink; every one holds 4.5:1 on every surface |
| `--line`, `--line-soft`, `--line-strong` | Hairlines |
| `--primary`, `--primary-hi`, `--primary-ink` | The accent of the one primary action of a view and of the selection (ruby under Acogni, emerald under Classic), its hover, the ink on it |
| `--brand-accent` (since 0.28) | The Marque's accent: the Acogni ruby of the mode, under every Theme. Paint a logo with it, never an action: the action is `--primary` |
| `--selected-edge`, `--focus-ring`, `--scrim`, `--shadow`, `--dim`, `--dim-soft` | The selection's edge, the focus ring, a dialog's backdrop, a floating layer's shadow, a tour's dim |
| `--color-st-running`, `-await`, `-done`, `-blocked`, `-failed`, `-skipped` | The six status colours (a status is shown as colour and icon) |
| `--fs-2xs` … `--fs-xl`, `--lh-ui`, `--w-regular`, `--w-medium`, `--w-strong` | The type scale, 10 to 16 px, 13 px for the body text; line height; weights |
| `--h-row`, `--h-row-2`, `--h-control`, `--h-control-sm`, `--h-bar`, `--h-topbar`, `--h-statusbar` | Heights: rows 24 and 40 px, controls 24 and 20 px, bars 32 px, top bar 36 px, status bar 22 px |
| `--g-1` … `--g-7`, `--pad-x`, `--gap` | Spacing, on a 4 px grid |
| `--radius-ui`, `--radius-pop` | 2 px corners; 6 px for the floating toolbar of a row only |
| `--font-ui`, `--font-code` | Archivo and Geist Mono, served by the binary under `/shared/fonts/` with their licence (SIL OFL 1.1) |

Two attributes select the palette (since 0.20, ADR-0093), and a third swaps the status colours:

| Attribute | Values | Where |
| --- | --- | --- |
| `data-theme` | `acogni` (the default), `classic` | `<html>` |
| `data-mode` | `dark` (the default), `light` | `<html>`, or any container: it repaints what is under it in the other mode |
| `data-status-palette` | `colour-blind`, absent by default | `<html>`: the Palette daltonienne, « Colour-blind friendly status colours » of Settings › Appearance. It changes `--color-st-await`, `-done`, `-failed` and `-blocked` in every Theme and mode |

A **Theme** changes the palette only, in each mode: the roles keep their names and their meaning,
and type, sizes and corners stay. An extension paints with the roles and the `--color-st-*`
tokens and reads none of these attributes:
its interface follows a switch at once. One that needs to know the mode (a library that takes
`light` or `dark`) reads `data-mode`. Before 0.20 `data-theme` carried the mode (`dark`, `light`):
it now carries the Theme, without an alias.

### The Marque's logos

The binary declares its **Marque** (PDO, or Acogni Driver for the enterprise distribution) at
compile time. The interface reads it; a page served outside the interface (a sign-in page, a
mounted page) takes the logos from the binary rather than embedding its own copy:

| Address | What it is |
| --- | --- |
| `/shared/brand/mark.svg` | The mark, square. Ink in `currentColor`, accent in `var(--brand-accent)` (ruby when absent) |
| `/shared/brand/lockup.svg` | The mark with the name: PDO's mark and « PDO » in `--font-code`; Acogni Driver's wordmark, rule and tag |
| `/shared/brand/favicon.svg` | The mark in fixed colours that follow `prefers-color-scheme`, for `<link rel="icon">` and `<img>`; `/shared/favicon.svg` answers the same |

`mark.svg` and `lockup.svg` take the colour of the page once inlined (fetch the file, insert its
text): through an `<img>` an SVG reads neither `currentColor` nor the tokens. Their accent reads
`--brand-accent` from `/shared/tokens.css`, so it stays the Acogni ruby of the mode under the
Classic Theme too, with no class or rule of the page's own. Before 0.28 it read `--primary`, and
turned emerald under Classic. `document.documentElement.dataset.brand` is not set on such a page;
the interface's own carries `pdo` or `acogni-driver`.

The interface is drawn at the **UI scale** (Settings › Interface, 100, 110 or 120 %, 120 by
default), a CSS `zoom` on its root. A length in pixels needs nothing. A position computed from
the screen (`getBoundingClientRect`, `clientX`, `innerWidth`) is divided by the zoom before it is
written to a style: the element's `currentCSSZoom`. The primitives place their floating layers
so.

The classes of the design system are there for an extension's own markup: `d-mono` (code), `d-meta`
(11 px muted), `d-caps` (a caps header), `d-row` (a 24 px row with its hover and selection),
`d-bar` (a 32 px bar).

Version 0.17 renamed every token, with no alias. An extension built against an earlier version
migrates its styles:

| Before 0.17 | Since 0.17 |
| --- | --- |
| `--color-bg-0`, `--color-bg-1` | `--surface-0` |
| `--color-bg-2` | `--surface-1` |
| `--color-bg-3` | `--surface-2` (a fill under a pointer: `--hover`) |
| `--color-bg-4`, `--color-bg-5` | `--hover`, `--active` |
| `--color-fg`, `--color-fg-2` | `--text`, `--text-2` |
| `--color-fg-3`, `--color-fg-4`, `--color-fg-5` | `--text-3` |
| `--color-line`, `--color-line-strong`, `--color-line-soft` | `--line`, `--line-strong`, `--line-soft` |
| `--color-acc`, `--color-acc-hi`, `--color-acc-dim` | `--primary`, `--primary-hi` |
| `--color-acc-bg` | `--selected` |
| `--color-on-acc` | `--primary-ink` |
| `--color-st-<status>-bg` | `color-mix(in oklab, var(--color-st-<status>) 14%, transparent)` |
| `--color-st-stopped`, `-archived`, `-stale`, `-pending` | `--color-st-skipped` |
| `--color-st-interrupted`, `--color-st-paused` | `--color-st-await`, `--color-st-blocked` |
| `--color-edge-selected` | `--selected-edge` |
| `--font-sans`, `--font-mono` | `--font-ui`, `--font-code` |

### Primitives

Dense (24 px controls, 13 px text), in each Theme and mode, keyboard and screen reader included. Their
props are in `pdo-extension-ui.d.ts`; an `icon` prop takes a `lucide-react` icon or any component
taking `size`, `strokeWidth` and `className`.

| Export | What it draws |
| --- | --- |
| `Button` | A text button, hairline: `tone` `primary` (the accent, the one main action), `ghost`, `danger`; `size` `sm` (20 px); an `icon`; `disabledReason` (0.23); `pending`, busy while its operation runs ([Operations in progress](#operations-in-progress)) |
| `IconButton` | An icon-only button, its `label` and `kbd` in a tooltip; `pressed`, a `badge` count; `disabledReason` (0.23) |
| `Tooltip` | Wraps one control: « Name (shortcut) », one `description` line at most. Shows once the pointer moves on the control (not when a surface opens under a still pointer) or on a keyboard focus (not on the focus a menu gives back after Escape or a pick) |
| `Kbd` | A key or a chord |
| `TextInput`, `TextArea` | Inputs; `invalid`, `mono`, `small` |
| `Field` | A form row: the label in a 96 px column (`help` in its tooltip), the control, the `error` at the row end |
| `Select` | A single value out of `options` (icons, hints, groups, a search box past 8); its tooltip is the value shown; `active` tints a filter in force (0.20) |
| `Segmented` | Two to four exclusive choices, arrow keys; `fill` (0.20) takes the row's width, the items sharing it, a long label ending in an ellipsis; an item's `title` and `description` show in the kit's `Tooltip`, an item's `disabledReason` greys it (0.23) |
| `Switch`, `Checkbox` | On/off, the accent when on; a box with its text, `mixed` |
| `Popover` | A non-modal panel under its `trigger`; Escape and a click outside close it |
| `Menu` | A menu under its `trigger`: check column, icon, label, shortcut; separators, labels, submenus, `danger`; an entry's `disabledReason` greys it and the menu says the sentence once, at its foot, with a lock (0.23) |
| `Modal` | A modal dialog: title bar, body, footer (`actions`, `footerNote`); Escape closes, Ctrl+Enter runs `onSubmit`; `locked` while its action runs. Since 0.46 it resizes, expands and zooms its body by default ([The cadre de modale](#the-cadre-de-modale)) |
| `ConfirmDialog` | A confirmation: the action and its object, the consequence, the mono target; Enter confirms. An `onConfirm` that hands back a promise is waited for ([A confirmation that waits](#a-confirmation-that-waits)), unless `closeOnConfirm` closes it as it is given ([A confirmation that closes at once](#a-confirmation-that-closes-at-once)) |
| `toast(text, kind?, options?)` | A toast in the core's stack: `info`, `success`, `warning`, `error`, a `title`, one action |
| `Tabs` | A tab strip, the live tab underlined in the accent, a count |
| `Section` | A section: caps head with a chevron and a count, actions on hover; folds |
| `KeyValue` | A read-only property grid |
| `Banner` | A tinted line at the top of a pane: status icon, fact, detail, actions; an `icon` in the tone's colour instead of the status icon (a lock on a read-only state, since 0.20); `wrap` (0.29): title and text wrap onto several lines, at body weight, the text under the title, instead of ending in an ellipsis, actions on the right |
| `EmptyState` | An icon, two to four words, one action; loading and error alike |
| `Chip` | A neutral chip, a status `tone` as its icon; removable |
| `StatusIcon` | A Run's or a node's status as the core draws it, or a `tone` with its name (and, since 0.20, a fixed `shape`: `todo`, `doing`, `review`, `done`) |
| `Avatar` | A person: round, a tint of its hue, its initials; a robot for an agent, a bolt for a trigger ([People](#people)) |
| `AvatarStack` | People overlapping, three then « +n » (0.20) |
| `personColor(person)` | The CSS colour of a person's marks outside its avatar (0.20) |

**A gesture the caller may not make** (0.23) stays visible and greyed, never hidden: give the
control `disabledReason` with the sentence the refusal carries (`POST /authorize` answers it with
each refused decision, `sentence`). `Button` and `IconButton` turn `aria-disabled` (still
focusable, a click or Enter does nothing) and their tooltip says the sentence, under the name for
an `IconButton`; a press on it shows the tooltip at once. In a `Menu`, the greyed entries carry no
tooltip each: the menu ends on one line, a lock and the sentence (each distinct sentence once).
Prefer `disabledReason` to `disabled` for a refusal of rights: `disabled` stays for a gesture the
state of the object forbids.

### People

Since 0.20 a person looks the same on every surface, the core's and the extensions': one round
avatar, the same hue, the same initials.

- **Initials**: the first letter of the first and of the last word of the name (`Alice Martin` → `AM`,
  `bob` → `B`).
- **Hue**: one of 8 fixed hues (`--av-h0` … `--av-h7` in the tokens), none of them a status colour
  nor the accent, picked from the person's **Actor**: give `actor` and the hue is the one the core
  draws for that Actor (its presence, its comments, the Runs it created). Without `actor`, the name
  picks it. Lightness and chroma follow the Theme and the mode.
- **States**: `size` 16 in a row, 20 in a bar or a presence, 24 in a profile; `hollow` reads only (a
  ring in its hue); `off` a deactivated account or a person who left (dashed, faint); `present` has
  it open now (a ring in the done colour). An agent or a trigger Actor keeps a neutral fill and its
  glyph. `src` draws an image instead of the initials. The tooltip is the name, or `title`.
- **`AvatarStack({ people, size?, max?, title? })`**: the first `max` (3) overlapping, then « +n »
  whose tooltip lists the others, one per line; nothing without anybody. Each entry takes the props
  of `Avatar`, and a `key` when two people share a name.
- **`personColor({ name?, actor? })`**: the person's hue, solid, for a mark that is not its avatar
  (a presence outline, a cursor, a name tag), so it matches the avatar.

```ts
import { Avatar, AvatarStack, personColor } from "@pdo/extension-ui";

<Avatar name="Alice Martin" actor={{ kind: "identified", namespace: "test", id: "alice" }} size={16} />
<AvatarStack size={16} people={people.map((p) => ({ key: p.id, name: p.name, actor: p.actor, present: p.here }))} />
<span style={{ outline: `1.5px solid ${personColor({ actor })}` }} />
```

The test extension `kit` (`crates/pdo/tests/test_extension/kit.js`) is a page drawn with nothing
else.

## The session terminal

Since 0.19 `@pdo/extension-ui` hands out the core's own session terminal: an extension shows any
session by its id without shipping xterm or writing the protocol of the shared terminal. Poste,
Pilote, Spectateur and Prise de main, the resizing of the grid, the veil and the reconnection of
a fallen connection are the core's, the same as on a Node.

```ts
import { SessionTerminal, TerminalZoom } from "@pdo/extension-ui";

// The terminal of a Session hébergée (`session.id`), in a parent with a height.
<div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
  <SessionTerminal session={session.id} zoom={hostZoom} />
</div>
// Its Zoom du terminal, for everyone watching.
<TerminalZoom session={session.id} />
```

| Export | What it does |
| --- | --- |
| `SessionTerminal({ session, zoom?, toolbarIdentity?, toolbarActions?, expanded?, onExpand?, onLiveSocketChange?, onSpectatingChange? })` | The terminal of the session `session` (its tmux session's name: a Session hébergée's `id`, or any session the daemon holds), filling its parent. Its text is the core's size times the session's Zoom du terminal, live, times `zoom`, the factor the host imposes (`1` by default: a surface it scales, a thumbnail). The toolbar slots and callbacks are those of the core's terminal. A Session hébergée is connected to once it is started (until then its screen says « The terminal opens once the session starts »), and anew when it is relaunched after it ended or resumes after it was set aside (until then, « The terminal opens once the session resumes ») |
| `TerminalZoom({ session })` | The control of the Zoom du terminal: 50, 75, 100, 125, 150 and 200 % between − and +, « same for everyone watching ». A refused change shows an error toast and goes back. Off for a session that carries none |
| `useTerminalZoom(session)` | `{ zoom, hosted, setZoom }`: the Zoom du terminal in percent (100 for a session that carries none), followed live; `hosted` is `null` until the daemon answered; `setZoom(zoom)` sets it for every Poste and rejects with the refusal |

The Zoom du terminal belongs to a Session hébergée, recorded with it: the same on every Poste and
in every place its terminal shows. Any Poste may change it, Spectateur included, as long as its
Actor may run `session` × `zoom`: it is a setting of the session, not a gesture in its terminal. The control and `setZoom` go through
`PUT /sessions/<id>/terminal-zoom` (`{"zoom": 150}`, the Operation `session` × `zoom` for the
browser's Actor; `400` out of 50 to 200, `404` for a session that is not hosted), the reading
through `GET /sessions/<id>/terminal-zoom` (`{"zoom", "hosted"}`, `session` × `read`; any other
session answers `{"zoom": 100, "hosted": false}`), and every change reaches the terminals in
`hosted_session_changed`. An extension sets it from its side with `Host::zoom_session`.

A Session hébergée's declared wait is lifted by a person's answer: at least one character typed in
its terminal (a laid text counts), then Enter. An Enter alone does not lift it.

The test extension's page at `#/ext/test/topbar/end/hosted` opens sessions, with where each works,
and shows one (`hosted/<key>`) with these exports.

## The detail of a Session hébergée

Since 0.19 `@pdo/extension-ui` hands out the **bricks** of a Session hébergée's detail: the
extension lays them out (a drawer, a pane, a page) and adds its own controls around them. Each
brick takes the session's id (`session.id`), reads it from the daemon and follows it
on `/ws`; every brick of one session shares one subscription. Each gesture is the Opération its
extension's would be, for the browser's Actor, with the same refusals.

```ts
import {
  LiveArtifacts, SessionActions, SessionConfig, SessionHeader, SessionInfo, SessionTabs,
  SessionWaiting, TerminalZoom,
} from "@pdo/extension-ui";

<aside style={{ width: 400, display: "flex", flexDirection: "column" }}>
  <SessionWaiting session={id} />
  <SessionHeader session={id} name={item.title} context="on the test page" actions={<Close />} />
  <SessionActions session={id}>
    <Button onClick={fullScreen}>Full screen</Button>
  </SessionActions>
  <SessionTabs
    session={id}
    details={[
      <LiveArtifacts key="live" session={id} />,
      <TerminalZoom key="zoom" session={id} />,
      <SessionInfo key="info" session={id} />,
      <SessionConfig key="config" session={id} />,
    ]}
  />
</aside>
```

**A session may change its id once.** One that an earlier version opened takes a new `id` when it is
relaunched (its relaunch opens a Run, see
[Relaunching](extension-api.md#sessions-hébergées-019)): the bricks, `useHostedSession`,
`SessionTerminal`, `TerminalZoom` and `useTerminalZoom` follow it from the id they were given, whoever
relaunched it, while the page is open; a relaunch made while the page had lost the daemon is followed
once it is back. What you do yourself with an id (a route, a comparison with an
event) takes `useHostedSession(id).session.id`, or the session read again by its key. Record the
**key** of a session, never its `id`: the daemon answers `404` for the former one.

| Export | What it does |
| --- | --- |
| `useHostedSession(session)` | `{ session, live, events, loading, error, terminate, relaunch, configure }`: the session (`HostedSession` plus `driving`, the Actor of its terminal's Pilote, or of the one Poste that shows it, `null` while none does), its Artefacts live, its journal, live. `error.status` is `403` when the Actor may not read it, `404` when there is no such Session hébergée or it was forgotten. Each gesture resolves to the session as it now stands and rejects with the refusal (its message as the daemon gave it) |
| `SessionHeader({ session, name?, context?, actions? })` | Its kind's icon, `name` (its key by default), its state (`Running`, `Waiting for you`, `Terminated`…) and its harness (the instance's default when its configuration names none); in mono its kind, how long it has been in that state and `context` (where the host shows it). `actions` at the right of the first line. Its folder, Projet, starter and driver are `SessionInfo`'s |
| `SessionActions({ session, children? })` | The host's buttons (`children`: « Full screen », a way back to what the session belongs to), then Terminate while it lives, Relaunch once it ended (not a shell: none is opened any more). A refusal shows under the buttons and in an error toast, until the next gesture or another `session` |
| `SessionWaiting({ session })` | « Waiting for you » and what its agent asked (`pdo wait-user --message`), while it waits; its tooltip says to type an answer then press Enter (an Enter alone does not answer). Since 1.13, « Waiting for a place » and why, with the way to one when the provider of Runners gives a link, while nothing runs it yet. Nothing otherwise |
| `SessionTabs({ session, details? })` | Details (`details`, what the host composes there), Events (their count), then the tabs of the [`session/detail`](#sessiondetail) location |
| `LiveArtifacts({ session })` | Its Artefacts live, live, the newest change in the head: a Markdown file rendered and open, an image or a text file on its name, each with its size and a download |
| `SessionInfo({ session })` | Its kind, its folder (what it holds when it is one of its own: a copy of a repository, or nothing), its Projet, who started it (who opened or last relaunched it: it acts on their behalf) and who drives its terminal |
| `SessionConfig({ session })` | The agent (harness, model, effort; a profile is stored as its combination) and the initial prompt of an agent session, « applies at next relaunch »; a prompt typed and not saved is kept for the page's life, the brick unmounted and back; a shell says it has none |
| `SessionEvents({ session })` | Its journal, newest first: opened, running, waiting for you (and the question), set aside, resumed, terminated, exited, relaunched, configuration changed; who did it, when |

The bricks reach the daemon through the routes of a Session hébergée by its id, each guarded by
the Opération on the Ressource `session`, in its Projet; terminating, relaunching and configuring
a session with a [Garde de pilotage](extension-api.md#a-garde-de-pilotage) ask it first (`403` with
its sentence, `404` when its refusal is concealed):

| Route | Opération | Answers |
| --- | --- | --- |
| `GET /sessions/<id>/hosted` | `read` | the session and `driving` |
| `GET /sessions/hosted?extension=<id>&key=<key>` | `read` | the same, for the session that has this key now; a refusal answers `404`, as for a key no session has |
| `POST /sessions/<id>/terminate` | `terminate` | the session; an ended one as it is |
| `POST /sessions/<id>/relaunch` | `relaunch` | the session; `409` while it lives |
| `PUT /sessions/<id>/config` | `configure` | the session; the body is the whole configuration (`{"harness", "model", "effort", "prompt"}`) |
| `GET /sessions/<id>/events` | `read` | its journal, oldest first (`{"at", "kind", "by"?, "message"?}`, the last 50) |
| `GET /sessions/<id>/live` | `read` | its Artefacts live (`{"path", "size", "modified_at"}`) |
| `GET /sessions/<id>/live/<path>` | `read` | one, with its content type; `?download` as an attachment |

A refused Opération answers `403` with the core's refusal (`{"error": "operation_refused",
"message", "reason", "sentence"}`, 0.23: `sentence` is what a person reads), before anything is read: the caller learns nothing of the session. Any
other refusal answers `{"error"}` with its status: `404` no such Session hébergée, `409` not in a
state for the gesture.

The test extension's page at `#/ext/test/topbar/end/hosted/<key>` composes a detail from these bricks,
and its icon carries a counter: the live sessions the Actor started, in the accent colour while
one waits.

## The Actors' names

Since 0.8 an extension may name the Actors (`Extension::display_name`, a name and an avatar),
and every extension's interface shows those names without knowing the extension that gave
them. The shared module `@pdo/extension-ui` exports:

| Export | What it does |
| --- | --- |
| `useCurrentActor()` | The Actor using the interface and its display name, `{ actor, display }` (`display` is `null` when no extension names it); `null` until known |
| `useActorDisplay(actor)` | The display name of any `Actor` (`{ name, avatar_url }`); `null` while unknown, or when no extension names it. Batched and cached: call it per row |
| `useActorDisplays(actors)` | The display names of a list of Actors, in their order, in one hook (a stack of avatars); since 0.20 |

The core shows them too: the `actor_display` of each row of the audit journal (`GET /audit`).
It draws no person on a Run (since 0.12): an extension does, at `run/item/people` and `run/info`.

Over HTTP: `GET /actors/me` (`{actor, display}`) and `POST /actors/display` (`{actors: [Actor]}`
→ `{displays: [ActorDisplay | null]}`, in order).

## Operations in progress

Every mutation the core's interface sends to the daemon (POST, PUT, PATCH, DELETE) is an
**Opération en cours** until it settles: its button turns busy, the daemon's indicator of the
status bar counts it once it lasts 300 ms (its name, or the list with durations, on hover), and
its outcome shows in a toast, a failure always, a success past 2 s. An extension's interface
sends its mutations with its own client: it names them with `trackOperation` of
`@pdo/extension-ui`, and they show in the same indicator and toasts.

```ts
import { Button, trackOperation, usePending } from "@pdo/extension-ui";

/** A `fetch` resolves on a 4xx: reject it, for the toast to say the failure. */
async function ok(resp: Response): Promise<Response> {
  if (!resp.ok) throw new Error((await resp.json().catch(() => null))?.error ?? `${resp.status}`);
  return resp;
}

function MoveButton({ note }: { note: string }) {
  const { pending, run } = usePending();
  return (
    <Button
      tone="primary"
      pending={pending && "Moving…"}
      onClick={() =>
        void run(() =>
          trackOperation("Moving note", fetch(`/ext/test/notes/${note}/move`, { method: "POST" }).then(ok), {
            done: "Note moved",
            icon: "/ext/test/icon.svg",
          }),
        ).catch(() => {})
      }
    >
      Move
    </Button>
  );
}
```

- **`trackOperation(label, work, options?)`**: `label` is short, in the present tense (« Moving
  note »). `work` is a promise, or a function that starts one; the result comes back, a rejection
  passes through unchanged after its toast (the error's `message`, after « Moving note failed »).
  `done` is the success toast's sentence, in the past tense (default « Done: Moving note »);
  `icon` an SVG URL drawn in its row of the list (a spinner otherwise). A `fetch` that resolves on
  a `4xx` is no failure: reject it yourself (`ok` above) for the toast to say it. A rejection
  that is not an object (a bare string) cannot be marked as said: reject with an `Error`.
- **`usePending()`**: `{ pending, run }`. `run(work)` starts the work and stays `pending` until it
  settles; a second call while pending does nothing.
- **`Button`'s `pending`**: `true`, or the text in the present tense to show in place of its own;
  a spinner replaces its icon, it is inert (`aria-disabled`, `data-pending="busy"`) and keeps the
  focus.
- Reads stay silent: name only what changes something.

### A confirmation that waits

A `ConfirmDialog` whose `onConfirm` hands back a promise waits for it. While it runs, the button
spins with `pendingLabel` (« Archiving… ») and the dialog is locked: Cancel and the close control
are greyed, Escape and a click on the backdrop do nothing. A success closes it (it calls
`onClose`). A failure keeps it open: a failed `Banner` at its top, `failedTitle` (« Archiving
failed ») and the error's `message`, and the button turns « Retry »; Cancel works again. The
operations the promise starts at once, before its first `await`, still show in the status bar; their
failure is said in the dialog only, not in a toast as well. Let the promise reject on a failure:
one that catches it and resolves closes the dialog, and the failure is then said in a toast.

```ts
import { ConfirmDialog, trackOperation } from "@pdo/extension-ui";

/** A `fetch` resolves on a 4xx: reject it, with the daemon's message, for the dialog to say it. */
async function ok(resp: Response): Promise<Response> {
  if (!resp.ok) throw new Error((await resp.json().catch(() => null))?.error ?? `${resp.status}`);
  return resp;
}

function ArchiveNote({ note, onClose }: { note: string; onClose: () => void }) {
  return (
    <ConfirmDialog
      title="Archive this note?"
      target={note}
      actionLabel="Archive"
      pendingLabel="Archiving…"
      danger
      onConfirm={() =>
        trackOperation("Archiving note", fetch(`/ext/test/notes/${note}/archive`, { method: "POST" }).then(ok))
      }
      onClose={onClose}
    />
  );
}
```

### A confirmation that closes at once

`closeOnConfirm` makes a `ConfirmDialog` close as the confirmation is given: it calls `onConfirm`,
then `onClose`, at once. It is never busy nor locked, and shows no failure banner. Hand back the
promise of the work, followed as an operation (`trackOperation`, or the requests of the core's
client): the status bar counts it while it runs, and its failure is said once, in an error toast
with the error's `message` (the operation's own toast; the dialog's, `failedTitle`, when no
operation said it). Keep it for an action the user need not watch, whose progress shows elsewhere
(the core archives a Run this way: its row waits in the list). Without the option, a confirmation
waits, as above.

```ts
<ConfirmDialog
  title="Archive this note?"
  target={note}
  actionLabel="Archive"
  danger
  closeOnConfirm
  onConfirm={() =>
    trackOperation("Archiving note", fetch(`/ext/test/notes/${note}/archive`, { method: "POST" }).then(ok))
  }
  onClose={onClose}
/>
```

`confirmDisabled` keeps the confirmation from being given (a name still to type, in a field passed as
`children`, marked `data-autofocus` to take the focus).

### The cadre de modale

Since 0.56 every `Modal` and `ConfirmDialog` carries the core's three gestures, without a change to
the extension's code:

- **Resize**: a grip on each edge and corner (a 2 px line on hover). The modal stays centred, so
  both sides move; never past the window minus a margin, never under 280 × 160 px. A double-click
  on a grip gives back the opening size.
- **Expand**: the button left of the close control, or a double-click on the title bar (its
  buttons and fields aside), turns it into a *Modale agrandie*, the window with a 16 px margin;
  again, the previous size. The button is `aria-pressed`. The Agrandir shortcut, Ctrl+Shift+Enter
  (⌘⇧↩ on a Mac), does the same on the modal in the foreground, with the same memory, and the
  button's tooltip ends with it; Ctrl+Shift+Enter never runs `onSubmit` (Ctrl+Enter does). A modal
  with `gestures={false}` is not enlarged by it, and the shortcut does not reach what is under it.
- **Zoom de modale**: the body alone, 50 to 200 %, multiplied by the UI scale; the title bar and
  the footer keep their size. `− 100% +` in the title bar when the modal is at least 600 px wide (a
  click on the percentage gives 100 %), else a `%` chip opening the steps. Ctrl+wheel over the
  modal, Ctrl+= / Ctrl+− / Ctrl+0 while the focus is in it; the browser's zoom keeps working
  elsewhere. Menus, `Select` lists and tooltips opened in a zoomed body keep the UI's size.

`size="l"` now opens at the reading width, `min(1280px, 85 %` of the window`)`, up to 90 % of its
height; `s` and `m` keep 380 and 500 px. Escape, the close control and the backdrop close as
before; a resize released over the backdrop does not.

Size, *Modale agrandie* and zoom are remembered **per kind of modal and per browser** (under
`pdo.modal.<key>` in its local storage), the key being, by default, the modal's `data-testid`.
Two optional props:

| Prop | Effect |
|---|---|
| `frameKey?: string` | The kind of modal, for the memory, in place of the `data-testid`. Without either, the modal keeps its gestures but reopens at its defaults. Give a key stable across versions, and distinct from another modal's: two modals of one key share a size |
| `gestures?: boolean` | `false`: no grip, no Expand, no zoom, no shortcut (a secret shown once). Default `true` |

```ts
<Modal title="Note" size="l" frameKey="notes-reader" onClose={onClose}>
  {markdown}
</Modal>
<Modal title="Token created" dismissable={false} gestures={false} onClose={onClose}>
  <code>{token}</code>
</Modal>
```

## WebSockets

An extension's interface opens its WebSockets to the daemon with `openProbedSocket` of
`@pdo/extension-ui` (since 0.10, ADR-0083), never with `new WebSocket` and its own reconnection
loop. A browser admits one connecting WebSocket per host, every tab and port together, and delays
the attempts towards an endpoint that failed: a socket retried blindly towards a stopped daemon
holds the sockets of every other tab of the host.

```ts
import { openProbedSocket } from "@pdo/extension-ui";

const socket = openProbedSocket("/ext/a/stream");
const stopState = socket.onState((state) => setIndicator(state)); // connexion | ouvert | hors_ligne
const stopMessages = socket.onMessage((data) => apply(data)); // string, or ArrayBuffer
socket.send(JSON.stringify({ hello: true })); // false while not open
socket.close(); // 1000
```

- **The probe**: before every opening, `GET /actors/me` (2 s timeout). While the daemon does not
  answer (or answers `5xx`), the probe repeats, never the socket: about 1 s, then twice as long
  each time up to about 30 s, a random half taken off. An opening resets the wait.
- **A hidden tab** (`document.visibilityState`) does not probe; it probes at once when it shows
  again. An open socket stays open whatever the visibility.
- **A refused session** (`401`) goes to the sign-in page the refusal names, as every request does
  ([Signing in](#signing-in)); no socket is opened.
- **The state**: `connexion` until the first opening or the first failure, `ouvert` while open
  (each opening fires it again: the state to read again after a cut), `hors_ligne` while down.
- **Messages**: text as a `string`, binary as an `ArrayBuffer` (`binaryType = "arraybuffer"`).
- **`reconnect: false`**: probed before its one opening, never reopened once it ended.
- **`reconnect: "after-drop"`**: reopened (through the probe) only when it was open and dropped
  without the daemon's Close (`1006`, or `1001`): the daemon stopped or restarted. A Close from
  the daemon, or an upgrade refused, ends it for good. The core's terminals open their PTY so.
- **`silenceMs`** (since 0.11, ADR-0083 §5): the delay of silence. An open socket that received
  nothing (a message, or the server's beat) for that long is closed and counts as a drop: it goes
  through the probe again, `"after-drop"` included, unless `reconnect` is `false`. A browser that
  goes offline drops it at once, and a browser back online probes at once. A half-open connection
  (sleep, network change, a proxy that cut it) fires no `close`: without the delay, the interface
  stays frozen. Beat the socket on the server side more often than the delay: the core's `/ws`
  beats every 5 s (delay 15 s), a terminal every 10 s (delay 30 s). Without the option, nothing
  changes.
- **The server side** answers the client's Close frame before ending the connection: a closing
  without it is a `1006`, which the browser counts as a failure. An extension serving a WebSocket
  route keeps reading after the Close it received until the answer is flushed.

The core's own event stream and terminals open through the same function. The test extension `test`
opens `/ws` through it on its page and shows the state.

## Signing in

An extension may refuse a request no extension identified (`Extension::admit`, 0.8): `401`
`{"error": "unauthenticated", "message", "reason"}`, plus `"redirect": "<its sign-in page>"`
when it redirects. The interface's files always load; before rendering anything it asks
`GET /actors/me`, and any call refused with a `redirect` sends the browser there, once, with
`next=<path, query and hash>` appended so the sign-in page brings the person back to the deep
link they opened. `/ws` and a terminal's PTY are refused at their upgrade; their sockets are
opened through the probe (`GET /actors/me`, [WebSockets](#websockets)), which follows the
redirection the same way.

The sign-in page is the extension's: a route under `/ext/<id>/` it admits itself (by its path),
served as a full HTML page outside the SPA.

## Version 0.1

An extension written for 0.1 keeps working: the daemon accepts an extension requiring any API
version from `OLDEST_COMPATIBLE_API_VERSION` (0.1.0) to its own, and maps each `UiSlot` onto its
location (`UiSlot::contribution`). The components receive the props they received in 0.1
(`entity`, `filter`, `setFilter`, `resource`) plus `context`. A 0.1 list filter of the Triggers,
the pipelines or the Projets, and a detail tab of a node, a Trigger, a skill or a Projet, map onto
the locations #31 added (0.1 declared them, never rendered them); another resource maps onto
nothing.

## Adding a location

A location of the core is added to the core; an extension adds its own as a hosted location
(above):

1. A variant of `UiLocation` (its id in `serde(rename)`), its line in `UiLocation::ALL`,
   `UiLocation::id` and `UiLocation::accepts`, then `make types`.
2. Its section on this page (a test fails while a location of `UiLocation::ALL` has none).
3. Its rendering in the front: a component that builds the location's context with
   `useLocationContext("<id>", extra)` and renders `useContributions("<id>", context)`.
4. A contribution of the internal test extension (`crates/pdo/tests/test_extension/`), and a
   minor bump of `pdo-extension-api`.
