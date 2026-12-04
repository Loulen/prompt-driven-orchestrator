# `run_names` nomme aussi un Run archivé

> Statut : draft (seam des vues de Run, API 0.47). Vocabulaire : CONTEXT.md § « Architecture
> runtime », termes *Noms d'un Run*, *Résumé de Run*. Amende le contrat de `Host::run_names`
> (API 0.37), qui ne répondait rien pour un Run archivé. Prolonge ADR-0084 (le Résumé de Run).

## Contexte

`Host::run_names` (API 0.37) dit à une extension comment les personnes nomment un Run et ses
Nodes, synchrone et depuis la mémoire : le daemon tient les noms tirés des Résumés de Run, les
charge au démarrage et les suit à chaque lancement, renommage et archivage, avant d'annoncer
l'événement. Il ne gardait que les Runs vivants : un Run archivé ou oublié répondait `None`.

Depuis que `GET /runs` ne liste plus les Runs archivés, une extension n'a plus aucun moyen de
nommer un Run archivé : un message qui parle d'un Run fini montre son id, une ligne de commande
qui dit où un Run a tourné répond qu'il est inconnu. Or c'est surtout d'un Run fini qu'on parle
longtemps après coup.

## Décision

**`run_names` répond aussi pour un Run archivé.** Le livre des noms garde l'entrée d'un Run à son
archivage et la charge au démarrage avec celles des Runs vivants ; il ne la retire qu'à l'oubli
(`forget`) du Run, ou quand son Résumé est illisible. `None` ne veut plus dire que « le core ne
connaît pas ce Run (ou plus) ». Le contrat reste synchrone et sans lecture du disque.

Nous élargissons le seam existant plutôt que d'en ouvrir un second (« les noms d'un Run
archivé ») : une extension n'a qu'un appel à faire quel que soit l'état du Run, et le sens de la
réponse reste celui de `GET /runs/<id>`, qui détaille aussi un Run archivé. Un seam distinct
aurait obligé chaque consommateur à essayer l'un puis l'autre, pour une différence que personne ne
veut voir.

## Coût mémoire

Le livre garde désormais une entrée par Run du journal, au lieu d'une par Run vivant. Il est
borné par le journal : l'oubli d'un Run libère son entrée, rien d'autre n'en ajoute. Mesuré :

- sur une instance réelle, 548 Runs archivés sur 578 ; texte moyen d'une entrée (id, nom, noms
  des Nodes) 120 octets, 322 au plus, 4,2 Nodes nommés en moyenne, 10 au plus ;
- un test borne l'entrée d'un Run du profil de cette plus grosse entrée (322 octets de texte :
  nom de 60 octets, dix Nodes nommés, ids de 10, noms de 14) à **moins de 1 Kio** sur le tas,
  structures comprises (environ 875 octets), et vérifie que l'oubli la libère.

Soit moins de 1 Mio pour mille Runs archivés, 10 Mio pour dix mille : négligeable devant le reste
du daemon. Le jour où ce ne l'est plus, l'oubli des Runs anciens reste le levier, pas un contrat
plus étroit.

## Conséquences

- Version mineure de l'API d'extension (0.47) : une extension qui comptait sur `None` pour
  reconnaître un Run archivé doit lire son état ailleurs (`GET /runs/<id>`).
- Le nom d'un Run archivé reste lisible par quiconque l'appelle : comme avant, cacher le nom à qui
  ne peut pas lire le Run (`run` × `read`) est le travail de l'extension.
- `Host::run_worktree` est inchangé : il rendait déjà un Run archivé, son worktree absent.
