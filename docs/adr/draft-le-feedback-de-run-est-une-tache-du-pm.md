---
status: accepted
---

# Le Feedback de Run est une Tâche de l'extension Project, pas un événement du core

Pour qu'un Run puisse recevoir un retour sur l'écart entre son exécution et l'intention, et que l'auteur du Pipeline améliore sa phase d'alignement (CORE-355), chaque **Feedback de Run** est une **Tâche** de l'extension Project, créée dans le **Backlog de feedback** du Pipeline et liée au Run. Le core ne stocke rien : il offre seulement les Emplacements d'UI où l'extension le saisit et le montre, dont un nouvel emplacement d'onglet `pipeline/detail` sur Pipeline info d'une template. On voulait que le feedback se traite comme le reste du travail (statuts, assignation, vues du Backlog), sans un second cycle de vie à maintenir dans le core et sans synchronisation entre deux objets.

## Considered Options

- **Événement du Run dans le core**, comme les commentaires de review : il marche sans extension et se relit post-mortem, mais il aurait fallu inventer un cycle de traitement (ouvert / pris en compte) que les Tâches ont déjà.
- **Entité `pm/feedback` liée à une Tâche** : n'ajoute aucune Propriété au Backlog, mais crée deux objets à garder cohérents.

## Consequences

- Sans l'extension Project, il n'y a pas de feedback.
- Toute personne qui peut lire le Run peut déposer un feedback, même sans droit d'écriture sur le Backlog de feedback : l'extension crée la Tâche en son nom, avec cette personne comme auteur. La règle est que tout le monde puisse aider à aligner un Pipeline.
- Le choix du Backlog de feedback vit dans l'extension, pas dans le YAML : un Pipeline exporté vers une autre instance le perd, ce qui est normal puisque ce Backlog n'y existe pas.
