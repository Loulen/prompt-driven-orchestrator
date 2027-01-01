# Un Runner fait le ménage de ce que le daemon ne lui confie plus

> Statut : accepted. Vocabulaire : CONTEXT.md, terme *Ménage de fin de Run* ; § « Cycle de vie process ». Complète ADR-0133 (Mise de côté) et ADR-0038 (balayage d'orphelins).

Un Runner fourni ne garde rien d'un Run fini en principe, mais en pratique il en garde beaucoup : les sessions d'un Pipeline Manager jusqu'à l'archivage, les serveurs tmux et les démons qu'un agent a lancés pour ses tests (détachés de sa session), et des workspaces de plusieurs gigaoctets. Mesuré sur un Runner fourni de longue durée : des sessions d'agent de Runs finis depuis un jour et demi (environ 1 Go chacune), 25 processus dans le workspace d'un seul Run terminé, un disque à 95 %. L'archivage envoie bien l'arrêt des sessions et l'oubli du Run, mais sans accusé de réception : un lien coupé à ce moment les perd, et un processus de Runner redémarré ne sait plus quels workspaces lui appartenaient. Rien n'arrête un processus détaché.

Nous décidons :

- **Le Runner fait le ménage par réconciliation**, pas sur un message unique : à chaque ouverture du lien, à chaque fin ou archivage d'un Run, et dès qu'un Run mis de côté a repris ailleurs, le daemon lui donne les Runs qu'il lui confie encore et leur état (vivant, terminal). Le Runner arrête tout ce qui concerne un autre Run, y compris ce qu'un processus précédent du Runner a laissé.
- **Ce qui s'arrête** : d'un Run terminal, ses sessions de nœuds et tout processus dont le répertoire de travail est dans le workspace du Run, sauf le Pipeline Manager (joignable jusqu'à l'archivage, comme avant) et ce qu'il a lancé ; d'un Run archivé ou que le daemon ne confie plus, tout, puis le workspace est supprimé. Un Run terminal garde son workspace : `reopen_run` le réutilise.
- **Comment** : TERM, puis KILL après 10 s.
- **Un Run qui revient passe avant le ménage** : mis de côté, repris ailleurs, puis de retour en quelques secondes, il peut revenir pendant que la liste qui le disait parti s'applique encore. La décision se reprend donc Run par Run, au moment de le ranger : un lancement arrivé avant l'épargne, un lancement arrivé pendant attend la fin du ménage. Ce qui reste de son séjour précédent est rangé avant que son workspace soit refait, jamais mélangé avec son Point de reprise.
- **Partout** : le Runner embarqué suit la même règle sur la machine du daemon.

## Alternatives écartées

- **Un message « fin du Run » au Runner** : perdu si le lien est coupé à cet instant, et sans effet sur ce qu'un processus précédent du Runner a laissé (cas mesuré après chaque mise à jour).
- **Tuer par l'identifiant du Run dans l'environnement** (`PDO_RUN_ID`) : les piles de test d'un agent se lancent volontiers sous `env -i`, qui le perd ; le répertoire de travail, lui, reste dans le workspace.
- **Un balayage local du Runner sans le daemon** : le Runner ne sait pas seul si un Run est fini, archivé ou seulement silencieux.
- **Ne rien arrêter avant l'archivage** : un Run fini mais jamais archivé garde ses processus indéfiniment.
- **Arrêter aussi le Pipeline Manager à la fin du Run** : change ce qu'une personne peut encore faire d'un Run fini ; la mémoire qu'il tient se rend à l'archivage.
