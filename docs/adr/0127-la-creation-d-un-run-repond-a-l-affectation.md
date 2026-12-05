# La création d'un Run répond à l'Affectation

> Statut : draft (Run en préparation). Vocabulaire : CONTEXT.md § « Runners », termes *Run en préparation*, *Run en attente*, *Affectation*. Prolonge ADR-0121 (l'Affectation attend ou refuse) et ADR-0122 (un clone refusé refuse le Run, par son nom).

Créer un Run qu'une Affectation met sur un Runner fourni attendait que ce Runner l'ait cloné : la branche poussée, le dépôt et ses secondaires clonés là-bas, puis provisionnés. 14 s pour un dépôt, 37 s pour cinq, contre une demi-seconde sur le Runner embarqué. Pendant ce temps New Run, `pdo run create` et le déclenchement d'un Trigger restaient bloqués, et un clone qui échouait finissait en refus de création (`409`) ou en `502`, sans Run à regarder.

Nous décidons :

- **La création répond dès l'Affectation.** Le Run est fait sur le daemon seul (journal, branche, worktree miroir, Résumé), comme un Run en attente ; la réponse part (`201`, avec `preparation` : le Runner et la phase). Le Runner reçoit ensuite son espace de travail, sur une tâche détachée : branche poussée, clone et dépôts secondaires (`cloning`), provisionnement (`provisioning`).
- **Un nouvel état générique : Run en préparation** (`preparing`), au même rang que le Run en attente. Il dit le lieu (le Runner, tel que son fournisseur le nomme) et la phase, sans nommer d'extension. Il est vivant (il bloque un déclenchement qui chevauche, compte pour la mise à jour), et rien n'y démarre : ni nœud, ni Pipeline Manager, ni édition de ses dépôts. Le journal porte `RunPreparing` (un par phase) ; le `RunAssigned` qui suit, une fois le clone fini, le fait passer `running` et ses premiers nœuds démarrent.
- **Un clone qui échoue fait échouer le Run**, aussitôt (événement `RunFailed` avec la cause), sans attendre le délai d'une Affectation non confirmée. Un clone dont l'hôte refuse les identifiants est nommé avec la phrase d'ADR-0122 (hôte, identifiants, remède), désormais aussi pour un Run qui sort de la file d'attente ou change de Runner. Le fournisseur est prié d'oublier l'Affectation, la branche poussée est supprimée.
- **Les chemins synchrones ne changent pas** : le Refus d'Affectation (`409`, code `5`, Trigger `refused`) reste celui d'ADR-0121 et d'ADR-0122.
- **`pdo run create` rend la main à l'Affectation** ; `--wait-prepared` attend la fin de la préparation (code `0`, `1` pour un clone qui échoue, `5` pour un clone refusé). Un Trigger inscrit `started` dès l'Affectation.
- **Un redémarrage du daemon reprend chaque Run en préparation** sur son Runner (même Affectation, mêmes identifiants), ou le fait échouer en disant pourquoi quand plus aucune extension ne fournit de Runners. Aucun Run ne reste `preparing`.
- **Arrêter un Run en préparation** le termine `halted` sans rien démarrer ; le Runner libère sa place à la fin du clone en cours. Comme un Run en attente arrêté, il ne se reprend pas sur place (`never_had_a_runner`) : on le relance en entier.

## Inventaire des consommateurs de l'état d'un Run

Chaque consommateur qui énumère les états traite `preparing` ; un test de non-régression par consommateur.

| Consommateur | Traitement de `preparing` | Test |
| --- | --- | --- |
| Projection (`RunPreparing`, `RunAssigned`, fin) | `preparing` + lieu et phase ; `running` au `RunAssigned` ; effacé à la fin | `a_run_in_preparation_starts_once_its_runner_holds_its_workspace` |
| `RunStatus::is_live` / `is_terminal` | vivant | idem |
| Résumé de Run, liste `GET /runs` et ses filtres | `status`, `preparation` ; `never_had_a_runner` après un arrêt | `a_summary_carries_a_run_in_preparation_and_one_stopped_meanwhile`, test d'intégration |
| Détail `GET /runs/{id}`, réponse `POST /runs` | `status`, `preparation` | `a_run_whose_clone_lasts_ten_seconds_is_answered_at_once_then_starts_once_cloned` |
| CLI `pdo run create` | ligne « preparing on … », `--wait-prepared` | `a_created_run_in_preparation_names_its_runner_and_its_phase`, `the_wait_for_a_preparation_ends_with_the_run_started_or_failed` |
| CLI `pdo run status` | « preparing on <Runner> · <phase> », raison d'un échec | `a_run_in_preparation_names_its_runner_and_its_phase`, `a_failed_run_says_why` |
| CLI `pdo reap` et sa politique | mot `preparing`, jamais candidat | `reap_policy` (match exhaustif) |
| Édition des dépôts (`PATCH /runs/{id}/repos`) | refusée `409` `run_preparing` | `statuses_match_the_table` |
| Purge des caches | refusée | `only_a_running_preparing_or_archived_run_refuses_the_purge` |
| Pipeline Manager | refusé `409` | test d'intégration (clone de 10 s) |
| Arrêt, reprise, réouverture | arrêt `halted` ; reprise et réouverture refusées (aussi après un clone échoué) | `stopping_a_run_in_preparation_ends_it_without_starting_anything` |
| Runner déclaré perdu | Run en préparation laissé à sa préparation | `a_lost_runner_leaves_a_run_in_preparation_to_its_preparation` |
| Redémarrage du daemon | reprise, ou échec nommé sans fournisseur | `a_restart_during_the_preparation_resumes_it`, `a_restart_without_a_provider_fails_a_run_in_preparation_with_why` |
| Triggers (chevauchement, `started`) | vivant, `started` dès l'Affectation | `a_fire_of_a_trigger_is_started_at_the_affectation` |
| Ordonnanceur, garde de transition, balayages | n'avancent qu'un Run `running` : inertes | `a_run_before_its_first_node_never_completes` |
| Stats, historique des Runs pour les extensions | lisent le mot du statut, sans énumérer | aucun changement |
| Interface | mot « Preparing », pastille neutre, Run vivant ; ligne « Preparing on <Runner> · <phase>… » de la liste, Bandeau de préparation et sa ligne de canvas, aucune durée tant qu'il prépare (« Created »), bandeau d'Échec de préparation (CORE-442) | `runStatus.test.ts`, `PreparationBanner.test.tsx`, `RunRow.test.tsx`, `runDuration.test.ts`, `RunFailureBanner.test.tsx` |

## Options écartées

- **Garder `running` avec un drapeau**, comme la préparation d'une Sandbox : l'ordonnanceur, le Pipeline Manager et les gestes liraient un Run `running` sans espace de travail sur son Runner ; chaque consommateur aurait dû apprendre le drapeau sans que le compilateur le signale.
- **Attendre la fin de la préparation par défaut dans `pdo run create`** : un agent qui lance des Runs enfants veut la main tout de suite ; celui qui veut attendre le demande.
- **Faire échouer à coup sûr un Run en préparation au redémarrage** : son Affectation tient toujours, sa branche est poussée ; le reprendre coûte un clone, l'échec coûte un Run.

## Conséquences

- Une erreur de clone ne répond plus `502` ni `409` à la création : elle se lit sur le Run, en échec. Les appelants qui attendaient ces codes lisent le statut du Run (ou `--wait-prepared`).
- **Dans l'interface** (CORE-442) : New Run se ferme dès la réponse, donc dès l'Affectation ; la liste et la page du Run montrent la préparation (lieu, phase, Stop) et la remplacent par le premier nœud sans recharger.
- **Un Échec de préparation garde sa cause et son remède séparés.** Le `RunFailed` d'une préparation porte, à côté de sa phrase (`reason`, inchangée), `cause`, `remedy` et `code` pour un clone dont l'hôte refuse les identifiants ; la projection garde le Runner, la phase et ces champs (`preparation_failure`). Le bandeau d'échec les montre sans découper la phrase, et propose « Start again » (New Run prérempli). Écarté : découper `failure_reason` dans le navigateur (la phrase est une prose, son découpage casserait au premier changement de formulation).
- **Le remède qui mène ailleurs vient des Extensions.** Le core ne sait pas où une personne range ses identifiants : un nouvel Emplacement d'Action, `run/failure` (API 0.49), reçoit l'échec (`failure.code`, `failure.cause`…) et une Extension y ajoute le bouton qui mène à son remède (la page où ranger un identifiant, par exemple) sous une clause `when` sur le code. Écarté : un lien du core vers une page d'Extension nommée (le core ne nomme aucune Extension).
- **Aucun toast d'échec** : la ligne Failed de la liste suffit, comme pour tout échec de Run.
