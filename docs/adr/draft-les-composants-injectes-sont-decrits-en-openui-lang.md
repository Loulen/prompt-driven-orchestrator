# Les composants injectés sont décrits en OpenUI Lang, rendus par un catalogue fermé

> Statut : proposé, **gaté par un spike** (premier ticket de la story). Vocabulaire : CONTEXT.md, termes *Mode Chat*, *Fil*, *Composant injecté*, *Réponse*. Prolonge ADR-0028 (aucun code d'agent exécuté dans le navigateur).

Le **mode Chat** laisse l'agent placer dans son message des éléments d'interface (schéma interactif, tableau, graphe, formulaire) à la place de texte difficile à lire, surtout sur mobile. Nous décidons que l'agent les décrit en **OpenUI Lang**, dans un bloc délimité de son message, et que PDO les rend avec un **catalogue fermé de quatre composants au design Acogni** : seuls `lang-core` et `react-lang` d'OpenUI sont repris, pas sa bibliothèque d'UI, dont le design n'est pas le nôtre. Ce qui n'est pas reconnu (bloc invalide, composant hors catalogue) reste affiché en texte. L'agent n'écrit jamais de HTML ni de JS, comme pour ADR-0028. Une action de l'humain devient une **Réponse en texte lisible**, visible comme bulle de la personne dans le fil.

Le but est de ne pas réinventer le parseur, la validation et la génération du prompt à partir du catalogue, et d'accepter une dépendance (MIT) pour cela.

## Chaque composant a aussi son Artefact live

Un composant ne s'affiche que dans le mode Chat. Le skill demande donc à l'agent de publier aussi chaque composant comme **Artefact live** (la même description OpenUI, rendue par le même catalogue dans la vue du Run), pour que la personne en mode Canvas le voie. C'est une consigne du skill, jamais une exigence : ADR-0089 garde l'Artefact live hors du contrat d'un Node.

## Le skill est livré à tous les nœuds agents

Le skill est court (« pour expliquer quelque chose à la personne, préfère un composant injecté ; chaque composant a aussi son Artefact live ») et livré à tous les nœuds agents, sans opt-in : l'agent doit connaître la syntaxe pour qu'un composant apparaisse sans réglage. Le coût en contexte reste borné par sa brièveté ; la gamme exacte est fixée par le spike.

## Le spike décide

Nous n'avons pas pu vérifier la grammaire, la gestion des actions et les charts d'OpenUI ; les gains de tokens publiés viennent du vendeur. Le premier ticket prouve, sur les quatre composants avec nos tokens de design et un vrai agent, que (1) le rendu tient, (2) l'agent écrit la syntaxe de façon fiable à partir d'un skill, (3) un bloc invalide ou partiel dégrade en texte sans casser le fil. S'il échoue sur l'un des trois, on bascule sur la spec JSON ci-dessous et l'on réécrit cet ADR.

## Options écartées

- **Spec JSON déclarative maison** : zéro dépendance, types générés depuis Rust, l'agent connaît le JSON. Écartée d'abord parce qu'il faut écrire parseur, validation et génération du prompt ; reste le **repli** si le spike échoue.
- **json-render (Vercel)** : moins mature d'après les sources trouvées (pas de version taguée fin novembre, un seul mainteneur, source secondaire).
- **A2UI (Google)** : protocole multi-plateforme (Flutter, natif), disproportionné pour quatre composants web.
- **Page mount ou iframe sans sandbox** : exécute du JS d'agent (ADR-0066), contraire à l'objectif d'un rendu sans code d'agent dans le fil.
- **Réponse JSON structurée** pour les actions : plus facile à parser pour l'agent, mais illisible pour l'humain dans le fil et demande un canal parallèle ; le texte lisible passe par la Réponse existante et marche avec tous les harnais.

## Conséquences

- Le rendu est dérivé du Transcript à la lecture, rien de plus à stocker ; un harnais dont PDO ne lit pas le transcript n'a pas de composants injectés.
- Un skill seedé et verrouillé enseigne la syntaxe, livré à tous les nœuds agents (pas un Skill de toggle).
- Une dépendance externe s'ajoute au frontend, à surveiller (versions, licence).
