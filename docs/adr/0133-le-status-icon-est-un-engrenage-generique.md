# Le Status icon est un engrenage générique, distinct de celui d'Acogni

Amende ADR-0103 : l'engrenage n'est plus réservé à la Marque et à Settings.

Le **Status icon** d'un Run, d'un nœud ou d'un Trigger est un **engrenage** : quelque chose qui s'exécute. La **forme du statut** s'inscrit au centre de l'engrenage, à la place du moyeu : une coche pour terminé, un point d'interrogation pour en attente de l'utilisateur, une croix pour échoué, etc. Running garde l'engrenage avec son moyeu et **tourne**, lentement ; un engrenage vide et immobile dit qu'un nœud n'a pas encore démarré. La forme porte toujours le statut ; la couleur des tonalités de statut et la Palette daltonienne ne changent pas, et sous `prefers-reduced-motion` rien ne tourne. Une forme fixe d'Extension (statut de ce qui n'est pas un Run : à faire, en cours, en revue, terminé) garde son cercle : l'engrenage est réservé à ce qui s'exécute.

L'engrenage du Status icon est **générique** : le contour de l'icône `Settings` de lucide (six lobes), sans son cercle central, lisible à 12 px. L'engrenage d'**Acogni**, avec son triangle rubis, reste le logo de l'éditeur et l'icône de Settings, et ne sert à rien d'autre.

L'engrenage est un dessin **à activer** dans l'Apparence de l'Acteur (interrupteur « Gear status icons », CORE-459, désactivé par défaut, choix du mainteneur après le test humain) : par défaut, le Status icon garde les glyphes lucide d'avant, running en spinner, immobile sous `prefers-reduced-motion` ; la forme du statut, sa couleur et son nom ne changent pas d'un dessin à l'autre.

## Considered Options

- **Le contour de l'engrenage d'Acogni, sans son triangle** : tous les statuts de la barre et des listes auraient ressemblé à l'icône de Settings et au logo. Un logo répété sur chaque ligne n'est plus un logo.
- **Le `Cog` de lucide** : ses rayons traversent l'anneau, aucun glyphe central n'y tient, et à 12 px ses douze dents se fondent en un anneau flou.
- **Un engrenage dessiné pour PDO** (huit dents, par exemple) : un dessin à maintenir à toutes les tailles sans rien apporter par rapport à un engrenage générique.
- **Running en rubis, comme la maquette** : rubis se lit comme échoué et comme le triangle de Settings, et l'accent change avec le Thème. Les tonalités de statut restent celles de la palette.
- **Seul running en engrenage** : deux familles de glyphes (engrenage, cercles) pour une même correspondance statut -> glyphe.
- **Tout ce qui tourne en engrenage** (spinners d'opération et de chargement) : un retour d'opération n'est pas un statut. L'engrenage dirait « un Run s'exécute » sur un bouton qui enregistre un formulaire.

Risque accepté : la forme rappelle l'icône « Réglages » universelle. Le triangle d'Acogni, que le Status icon ne porte jamais, garde Settings distinct.
