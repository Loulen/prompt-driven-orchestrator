# L'exécution d'un Run passe par un contrat runner ; l'exécution actuelle en est le Runner embarqué

> Statut : draft (CORE-387, story CORE-386). Vocabulaire : CONTEXT.md § « Contrat runner »,
> termes *Contrat runner*, *Runner embarqué*, *Tentative*, *Commande de nœud*, *Fin de nœud*.
> S'appuie sur ADR-0009 (primitives en trois couches), ADR-0023 (avance détachée), ADR-0036
> (merge-back en faveur du nœud), ADR-0038 (réserver avant de lancer), ADR-0049 (`Interrupted`),
> ADR-0050 (spawn idempotent), ADR-0079 (monolithe modulaire, hexagonal), ADR-0092 (sessions hors
> Run).

## Contexte

La décision d'un Run (l'ordonnanceur, l'event log, le routage, les cas d'usage HTTP et CLI) et
son exécution (les sessions tmux, les worktrees et merges git, le conteneur Docker) vivaient
dans le même contexte, `pdo-run`, qui appelait les mécaniques directement : une soixantaine de
sites de `launch::spawn`, `reap::snapshot_and_kill`, `pdo_workspace::adapters::git::*`,
`local_runtime` et de `Command::new("git")` bruts.

Héberger l'exécution ailleurs que dans le daemon, ou laisser une extension fournir la sienne,
demande d'abord que la décision ne touche plus aux mécaniques. C'est ce que pose ce ticket ; le
transport hors du daemon est la tranche suivante (CORE-388).

## Décisions

**1. Un contrat versionné, dans son propre contexte.** Le crate `pdo-runner` porte le contrat
runner. `domain/contract/` : la Commande de nœud, les événements, la Fin de nœud, l'ouverture
(`Hello`, `Welcome`) et `PROTOCOL_VERSION`. Chaque message est serde ; un champ ajouté est
facultatif et un champ inconnu est ignoré, un changement cassant incrémente la version et
l'ouverture refuse un pair qui ne la parle pas, en nommant les deux listes. `pdo-run` dépend de
`pdo-runner`, jamais l'inverse : la frontière est un fait de dépendances.

**2. La décision ne parle aux mécaniques qu'à travers le port `Runner`.** Le port se découpe par
préoccupation : `Sessions` (sondes de vivacité, messages à l'agent, reap), `Workspaces` (worktree
du Run, sous-worktrees, instantanés secondaires, provisionnement, livraison, suppression),
`Sandboxes` (conteneur, home de staging, emplacement des transcripts), `Reads` (refs, diffs,
fichiers suivis), et le cœur (ouverture, acquittement, lancement, reprise, inventaire). `Runs`
tient un `RunnerLink` au lieu de tmux et des réglages d'exécution. Ce qui décide reste côté
décision : la résolution du harnais, du modèle et des skills, le rendu du prompt, l'admission, la
garde de transition, la validation des outputs, les verdicts purs du balayage de vivacité, la
boot recovery. Ce qui touche un processus, un worktree ou un conteneur est au Runner.

**3. Le Runner embarqué est l'exécution par défaut.** `adapters/embedded/` implémente tout le port
sur les contextes session, workspace, sandbox et harnais, dans le daemon, par un transport en
mémoire : une commande est un appel direct, un événement que le Runner envoie sans qu'on le lui
demande passe par un canal que la décision lit (`application/runner_events.rs`). La racine de
composition le construit et ouvre le lien avant toute requête. Les sessions hors Run (Session
hébergée, Assistant de bibliothèque, Agent de support, ADR-0092) ne passent pas par le contrat,
ni le relais du terminal (pont PTY et terminal partagé du contexte session), que `pdo-run` n'a
jamais tenu.

**4. La Tentative.** `(Run, nœud, itération, tentative)` désigne un lancement. Chaque
`NodeStarted` inscrit `attempt` dans sa charge : un de plus que la plus haute tentative de
l'itération dans le journal. Un redémarrage en ouvre donc une nouvelle ; une reprise (reattach)
ré-écrit la charge qu'elle reprend et garde la sienne. Un journal antérieur se lit en tentative 1.
Le champ est additif : aucune route ni aucun DTO ne change.

**5. Classes de livraison.** Fiables (renvoyés jusqu'à acquittement, appliqués une fois par
Tentative) : `NodeLaunched`, `LaunchFailed`, `TurnEnded`, `SessionEnded`, `CompletionRequested`,
`NodeEnded`, `Inventory`. Au mieux : `TerminalOutput`, `TokenUsage`, `SessionState`, `Heartbeat`.
Le Runner numérote chaque événement et garde les fiables dans une boîte d'envoi jusqu'à leur
acquittement ; il les renvoie à chaque ouverture du lien. Côté décision, le registre du lien
statue : frais, doublon, ou périmé (la fin d'une tentative qu'une plus récente a remplacée).
Le registre est le chemin rapide en mémoire ; la déduplication durable est le journal, consulté
pour une Tentative que le registre ne connaît pas (après un redémarrage).

**6. La livraison répond par la Fin de nœud, réglée quand le nœud l'est.** La complétion demande
au Runner de livrer (sous son verrou de merge) ; il répond par `NodeEnded` (issue `completed`,
livraison, commit). La décision statue sur la réponse sans l'inscrire, ajoute `NodeDelivered`,
`MergeResolvedInNodeFavour` ou `MergeConflictDetected`, puis l'événement terminal ; ce n'est
qu'une fois celui-ci durable qu'elle inscrit la Fin de nœud et l'acquitte. Une complétion qui
s'arrête après la livraison (un conflit, un ajout refusé) l'acquitte sans l'inscrire : la livraison
d'une complétion suivante de la même Tentative s'applique de nouveau. L'ordre « livré, puis
terminé » ne change pas.

**7. Jamais deux lancements d'une Tentative, des deux côtés.** Côté décision, la garde d'ADR-0050
§2 et le numéro de tentative. Côté Runner, un registre des lancements par `AttemptKey` : un second
`launch_node` de la même clé répond `AlreadyLaunched` sans rien lancer, comme le perdant d'un
`duplicate session` sur une session vivante, et la décision le traite en doublon bénin
(`SpawnOutcome::Refused`). Un lancement qui échoue rend sa clé ; le reap d'une itération rend
toutes les siennes, et l'archive ou l'oubli d'un Run vide les deux registres du lien. Le registre
garde le rejeu d'une même commande. Deux dispatches concurrents d'une itération, eux, numérotent
deux tentatives (le perdant relit le `NodeStarted` du gagnant) : c'est toujours le `duplicate
session` de tmux sur la session vivante qui écarte le perdant, comme avant, et le journal garde
les deux `NodeStarted`, comme avant.

**8. La boot recovery lit l'inventaire du Runner.** À la reprise du daemon, la décision demande
au Runner lesquelles de ses Tentatives vivantes tiennent encore une session ; une orpheline passe
`Interrupted` avec sa raison, comme avant. Le Runner embarqué partage le processus du daemon : il
n'émet pas de battement, sa vivacité est celle du daemon.

**9. Une règle `tidy` tient la frontière.** `crates/tidy/tests/runner_boundary.rs` refuse, dans le
code de production de `crates/pdo-run/src`, les modules entiers `pdo_session::application` (le
registre des sessions à part), `pdo_workspace::adapters` et `pdo_sandbox::adapters` (sa lecture
d'environnement, son store de profils et ses routes à part), `Tmux`, tout `Command` (la décision
ne lance aucun processus), et un crate des mécaniques renommé ou groupé à sa racine. Le code de
test en est exempt. Elle ne voit pas un appel git qu'un autre crate cacherait derrière sa propre
couche `application` : la revue l'écarte (la validation du dépôt cible d'un Run passe donc par
`Reads::validate_target_repo`, et non par la règle du contexte workspace que les Triggers
appellent).

**10. Ce que la tranche 1 laisse en sondes.** Le Runner embarqué répond aux sondes de la décision
(vivacité, captures, transcripts, refs) au lieu de pousser `TurnEnded`, `SessionEnded`,
`SessionState`, `TerminalOutput` ou `TokenUsage` ; il n'envoie de lui-même que ses renvois. Le
canal d'événements est câblé (`runner_events.rs` statue et acquitte) mais ne reçoit, en
production, que ce qu'un acquittement manqué fait renvoyer. La complétion est un seul
`deliver_node`, pas le couple « collecter les outputs, puis livrer » : la validation des outputs
lit le disque partagé. La Fin de nœud ne porte encore ni ses outputs ni ses références de
transcript (le coût et les transcripts se lisent sur le disque partagé, par le harnais) ; seule la
complétion livre, d'où l'issue `completed`. Le relais du terminal reste le pont PTY du contexte
session, hors contrat.

## Alternatives écartées

- **Garder un port par mécanique** (`Tmux`, une façade git, `DockerCli`) appelé par `pdo-run` :
  les mécaniques restent appelées par la décision, et un Runner hors du daemon devrait les
  exposer une à une sur le réseau, au grain d'une commande tmux.
- **Un trait par cas d'usage** (`SpawnNode`, `CompleteNode`…) : il colle la frontière aux cas
  d'usage d'aujourd'hui ; chaque nouveau geste ouvrirait une méthode du contrat.
- **Tout passer par messages sérialisés dès maintenant**, commandes comprises : le transport en
  mémoire n'en tire rien, et le coût porte sur chaque sonde de vivacité. Les types des commandes
  sont serde ; les mettre sur un fil est la tranche suivante.

## Conséquences

- `pdo-run` ne dépend plus des adaptateurs git, du provisionneur ni des mécaniques Docker ;
  l'architecture compte quatorze contextes.
- Points ouverts pour CORE-388 : le transfert des outputs et des artefacts quand le Runner ne
  partage pas le disque ; le coût calculé depuis `TokenUsage` plutôt que depuis les fichiers de
  transcript ; la ré-exportation des messages du contrat par l'API d'extension ; le mode d'espace
  de travail cloné ; les formes d'événements de la vivacité (`TurnEnded`, `SessionEnded`,
  `SessionState`) qu'un Runner distant enverra là où le Runner embarqué répond aux sondes.
