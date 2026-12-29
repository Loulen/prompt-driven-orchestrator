---
level: minor
---

- An agent asks for a secret by its name instead of having it pasted in the conversation:
  `pdo secret request <NAME>`. The Run awaits you, the node's banner names the secret, and its
  Conversation opens a card with a masked field: "Give it to the Run", or "Refuse". Whoever can
  answer the node can answer the card; the others see the request without the field. The agent
  resumes knowing only that the secret is available, or that it goes on without it.
  Under the Terminal, the card is laid out low and leaves the agent's input box in sight.
  `pdo secret set` answers the same request, and it survives a Run set aside.
- `pdo secret refuse <NAME> --node <id>` refuses a request from a terminal, and
  `pdo secret exec` says what became of a request when the secret is missing.
- API: `POST /runs/{run_id}/nodes/{node_id}/secret-requests`,
  `POST /runs/{run_id}/nodes/{node_id}/secret-requests/{name}/refuse`, the wait cause
  `secret_requested` with its `secret`, and `requests` in the Run's `secrets`.
