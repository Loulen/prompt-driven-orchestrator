# Le Run sans dépôt, choisi au lancement

> Statut : accepted (grilling CORE-375). Vocabulaire : CONTEXT.md § « Multi-repo par Run », termes *Run sans dépôt*, *Racine des Runs*. Amende ADR-0033 (un dépôt reste obligatoire à l'écriture, sauf pour un Run qui demande explicitement à ne pas en avoir). Amendé par ADR draft-une-session-hors-pipeline-est-un-run : un Run sans dépôt s'affecte à un Runner fourni, et un Run de session peut n'avoir aucun Projet.

Certains Pipelines (une veille, un rapport) n'ont besoin d'aucun checkout, et ADR-0033 interdit qu'un Run tombe en silence sur le cwd du daemon. Nous ouvrons un mode explicite : un Run peut être lancé **sans dépôt**, par choix au lancement, dans un **Projet obligatoire** qui porte ses Droits. Ses nœuds travaillent dans un dossier `work/` du Run, sous la Racine des Runs, sans branche, commit, livraison ni Review : seuls restent ses artefacts. Le repli de lecture sur le cwd du daemon reste interdit à l'écriture : l'absence de dépôt est demandée, jamais déduite.

## Options écartées

- **Déclaré par le Pipeline** : écarté au grilling ; le même Pipeline peut servir avec ou sans dépôt, et le choix revient à qui lance.
- **Hors Projet** : un Run sans dépôt n'aurait alors aucun Projet pour juger ses Droits.
