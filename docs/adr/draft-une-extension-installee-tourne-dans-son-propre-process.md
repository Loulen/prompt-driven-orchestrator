# Une extension installée à chaud tourne dans son propre process, sans bac à sable

> Statut : accepted (grilling du 2026-12-04, story CORE-451 « marketplace d'extensions »).
> Revient sur l'alternative « chargement à l'exécution » qu'ADR-0081 reportait : le besoin d'un
> tiers est là (deux sources d'extensions à composer sur une instance).

Une extension qu'on installe sur une instance en marche est un **exécutable séparé**, un par
extension, que le daemon lance, surveille et relance. Le daemon lui parle par un protocole local
qui porte les hooks d'ADR-0081, et l'extension rappelle l'Hôte par ce même protocole. Le front
ne change pas : ses bundles se chargent déjà à l'exécution. Les extensions compilées
(`main_with(extensions)`) restent possibles et coexistent avec les extensions installées.

Les hooks d'ADR-0081 sont calqués sur les webhooks de Kubernetes, qui sont déjà des appels hors
processus : on va au bout de cette idée. C'est aussi le modèle de Terraform, Vault et Grafana
(go-plugin), où chaque plugin est un sous-process. Une extension écrite contre le trait Rust se
porte en changeant son `main`, et une extension qui plante ne fait pas tomber le daemon.

Quatre règles viennent avec ce choix :

- **Le lien est privé.** Le daemon crée le canal et le remet au process qu'il lance, avec un
  secret propre à l'extension ; l'extension n'écoute sur aucun port. Sans cela un process local
  pourrait se faire passer pour une extension de droits, ou appeler l'Hôte au nom d'un autre.
- **Le protocole est HTTP et JSON** dans les deux sens. Les routes d'une extension sont déjà du
  HTTP : le daemon les relaie telles quelles, flux et WebSocket compris, et les hooks comme
  l'Hôte empruntent la même voie. gRPC aurait demandé de relayer les routes à côté ; un tuyau
  stdin/stdout aurait obligé à y réinventer HTTP.
- **Une seule Version de contrat**, distincte du semver de la crate Rust, couvre le protocole,
  les Emplacements d'UI et le module partagé. Elle n'est rompue que par un retrait, un renommage
  ou un changement de sens. Une extension figée, construite une fois contre chaque majeure
  vivante, rejoue ses hooks et affiche son écran dans la suite de tests du core : c'est elle qui
  dit si un changement est une rupture, pas un jugement.
- **Deux extensions ne se parlent jamais en direct.** Celle qui a besoin d'une autre nommément
  passe par l'Hôte, qui relaie. L'appelante ignore si l'autre est compilée ou installée, ce qui
  permet à une Distribution de migrer ses extensions une par une. C'est ce que fait VS Code entre
  deux hôtes d'extensions (des commandes routées, aux paramètres sérialisés).

## Considered Options

- **WASM (wasmtime + WIT, le choix de Zed)** : un seul artefact multiplateforme et un vrai bac à
  sable. Écarté parce que les extensions réelles ont besoin de SQLite, du réseau sortant, d'un
  CRDT et de routes HTTP. Il faudrait une porte WIT par besoin, ce qui revient
  à réécrire l'essentiel des extensions existantes. Le bac à sable ne couvre pas non plus le
  risque principal : une extension répond à l'identité et à l'autorisation et lit les Runs par
  l'Hôte, en WASM comme ailleurs.
- **Recompiler sur l'instance** : peu de code côté core, mais redémarrage, toolchain Rust sur le
  serveur, et pas de livraison sans le code source.
- **Un seul process hôte pour toutes les extensions (VS Code)** : moins de RAM, mais une
  extension qui plante fait tomber toutes les autres. Une extension Rust native ne coûte pas un
  runtime JS : un process par extension est abordable.
- **Bibliothèque dynamique (`dlopen`)** : l'ABI Rust n'est pas stable, et un plantage emporte le
  daemon.

## Consequences

- **Pas de bac à sable de l'OS.** L'extension tourne avec les droits du daemon. Une instance
  hébergée est une VM dédiée à PDO, et en local la personne qui lance PDO le confine si elle le
  veut. La confiance repose sur qui installe (une Opération hors Projet) et sur les sources
  qu'il choisit.
- Une extension en panne ou muette au-delà du délai d'un hook répond comme ADR-0081 le prévoit :
  `authorize` refuse, les autres hooks prennent leur défaut neutre.
- Un auteur publie un exécutable par plateforme.
- Mesuré le 2026-12-04 sur une instance Linux : un process Rust minimal (HTTP et SQLite) occupe
  environ 5 Mo, contre 43 Mo pour un process Node vide ; un aller-retour de hook, lecture de base
  comprise, prend 0,16 ms en médiane. Les raisons qui font tenir toutes les extensions de VS Code
  dans un seul process (création de process sous Windows, mémoire d'un moteur JS par process,
  miroir de l'état de l'éditeur vers chaque hôte) ne s'appliquent pas ici.
- Fournir des Runners reste réservé aux extensions compilées. Le transport d'un fournisseur
  tourne aussi dans le processus `pdo runner`, sur une autre machine, sans daemon pour y
  installer ni surveiller une extension : il faudrait y porter tout le mécanisme. Une extension
  installée garde ses hooks sur les Runs, quel que soit le Runner qui les exécute.
- Un agent d'un Run non sandboxé tourne sous le même utilisateur que le daemon et lit déjà les
  données des extensions sur le disque. Le canal privé n'y change rien, dans un sens comme dans
  l'autre.

## La forme du canal (arrêtée avec la première pièce installable)

Le canal est du **HTTP/JSON sur des sockets Unix**, dans un dossier privé du daemon (mode `0700`).
Il n'ouvre aucun port TCP.

- **Un socket par extension, créé par le daemon.** Le daemon crée et lie le socket d'écoute, puis
  le passe au process comme descripteur 3 (`LISTEN_FD`), comme le fait systemd. L'extension ne choisit
  ni chemin ni port, et le socket existe avant son premier octet : le daemon peut déjà lui
  parler, sans course à l'ouverture.
- **Un secret par extension** (`PDO_EXTENSION_SECRET`, en-tête `x-pdo-extension-secret`,
  comparé en temps constant) accompagne chaque appel, dans les deux sens. Le dossier privé garde
  les autres utilisateurs de la machine dehors ; le secret sépare les extensions entre elles.
- **Un socket partagé pour l'Hôte** (`PDO_EXTENSION_HOST_SOCKET`) : l'extension y rappelle
  le daemon, et c'est le secret qui dit qui appelle (`GET /whoami`). Une extension ne peut
  donc pas appeler l'Hôte au nom d'une autre.
- **Démarrage en deux temps.** `GET /_pdo/handshake` rend le manifeste, les emplacements d'UI, les
  verbes de CLI, les routes et la version du canal. Le daemon les valide (id libre, version de
  contrat compatible), puis `POST /_pdo/start` donne le dossier de données. Une extension
  refusée n'a rien écrit nulle part.
- **Relais des routes.** `/ext/<id>/…` est transmis sans le préfixe, en-têtes et corps en flux
  inchangés, WebSocket compris (le daemon tunnelle l'upgrade). L'Acteur résolu par le daemon
  voyage en JSON dans `x-pdo-actor`, l'URI d'origine dans `x-pdo-original-uri` : l'extension ne
  réidentifie personne. Process arrêté : `502 extension_unavailable`.
- **L'Hôte, un appel JSON par méthode.** L'extension envoie `POST /host/call` au socket de l'Hôte
  avec son secret, un `HostCall` (`{"method": …, "args": …}`) ; le daemon exécute la méthode sur
  l'Hôte de l'extension que le secret désigne. Aucun champ ne dit « qui appelle », donc une
  extension ne peut pas agir sous l'id d'une autre. Les appels sont bloquants côté extension
  (comme les méthodes synchrones d'un Hôte compilé) ; les méthodes qui rendent un futur
  s'exécutent sur un thread bloquant. Daemon qui s'arrête ou extension retirée : `authorize`
  refuse, les futurs répondent `503`, les lectures ne répondent rien.
- **Appel entre Extensions.** L'appelante demande à l'Hôte (`call_extension`) ; le daemon appelle
  le hook `on_call` de l'appelée (`POST /_pdo/call` si elle est installée) en lui donnant l'id de
  l'appelante, nommé par le core. Absente, inconnue ou en échec : un refus typé.
- **Vie du process.** Le daemon garde le tube stdin de l'enfant ; il le ferme pour demander
  l'arrêt, et le kit d'extension sort à la fin du flux. Un daemon qui meurt, même de force,
  emporte donc ses extensions sans orphelin.
- **Plateformes.** Linux et macOS, les deux cibles de distribution. Windows n'est pas pris
  en charge : il faudrait des tubes nommés à la place des sockets Unix et une autre remise du
  descripteur d'écoute. Le choix n'enferme pas : le contenu du canal (HTTP/JSON, ces en-têtes)
  ne dépend pas du transport.

Le **kit d'extension** (`pdo-extension-kit`) écrit ce côté une fois : une extension écrite contre
le trait Rust passe en installée en changeant son `main` pour `pdo_extension_kit::run(extension)`.

## La forme d'une Release (arrêtée avec le dépôt modèle)

Une Source publie, dans chaque Release GitHub et pour chaque extension `<id>` du dépôt : un
manifeste `<id>.manifest.json`, un exécutable `<id>-<plateforme>` par plateforme du core (les
quatre triplets de ses binaires) et le bundle d'écran `<id>-ui.js`. Les noms commencent par l'id,
donc un dépôt peut publier plusieurs extensions ; le manifeste dit id, version, Version de contrat,
Pouvoirs déclarés, hooks déclarés, README et le SHA-256 de chaque fichier. Le détail est dans
`docs/reference/extension-release.md`, et le dépôt public `Loulen/pdo-extension-template` en est
l'exemple construit et publié. Le kit s'y référence par révision git tant qu'aucun tag du core ne
le porte.
