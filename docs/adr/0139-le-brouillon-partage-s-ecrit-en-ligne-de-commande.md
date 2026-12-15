# Le brouillon partagé d'un Pipeline s'écrit en ligne de commande, sans version

> Statut : accepted (Spec « Pipeline Doctor », décision 2, CORE-535). Amende ADR-0088 § 4.
> Depuis CORE-536, l'assistant de bibliothèque est retiré : la ligne de commande est le seul
> écrivain du brouillon hors canevas (ADR « L'assistant de Pipeline est l'agent de support »).

## Contexte

Seul l'assistant de bibliothèque écrivait dans le brouillon partagé d'un Pipeline (ADR-0088 § 4),
par des routes réservées à sa session, la cible venant du focus de l'interface. Un agent qui
travaille sur un Pipeline hors de cette session (l'agent support, un nœud de Run) n'avait que
`pdo pipeline save`, qui fige une version sans passer par le brouillon ni par les canevas ouverts.

## Décision

1. **`pdo pipeline draft show <id>` et `pdo pipeline draft save <id> <fichier>`**, sur
   `GET | PUT /pipelines/{id}/draft/content` : lire et écrire le brouillon partagé nommé, avec les
   droits de l'éditeur (lire le Pipeline ; le mettre à jour pour écrire).
2. **Même mécanisme que l'assistant** : l'écriture entre dans le brouillon comme un participant
   signé de l'Acteur appelant, fusionnée au grain du champ depuis ce que cet Acteur a lu en
   dernier, en direct sur chaque canevas ; le participant quitte le brouillon une fois l'écriture
   faite. Le canevas le dit à ses participants comme une écriture en ligne de commande de
   l'Acteur (« Alice a écrit en ligne de commande »), distincte de son assistant de bibliothèque ;
   les écritures successives d'un même Acteur tiennent sur une seule ligne.
3. **Jamais de version** : un YAML qui ne se lit pas est refusé avant tout changement ; un fichier
   qui ne se lit pas n'a pas de brouillon, l'écriture est refusée (409) et renvoie à
   `pdo pipeline save`. Un humain enregistre la version.
4. **Ce qu'on écrit se relit** : `show` donne le YAML dans la forme du fichier (clés dans l'ordre
   du fichier, champs non posés omis) et les prompts en commentaires, si bien que sa sortie se
   réécrit telle quelle. Un prompt pour un nœud que le YAML ne définit pas est refusé ; les
   avertissements du YAML (une arête vers un nœud absent…) sont rendus à l'appelant, le brouillon
   gardant ce qu'un canevas pourrait tenir.

## Conséquences

- La base de fusion est tenue **par Acteur et par Pipeline**, partagée avec l'assistant de
  bibliothèque de cet Acteur, et une lecture (`show`) la remplace. Deux écrivains sous le même
  Acteur qui lisent puis écrivent en alternance peuvent défaire le changement de l'autre sur un
  même champ, sans erreur. Accepté : un seul agent travaille à la fois sur le brouillon d'un
  Acteur ; une base par lecteur demanderait un jeton de lecture à renvoyer à l'écriture.
- Une écriture en ligne de commande fait quitter le brouillon à l'assistant de bibliothèque du
  même Acteur s'il y siégeait.
