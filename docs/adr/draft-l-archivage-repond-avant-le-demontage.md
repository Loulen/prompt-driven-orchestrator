# L'archivage répond avant le démontage

> Statut : draft. Vocabulaire : CONTEXT.md, *Démontage d'un Run*, *Archivage incomplet*, *Cycle de
> vie*. Amende ADR-0020 (le moment des copies) ; suit ADR draft-archiver-verifie-que-le-travail-est-retenu.

## Contexte

L'archivage d'un Run parent démontait ses descendants un par un, puis le parent, dans la même
requête HTTP et sous le verrou des pages montées : 422 s mesurées pour 23 enfants (issue GitHub
1096). `RunArchived` n'était émis qu'à la fin de chaque démontage, et un échec à mi-cascade
laissait des enfants archivés sans que la réponse le dise.

## Décisions

1. **La partie synchrone ne fait que décider.** Elle autorise, vérifie que la cascade n'a pas de Run
   vivant et que son travail est retenu, émet `RunArchived` pour chaque Run de la cascade, puis
   répond. Le Run est `archived` dès la réponse.
2. **Le démontage se fait en arrière-plan.** Ménage de fin de Run, copies de ce qui est gardé
   (Blackboard archivé, Transcript gardé), puis suppression des worktrees, des branches et du
   dossier du Run, dans cet ordre, plusieurs Runs à la fois dans une limite fixe, hors de tout
   verrou partagé. Une lecture pendant le démontage prend la copie durable, sinon le miroir encore
   présent.
3. **Un démontage en échec rend l'Archivage incomplet visible.** Un événement générique du Run porte
   sa cause et ce qui reste sur le disque. L'UI montre une alerte et un geste Retry sur le Run
   archivé. Le core ne nomme aucune extension : une extension peut transformer l'événement en avis
   pour les administrateurs.
4. **Le démontage est idempotent et repris.** Au démarrage, le daemon reprend le démontage de tout
   Run archivé dont le dossier est encore là ; Retry fait de même pour un Run.

## Options écartées

- **Un état intermédiaire « Archiving »** : un statut de plus dans la projection, les filtres et
  l'UI, pour une attente que la personne n'a pas à suivre ; un échec l'aurait ramenée à un Run actif
  dont les sessions sont déjà tuées.
- **Échec dans les seuls journaux du daemon** : l'espace non repris et un Transcript non copié
  passaient inaperçus.
- **Garder la boucle série et allonger les délais** : ne règle ni l'attente, ni le verrou.

## Conséquences

- La réponse de l'archivage ne dit plus que le disque est repris ; `pdo disk` et l'alerte d'un
  Archivage incomplet le disent.
- La boucle séquentielle de l'action groupée de l'UI redevient rapide sans changer de forme.
