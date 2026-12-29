# L'Affectation attend une place ou refuse le Run

> Statut : accepted (seam du fournisseur de Runners, API 0.46). Vocabulaire : CONTEXT.md § « Runners », termes *Affectation*, *Run en attente*, *Refus d'Affectation*. Amende ADR-0114 (l'Affectation n'avait que deux issues : le Runner embarqué ou un Runner fourni).

Un fournisseur de Runners sait quand tous ses Runners sont pleins, et quand aucun ne pourra porter un Run (un harnais qu'aucun n'a, des identifiants qu'aucun ne porte). Avec deux issues seulement, il n'avait le choix qu'entre surcharger un Runner et renvoyer le Run sur le Runner embarqué, même quand celui-ci ne doit plus en prendre. Nous ajoutons deux issues à l'Affectation : **attendre** (`Assignment::Wait`) et **refuser avec une raison** (`Assignment::Refused`, un code stable, une raison et un remède), et un signal du fournisseur vers le core : **une place peut s'être libérée** (`Host::runner_place_freed`).

Un Run qui attend est **créé** (journal, branche dans le dépôt du daemon, worktree miroir) avec un nouvel état persistant, `waiting_for_runner`, inscrit au journal (`RunWaitingForRunner`) : rien n'y démarre, le garde des transitions refuse tout démarrage de nœud sur un Run qui n'est ni `running` ni `awaiting_user`. Au signal et au démarrage du daemon, le core redemande l'Affectation des Runs en attente **dans l'ordre de création**, un parcours à la fois, et s'arrête au premier qui attend encore : un Run plus récent ne double jamais un plus ancien. Celui qui obtient un Runner fourni voit sa branche poussée puis clonée là-bas, comme la relance après une perte, et démarre ; son `RunAssigned` le fait repasser `running`. Pas de délai maximal ; l'arrêter (`cancel_run`) le termine `halted` sans rien démarrer.

Un refus fait **échouer la création** avant tout effet : `409` avec la raison, jamais `500` ; `pdo run create` sort en code `5` ; le déclenchement d'un Trigger est inscrit `refused`. Aucun Run, aucune branche sur l'origin.

## Options écartées

- **Attendre côté fournisseur** (garder la demande ouverte jusqu'à une place) : `assign` est sur le chemin de la création, qui doit répondre vite ; et l'attente ne survivrait pas à un redémarrage du daemon.
- **Créer le Run refusé en échec** : un Run qui n'a jamais pu exister encombrerait la liste ; l'appelant (formulaire, CLI, Trigger) est le bon endroit pour lire la raison.
- **Un délai maximal d'attente** : écarté au grilling ; la file se vide au rythme des Runners, et l'arrêt reste un geste de la personne.
- **Statut `running` avec un indicateur d'attente** (comme la préparation de la Sandbox) : la détection de blocage, la reprise au démarrage et les gestes liraient un Run `running` sans nœud ; un état à part les tient tous à l'écart.

## Conséquences

- Un fournisseur ancien, qui ne répond jamais `Wait` ni `Refused`, se comporte comme avant ; seul un fournisseur qui fait un `match` exhaustif sur `Assignment` doit ajouter deux bras.
- Un Run en Sandbox reste sur le Runner embarqué quelle que soit la réponse, sauf un refus qui dit valoir aussi pour lui (`AssignmentRefusal::sandboxed_too`, contrat 1.8) : sa raison ne dépend pas du Runner, et choisir le Sandbox ne la contourne pas. La relance d'un nœud après la perte de son Runner ne peut pas attendre : `Wait` ou `Refused` la refusent avec la raison, le nœud reste interrompu.
- La liste des Runs et la vue d'un Run disent le rang dans la file (`queue_rank`), compté sur tous les Runs ; le sablier neutre est le même dessin que le nœud qui attend une place du Cap de sessions.
