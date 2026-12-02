# La fin de tour d'un nœud interactif déclare l'attente

**Status** : proposed — amende ADR-0069 (« l'attente est déclarée par l'agent, jamais inférée »).

Sur un nœud `interactive: true` dont le harnais signale la fin de tour (`claude`, son hook `Stop`),
cette fin de tour **déclare l'attente** (cause `turn_ended`), sans jamais remplacer une attente déjà
déclarée (`pdo wait-user`, question native d'ADR-0110). Le **mode Conversation** (CORE-354) ouvre le
nœud à des Acteurs qui ne lisent pas un terminal : pour eux, un agent qui pose sa question en prose
et oublie `pdo wait-user` laisse le Run « Running » sans que personne sache que c'est son tour. Ce
n'est pas l'inférence qu'ADR-0069 écartait — un silence, une heuristique d'inactivité : c'est un
signal explicite du harnais, et sur un nœud interactif une fin de tour ne peut que rendre la main à
l'humain (la complétion y est gardée, ADR-0068).

## Considered Options

- **Garder ADR-0069 tel quel** (seul l'agent déclare) : rejeté, un oubli de l'agent rend le nœud
  muet, ce que la vue Conversation ne peut pas compenser.
- **Déclarer à chaque fin de tour, nœud non interactif compris** : rejeté, un nœud autonome finit
  ses tours sans attendre personne ; il fausserait les Alertes d'attente (ADR-0100).

## Consequences

- Un harnais sans signal de fin de tour garde le seul chemin `pdo wait-user` (instrumentation
  inégale, jamais silencieuse — ADR-0045).
- La fin de tour qui suit une complétion refusée (garde non libérée) déclare elle aussi l'attente :
  c'est voulu, l'agent attend le mot de l'utilisateur.
