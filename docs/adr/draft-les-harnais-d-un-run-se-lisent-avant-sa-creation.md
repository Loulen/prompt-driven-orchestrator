# Les harnais d'un Run nomment leurs nœuds, et se lisent avant sa création

> Statut : draft (seams des nœuds par harnais et des harnais d'un pipeline, API 0.51). Vocabulaire : CONTEXT.md § « Runners », termes *Affectation*, *Refus d'Affectation*, *Harnais d'un Run*. Prolonge le draft « un clone refusé refuse le Run, par son nom » (les harnais d'une Affectation, API 0.47).

Depuis l'API 0.47, la demande d'Affectation porte tous les harnais que les nœuds d'un Run peuvent lancer, mais pas les nœuds qui les demandent. Un fournisseur de Runners qui refuse un Run faute de Runner portant l'un d'eux ne pouvait dire que « un nœud de son pipeline l'épingle », sans le nommer. Et pour nommer ce nœud avant la création (un aperçu, le formulaire New Run), une extension devait lire le fichier du pipeline dans le dossier du daemon et refaire une partie de la résolution des Agents, sans les profils : un couplage à un stockage et à un schéma que l'API ne garantit pas, et une résolution fausse dès qu'un profil entre en jeu.

Nous décidons :

- La demande d'Affectation porte, **pour chaque harnais autre que celui du Run**, les nœuds agents qui y tournent (`AssignmentRequest::harness_nodes`, harnais → `[PipelineNode { id, name }]`, dans l'ordre du pipeline, le nom absent quand le pipeline n'en donne pas). Les nœuds qui tournent sur le harnais du Run ne sont pas listés : un Runner qui n'a pas ce harnais ne porte pas le Run du tout.
- Une méthode du Host, **`pipeline_harnesses(actor, HarnessesQuery)`**, rend ces mêmes trois champs (`harness`, `harnesses`, `harness_nodes`) pour un Run qui n'existe pas encore : un pipeline de la bibliothèque, le Projet, le harnais et l'Agent que la création nommerait. **Une seule résolution** : celle de la création (`Node → Run → Projet → Défaut de l'Acteur → instance`, profils compris), appliquée pour l'Acteur qui demande. Rien n'est créé, aucun fournisseur n'est interrogé.
- La méthode **refuse ce que l'Acteur ne peut pas voir** : `pipeline` × `read` (comme `GET /pipelines/<id>`, hors Projet), puis `project` × `read` sur le Projet nommé. Un refus qui dissimule répond `404`, comme un pipeline ou un Projet inconnu ; un autre, `403` avec sa phrase. Un id qui n'est pas un nom simple de la bibliothèque est inconnu.
- Changement **additif** : un champ, une méthode au défaut neutre (`503`), des types nouveaux ; un fournisseur ou un Host d'avant compile et se comporte comme avant.

## Options écartées

- **Laisser le contrôle des Droits à l'appelant**, comme `run_names` : la méthode lit des réglages (le Défaut de l'Acteur, l'Agent du Projet) et un pipeline ; une extension qui oublie le contrôle exposerait un pipeline ou un Projet qu'une personne ne peut pas lire. Prendre l'Acteur, c'est aussi la seule façon de résoudre son Défaut.
- **Exposer le YAML du pipeline** (ou ses nœuds bruts) et laisser l'extension résoudre : c'est le couplage qu'on retire ; la résolution des profils resterait à refaire, et divergerait.
- **Ne lister que les nœuds `pin_harness`** : un nœud qui nomme son propre Agent (un profil, un choix personnalisé) lance aussi un autre harnais ; la résolution par nœud les couvre tous, comme pour `harnesses`.
- **Prendre un `NewRun` entier** : la création porte des dépôts, une entrée, des données d'extension, sans effet sur les harnais ; la requête ne prend que ce qui change la résolution.

## Conséquences

- Un fournisseur peut nommer le nœud dans son Refus d'Affectation, à la création comme dans un aperçu, avec les mêmes mots.
- Le pipeline lu est celui de la bibliothèque du daemon, au moment de l'appel, comme à la création : un pipeline modifié entre l'aperçu et la création peut changer la réponse.
- Le Projet se **nomme** : une création qui n'en nomme pas le déduit de son dépôt, un aperçu n'a pas de dépôt. Un Projet supprimé est inconnu (`404`), là où une création se lance hors Projet.
- Les profils agentiques sont lus pour la résolution sans demander `agent_profile` × `read` : l'aperçu ne livre que le harnais qu'un profil résout, comme le formulaire New Run le montre déjà.
- La validation d'un pipeline pour un Projet (*Pipeline validé*) ne filtre pas la lecture : elle règle ce qui est proposé au lancement, pas ce qu'on peut lire.
- Le Pipeline Manager, lancé à la demande, résout son propre harnais ; il n'est compté ni dans la demande ni dans l'aperçu.
