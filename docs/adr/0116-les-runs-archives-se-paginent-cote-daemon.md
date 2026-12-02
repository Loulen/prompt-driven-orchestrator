# Les Runs archivés se chargent à la demande, paginés et filtrés par le daemon

> Statut : accepted (grilling CORE-374). Vocabulaire : CONTEXT.md, termes *Archivés à la demande*, *Filtre de la liste des Runs*, *Recherche de Runs*.

`GET /runs` rendait tous les Runs, archivés compris (763 kB mesurés pour 1000 Runs), et l'interface les filtrait. Les archivés croissent sans fin, alors qu'on les consulte rarement.

Nous décidons que la liste ne charge que les Runs non archivés, et que la section « Archived » demande les siens **à son ouverture, par pages de 50**, triés par **date d'archivage** décroissante. Le daemon enregistre donc cette date (un Run archivé avant retombe sur sa fin). Le Filtre de la liste et la Recherche de Runs partent dans la requête des archivés : filtrer côté client des pages déjà chargées donnerait des pages presque vides sur un filtre étroit. La recherche est floue, avec **le même algorithme** dans l'interface et dans le daemon, gardé identique par un jeu de cas partagé.

Sur le fil : `GET /runs` exclut les archivés par défaut, `archived=only` les rend seuls et paginés
(`offset`, `limit`), le total avant la page dans `X-Total-Count` ; le filtre et la recherche passent
en paramètres (`project`, `pipeline`, `launched_by` répétables, `date_from`/`date_to` calculés par le
navigateur, `q`). Une ligne active dont le parent est archivé reçoit son nom et son statut
(`parent_name`, `parent_status`), pour garder le lien vers lui sans charger les archivés.

## Options écartées

- **Cache client à rafraîchissement adaptatif** (1 ou 5 min selon le temps de réponse) : les pushes du flux d'événements tiennent déjà la liste à jour ; le coût venait des archivés, pas de la fréquence.
- **Tri sur la fin du Run, filtres côté client** : aucun nouvel état, mais l'ordre ne dit pas « récemment archivé » et un filtre étroit vide les pages.
- **Recherche par sous-chaîne côté daemon** : plus simple, mais une même saisie trouverait des Runs différents dans les deux sections.
