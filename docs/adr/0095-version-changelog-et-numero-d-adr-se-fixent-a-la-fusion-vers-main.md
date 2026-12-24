# Version, CHANGELOG et numéro d'ADR se fixent à la fusion vers `main`

> Statut : accepted (grilling du 2026-10-31, CORE-156). Amendé par le grilling du 2026-12-19
> (CORE-570) : le bump passe de l'agent qui fusionne à la CI de `main`, le niveau est déclaré par
> un fragment de changelog. Numéro attribué à la fusion vers `main`, selon la règle qu'il pose.

## Contexte

Chaque ticket bumpait la version du workspace, celle de l'API d'extension et du module partagé du
front, écrivait son entrée de CHANGELOG et prenait le numéro d'ADR suivant. Des tickets parallèles
d'une même branche d'intégration se disputaient donc les mêmes lignes : sur une story, le core est
passé de 2.53 à 2.67, cinq fusions sont entrées en conflit, et une fusion de `main` a renuméroté
l'API (0.17 -> 0.19) et un ADR (0091 -> 0092), suivie de 24 min de re-vérification.

La première version de cette décision faisait faire le bump par l'agent, sur la branche
d'intégration, juste avant la fusion. Trois trous sont restés :

- les numéros étaient fixés dans la branche avant la recette : si `main` avançait, bump, ADR et
  vérifications étaient à refaire (quatre bumps successifs sur un même Run) ;
- la fusion `union` du CHANGELOG rangeait sans conflit des entrées non publiées sous une version
  publiée (quinze entrées sous une version déjà sortie, un test en échec) ;
- le niveau se déduisait des commits depuis le dernier tag local : un tag pas encore posé par la CI
  ou pas rapatrié faisait compter les commits de la story précédente (mineure au lieu de patch).

## Décision

1. Un ticket ne touche à aucune version (workspace, API d'extension, module partagé du front,
   `Cargo.lock`) ni au `CHANGELOG.md`. Il écrit un **fragment de changelog**,
   `changelog.d/<ticket>-<slug>.md` : en tête, le niveau semver qu'il demande (`patch`, `minor`,
   `major`) et, s'il touche l'API d'extension, le niveau de celle-ci ; dessous, son entrée. Deux
   branches n'écrivent jamais le même fichier : plus de fusion `union`.
2. Une story fusionne vers `main` sans bump. **La CI de `main`** fait le bump : niveau le plus haut
   des fragments présents, bump de toutes les versions, fragments assemblés en une entrée de version
   en tête du CHANGELOG puis supprimés, ADR en brouillon numérotés, un commit, son tag, puis la
   publication. Les passes de cette CI sont sérialisées : deux fusions rapprochées publient dans leur
   ordre. Le niveau n'est plus confirmé par l'agent qui fusionne : il est déclaré dans le fragment et
   relu à la recette.
   L'API d'extension prend le niveau que déclarent les fragments qui la touchent (un majeur y compte
   pour un mineur tant qu'elle est en 0.x), et un patch si aucun ne la touche, qu'une extension qui
   demande `^0.N` accepte encore.
3. Un ADR naît en brouillon, `docs/adr/draft-<slug>.md`, et se cite `ADR draft-<slug>`. Le bump de
   la CI lui donne le numéro suivant et réécrit ses citations.

## Alternatives écartées

- **Bump par ticket, conflits résolus à la main** : c'est la situation de départ et son coût.
- **Numéro d'ADR pris au grilling, renuméroté à la main en cas de collision** : deux stories
  parallèles entrent encore en collision, et la renumérotation retouche les citations à la main.
- **Pas de section `Unreleased`, CHANGELOG écrit à la fusion** : celui qui fusionne devrait
  reconstituer l'entrée depuis les commits, sans le contexte des tickets. Le fragment garde ce
  contexte, écrit par le ticket.
- **Bump par l'agent en dernier geste avant le push sur `main`** (retenu un temps au grilling du
  2026-12-19) : une course reste possible entre deux stories, à rattraper par un nouveau bump, et
  le niveau dépend encore de tags locaux.
- **Niveau déduit des commits conventionnels par la CI** : dépend d'un format de commit, et un
  commit de correction mal préfixé change le niveau en silence ; le fragment le dit explicitement.
- **File de fusion** (une story à la fois vers `main`) : inutile dès que personne ne choisit de
  numéro dans une branche.
