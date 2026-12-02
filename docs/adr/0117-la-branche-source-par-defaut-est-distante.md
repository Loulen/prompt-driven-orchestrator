# La branche source par défaut est la branche distante, fixable par dépôt d'un Projet

> Statut : accepted (grilling CORE-375). Vocabulaire : CONTEXT.md § « Repo cible », terme *Branche source* ; § « Projet », terme *Rôle de dépôt*. Amende ADR-0070 (la coupe sur la branche par défaut est précédée d'un fetch).

Le formulaire proposait la branche `main` **locale**, et le serveur coupait sur le HEAD local : un Run partait souvent de plusieurs commits en retard (« 4↓ »), et une Review comparait à une base périmée. Nous décidons qu'à défaut d'une branche choisie, la branche source est celle que le dépôt fixe dans le Projet du Run, sinon la **branche par défaut du remote** (`origin/HEAD`), une réf de suivi, récupérée par un fetch avant la coupe, comme pour un Trigger. Sans remote, le HEAD local, signalé. Une branche choisie par la personne reste coupée telle quelle, sans fetch implicite (ADR-0070 inchangé sur ce point). La Review prend la même branche distante comme référence par défaut, au moment de la Review.

## Options écartées

- **`origin/main` en dur** : faux pour un dépôt en `master` ou `develop`.
- **Fast-forward de la branche locale** : PDO ne modifie jamais une branche locale sans geste (ADR-0070).
