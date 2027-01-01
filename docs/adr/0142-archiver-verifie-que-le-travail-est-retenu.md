# Archiver vérifie que le travail du Run est retenu, sinon refuse

> Statut : draft. Vocabulaire : CONTEXT.md, *Travail retenu*, *État de fusion*, *Espace de travail
> cloné*. Complète ADR-0020 (l'ordre de l'archivage).

## Contexte

L'archivage supprime la branche `pdo/run-<id>` (`git branch -D`) et les worktrees sans regarder si
leur travail existe ailleurs. Sur le Runner embarqué, la branche d'un Run n'est souvent que locale :
deux Runs du 30/11/2026 ont perdu un travail fini (gates verts, commit) à l'archivage de leur Run
précédent, et ont dû repartir de zéro. Les janitors passaient jusqu'à 6 min de scripts git, ou un
clone bare dans `/tmp`, pour savoir si un Run pouvait être archivé.

## Décisions

1. **Ordre, toujours** : vérifier que le travail est retenu, copier ce qui est gardé, puis supprimer.
2. **Définition testable du travail retenu**, évaluée pour le dépôt primaire et chaque dépôt
   secondaire en écriture : aucun commit depuis le point de fork, ou État de fusion « fusionné »
   (merge, fast-forward, squash, rebase), ou tête atteignable depuis une autre ref que les branches
   du Run (branche locale, branche distante suivie) ; et aucune modification non commitée. Elle ne
   suppose pas de remote : un travail fusionné dans une branche d'intégration locale est retenu.
   Elle couvre la HEAD détachée des secondaires : un commit qu'aucune branche ne tient est non
   retenu. Elle couvre aussi les sous-worktrees des nœuds isolés encore sur le disque (leurs commits
   que la branche du Run ne tient pas, leurs fichiers non commités). La source est lue en local,
   puis par la branche distante que suit sa branche locale (un travail fusionné sur le remote, la
   source locale en retard). Ces réfs datent du dernier fetch : quand le premier verdict d'un dépôt
   est « non fusionné » (`not_integrated`), et dans ce cas seulement, le daemon fetch ce dépôt (10 s
   au plus, avec les identifiants de la personne qui archive, sinon les siens), puis relit le verdict
   de **toute** la cascade, car un fetch élague les réfs et peut retirer celle qui retenait un autre
   Run. Un fetch qui échoue garde le refus et le dit : « Could not refresh from the remote
   (<raison>). Verdict as of the last fetch, <date>. » Un dépôt sans remote garde son verdict, sans
   message. Un dépôt disparu a emporté la branche du Run : aucun commit n'y reste
   à perdre, seul un worktree encore présent compte.
3. **Le Runner fourni est interrogé.** Son Espace de travail cloné peut tenir un travail jamais
   livré (nœud interrompu) que l'archivage efface. Le daemon lui demande l'état git du clone
   (requête `CloneState` du contrat Runner, révision 8) : les fichiers non commités et les commits
   non poussés de son worktree, des sous-worktrees de ses nœuds isolés et de ses secondaires. Le
   Runner pousse par URL sans déplacer ses branches distantes suivies : le daemon lui dit les
   commits qu'il sait poussés (la tête de la branche du Run dans son miroir). Le refus les nomme
   avec la raison `runner_clone` et le Runner. Un Runner injoignable, muet plus de quelques
   secondes, ou un pair qui ne parle pas cette révision, rend le Run non retenu
   (`runner_unreachable`).
   Un Run mis de côté (ADR-0133) n'est sur aucun Runner : son travail non commité et ses commits
   non poussés sont dans son Point de reprise, que l'archivage supprime. Le daemon le lit sur le
   dépôt distant, sans dépendre du Runner quitté, et le refus les nomme avec la raison `set_aside`.
   Un commit que l'agent a poussé lui-même n'est pas perdu : le daemon, qui n'apprend pas ce push,
   lit les branches du dépôt distant avant de refuser.
   Ses dépôts secondaires en écriture, absents du Point de reprise, se demandent au Runner quitté,
   qui garde sa copie.
4. **Illisible = non retenu.** On ne supprime jamais ce qu'on n'a pas pu vérifier.
5. **Refus, avec un forçage explicite.** Un Run non retenu est refusé (409) avec, par dépôt, les
   commits et les fichiers concernés ; `pdo run archive --force` et « Archive anyway » dans l'UI
   archivent quand même, après avoir nommé ce qui sera perdu. Même Droit que l'archivage.
6. **La cascade est vérifiée en entier.** Le parent et tous ses descendants sont vérifiés avant de
   toucher quoi que ce soit ; un seul non retenu refuse toute la cascade.
7. **Le verdict se lit sans archiver.** `pdo run archive --dry-run` (et la même route) rend le
   verdict de l'archivage réel, fetch compris : il n'archive rien, mais peut rafraîchir les réfs ;
   `pdo reap` ne force jamais : il saute les Runs refusés et les liste.

## Options écartées

- **Confirmation seule, sans refus côté daemon** : un agent ou un script archivait sans garde, le
  cas même des pertes du 30/11.
- **Retenu = présent sur le remote** : refusait un travail fusionné dans une branche locale, et tout
  Run d'un dépôt sans remote.
- **Retenu = fusionné seulement** : refusait une branche poussée en attente de revue.
- **Archiver les Runs retenus d'une cascade et laisser les autres** : un parent à moitié archivé,
  déjà le défaut de l'échec à mi-cascade.
- **Fetch avant chaque verdict** : du réseau pour un travail déjà retenu, et un élagage qui peut
  retirer la réf qui le retenait.
- **Dater le refus et proposer un geste « fetch and re-check »** : un geste de plus sur le chemin
  normal d'un Pipeline qui fusionne sa PR, et l'habitude de `--force` en attendant.
- **Un champ « retenu » calculé sur chaque Run de la liste** : un calcul git par Run à chaque
  lecture, sur des centaines de Runs.

## Conséquences

- Archiver un Run non retenu demande un geste de plus ; les janitors cessent leurs scripts git.
- Archiver un Run d'un Runner fourni hors ligne demande `--force`.
- Archiver un Run mis de côté demande que son dépôt distant réponde, sinon `--force`.
- La vérification ajoute quelques commandes git par dépôt au chemin synchrone de l'archivage, et un
  aller-retour vers le Runner d'un Run fourni. Un travail non fusionné y ajoute un fetch par dépôt,
  en parallèle : jusqu'à 10 s de plus avant le refus. Un travail retenu n'use pas du réseau.
