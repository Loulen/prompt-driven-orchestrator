# Le runtime purge les caches de build d'un Run terminé

> Statut : accepted ; amendement CORE-397 en draft. Vocabulaire : CONTEXT.md § *Purge des caches*,
> *Cache de build*, *Empreinte disque d'un Run*, *Santé du disque*.
> Amende ADR-0012 (a) : une action durable s'entend d'un effet qu'aucun build ne refait.

## Contexte

Le 30 novembre et le 1er décembre 2026, le volume des Runs d'ippon.acogni.fr a été plein quatre fois en deux jours (150 Go, puis 300 Go). Le 01/12 à 14:45, sur 257 Go utilisés, 212 Go étaient des `target/` de Cargo dans des worktrees de Runs, dont 171 Go dans des Runs `completed` pas encore archivés. Un seul Run sur `acogni-driver` pesait 50 Go. En journée, le disque se remplissait de 20 à 30 Go par heure.

Le janitor (`disk-janitor`, ADR-0012 (a) : la suppression a pour origine un pipeline) tournait une fois par jour avec un TTL de 24 h : un Run terminé gardait son `target/` jusqu'à 48 h. Le janitor supprime en plus la branche et le worktree, ce qu'on ne veut pas faire tôt (review, reprise, shell sur Run terminé).

## Décision

1. **À la transition terminale d'un Run** (`completed`, `failed`, `halted`, `skipped`), le runtime supprime de lui-même ses **Caches de build** : tout répertoire de ses worktrees (principal, sous-worktrees, dépôts secondaires) qui porte un `CACHEDIR.TAG` valide. Branche, worktree, sorties et transcripts restent.
2. **Une commande `purge_caches`** fait la même chose sur demande (CLI, API, janitor) pour tout Run qui n'est pas en cours, `awaiting_user` compris (37 Go le 01/12).
3. **Le critère est la norme Cache Directory Tagging**, pas une liste de chemins : le core ne nomme aucun outil de build, et un outil qui étiquette son cache en profite sans réglage.
4. ADR-0012 (a) tient pour tout le reste : merge, PR, suppression de branche ou de worktree n'ont jamais le runtime pour origine. La purge passe parce qu'elle ne détruit rien qu'un build ne refasse ; avec sccache, la recompilation des dépendances est servie par le cache.
5. La purge est une **opération d'exécution** : le Runner embarqué l'exécute sur le disque du daemon ; un Runner fourni l'exécutera sur son Espace de travail cloné, par une opération grossière du contrat runner.

## Options écartées

- **Janitor plus fréquent** (`pdo reap --caches`, cron horaire) : conforme à la doctrine, mais jusqu'à 1 h de latence face à 20 à 30 Go par heure, et un Trigger à configurer sur chaque instance. Une instance sans Trigger reste sans remède.
- **Dernière étape de chaque pipeline** : un Run qui s'arrête avant cette étape (`failed`, `halted`) garde son cache, et chaque auteur de pipeline doit y penser.
- **Cron sur la machine** (`find … target -exec rm`) : ne sait pas si le Run est vivant, et purgerait un build en cours.
- **Liste de chemins configurable par dépôt** : un réglage et une UI de plus pour un besoin que `CACHEDIR.TAG` couvre.
- **Purge à chaque fin de Node** : le Node suivant du même Run recompilerait tout.

## Amendement CORE-397 : la purge et la Santé du disque d'un Runner fourni

> Statut : draft. S'appuie sur ADR-0114 (contrat runner, Runner fourni, Espace de travail cloné).

### Contexte

Le point 5 annonçait la purge chez un Runner fourni sans la livrer : un Run affecté à un Runner
fourni ne purgeait que le miroir du daemon, et son clone gardait ses caches jusqu'à l'archivage.
Sur une machine de Runner de 100 Go, le seul endroit où s'accumulent clones et caches, rien ne le
disait non plus : la Santé du disque ne lisait que le disque du daemon.

### Décision

6. **La purge passe par le contrat runner.** Le protocole 3 ajoute une opération grossière,
   `purge_caches { run_id }`, que le Runner exécute sur le répertoire du Run dans son clone (même
   critère, mêmes gardes : `CACHEDIR.TAG` valide, aucun lien suivi, aucun worktree supprimé) et
   à laquelle il répond par ce qu'il a libéré. Le daemon l'envoie à la transition terminale (en
   tâche détachée, comme sa propre purge) et sur `purge_caches`. Le miroir du daemon reste purgé
   par le Runner embarqué : un Run sur un Runner fourni est purgé aux deux endroits.
7. **La version se négocie ; l'ancien Runner ne casse rien.** Le daemon offre `[3, 2]`, le Runner
   répond la plus haute qu'il parle, et chaque trame porte la version négociée (l'ouverture, la
   plus ancienne) : un `pdo runner` de protocole 2 lit toutes les trames et n'en reçoit aucune
   qu'il ignore. Avec lui, la purge n'est pas envoyée : elle est **consignée comme non faite**,
   avec sa raison, dans le journal du daemon et dans la réponse de `purge_caches` (`runner.done:
   false`), comme pour un Runner perdu ou injoignable. Jamais une erreur : le Run et le miroir ne
   dépendent pas d'elle.
8. **Le battement porte la Santé du disque.** Un Runner fourni de protocole 3 envoie avec chaque
   battement un `disk_report` au mieux : le système de fichiers de sa racine (lu au battement, en
   octets entiers, le pourcentage calculé par le daemon comme `df`) et l'empreinte de chaque clone
   (mesurée toutes les `--disk-measure-ms`, 5 min par défaut, et après une purge). Le daemon garde
   le dernier rapport de chaque Runner avec l'instant où il l'a reçu ; une requête n'attend jamais
   un Runner. `GET /disk/health` et `pdo disk` le rendent **par Runner**, le Runner embarqué en
   tête (le disque du daemon, les mêmes chiffres qu'avant au premier niveau de la réponse), avec
   l'âge du rapport et l'instant de la mesure ; les seuils restent ceux du daemon, et le niveau
   global, donc le bandeau, est le pire de tous les Runners. La forme réduite (un
   non-administrateur) n'a que ce niveau.
9. **`RUSTC_WRAPPER` suit le Runner qui lance le Node.** Le script de session est construit par le
   Runner, sur son `PATH` : un Runner fourni l'exporte quand sccache est sur le sien, quel que soit
   celui du daemon. Le daemon ne l'inscrit jamais dans la Commande de nœud.
10. **La marche et la mesure vivent dans le contexte runner.** La purge d'un répertoire, statvfs et
    la mesure d'une empreinte passent de `pdo-run` à `pdo-runner` (`adapters::disk`), avec le
    rapport de purge et l'empreinte (`domain`) : le Runner embarqué et `pdo runner` exécutent le
    même code. `pdo-run` garde la décision (quels Runs se purgent, les niveaux, la lecture).

### Options écartées

- **Une version 3 sans repli** : chaque Runner déployé devrait être mis à jour avant le daemon,
  sinon plus aucun Run ne lui serait affecté.
- **Un champ facultatif sur le battement existant**, sans négociation : un Runner de protocole 2
  ne dirait jamais qu'il ne sait pas purger ; la purge serait demandée puis perdue en silence.
- **Mesurer les clones au battement** : une marche de l'arbre toutes les 5 s sur un disque de
  100 Go.
- **Purger le clone à la reprise suivante du Runner** : un Runner qui ne revient pas garde ses
  caches, et la purge à la demande ne dirait rien de ce qu'elle a fait.

### Conséquences

- Un Run sur un Runner fourni libère ses caches là où ils pèsent, à sa fin.
- Un Runner fourni qui n'a encore reçu aucun Run de ce daemon n'apparaît pas dans la Santé du
  disque : le daemon ne connaît que les Runners qu'il a joints.
