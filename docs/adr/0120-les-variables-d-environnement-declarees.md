# Les variables d'environnement déclarées : quatre couches, fusion par nom, jetons

> Statut : accepted (grilling CORE-375). Vocabulaire : CONTEXT.md, terme *Variable d'environnement déclarée*. Même forme de précédence qu'ADR-0015 ; s'appuie sur ADR-0098 (aucune variable d'une session ne passe par une ligne de commande).

Toute redirection de cache de build est une variable d'environnement (`CARGO_TARGET_DIR`, `SCCACHE_BASEDIR`, `GOCACHE`…), et aucune ne pouvait être déclarée pour un Run. Mesure qui a fixé les jetons : sccache n'a eu **aucun** hit d'un worktree à l'autre (323 miss) tant que `CARGO_TARGET_DIR` différait, et 323 hits (75 s → 48 s) au même emplacement ; il faut donc des valeurs **par nœud** (`{worktree}`), pas seulement fixes par Projet.

Nous décidons de quatre couches, Configuration d'instance < Projet < Run < Node, fusionnées **par nom**, avec les jetons `{run_id}`, `{node_id}`, `{iter}`, `{run_dir}`, `{worktree}` et `{repo}`. Les noms réservés par le core sont refusés à l'écriture : une redéfinition silencieuse de `PDO_RUN_ID` casserait la complétion. Une valeur peut être marquée secrète et ne se relit plus. Une modification suit la Visibilité au spawn.

## Mise en œuvre (CORE-382)

- Les couches instance, Projet et Run sont rangées par le contexte workspace (une table, une ligne par couche), secrets compris : le journal d'événements, lu par tout Lecteur du Run, n'en reçoit que les noms. `RunStarted` garde la couche Run masquée ; chaque `NodeStarted` fige ce que la session a reçu (`declared_env` : nom, valeur résolue, couche), chaque secret sans sa valeur.
- La couche Node est la clé `env` d'un nœud du `pipeline.yaml` (texte clair, jamais secrète) ; un nom réservé y rend le pipeline illisible, comme tout refus de parse.
- Les quatre couches sont relues au lancement de chaque session (Node, Retry, reprise), ce qui donne la Visibilité au spawn sans état figé à la création du Run.
- Une variable déclarée l'emporte sur celle d'une extension (`node_env`, `session_env`) de même nom : c'est le choix le plus précis de l'opérateur. Un nom que pose le profil de sandbox du Run reste celui du sandbox.
- Un secret renvoyé sans valeur à l'écriture garde la valeur rangée : l'interface réenregistre une couche sans jamais relire ses secrets.

## Options écartées

- **Instance et Projet seulement** : ne permet ni l'essai sur un Run, ni la valeur propre à un nœud.
- **Remplacement du bloc par couche** : une couche basse perdrait toutes ses variables dès qu'une couche haute en pose une.
