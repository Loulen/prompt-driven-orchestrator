# Interface template fixtures

An example **Modèle d'interface** (`grilling.html`) and its **Consigne du modèle**
(`grilling-template-prompt.md`), as a Pipeline author would attach them to an interactive node.
They are test material: no team receives them, no starter pipeline carries them.

- `grilling.html`: a grilling page on PDO's design system (`/shared/tokens.css`,
  `/shared/theme.js`). The agent fills its `<script id="grilling-data">` block and publishes it with
  `pdo page mount`; the page sends the person's answers to the node as Réponses, releases the
  node's completion on *Finish*, and reloads itself when the agent publishes a new version.
- `grilling-template-prompt.md`: what the agent is told to do with it.

Where a template is kept once attached to a node (the node's `interface_template` field, the file
in `<pipeline>.prompts/templates/<sha256>.html`): see
`crates/pdo-pipeline/src/domain/pipeline/interface_template.rs`.
