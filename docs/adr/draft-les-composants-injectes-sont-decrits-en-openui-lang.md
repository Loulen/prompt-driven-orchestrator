# Les composants injectés sont décrits en OpenUI Lang, rendus par un catalogue fermé

> Statut : proposé. **Verdict du spike (CORE-466) : OpenUI confirmé**, voir « Verdict du spike » (les composants tableau et formulaire sont livrés ; les deux autres restent à livrer). Vocabulaire : CONTEXT.md, termes *Mode Chat*, *Fil*, *Composant injecté*, *Réponse*. Prolonge ADR-0028 (aucun code d'agent exécuté dans le navigateur).

Le **mode Chat** laisse l'agent placer dans son message des éléments d'interface (schéma interactif, tableau, graphe, formulaire) à la place de texte difficile à lire, surtout sur mobile. Nous décidons que l'agent les décrit en **OpenUI Lang**, dans un bloc délimité de son message, et que PDO les rend avec un **catalogue fermé de quatre composants au design Acogni** : seuls `lang-core` et `react-lang` d'OpenUI sont repris, pas sa bibliothèque d'UI, dont le design n'est pas le nôtre. Ce qui n'est pas reconnu (bloc invalide, composant hors catalogue) reste affiché en texte. L'agent n'écrit jamais de HTML ni de JS, comme pour ADR-0028. Une action de l'humain devient une **Réponse en texte lisible**, visible comme bulle de la personne dans le fil.

Le but est de ne pas réinventer le parseur, la validation et la génération du prompt à partir du catalogue, et d'accepter une dépendance (MIT) pour cela.

## Chaque composant a aussi son Artefact live

Un composant ne s'affiche que dans le mode Chat. Le skill demande donc à l'agent de publier aussi chaque composant comme **Artefact live** (la même description OpenUI, rendue par le même catalogue dans la vue du Run), pour que la personne en mode Canvas le voie. C'est une consigne du skill, jamais une exigence : ADR-0089 garde l'Artefact live hors du contrat d'un Node.

## Le skill est livré à tous les nœuds agents

Le skill est court (« pour expliquer quelque chose à la personne, préfère un composant injecté ; chaque composant a aussi son Artefact live ») et livré à tous les nœuds agents, sans opt-in : l'agent doit connaître la syntaxe pour qu'un composant apparaisse sans réglage. Le coût en contexte reste borné par sa brièveté ; la gamme exacte est fixée par le spike.

## Le spike décide

Nous n'avons pas pu vérifier la grammaire, la gestion des actions et les charts d'OpenUI ; les gains de tokens publiés viennent du vendeur. Le premier ticket prouve, sur les quatre composants avec nos tokens de design et un vrai agent, que (1) le rendu tient, (2) l'agent écrit la syntaxe de façon fiable à partir d'un skill, (3) un bloc invalide ou partiel dégrade en texte sans casser le fil. S'il échoue sur l'un des trois, on bascule sur la spec JSON ci-dessous et l'on réécrit cet ADR.

## Verdict du spike (CORE-466) : OpenUI confirmé

Mesuré sur le composant tableau, avec `@openuidev/lang-core` et `@openuidev/react-lang` 1.2.1 (MIT) seuls, sans la bibliothèque d'UI d'OpenUI ni dépendance de plus que `zod` (pair requis de `react-lang`). Le critère 2 est mesuré sur un échantillon petit : le FP agentique le rejoue avec un vrai agent.

1. **Le rendu tient.** Le bloc `openui` d'un message est extrait (`splitInjectedBlocks`), validé par le parseur contre le catalogue fermé (`createParser`, `isRenderable`), puis rendu par `Renderer` avec notre composant `Table` (tokens Acogni, tri au clic sur un en-tête, défilement horizontal en viewport téléphone). Aucun HTML ni JS de l'agent n'est interprété : le test fournit une balise `<img onerror>` et vérifie qu'aucun élément n'est créé.
2. **L'agent écrit la syntaxe de façon fiable.** Le guide généré par `library.prompt()` pèse 2 474 caractères pour un composant. Quatre agents du plus petit modèle (Haiku), n'ayant lu que ce guide, ont écrit chacun un tableau valide du premier coup (4 sur 4 : colonnes de texte et de nombres, guillemet échappé, phrases avec virgules et apostrophes, message sans texte autour). Un cinquième agent a refusé d'inventer des données : ce n'est pas un échec de syntaxe, il n'est pas compté.
3. **La dégradation est sans casse.** Un bloc invalide (`type-mismatch`), hors catalogue (`unknown-component`), partiel (message en cours de flux, `incomplete`), sans `root`, une fence jamais fermée ou une autre fence restent affichés en texte tel que l'agent l'a écrit, le texte autour et le reste du fil intacts (tests de `MessageBody`).

Coût : `react-lang` pèse 53 Ko et `lang-core` 195 Ko non minifiés (`dist/index.mjs`), tous deux dans le bundle principal à ce stade (le chargement différé du rendu est une optimisation possible, non faite).

Décisions de format prises par le spike : le bloc est une fence Markdown étiquetée `openui` (le texte autour reste du Markdown) ; le parseur est permissif, donc PDO n'affiche en composant que ce qui se parse **sans aucune erreur** et sans référence non résolue ; le catalogue grandit composant par composant (tickets suivants), en `defineComponent` avec un schéma Zod. Le repli sur la spec JSON n'est pas déclenché.

## Composant Architecture (CORE-469)

Le schéma interactif est un seul composant `Architecture` : groupes imbriqués, nœuds (titre, description, puces, badges, statut), arêtes typées (appel, événement, retour, optionnel) avec libellé, légende, détail au clic. L'agent donne la structure, jamais de coordonnées : PDO calcule la mise en page (`layoutArchitecture`, fonction pure : colonnes par plus long chemin, groupes imbriqués, courbes). **Aucune bibliothèque de mise en page** : elkjs n'a pas été retenu (poids et API non vérifiés pour un besoin de quelques dizaines de boîtes) ; le repli sur l'Architecture D3 n'est pas déclenché. Limites assumées : pas d'optimisation des croisements d'arêtes, ni de couloirs, nœuds numérotés ou forme « décision » (deuxième niveau du design). Un clic sur une partie n'envoie rien : « Ask about » préremplit la Réponse (`askAboutText`) via un contexte fourni par le seul mode Chat, et le bouton est absent quand la saisie n'est pas offerte.

## Composant graphe (CORE-470)

Un seul composant `Chart(kind, labels, series, title?)` porte les quatre types (`bar`, `line`, `pie`, `scatter`), dessiné par `recharts` (déjà dépendance) aux couleurs des tokens. Les séries sont des objets `{name, values}` (le parseur OpenUI les accepte). La légende est du HTML sous le tracé ; les valeurs, en tableau HTML, s'ouvrent par « Show the values » dans l'en-tête du cadre (design validé du second lot, CORE-482), lisibles sans survol sur téléphone. Des données vides, de longueur inégale, non numériques, un secteur négatif ou plus de 6 séries ne se dessinent pas : le bloc reste en texte (`isDrawable`).

## Livraison du skill et Artefact live (CORE-467)

Le skill seedé s'appelle `pdo-components` (dossier « PDO », verrouillé). Il n'est pas lié à un toggle : au lancement de chaque nœud agent, le daemon l'ajoute aux skills actifs (`with_always_delivered`), sans opt-in et sans toucher au préambule de base. L'Artefact live d'un composant est un fichier Markdown de `live/` qui contient le même bloc `openui` : aucun nouveau type de port, le visualiseur d'artefact et le fil rendent par le catalogue tout Markdown qui porte un bloc `openui` ; le fil n'affiche que ces Artefacts live-là, les autres n'étant listés que dans les Files (CORE-490).

## L'Artefact live devient la seule écriture (CORE-460, second lot)

Retour d'usage : dans le terminal, un bloc `openui` écrit dans un message s'affiche brut, et la double écriture (message et fichier) dépend de la discipline de l'agent. PDO ne peut pas réécrire ce que le terminal du harnais imprime. Nous décidons donc que l'agent écrit sa description **seulement** dans un fichier Markdown de `live/` : le terminal montre l'écriture du fichier, le fil du mode Chat rend le composant **à l'endroit de cette écriture** (une mise à jour du fichier met à jour le composant en place), le mode Canvas le lit dans les Artefacts live du nœud. Cela remplace la section « Chaque composant a aussi son Artefact live » : il n'y a plus deux écritures. Un bloc écrit dans un message reste rendu (Runs antérieurs, agent qui n'a pas lu le skill), sans être enseigné. Écarté : un Artefact live HTML « interprété », qui ferait écrire du HTML à l'agent ou demanderait un rendu côté daemon, alors que le catalogue rend déjà le Markdown.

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
