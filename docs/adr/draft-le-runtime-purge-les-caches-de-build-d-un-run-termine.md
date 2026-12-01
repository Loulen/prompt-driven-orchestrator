# Le runtime purge les caches de build d'un Run terminé

> Statut : accepted. Vocabulaire : CONTEXT.md § *Purge des caches*, *Cache de build*, *Santé du disque*.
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
