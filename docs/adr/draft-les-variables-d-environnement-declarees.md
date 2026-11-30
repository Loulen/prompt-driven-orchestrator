# Les variables d'environnement déclarées : quatre couches, fusion par nom, jetons

> Statut : accepted (grilling CORE-375). Vocabulaire : CONTEXT.md, terme *Variable d'environnement déclarée*. Même forme de précédence qu'ADR-0015 ; s'appuie sur ADR-0098 (aucune variable d'une session ne passe par une ligne de commande).

Toute redirection de cache de build est une variable d'environnement (`CARGO_TARGET_DIR`, `SCCACHE_BASEDIR`, `GOCACHE`…), et aucune ne pouvait être déclarée pour un Run. Mesure qui a fixé les jetons : sccache n'a eu **aucun** hit d'un worktree à l'autre (323 miss) tant que `CARGO_TARGET_DIR` différait, et 323 hits (75 s → 48 s) au même emplacement ; il faut donc des valeurs **par nœud** (`{worktree}`), pas seulement fixes par Projet.

Nous décidons de quatre couches, Configuration d'instance < Projet < Run < Node, fusionnées **par nom**, avec les jetons `{run_id}`, `{node_id}`, `{iter}`, `{run_dir}`, `{worktree}` et `{repo}`. Les noms réservés par le core sont refusés à l'écriture : une redéfinition silencieuse de `PDO_RUN_ID` casserait la complétion. Une valeur peut être marquée secrète et ne se relit plus. Une modification suit la Visibilité au spawn.

## Options écartées

- **Instance et Projet seulement** : ne permet ni l'essai sur un Run, ni la valeur propre à un nœud.
- **Remplacement du bloc par couche** : une couche basse perdrait toutes ses variables dès qu'une couche haute en pose une.
