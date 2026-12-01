# Une contribution d'Extension peut déclarer son défaut masqué

> Statut : accepted (story CORE-389). Vocabulaire : CONTEXT.md § *Élément masquable*, *Apparence*.
> Amende la règle « une contribution d'Extension est affichée par défaut, sans exception » posée
> avec les Éléments masquables ; s'appuie sur ADR-0096 (seuls les écarts aux défauts sont
> enregistrés).

## Contexte

Une contribution d'Extension posée à un emplacement masquable (`run/item`, `run/item/people`,
`run/info`, `marker/item`, `trigger/item`, `pipeline/item`) est un Élément masquable : un switch
de Settings › Appearance la cache. Jusqu'ici elle était toujours affichée par défaut ; seul le
core avait une table de défauts. Une extension ne pouvait donc pas livrer une information
secondaire, disponible mais discrète, sans charger chaque ligne pour tous ceux qui ne vont
jamais dans Settings.

## Décision

Une contribution déclare `hidden_by_default` (booléen du contrat d'extension, absent du fil
quand il est faux ; ajout mineur de l'API). Son défaut est alors « masqué » : il remplace, pour
cet élément, le « affiché par défaut » des contributions d'Extension. Il se comporte en tout
point comme un défaut du core : un écart de l'utilisateur reste un écart, « Reset to defaults »
y revient, Settings › Appearance le montre comme défaut, et la hauteur des lignes et des cartes
se calcule depuis l'Apparence et ces défauts, jamais depuis les données d'une entité.

Hors d'un emplacement masquable (`statusbar` compris), la déclaration est ignorée, comme les
autres attributs de contribution qui n'ont pas de sens à leur emplacement (`counter`, `rank`).
Elle ne rend aucun nouvel emplacement masquable.

## Options écartées

- **Refuser l'extension qui déclare le défaut hors d'un emplacement masquable** : plus strict,
  mais sans précédent dans l'API, et un emplacement qui deviendrait masquable plus tard ferait
  changer le verdict.
- **`shown_by_default: Option<bool>`** : deux façons de dire « affiché », pour aucun besoin.

## Conséquence

Comme le défaut n'est pas enregistré (ADR-0096), une extension qui change de défaut d'une
version à l'autre change l'affichage de quiconque n'a pas fait d'écart sur cet élément.
