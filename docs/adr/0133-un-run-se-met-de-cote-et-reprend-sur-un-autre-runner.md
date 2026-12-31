# Un Run se met de côté et reprend sur un autre Runner ; son fournisseur décide quand

> Statut : accepted. Vocabulaire : CONTEXT.md § « Contrat runner », termes *Mise de côté*, *Reprise*, *Point de reprise*, *Drain*. Amende ADR-0114 (§17 : une relance après la perte d'un Runner reprend la conversation quand le daemon la détient ; §21 : le travail de la dernière fin de tour survit à la relance). N'amende pas ADR-0049 : le core ne relance toujours rien de lui-même.

Un Run sur un Runner fourni garde son Runner du début à la fin, même quand tous ses nœuds attendent une personne pendant des jours, et un Runner qu'on retire coupe ses Runs. Or le daemon détient déjà la conversation brute de chaque harnais (Relais de transcript, ADR-0123), et deux harnais (claude, pi) reprennent une session sur une autre machine à partir de ce seul fichier, avec un travail en cours transporté par une ref git.

Nous décidons :

- **Un Run a un Point de reprise** : son travail en cours, commité sur une ref cachée du dépôt distant (`refs/pdo/…`) à chaque fin de tour d'un agent et à la Mise de côté, supprimée à la fin du Run (à son archivage pour une session terminée pendant sa Mise de côté : sa relance en repart) ; et la conversation de chaque harnais dans le Miroir des transcripts, complétée à la Mise de côté (conversations annexes comprises). Ce qui est ignoré par git n'en fait pas partie.
- **Le core sait mettre un Run de côté** : il pousse le Point de reprise, arrête les sessions du Run (nœuds et Pipeline Manager) et rend son Affectation. Ses nœuds en attente restent `AwaitingUser`, avec un marqueur « mis de côté » : aucun nouveau statut. Un Run dont un nœud vivant ne peut pas reprendre sa conversation (harnais sans reprise par identifiant, conversation hors du Miroir) n'est pas mis de côté, avec la raison.
- **Qui met de côté** : le Fournisseur de Runners, par un verbe de l'Hôte, et une personne, par un geste manuel (CLI et API). Le core n'a aucune règle automatique : sur le Runner embarqué seul, rien ne change.
- **La Reprise vient de la personne** : sa réponse à un nœud mis de côté, un « Reprendre », ou un message au Pipeline Manager. Le core redemande l'Affectation en nommant le Runner précédent (un fournisseur peut le préférer) ; un Run qui attend une place passe devant les Runs neufs, et la réponse est gardée jusqu'à la reprise de la session. Le nouveau Runner reçoit le Point de reprise, ramené à son propre chemin de travail (la conversation d'un harnais qui retient son dossier est réécrite en conséquence), et chaque session reprend par son identifiant.
- **Un Runner fourni se vide (Drain)** sur demande de son fournisseur ou sur son propre signal d'arrêt, qu'il annonce : il ne prend plus rien, ses Runs en attente sont mis de côté, un nœud au travail a un délai pour finir son tour, puis il est mis de côté et repris ailleurs aussitôt. Vide, il s'arrête. Un Drain venu du signal d'arrêt dure jusqu'à ce qu'un **nouveau processus** du Runner (une nouvelle Instance, que dit l'ouverture de son lien) se relie : le Runner revenu reprend des Runs seul, sans geste et sans avoir été déclaré perdu. La même Instance qui se relie (une coupure du lien) ne le lève pas. Un Drain demandé par le fournisseur n'est jamais levé par une reconnexion : la suite reste sa décision.
- **Un processus de Runner qui redémarre arrête d'abord les sessions laissées par le précédent**, et le dit à son ouverture : c'est ce qui permet à un fournisseur de prouver une perte.
- **Relancer après une perte reste la décision d'un humain ou d'un fournisseur** : le core offre à l'Hôte un verbe de relance, qui reprend la conversation depuis le Point de reprise (sinon, restart). ADR-0049 tient : le core ne prouve aucune mort et ne relance rien de lui-même ; un fournisseur qui connaît ses machines peut en apporter la preuve.

## Alternatives écartées

- **Un statut de nœud nouveau, ou `Paused`** : chaque projection, filtre et extension devrait l'apprendre ; `Paused` garde les sessions vivantes.
- **Une règle automatique dans le core** (délai d'attente) : le core cible une personne sur son poste, où une place ne coûte rien.
- **Un volume persistant par Run** : attache le Run à un lieu, alors que le Point de reprise suffit.
- **Le travail en cours stocké par le daemon** : un canal et un stockage nouveaux, alors que les Runners poussent déjà sur le dépôt distant.
- **Amender ADR-0049** (relance automatique dans le core) : la preuve d'une mort appartient à qui connaît les machines.
