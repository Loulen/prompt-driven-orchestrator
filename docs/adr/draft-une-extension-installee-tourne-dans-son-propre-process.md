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

## Les hooks par le canal (CORE-454)

Tous les hooks d'ADR-0081 passent par le canal, sauf `runner_provider` et `runner_transport`
(voir plus haut). Un hook est un `POST /_pdo/hook/<nom>` dont le corps et la réponse sont du JSON ;
les types qui traversent le canal se lisent et s'écrivent dans les deux sens, et leur forme JSON est
figée par `crates/pdo-extension-api/tests/hook_wire.rs`.

- **Déclaration.** L'Extension annonce au handshake les hooks qu'elle implémente, et le daemon ne
  lui envoie que ceux-là. Le kit les tire du bloc `impl Extension` lui-même (attribut
  `#[pdo_extension_kit::extension]`), donc la déclaration ne peut pas s'écarter du code. Sans
  l'attribut, rien n'est déclaré : le daemon envoie tous les hooks (correct, plus lent) et le kit le
  dit sur sa sortie d'erreur au démarrage. Un hook implémenté mais non déclaré ne peut donc pas
  exister avec l'attribut, et sans lui l'oubli se voit au lancement.
- **Neutre en cas de défaillance.** Process arrêté, silencieux au-delà du délai, en erreur (un
  panic) ou répondant autre chose qu'une réponse : `authorize` refuse, `validate_create` refuse,
  `receive_bug_report` échoue, tous les autres hooks prennent le défaut du trait. Un hook non
  déclaré ne refuse jamais. Seule exception : restart et retrait de l'Extension elle-même restent
  permis tant qu'elle est indisponible, sinon celle qui refuse tout verrouillerait sa propre
  réparation.
- **Pas de trou au redémarrage du daemon.** Le handshake est gardé avec l'enregistrement de
  l'Extension installée : au démarrage, elle est inscrite au registre avant que son process ne
  réponde, et son `authorize` refuse jusque-là.
- **Délais.** Chemin des requêtes (`identify`, `admit`, `display_name`, `authorize`,
  `validate_create`, `trigger_suspension`, `bug_report_destinations`) : 1 s. Chemin de lancement
  d'une session, hooks sans réponse et `on_create` : 2 s. `receive_bug_report`, qui crée un élément
  ailleurs, hors du chemin des requêtes : 30 s. Passé le délai, la réponse neutre est rendue et le
  retard est journalisé avec l'id de l'Extension. Ensuite l'Extension répond neutre sans qu'on la
  questionne pendant 3 s : une liste de Runs demande `authorize` une fois par Run, et attendre le
  délai à chaque ligne figerait la liste.
- **Les hooks sont synchrones, appelés depuis des handlers async.** L'appel est une socket `std`
  avec des délais, déclarée à tokio par `block_in_place` : le thread qui attend laisse ses autres
  tâches à un autre worker. Un test lance une Opération qui reste suspendue sur une Extension
  bloquée 30 s : dix requêtes du daemon répondent chacune en moins de 500 ms pendant ce temps, et
  l'Opération est refusée au bout d'un délai.
- **Isolation des événements.** `on_event` est reçu par le kit dans une file et livré sur le thread
  de l'Extension, dans l'ordre, comme pour une Extension compilée ; le daemon y envoie sur le
  thread de livraison propre à chaque Extension, et ne lui envoie jamais ses propres événements
  (règle du registre, inchangée).
- **Redémarrage.** Un process qui sort de lui-même est relancé après 1 s, puis 2 s, 4 s, 8 s (plafond
  30 s). Cinq plantages d'affilée l'arrêtent (« Stopped after 5 crashes », `Restart` dans le menu de
  la ligne) ; un process qui a tenu une minute repart de zéro. États affichés : en marche, en
  démarrage, en redémarrage (« 2 of 5 », sortie et prochaine tentative en infobulle), arrêté. Ses
  routes répondent `502 extension_unavailable` pendant ce temps.

### Mesure : le coût d'un hook avec N Extensions installées

`crates/pdo/tests/extension_hook_cost.rs`, sur une instance Linux, médiane de 60 Opérations
(création d'un Projet, qui demande `authorize` à chaque Extension), N Extensions factices
installées, chacune déclarant `authorize` seul ou `on_event` seul :

| N | `authorize` déclaré | `on_event` seul |
| --- | --- | --- |
| 0 | 5 à 11 ms (le bruit de la machine) | idem |
| 1 | +1 à +2 ms | +0,3 à +2 ms |
| 5 | +4 ms (0,8 ms par Extension) | +1,5 à +2 ms (0,3 ms) |
| 10 | +8 ms (0,8 ms par Extension) | +3 à +8 ms (0,3 ms) |

Un aller-retour de hook coûte donc de l'ordre de 0,5 à 0,8 ms (une connexion par appel, un process
Rust minimal derrière), et rien de plus pour un hook non déclaré : seuls les événements arrivent
encore à une Extension qui n'a déclaré que `on_event`. Dix Extensions qui répondent `authorize`
ajoutent environ 8 ms à une Opération. Les délais ci-dessus bornent le pire cas, d'un à deux ordres
de grandeur au-dessus de ces chiffres. Le test rend le tableau avec `-- --nocapture` ; ses
assertions sont larges (30 ms par Extension qui répond `authorize`, 5 ms par Extension qui ne le
déclare pas) pour ne rougir que si un hook devient dix fois plus cher.


## La forme d'une Release (arrêtée avec le dépôt modèle)

> Remplacé par le draft « Une Source d'extensions publie un Index » (grilling du 2026-12-07) :
> le core lit un Index de Source, plus les Releases. Ce qui suit décrit la première forme.

Une Source publie, dans chaque Release GitHub et pour chaque extension `<id>` du dépôt : un
manifeste `<id>.manifest.json`, un exécutable `<id>-<plateforme>` par plateforme du core (les
quatre triplets de ses binaires) et le bundle d'écran `<id>-ui.js`. Les noms commencent par l'id,
donc un dépôt peut publier plusieurs extensions ; le manifeste dit id, version, Version de contrat,
Pouvoirs déclarés, hooks déclarés, README et le SHA-256 de chaque fichier. Le détail est dans
`docs/reference/extension-release.md`, et le dépôt public `Loulen/pdo-extension-template` en est
l'exemple construit et publié. Le kit s'y référence par révision git tant qu'aucun tag du core ne
le porte.

## La Version de contrat (CORE-458)

Le numéro est défini à un seul endroit (`crates/pdo-extension-api/src/contract.rs`) : `MAJOR.MINOR`,
affiché « Extension API 1.0 », qui part de `1.0`. La mineure monte à chaque ajout, la majeure à
chaque retrait, renommage ou changement de sens. Une règle unique, `check_contract`, que le
handshake, `pdo ext install` et le Marketplace appellent : acceptée quand les majeures sont égales et
que la mineure de l'extension n'est pas au-dessus de celle du daemon, et le refus dit quel côté est
trop ancien.

- **Le numéro remplace le test de version de la crate Rust pour une extension installée.** Une
  extension compilée est construite contre la crate : sa version de l'API (`api_version`) reste
  vérifiée au démarrage. Un process n'est jugé que sur la Version de contrat de son handshake ; un
  exécutable qui n'en porte pas (construit avant) est refusé comme trop ancien.
- **Le module partagé de l'UI prend la majeure du contrat** (`UI_MODULE_MAJOR`). La majeure de
  React que le front épingle reste vérifiée à côté ; la changer casse tous les bundles, donc elle
  compte comme un retrait et monte la majeure du contrat.
- **Transition.** Quand la majeure N+1 sort, le daemon continue d'accepter N, quelle que soit sa
  mineure (`OLDEST_ACCEPTED_MAJOR` = N) ; quand N+2 sort, N n'est plus acceptée. Une majeure vit donc
  jusqu'à la deuxième majeure suivante.
- **Ce qui dit qu'un changement est une rupture, c'est un test.** Une extension figée par majeure
  vivante (`crates/pdo/tests/frozen/contract-<N>/`, avec sa recette) rejoue ses hooks, ses appels à
  l'Hôte et son écran contre le vrai daemon. Elle est jouée par un exécutable qui n'a aucun type du
  core, pour qu'un renommage la fasse échouer au lieu d'être absorbé.
- **Outillage de release.** `make release-bump` refuse une release dont la surface (API d'extension,
  kit, module partagé) a reçu un `feat` ou un commit cassant sans que le numéro ait bougé, sauf
  trailer `Contract: unchanged (<raison>)`. Il juge des commits, pas du sens : un `fix` qui change un
  comportement n'est attrapé que par l'extension figée.

## Les Sources et l'installation (CORE-456)

> Remplacé par le draft « Une Source d'extensions publie un Index » (grilling du 2026-12-07) :
> le core lit un Index de Source, plus les Releases. Ce qui suit décrit la première forme.

Une Source est un dépôt GitHub, public ou privé. Le daemon lit ses 30 dernières Releases publiées,
puis les manifestes qu'elles portent. Un manifeste qui ne tient pas est un problème de cette
Release, montré sur la Source ; le reste de la Source et les autres Sources restent listés. Une
Source illisible (injoignable, jeton refusé, dépôt inconnu) montre son erreur dans Settings, et le
Marketplace n'en dit rien.

- **Jeton.** Le jeton d'une Source privée est gardé dans `.pdo/extension-sources/tokens.json`
  (mode 0600), à part de la liste des Sources. Aucune réponse de l'API ne le renvoie, aucun journal
  ne l'écrit (le type qui le porte s'imprime vide) ; le remplacer relit la Source. Une Source
  publique télécharge par l'adresse publique des assets, qui ne consomme pas le quota de l'API ;
  une Source privée par l'API, avec le jeton.
- **Vérifier avant d'exécuter.** Le téléchargement est comparé au SHA-256 du manifeste, à sa taille
  si le manifeste la donne et à celle que GitHub annonce pour l'asset : une différence n'installe
  rien. Une fois lancé, l'exécutable doit déclarer au handshake ce que le manifeste a publié (id,
  nom, version, contrat, hooks) : sinon l'installation est refusée et le dossier d'attente est
  supprimé.
- **Compatibilité.** Première forme : l'id n'est ni une extension compilée ni un mot de `pdo ext`,
  le contrat est un que ce core implémente, l'exécutable de la plateforme existe. CORE-458 fixe les
  règles du numéro de contrat.
- **Confirmation.** Les Pouvoirs déclarés s'affichent avant l'installation. L'écran demande la
  confirmation dans la fenêtre d'installation, la CLI exige `--accept-capabilities` et le serveur
  refuse sans `confirmed` (`422`, avec la liste à montrer).
- **Droits.** Ajouter, retirer, relire une Source et remplacer son jeton sont des Opérations hors
  Projet sur la Ressource `extension_source` ; installer est le `create` de `installed_extension`.
  Les lectures restent ouvertes.
- **Retirer une Source** garde ses extensions installées en marche : elles passent à « No Source ».

## Changer de version, retirer, purger (CORE-457)

Une mise à jour vérifie avant de remplacer. Le nouvel exécutable est téléchargé, comparé au manifeste
(taille, SHA-256), lancé et interrogé à son handshake **pendant que l'ancien tourne** : id, nom,
version, contrat et hooks doivent être ceux que la Release a publiés. Un échec à ce stade ne touche à
rien. Ensuite seulement l'ancien process s'arrête (les hooks rendent leur réponse neutre, donc
`authorize` refuse, le temps de l'échange), le nouveau démarre sur **le même dossier de données**, et
l'entrée du registre change de place en une seule étape (`Extensions::replace`) : l'id n'est jamais
désenregistré, une Extension de droits ne laisse donc aucun trou. Si le nouveau ne démarre pas, l'ancien
est relancé et la raison est montrée.

- **Versions sur le disque.** Chaque version vit dans `<id>/<version>/` ; la précédente reste après un
  échange. Choisir une version déjà sur le disque ne télécharge rien, même quand la Source est
  injoignable. Retirer l'Extension efface ses exécutables, jamais son dossier de données.
- **Retour arrière.** Toute version publiée peut être choisie, une version plus ancienne comprise ; le
  serveur exige la confirmation (`consequences_to_confirm`) parce que le contenu écrit par la version
  plus récente peut ne pas se relire.
- **Extension qui répond à l'identité ou à l'Autorisation.** Elle est reconnue à ses hooks déclarés
  (`identify`, `admit`, `authorize`), pas à ses Pouvoirs déclarés en clair, que le core ne lit pas.
  Une Extension qui ne déclare aucun hook reçoit tous les hooks sans être dite « de droits ». La mise à
  jour, le retour arrière et le retrait de celle-là demandent toujours une confirmation qui nomme la
  conséquence. Elle n'est jamais refusée de s'échanger ou de se retirer elle-même.
- **Purge.** Supprimer le dossier de données d'une Extension retirée est une Opération à part (`purge`),
  refusée tant que l'Extension est installée ou compilée. L'écran et la CLI (`--yes`) la confirment en
  nommant le dossier et son poids.
- **Fenêtre de l'interface.** L'URL du bundle d'UI porte la version (`?v=`) : un module ES est mis en
  cache par URL, sans cela l'écran d'une Extension mise à jour garderait l'ancien code.
