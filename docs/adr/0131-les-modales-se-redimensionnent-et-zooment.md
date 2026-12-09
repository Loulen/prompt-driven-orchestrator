# Les modales se redimensionnent et zooment, celles des Extensions par défaut

> Statut : accepted (grilling CORE-273). Vocabulaire : CONTEXT.md, termes *Modale*, *Modale agrandie*, *Zoom de modale*. Étend le Design system partagé (ADR-0091).

Les modales affichaient beaucoup d'information dans une largeur fixe (380 à 1020 px selon la modale), et le seul levier de lecture était l'UI scale, qui agrandit toute l'app. Nous décidons que **toute** modale (core et Extensions) porte trois gestes communs : redimensionnement par ses bords (centrée, pas de déplacement), bascule « agrandie », et un Zoom de modale (50 à 200 %) qui ne touche que son corps et se multiplie à l'UI scale. Taille, état agrandi et zoom sont retenus par type de modale et par navigateur.

Le Modal du kit servi aux Extensions reçoit ces gestes **par défaut** (une option les retire, pour un secret montré une fois par exemple) : une évolution mineure, rétrocompatible, de l'API d'UI d'Extension. Une modale d'Extension sans identifiant stable garde ses gestes sans être retenue d'une ouverture à l'autre.

## Options écartées

- **Seulement les modales de lecture du core**, pour ne pas toucher au seam public : rejeté, la gêne de lecture vaut aussi pour les modales des Extensions et pour les confirmations longues ; l'ajout reste rétrocompatible.
- **Opt-in pour les Extensions** : chaque Extension aurait dû être republiée pour en profiter, alors que le Design system partagé existe justement pour qu'elles suivent le core sans recompilation.
- **Persistance par Acteur (daemon)**, comme l'Apparence : la bonne taille dépend de l'écran du poste, comme l'UI scale, qui reste par navigateur.
- **Modale déplaçable** : une modale tirée hors de l'écran devient introuvable ; centrée, elle reste lisible à toute taille.
