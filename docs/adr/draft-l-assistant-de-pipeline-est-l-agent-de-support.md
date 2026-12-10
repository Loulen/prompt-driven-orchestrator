# L'assistant de Pipeline est l'agent de support, sur le skill `pipeline-doctor`

> Statut : accepted (Spec « Pipeline Doctor », décision 3, CORE-536). **Remplace ADR-0048 et
> ADR-0051** (assistant de bibliothèque) ; amende ADR-0088 § 4 (qui écrit dans le brouillon
> partagé).

## Contexte

L'assistant de bibliothèque (ADR-0048, ADR-0051) était une session d'agent à part : une par
Acteur, ouverte dans un onglet « Assistant » du panneau d'info du Pipeline, avec son prompt
embarqué (`library-assistant.md`), son focus envoyé par l'interface toutes les 20 s, ses routes
`/sessions/libassist/*` pour lire et écrire le brouillon, son délai d'inactivité et son balayage.
Tout ce qu'il savait faire, l'agent de support le fait désormais avec deux pièces livrées par
la même story : le skill semé `pipeline-doctor` (décision 1, livré d'office à l'agent de support)
et `pdo pipeline draft show | save` (décision 2, voir l'ADR « Le brouillon partagé d'un Pipeline
s'écrit en ligne de commande »). Garder les deux faisait deux agents, deux prompts et deux
chemins d'écriture pour un même geste.

## Décision

1. **Le bouton de l'assistant de Pipeline** (le glyphe « agent » à gauche de `(i)`, sur le
   canevas d'un Pipeline, jamais d'un Run ni d'une version) **ouvre la fenêtre de l'agent de
   support**, pré-remplie avec `/pipeline-doctor source pipeline : <nom du Pipeline> question : `,
   le curseur à la fin. L'utilisateur finit sa question et choisit son agent comme pour toute
   ouverture ; avec un agent de support déjà ouvert, la fenêtre propose de lui poser la question.
   Le bouton n'est plus une bascule : il n'a pas d'état enfoncé.
2. **Retrait de l'assistant de bibliothèque** : l'onglet « Assistant » du panneau d'info, les
   routes `/sessions/libassist`, `/sessions/libassist/focus`, `/sessions/libassist/save` et
   `/sessions/libassist/draft` (désormais 404), le prompt `library-assistant.md`, le focus, le
   délai d'inactivité de l'assistant (réglage d'instance) et sa place dans le balayage.
3. **L'agent écrit le brouillon par la ligne de commande** : signé de l'Acteur qui l'a ouvert,
   annoncé sur les canevas comme une écriture en ligne de commande, sans version. Un humain
   enregistre la version depuis l'éditeur.

## Conséquences

- Le comportement général de l'agent de support ne change pas : une session par Acteur, ses
  Droits, son délai d'inactivité à lui.
- L'agent ne connaît plus le Pipeline par un focus : il le reçoit nommé dans la question et le
  résout lui-même (`pdo pipeline list`, puis `pdo pipeline draft show <id>`). Changer d'onglet ne
  change pas le Pipeline dont il parle.
- L'avis de brouillon de genre `assistant` disparaît : une écriture d'agent s'annonce comme une
  écriture en ligne de commande, et l'agent siège parmi les participants le temps de son
  écriture sous le nom « Agent ». L'Opération `pipeline` × `open_assistant` disparaît du
  catalogue des droits ; le genre de session `library_assistant` de l'API d'extension reste
  déclaré, jamais produit, pour ne pas casser la compilation d'une extension qui le nomme.
- Une adresse inconnue sous les chemins de l'API du daemon (`/sessions/…`, `/pipelines/…`, …)
  répond 404 au lieu de la page : une route retirée se voit comme retirée.
- Le savoir technique du prompt retiré (format YAML, arêtes, boucles, conditions) vit dans les
  `references/` du skill `pipeline-doctor`.
