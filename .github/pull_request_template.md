## What

<!-- One or two sentences a user understands: what changes, for whom. -->

## Before / after

<!-- System sequence diagrams: the user and PDO as one box. Always.
     No visible effect: write « unchanged » under After. -->

<table><tr><th>Before</th><th>After</th></tr><tr><td>

```mermaid
sequenceDiagram
  actor U as User
  participant P as PDO
  U->>P: …
  P-->>U: …
```

</td><td>

```mermaid
sequenceDiagram
  actor U as User
  participant P as PDO
  U->>P: …
  P-->>U: …
```

</td></tr></table>

## To see

<!-- Interaction: an MP4 of it. Static change: a screenshot. No UI change: delete this section. -->

## Checked

| Check | Result |
| --- | --- |
| `make test SCOPE=INTEGRATION` | |
| Feature Path | |
| Tests added | |

<details><summary>Details</summary>

<!-- The Feature Path steps, or the output worth reading. -->

</details>

## Risks

<!-- Breaking changes, migrations, extension API. Delete if none. -->

<!-- Story PRs (integration/* -> main) only:
## Release
Workspace x.y.z -> **x.y.z** (level, why) · extension API · ADRs numbered
-->
