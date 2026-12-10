# ADR-0050 — Un échec de spawn est toujours un événement ; le spawn est idempotent

> Statut : accepted (grilling du 2026-08-24, spec résilience des runs). Vocabulaire : CONTEXT.md
> § « Cycle de vie d'un run — résilience ». **Étend ADR-0037** : « un abort n'est jamais un 2xx » ne
> valait que sur la réponse HTTP ; il vaut désormais sur la couche **scheduler/event**, où il n'y a
> pas de réponse à dire vrai. **Fondation d'ADR-0049** : un `Interrupted` visible suppose un spawn
> qui appende son propre échec.
> **Amendé (CORE-493)** : le perdant bénin ne vaut que pour la même Tentative ; un lancement arrête
> les sessions des Tentatives antérieures ; la reconnexion d'un Runner cru perdu réattache la courante ;
> une reprise après la perte de son Runner ouvre une nouvelle Tentative.

## Contexte

Sans cette ADR, un échec de spawn côté scheduler ne fait qu'un `error!` et laisse le run figé
`running`, seul `journalctl` connaissant la cause. Deux gaps ouverts (1.31.1) :

- **#498** — un échec de spawn sur le chemin scheduler (`git worktree add -b` sur une branche
  survivante) est **fondu dans le seau `skipped`** avec les temporisations bénignes. Aucun événement
  appendé → les **trois filets ratent** : la liveness ne voit pas de session morte, le stall detector
  ne voit pas de node `Running`, `run_stall_reason` voit un node « schedulable ».
- **#592** — `resume_run` et le balayage d'admission spawnent le **même `(node, iter)`** ; le perdant
  renvoie `duplicate session`, traité comme `node_failed`, qui **écrase le gagnant vivant** →
  `RunFailed` irrécupérable en boucle fermée. Récidive de l'invariant « une seule itération vivante »
  (#196/#201/#212) sur le chemin `resume`, non couvert par la garde.

## Ce qu'on décide

### 1. Un échec de spawn appende un événement, toujours

Tout échec ou abort de spawn sur le chemin scheduler appende un **événement terminal**
nommant le node et la cause. Le run se réconcilie visiblement (→ `Interrupted`/`AwaitingUser`,
ADR-0049), jamais figé. L'événement est le **seul canal** de vérité côté scheduler — il n'y a pas de
réponse HTTP à laquelle mentir.

### 2. Le spawn est idempotent

- **Reap avant recréation** : un worktree ou une branche survivant est ramassé avant de recréer, ce
  qui clôt la collision de #498.
- **Garde « une seule itération vivante » partagée** entre le handler de `resume` et le balayage
  d'admission — l'invariant #212 cesse d'avoir un chemin qui le contourne.
- **`duplicate session` est un perdant bénin quand la session vivante est celle de la même
  Tentative** : un `no-op`, jamais un `node_failed`.
- **Une Tentative n'adopte jamais la session d'une autre.** La session porte sa Tentative, inscrite
  à sa création. Avant de créer la sienne, le lancement d'une Tentative arrête, sur le Runner, toute
  session vivante d'une Tentative antérieure du même nœud, quelle que soit son itération ; une
  session sans Tentative inscrite compte comme antérieure. La garde est au lancement, là où vit la
  session, et non dans chaque geste de relance : elle ne dépend pas de ce que le daemon croit du
  Runner (une perte présumée laisse la session tourner). Mesuré (CORE-493) : après une perte
  présumée, un Retry sur le même Runner a adopté la session de la Tentative précédente ; deux
  personnes y ont travaillé pendant que la nouvelle Tentative n'existait pas, et sa complétion
  était refusée. **Exception : les tours d'une région collection**, lancés côte à côte (un par
  item, plusieurs vivants à la fois, #453). Tant que sa région est ouverte, le lancement d'un
  membre de collection n'arrête que les Tentatives antérieures de sa propre itération : il ne
  touche ni n'est refusé par un autre tour. Une fois le barrage franchi, le membre redevient un
  nœud ordinaire (un Retry ouvre l'itération suivante et arrête l'orpheline du tour précédent). La Commande de nœud le dit au Runner (`iterations`, `in_sequence` ou
  `side_by_side`) ; absent (daemon antérieur), côte à côte, le sens sûr. Sur un Runner fourni,
  un `pdo complete` relayé complète la Tentative de **l'itération qu'il nomme** (`PDO_NODE_ITER`),
  jamais le tour lancé en dernier.
- **Un Runner fourni cru perdu qui se reconnecte** : la session vivante de la Tentative courante
  d'un nœud interrompu par cette perte est réattachée (même Tentative, rien n'est relancé :
  ADR-0049 tient) ; une session d'une Tentative antérieure est arrêtée. Mise en œuvre (CORE-502) :
  au signal `Host::runner_place_freed` du fournisseur (un Runner qui se relie apporte ses places),
  le daemon rejoint chaque Runner déclaré perdu ; à l'ouverture du lien, le Runner déclare ses
  sessions de nœud vivantes avec leur Tentative (révision 4 du contrat). Le daemon tranche sur le
  journal du Run : réattachée si c'est la Tentative courante d'une itération interrompue par la
  perte de ce Runner, sous le plafond de sessions ; arrêtée si elle est antérieure, sans marqueur
  alors que son nœud ne tient aucune session, si le nœud ou le Run est terminé, ou si le Run
  tourne ailleurs ; laissée sinon (nœud interrompu pour une autre cause, déjà rattaché, Run
  inconnu de ce daemon). Une relance du Run et ce verdict ne se croisent jamais : chacun lit le
  journal et y écrit sous le tour du Run. L'arrêt est conditionnel, sur le Runner : la session
  n'est arrêtée que si elle porte encore la Tentative déclarée, car une Tentative lancée depuis
  sous le même nom ne doit pas l'être. Si aucun nœud ne repart, le Run est de nouveau inscrit
  perdu. Un Runner qui ne déclare rien ne déclenche rien. Le signal existant a été préféré à une
  nouvelle méthode du Host : le fournisseur l'émet quand un Runner se relie (vérifié sur
  l'extension de test), et le contrat d'extension ne change pas de version.
- **Une reprise après la perte de son Runner est une nouvelle Tentative** (« Relaunch node »,
  ADR-0133, qu'une personne la demande ou qu'un fournisseur la demande après une perte prouvée).
  Le nœud reprend sa conversation, mais sous la tentative suivante de son itération, inscrite dans
  son `NodeStarted` et dans sa session ; la reprise passe par la même garde que le lancement : le
  Runner qui reprend arrête d'abord les sessions des Tentatives antérieures de l'itération, et
  une reprise qu'une Tentative plus récente dépasse est refusée. Reprise sur un autre Runner, la
  session laissée sur le Runner cru perdu y vit jusqu'à sa reconnexion, qui l'arrête ; d'ici là,
  sa complétion n'est jamais appliquée (une Tentative remplacée ne complète pas son nœud). Mesuré (fusion de CORE-492 et CORE-493) :
  la reprise gardait la Tentative perdue ; sur le Runner cru perdu, elle se heurtait à la session
  vivante de cette Tentative, et la reconnexion n'aurait pas su distinguer les deux. Une reprise
  en place (session morte, Runner joignable) et la Reprise d'une Mise de côté gardent leur
  Tentative.

### 3. La classification de sous-worktree tolère l'environnement de l'agent

PDO **n'impose pas** à l'agent son git (ADR-0001) ; il encaisse ce que l'agent fait. Un worktree à
**notre propre chemin** mais sur une branche nommée ≠ `pdo/sub-*` — l'agent a fait `git checkout -b
feature/…` en suivant un git-flow projet — est classé **`Reusable`** (c'est le travail du node), pas
`Occupied`. Le `Occupied` légitime reste « la branche est checkoutée dans un **autre** worktree
vivant ».

## Ordre de livraison

Cette ADR est la **fondation** : sans (2), toute reprise (ADR-0049) ou ré-ouverture (amendement
ADR-0032) rouvre la course de #592 ou re-heurte la branche de #498. À livrer en premier.

## Antériorité

#498, #592, #196/#201/#212, #279 (la classe « spawn abort silencieux »), ADR-0037, ADR-0009
(la primitive de spawn de référence porte les gardes), ADR-0038 (réservation avant session).

## Amendement (#30) : le perdant est écarté sous le verrou d'admission

La sonde du perdant bénin (§2) testait la session tmux du gagnant. Or le `NodeStarted` du gagnant
est durable bien avant sa session (sous-worktree, skills, prompt entre les deux). Un second
dispatch du même `(node, iter)` dans cette fenêtre ne voyait aucune session et passait : il
ajoutait un `NodeStarted` redondant, ou gagnait la course tmux si la première session venait
d'être tuée, ce qui faisait refuser le `restart_node` suivant. C'est ce qu'a montré le
`advance_run` du watcher de pipeline (l'écho débouncé de la création du Run), en course avec le
spawn d'une complétion sur une machine chargée.

Désormais, sous le verrou d'admission (tenu jusqu'à l'ajout de l'événement de réservation), un
dispatch qui trouve son itération déjà démarrée (`Running` ou `AwaitingUser`) est le perdant
bénin, écarté avant tout effet de bord. Seul `restart_node` remplace une itération démarrée
(`SpawnDeps::replacing_live_iteration`, après avoir tué sa session) ; une itération `waiting` reste
promue par sa relance.
