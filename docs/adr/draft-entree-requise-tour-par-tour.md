# Une entrée requise qui ne peut plus arriver fait sauter le nœud, tour par tour

> Statut : accepted (décisions du 23 et du 24 décembre 2026 sur CORE-646, grilling CORE-749). Amende ADR-0082, point 2. Vocabulaire : CONTEXT.md « Convergence », « Nœud élagué », « Résolution d'inputs ».

**Un nœud dont un input `required` ne peut plus arriver est toujours sauté, avec la raison, quel que soit l'ordre dans lequel ses autres branches finissent. Dans une boucle, cela se juge à chaque tour.** ADR-0082 ne sautait un nœud que si toutes ses arêtes entrantes étaient mortes ; le résultat dépendait de la branche qui finissait en premier, et un nœud partait sans ce dont il avait déclaré avoir besoin.

Quel tour un input lit :

| La source est | Tour lu |
| --- | --- |
| un membre de la même boucle, input requis | le tour en cours ; un fichier d'un tour précédent ne compte pas |
| la source de l'arête qui revient à l'entrée de la boucle | le dernier tour complété |
| un nœud avant la boucle | la dernière itération complétée |
| un membre, lu après la boucle | la dernière itération complétée, même si le membre a été sauté au dernier tour |

- **Le saut est noté au tour où il a lieu**, et n'écrase aucun fichier.
- **Un Retry sur un nœud sauté** rejoue le tour où il a été sauté, avec la confirmation habituelle s'il réinitialise un aval qui a des artefacts.
- **Un input optionnel ne change pas** : sa branche morte ne retient ni ne saute le nœud.

## Considered Options

- **Démarrer en disant au nœud ce qui manque** : rejeté, `required` ne promettrait plus rien.
- **Arrêter le Run et demander** : rejeté, une branche non prise est un cas normal ; le Run ne s'arrête que si `End` devient inatteignable.
