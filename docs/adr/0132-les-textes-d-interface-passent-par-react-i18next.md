# Les Textes d'interface passent par react-i18next, un Fichier de textes par module du front

> Statut : accepted (grilling CORE-279 du 2026-12-03). Numéro attribué
> à la fusion vers `main` (ADR-0095). Vocabulaire : CONTEXT.md § *Texte d'interface*, *Fichier de
> textes*, *Langue d'interface*. S'appuie sur ADR-0096 pour la direction de la préférence de langue.

## Contexte

Tous les Textes d'interface du core sont écrits en dur, en anglais, dans les composants React. On
veut proposer PDO en français plus tard, ce qui demande de sortir ces textes du code. Le choix de
la bibliothèque, de la forme des clés et du découpage des fichiers engage chaque écran migré
ensuite : le changer après une migration large coûte une réécriture de toute l'interface.

## Décision

1. **Bibliothèque : i18next + react-i18next** (vérifiés le 2026-12-03 : i18next 27.2, react-i18next
   18.0, compatibles React 19 et TypeScript 6). Les ressources sont **embarquées dans le bundle**
   (imports statiques, aucun chargement HTTP) : l'interface n'attend jamais ses textes.
2. **Clés sémantiques** : une clé dit le rôle du texte (`daemon.disconnected`), pas sa rédaction.
   Les clés sont **typées** : un appel à une clé inexistante ne compile pas.
3. **Un Fichier de textes par module du front et par langue** (`frontend/src/i18n/locales/<langue>/<module>.json`,
   le module étant le dossier de premier niveau de `frontend/src`), plus un fichier `common` pour
   les mots partagés. PDO fait travailler beaucoup de Runs en parallèle : un fichier unique par
   langue serait touché par chaque changement d'interface et deviendrait un point chaud de
   conflits de merge.
4. **L'anglais est la langue par défaut et le repli.** Une clé absente s'affiche brute (et avertit
   en développement) : l'erreur se voit en revue et en test agentique au lieu d'un texte vide.
5. **Les tests voient les vrais textes anglais** : le setup de test initialise i18next avec les
   ressources `en`, de façon synchrone. Les assertions existantes sur le texte affiché restent
   valides et continuent de vérifier ce que lit l'utilisateur.
6. **Direction pour la langue choisie** (non livrée tant qu'il n'y a qu'une langue) : la Langue
   d'interface sera une préférence de l'Acteur gardée par le daemon, comme l'Apparence
   (ADR-0096), avec une copie dans le navigateur pour le premier affichage. La langue du
   navigateur ne décide pas.
7. **Hors périmètre** : les Extensions (`@pdo/extension-ui` est une API publique semver ; leur
   accès à la langue sera une décision à part) et les messages renvoyés par le daemon.

Convention au quotidien (où ranger un texte, nommer la clé, pluriel, interpolation, clé absente,
test de parité) : [docs/reference/i18n.md](../reference/i18n.md).

## Alternatives écartées

- **Lingui** : extraction des messages par macro, qui ajoute babel-plugin-macros ou un plugin de
  build à une chaîne Vite aujourd'hui sans Babel.
- **react-intl (FormatJS)** : ICU natif, mais API plus verbeuse et typage des clés à construire.
- **Système maison** : zéro dépendance, mais pluriels, interpolation, repli et changement de
  langue à réécrire et à maintenir.
- **Texte anglais comme clé** : lisible dans le code, mais toute retouche de l'anglais rend
  orphelines ses traductions.
- **Un seul fichier par langue** : plus simple au départ, mais conflits de merge à chaque Run
  qui touche l'interface (voir point 3).
- **Tests en mode clés (`cimode`)** : indépendants de la rédaction anglaise, mais imposent de
  réécrire les tests de chaque écran migré et ne vérifient plus le texte réellement affiché.
