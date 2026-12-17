# Un mount de port sert l'app d'un Run à sa propre origine, derrière la session PDO

> Statut : accepted (grilling CORE-325). Amende ADR-0066 (un Page mount n'est plus seulement un
> répertoire servi à l'origine du daemon). Vocabulaire : CONTEXT.md § « Page mount ».

## Contexte

Faute de moyen de montrer une app qui tourne (une instance de recette), chaque node de recette
bricole un proxy de réécriture sous préfixe, ou une route nginx publique `/<x>/<port>/`. Mesuré sur
33 Runs du 13/11 au 11/12 (rétro du 14/12) : apps à chemins absolus cassées sous préfixe, boucle de
connexion, 502 dès que le Run tourne sur un Runner distant, et une app de recette joignable par
n'importe qui sur Internet avec les mots de passe des personas de test. Le 17/12, la personne qui
recette une app sur le Runner `aws-2` n'a ni clé SSH ni accès AWS : il lui faut un lien PDO.

## Décision

1. **Mount de port** : `pdo page mount <nom> --port <port>` lie un nom au port d'écoute d'une app
   **en loopback de la machine où tourne la session** (le Runner du Run, ou le daemon hors Run).
   Jamais un hôte arbitraire : le proxy ne doit pas devenir un pont vers le réseau du daemon ou du
   Runner.
2. **Le trafic vers un Runner passe par le lien qu'il a déjà ouvert** : un nouveau flux du contrat
   Runner (ouvrir un port, octets, fermer), comme les flux de terminal. Le Runner se connecte en
   local ; le daemon fait HTTP et WebSocket par-dessus. Le contrat est au core, l'extension qui
   transporte les trames ne les lit pas (ADR-0114) : aucun seam d'extension, une montée de version
   du protocole Runner. Le mount suit le Runner courant du Run à chaque connexion.
3. **Une origine par mount de port** : `<nom>.<Pages domain>`. Une app à chemins absolus marche sans
   réécriture, et son script ne voit pas la session PDO. Le daemon aiguille par `Host` : une requête
   vers un sous-domaine de pages n'atteint jamais l'API de PDO. Les mounts de répertoire restent
   sous `/pages/<nom>/` à l'origine du daemon.
4. **Pages domain** : réglage d'instance, `stored -> env -> défaut`, le défaut déduit de la Public
   URL (`pages.<hôte>`, `pages.localhost` pour un daemon local). Il suppose un DNS et un certificat
   wildcard ; PDO ne les vérifie pas et le dit (aide du réglage, sortie de `pdo page mount`).
5. **Accès** : la lecture du mount (`page_mount` × `read` dans son Projet). PDO, qui a la session,
   émet un ticket à usage unique (60 s) et redirige vers l'origine du mount, qui l'échange contre son
   propre cookie, opaque, host-only, 8 h. Le daemon re-juge les Droits de ce cookie (cache court) :
   démonter le mount ou retirer un Droit coupe l'accès sans attendre l'expiration. Le cookie posé
   est vérifié avant l'app (`/__pdo/check`) : un navigateur qui ne l'a pas gardé (cadre d'un autre
   site, comme `localhost` pour `*.pages.localhost`) lit une page qui ouvre l'app dans son propre
   onglet, au lieu de boucler par PDO. Ce lien demande `allow-popups` dans le sandbox de l'iframe.
6. **Garde same-site** : le sous-domaine d'un mount est same-site avec PDO, son script peut donc
   envoyer des requêtes avec le cookie de session. À l'origine de PDO, une requête qui n'est ni GET
   ni HEAD et vient d'un autre site ou d'un site voisin (`Sec-Fetch-Site`, à défaut `Origin`) est
   refusée.

7. **Encadrement par PDO seul** : PDO montre un mount de port dans un onglet, dans une iframe
   sandboxée sans navigation du haut. Le proxy remplace `X-Frame-Options` et la directive
   `frame-ancestors` des réponses de l'app par `frame-ancestors <origine de PDO>` : une app qui
   refuse l'encadrement s'affiche quand même dans PDO, et aucun autre site, mount voisin compris,
   ne peut l'encadrer. Seul en-tête de réponse réécrit ; le contenu ne l'est jamais. Un fournisseur
   d'identité externe garde ses propres en-têtes : « Ouvrir dans un nouvel onglet » reste la sortie.

## Alternatives écartées

- **Proxy sous préfixe `/pages/<nom>/`** : il faut réécrire HTML, JS et redirections ; les essais
  des Runs ont buté sur des template literals non réécrits, une redirection OAuth réécrite à tort
  et un bouton qui sortait du préfixe, invisible aux tests qui servaient l'app à la racine.
- **`--upstream <URL>` libre** : plus général, mais un proxy vers toute adresse joignable du VPC.
- **Une trame par requête HTTP** (le relais `AgentCall` retourné) : ni WebSocket ni streaming, et
  une réponse bornée à la taille d'une trame.
- **Le tunnel porté par l'extension des Runners** : un seam de plus, alors que le core tient déjà les
  deux bouts du contrat.
- **Cookie signé sans état** : rien à stocker, mais un démontage ou un Droit retiré n'agirait qu'à
  l'expiration.
- **Laisser les en-têtes d'encadrement de l'app** : fidèle à la prod, mais une app qui refuse
  l'iframe ne s'ouvre qu'hors de PDO, sans son guide.
- **Passer aussi les mounts de répertoire en sous-domaine** : un seul modèle, mais une migration des
  liens et le wildcard exigé de toute instance, pour un risque que personne n'a mesuré.

## Conséquences

- Une instance qui sert des mounts de port a un DNS et un certificat wildcard `*.<Pages domain>`
  (une fois, par l'administrateur), et son reverse proxy transmet le `Host`.
- Les routes publiques qui exposaient un port sans auth deviennent inutiles et sont retirées.
- Le flux partage le lien du Runner avec le trafic de contrôle du Run : il est borné (taille des
  morceaux, connexions simultanées par mount).
