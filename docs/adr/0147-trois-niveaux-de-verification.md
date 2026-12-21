# Trois niveaux de vérification, une seule commande

> Statut : accepted (grilling du 2026-12-19, CORE-551, CORE-556, CORE-571). Remplace les cibles
> `fast`, `scoped`, `gate` et `e2e` et les trois gates de l'ADR-0094 pour ce qu'elles lancent et
> quand. Numéro attribué à la fusion vers `main` (ADR-0095).

## Contexte

Un agent qui modifiait le core attendait 10 à 50 min à chaque `make scoped`, plusieurs fois par
Run : un crate central entraînait les tests de tous ses dépendants (6 476 tests sur 35 binaires
pour un champ optionnel), un CHANGELOG modifié lançait les tests du crate qui l'embarque, tout
diff du front lançait toute la suite vitest, les étapes continuaient après un échec (une erreur
TypeScript faisait échouer nextest et clippy en cascade), et une correction d'une ligne rejouait
tout. `make gate` (30 à 57 min) repassait sur le même commit à chaque nœud qui la lançait. Sur un
Run de 424 min, `make scoped` a pris environ 4 h 20.

## Décision

1. Une seule commande, `make test SCOPE=<niveau>`, à trois niveaux. Les cibles `fast`, `scoped`,
   `gate` et `e2e` disparaissent.
   - **UNIT** (défaut) : format et contrôles structurels, typecheck et lint du front si le front
     est touché, tests des seuls crates touchés, `vitest related` sur les fichiers touchés, tests
     des scripts touchés. Lancé par l'implémenteur, à chaque cycle.
   - **INTEGRATION** : UNIT, plus types exportés, `cargo check` et clippy, puis les tests des
     crates touchés **et de leurs dépendants**, doctests compris. Une fois par ticket, sur son SHA
     final, avant qu'il entre dans la branche d'intégration.
   - **FULL** : tout ce que déclare `.github/workflows/ci.yml`, E2E compris. Une fois par story,
     avant la fusion vers `main` : c'est la CI de la PR vers `main` qui la lance (dépôt public,
     minutes gratuites).
2. La base du diff est la branche dont le Run est parti, que le core donne au nœud ; `BASE=` la
   remplace.
3. Les étapes vont de la moins chère à la plus chère et **s'arrêtent à la première en échec**.
   Dans une étape, l'outil liste tous ses échecs (nextest sans fail-fast), pour qu'une passe suffise
   à les corriger.
4. **UNIT est incrémental** : il retient sa dernière passe et ne relance que les étapes échouées et
   celles que le nouveau delta touche. **INTEGRATION et FULL se souviennent d'un SHA vert** (arbre
   propre, même toolchain) et répondent aussitôt sur ce SHA. Un delta limité à de la documentation
   non embarquée s'arrête aux contrôles structurels, quel que soit le niveau.
5. L'oubli de `CONTRACT_MINOR` quand le diff touche l'API d'extension est refusé dès UNIT.

Ce qu'un ticket ne vérifie plus avant d'entrer dans la branche d'intégration : les crates sans lien
avec son diff, les tests vitest non liés à ses fichiers, les E2E. Ils sont rattrapés par FULL, sur
la PR vers `main`, avant toute release.

## Alternatives écartées

- **Garder les tests des dépendants dans la boucle de l'implémenteur** : c'est le coût de départ.
- **Dépendants à profondeur 1** : arbitraire ; un dépendant indirect casse aussi.
- **Relance explicite `RERUN=failed`** : l'agent doit savoir quoi relancer ; la mémoire de la
  dernière passe le calcule.
- **Mémoire de la gate dans une note git** : partagée entre clones, mais un nœud n'a besoin que de
  la mémoire de son propre arbre de travail.
- **Garder `fast`, `scoped` et `gate` comme alias** : les consignes versionnées avec le dépôt
  changent dans le même commit ; un alias ferait coexister deux vocabulaires.
