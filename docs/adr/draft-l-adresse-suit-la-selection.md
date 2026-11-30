# L'adresse suit la Sélection, en push

> Statut : accepted (grilling CORE-374). Vocabulaire : CONTEXT.md, termes *Sélection*, *Lien profond vers un Pipeline*.

L'interface effaçait `#/runs/<id>` de l'adresse dès l'ouverture du Run (« l'app ne garde aucun Run dans son URL »), et un Pipeline n'avait pas d'adresse : rien à partager, et « Précédent » ne défaisait pas une ouverture. Deux surlignages vivaient côte à côte (le Run sélectionné et l'onglet actif), et la Présence restait sur un Run qu'on ne regardait plus.

Nous décidons que la **Sélection est l'onglet actif du canvas**, et que **l'adresse la dit toujours** : ouvrir un Run, un Pipeline ou une vue d'extension **pousse** une entrée d'historique, « Précédent » rend la Sélection d'avant, et l'adresse nue est l'accueil. Le Pipeline gagne `#/pipelines/<portée>/<id>` : la portée fait partie de l'adresse, parce qu'un Pipeline de bibliothèque et un Pipeline de dépôt peuvent partager un id. La Présence suit la Sélection : ouvrir un Pipeline fait quitter le Run.

## Options écartées

- **Replace au lieu de push** : l'adresse se partage, mais « Précédent » sort de l'application au lieu de défaire une ouverture, ce qui était la plainte d'origine.
- **Surlignage seul** (la Présence garde l'ancien Run) : laisse les autres Acteurs voir quelqu'un « sur » un Run qu'il ne regarde plus.
- **`#/pipelines/<id>` sans portée** : ambigu dès qu'un même id existe en bibliothèque et en dépôt.
