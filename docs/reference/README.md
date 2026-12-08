# Reference

| Page | Content |
| --- | --- |
| [cli.md](cli.md) | Install, update, runtime requirements, service, and every `pdo` command |
| [extension-api.md](extension-api.md) | What an extension gets from `pdo-extension-api`: the hooks, the Manifest and its Ressources, the Operation and its Projets, the Host, the catalogue of the Ressources (`GET /resources`) |
| [extension-ui.md](extension-ui.md) | What an extension adds to the interface: the catalogue of UI locations, contributions, commands, `when` clauses, deep links |
| [extension-development.md](extension-development.md) | Writing an installed extension end to end: the model, the kit, a first extension from an empty folder, trying it, the manifest and Pouvoirs déclarés, declared hooks, the Version de contrat and how long a major lives, the protocol without the kit, building per platform, publishing in a Source, what an installed extension cannot do |
| [extension-release.md](extension-release.md) | How an installed extension is published: the assets of a Release (manifest, executable per platform, UI bundle), the manifest's fields, several extensions in one repository |
| [harnesses.md](harnesses.md) | The generated harness support table and the harness prerequisites |
| [reverse-proxy.md](reverse-proxy.md) | Exposing the daemon: WebSocket origins, TLS, attachments through a proxy |
| [i18n.md](i18n.md) | Interface texts: where a text goes, naming its key, plurals, interpolation, a missing key, the parity test |
| [terminal.md](terminal.md) | Copy and paste in the terminal pane |
| [runbook.md](runbook.md) | Operating the daemon: its logs, the `RUST_LOG` targets of each context, and the old targets they replace |

What each feature does, with its design decisions: [features.md](../features.md).
Developing PDO itself: [CONTRIBUTING.md](../../CONTRIBUTING.md).
