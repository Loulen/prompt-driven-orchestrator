# Le Défaut d'un Acteur, tier de la chaîne des profils agentiques entre le Projet et l'instance

> Statut : accepted (grilling CORE-375). Vocabulaire : CONTEXT.md § « Profil agentique », terme *Défaut d'un Acteur*. Amende ADR-0057 (la chaîne gagne un tier) ; s'appuie sur ADR-0096 (une préférence par Acteur gardée par le daemon).

Sur une instance partagée, chacun paie ses tokens sur ses identifiants, mais le modèle reste un défaut d'instance, et New Run repart d'Inherit à chaque ouverture. Nous ajoutons un tier **Acteur** : la chaîne devient `Node → Run → Projet → Acteur → Configuration d'instance → Default`. Le tier est placé **sous le Projet** : une préférence personnelle ne remplace jamais ce qu'une équipe a fixé. Le premier tier explicite fournit toujours harnais, modèle et effort atomiquement, et le Défaut reste une référence vivante à un profil nommé de l'instance (jamais un profil possédé, jamais du Custom).

Le Défaut vaut pour l'auteur de l'exécution : le Créateur du Run ; pour un Run de Trigger, le **Dernier éditeur** du Trigger, qui répond déjà des Runs qu'il déclenche ; l'Acteur d'une Session hébergée, qui résout désormais par la chaîne complète plutôt que par le seul harnais d'instance. New Run montre le profil hérité sans le figer : un champ prérempli au tier Run court-circuiterait le Projet au Run suivant.

Les provenances gelées des Runs déjà démarrés ne connaissent que cinq tiers ; elles se relisent telles quelles.

## Options écartées

- **Acteur au-dessus du Projet** : laisse une préférence personnelle écraser une décision d'équipe.
- **Run de Trigger sans Défaut** : le Trigger tourne alors sur un modèle que personne n'a choisi, alors que son Dernier éditeur en répond déjà.
- **Préremplir New Run avec le Défaut** : le fige au tier Run et fait perdre le profil du Projet.
