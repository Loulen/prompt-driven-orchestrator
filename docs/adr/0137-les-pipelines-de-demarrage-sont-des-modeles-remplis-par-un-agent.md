# Les Pipelines de démarrage sont des modèles qu'un agent remplit et importe, pas des Pipelines seedées

> Statut : accepted. Vocabulaire : CONTEXT.md, termes *Pipelines de démarrage*, *Trou (de modèle)*, *Run d'initialisation*, *Skill seedé*. Amende ADR-0064 et ADR-0069 : un Skill seedé ne sert plus seulement un toggle de nœud, et il peut porter des fichiers de référence.

Une instance vierge n'offre aucune Pipeline utile, et une Pipeline copiée d'une autre instance cite des skills, des commandes, un backlog et un git flow qui ne sont pas ceux du Projet. Le kit bêta (2026-12-10) a montré qu'un agent qui lit le dépôt et pose une question à la fois produit cinq Pipelines qui tournent de bout en bout, y compris sur un dépôt sans hébergeur de code.

Nous décidons :

- **Les cinq Pipelines de démarrage sont des modèles à trous**, livrés comme fichiers de référence d'un Skill seedé verrouillé (`pdo-starter-pipelines`), réécrits avec lui quand sa `skill_version` change. Une fois remplie et importée, une Pipeline de démarrage appartient à l'instance : PDO ne la met jamais à jour, et une relance importe des copies (« (2) »).
- **Le remplissage est une commande locale et déterministe** (`pdo pipeline fill`) : un trou sans valeur est refusé, et rien n'est écrit. L'agent choisit les valeurs, la commande les place. C'est une commande sans route, comme `pdo migrate` ou `pdo docs` : ADR-0097 exige une commande par route, pas une route par commande.
- **La Pipeline d'initialisation est embarquée et importée à la demande** par le geste (Ctrl+K, `pdo starter-pipelines setup`), seulement si le registre n'en a pas : une version que l'équipe a éditée est gardée. Elle reste une Pipeline de test. Il n'y a pas de notion de « Pipeline seedée ».
- **L'agent de support ne reçoit pas ce skill** : ses modèles alourdiraient son contexte sans l'aider à répondre.

## Alternatives écartées

- **Seeder les cinq Pipelines dans le registre** : leurs prompts dépendent du dépôt (méthode, backlog, hébergeur, version). Seedées, elles seraient fausses partout, et chaque mise à jour du binaire écraserait les éditions de l'équipe.
- **Remplir les modèles par l'agent seul (sans commande)** : rien ne garantit alors qu'aucun `{{…}}` ne reste ni que l'indentation YAML d'une valeur multiligne tienne. La bêta passait déjà par un script (`fill.py`).
- **Garder le script `fill.py` du kit** : il impose Python sur la machine qui exécute les agents.
