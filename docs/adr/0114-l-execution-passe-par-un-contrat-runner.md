# L'exécution d'un Run passe par un contrat runner ; l'exécution actuelle en est le Runner embarqué

> Statut : draft (CORE-387, story CORE-386). Vocabulaire : CONTEXT.md § « Contrat runner »,
> termes *Contrat runner*, *Runner embarqué*, *Tentative*, *Commande de nœud*, *Fin de nœud*.
> S'appuie sur ADR-0009 (primitives en trois couches), ADR-0023 (avance détachée), ADR-0036
> (merge-back en faveur du nœud), ADR-0038 (réserver avant de lancer), ADR-0049 (`Interrupted`),
> ADR-0050 (spawn idempotent), ADR-0079 (monolithe modulaire, hexagonal), ADR-0092 (sessions hors
> Run). Amendé par ADR draft-une-session-hors-pipeline-est-un-run (§3 : les sessions hors Run passent par le contrat ;
> §14 : un Run sans dépôt s'affecte à un Runner fourni).

## Contexte

La décision d'un Run (l'ordonnanceur, l'event log, le routage, les cas d'usage HTTP et CLI) et
son exécution (les sessions tmux, les worktrees et merges git, le conteneur Docker) vivaient
dans le même contexte, `pdo-run`, qui appelait les mécaniques directement : une soixantaine de
sites de `launch::spawn`, `reap::snapshot_and_kill`, `pdo_workspace::adapters::git::*`,
`local_runtime` et de `Command::new("git")` bruts.

Héberger l'exécution ailleurs que dans le daemon, ou laisser une extension fournir la sienne,
demande d'abord que la décision ne touche plus aux mécaniques. C'est ce que pose ce ticket ; le
transport hors du daemon est la tranche suivante (CORE-388).

## Décisions

**1. Un contrat versionné, dans son propre contexte.** Le crate `pdo-runner` porte le contrat
runner. `domain/contract/` : la Commande de nœud, les événements, la Fin de nœud, l'ouverture
(`Hello`, `Welcome`) et `PROTOCOL_VERSION`. Chaque message est serde ; un champ ajouté est
facultatif et un champ inconnu est ignoré, un changement cassant incrémente la version et
l'ouverture refuse un pair qui ne la parle pas, en nommant les deux listes. `pdo-run` dépend de
`pdo-runner`, jamais l'inverse : la frontière est un fait de dépendances.

**2. La décision ne parle aux mécaniques qu'à travers le port `Runner`.** Le port se découpe par
préoccupation : `Sessions` (sondes de vivacité, messages à l'agent, reap), `Workspaces` (worktree
du Run, sous-worktrees, instantanés secondaires, provisionnement, livraison, suppression),
`Sandboxes` (conteneur, home de staging, emplacement des transcripts), `Reads` (refs, diffs,
fichiers suivis), et le cœur (ouverture, acquittement, lancement, reprise, inventaire). `Runs`
tient un `RunnerLink` au lieu de tmux et des réglages d'exécution. Ce qui décide reste côté
décision : la résolution du harnais, du modèle et des skills, le rendu du prompt, l'admission, la
garde de transition, la validation des outputs, les verdicts purs du balayage de vivacité, la
boot recovery. Ce qui touche un processus, un worktree ou un conteneur est au Runner.

**3. Le Runner embarqué est l'exécution par défaut.** `adapters/embedded/` implémente tout le port
sur les contextes session, workspace, sandbox et harnais, dans le daemon, par un transport en
mémoire : une commande est un appel direct, un événement que le Runner envoie sans qu'on le lui
demande passe par un canal que la décision lit (`application/runner_events.rs`). La racine de
composition le construit et ouvre le lien avant toute requête. Les sessions hors Run (Session
hébergée, Assistant de bibliothèque, Agent de support, ADR-0092) ne passent pas par le contrat,
ni le relais du terminal (pont PTY et terminal partagé du contexte session), que `pdo-run` n'a
jamais tenu.

**4. La Tentative.** `(Run, nœud, itération, tentative)` désigne un lancement. Chaque
`NodeStarted` inscrit `attempt` dans sa charge : un de plus que la plus haute tentative de
l'itération dans le journal. Un redémarrage en ouvre donc une nouvelle ; une reprise (reattach)
ré-écrit la charge qu'elle reprend et garde la sienne. Un journal antérieur se lit en tentative 1.
Le champ est additif : aucune route ni aucun DTO ne change.

**5. Classes de livraison.** Fiables (renvoyés jusqu'à acquittement, appliqués une fois par
Tentative) : `NodeLaunched`, `LaunchFailed`, `TurnEnded`, `SessionEnded`, `CompletionRequested`,
`NodeEnded`, `Inventory`. Au mieux : `TerminalOutput`, `TokenUsage`, `SessionState`, `Heartbeat`.
Le Runner numérote chaque événement et garde les fiables dans une boîte d'envoi jusqu'à leur
acquittement ; il les renvoie à chaque ouverture du lien. Côté décision, le registre du lien
statue : frais, doublon, ou périmé (la fin d'une tentative qu'une plus récente a remplacée).
Le registre est le chemin rapide en mémoire ; la déduplication durable est le journal, consulté
pour une Tentative que le registre ne connaît pas (après un redémarrage).

**6. La livraison répond par la Fin de nœud, réglée quand le nœud l'est.** La complétion demande
au Runner de livrer (sous son verrou de merge) ; il répond par `NodeEnded` (issue `completed`,
livraison, commit). La décision statue sur la réponse sans l'inscrire, ajoute `NodeDelivered`,
`MergeResolvedInNodeFavour` ou `MergeConflictDetected`, puis l'événement terminal ; ce n'est
qu'une fois celui-ci durable qu'elle inscrit la Fin de nœud et l'acquitte. Une complétion qui
s'arrête après la livraison (un conflit, un ajout refusé) l'acquitte sans l'inscrire : la livraison
d'une complétion suivante de la même Tentative s'applique de nouveau. L'ordre « livré, puis
terminé » ne change pas.

**7. Jamais deux lancements d'une Tentative, des deux côtés.** Côté décision, la garde d'ADR-0050
§2 et le numéro de tentative. Côté Runner, un registre des lancements par `AttemptKey` : un second
`launch_node` de la même clé répond `AlreadyLaunched` sans rien lancer, comme le perdant d'un
`duplicate session` sur une session vivante, et la décision le traite en doublon bénin
(`SpawnOutcome::Refused`). Un lancement qui échoue rend sa clé ; le reap d'une itération rend
toutes les siennes, et l'archive ou l'oubli d'un Run vide les deux registres du lien. Le registre
garde le rejeu d'une même commande. Deux dispatches concurrents d'une itération, eux, numérotent
deux tentatives (le perdant relit le `NodeStarted` du gagnant) : c'est toujours le `duplicate
session` de tmux sur la session vivante qui écarte le perdant, comme avant, et le journal garde
les deux `NodeStarted`, comme avant.

**8. La boot recovery lit l'inventaire du Runner.** À la reprise du daemon, la décision demande
au Runner lesquelles de ses Tentatives vivantes tiennent encore une session ; une orpheline passe
`Interrupted` avec sa raison, comme avant. Le Runner embarqué partage le processus du daemon : il
n'émet pas de battement, sa vivacité est celle du daemon.

**9. Une règle `tidy` tient la frontière.** `crates/tidy/tests/runner_boundary.rs` refuse, dans le
code de production de `crates/pdo-run/src`, les modules entiers `pdo_session::application` (le
registre des sessions à part), `pdo_workspace::adapters` et `pdo_sandbox::adapters` (sa lecture
d'environnement, son store de profils et ses routes à part), `Tmux`, tout `Command` (la décision
ne lance aucun processus), et un crate des mécaniques renommé ou groupé à sa racine. Le code de
test en est exempt. Elle ne voit pas un appel git qu'un autre crate cacherait derrière sa propre
couche `application` : la revue l'écarte (la validation du dépôt cible d'un Run passe donc par
`Reads::validate_target_repo`, et non par la règle du contexte workspace que les Triggers
appellent).

**10. Ce que la tranche 1 laisse en sondes.** Le Runner embarqué répond aux sondes de la décision
(vivacité, captures, transcripts, refs) au lieu de pousser `TurnEnded`, `SessionEnded`,
`SessionState`, `TerminalOutput` ou `TokenUsage` ; il n'envoie de lui-même que ses renvois. Le
canal d'événements est câblé (`runner_events.rs` statue et acquitte) mais ne reçoit, en
production, que ce qu'un acquittement manqué fait renvoyer. La complétion est un seul
`deliver_node`, pas le couple « collecter les outputs, puis livrer » : la validation des outputs
lit le disque partagé. La Fin de nœud ne porte encore ni ses outputs ni ses références de
transcript (le coût et les transcripts se lisent sur le disque partagé, par le harnais) ; seule la
complétion livre, d'où l'issue `completed`. Le relais du terminal reste le pont PTY du contexte
session, hors contrat.

## Alternatives écartées

- **Garder un port par mécanique** (`Tmux`, une façade git, `DockerCli`) appelé par `pdo-run` :
  les mécaniques restent appelées par la décision, et un Runner hors du daemon devrait les
  exposer une à une sur le réseau, au grain d'une commande tmux.
- **Un trait par cas d'usage** (`SpawnNode`, `CompleteNode`…) : il colle la frontière aux cas
  d'usage d'aujourd'hui ; chaque nouveau geste ouvrirait une méthode du contrat.
- **Tout passer par messages sérialisés dès maintenant**, commandes comprises : le transport en
  mémoire n'en tire rien, et le coût porte sur chaque sonde de vivacité. Les types des commandes
  sont serde ; les mettre sur un fil est la tranche suivante.

## Conséquences

- `pdo-run` ne dépend plus des adaptateurs git, du provisionneur ni des mécaniques Docker ;
  l'architecture compte quatorze contextes.
- Points ouverts pour CORE-388 : le transfert des outputs et des artefacts quand le Runner ne
  partage pas le disque ; le coût calculé depuis `TokenUsage` plutôt que depuis les fichiers de
  transcript ; la ré-exportation des messages du contrat par l'API d'extension ; le mode d'espace
  de travail cloné ; les formes d'événements de la vivacité (`TurnEnded`, `SessionEnded`,
  `SessionState`) qu'un Runner distant enverra là où le Runner embarqué répond aux sondes.

## Amendement CORE-388 : l'exécution hébergeable hors du daemon

La tranche 2 fait passer le contrat une frontière de processus. Vocabulaire : CONTEXT.md, termes
*Fournisseur de Runners*, *Runner fourni*, *Affectation*, *Espace de travail cloné*.

**11. Une extension fournit des Runners ; elle transporte des trames opaques.** L'API
d'extension (0.41) gagne `Extension::runner_provider` (un `RunnerProvider` : `assign` répond
l'Affectation d'un Run, `open_link` ouvre un lien vers un Runner nommé), `Extension::
runner_transport` (le lien sortant du processus `pdo runner`) et `Host::runner_lost`. Ce qui
voyage est un `RunnerFrame { protocol, body }` que l'extension ne lit jamais : les deux bouts
sont le core (le `RemoteRunner` du daemon, le mode `pdo runner`). `pdo-extension-api` ne dépend
donc d'aucun crate du core (règle `tidy`). Le premier fournisseur enregistré répond pour tous ;
une panique vaut `Embedded`.

**12. Protocole 2 : seules des opérations grossières traversent le lien.** `domain/contract/wire.rs`
porte les trames (`ToRunner`, `FromRunner`) et les requêtes : préparation d'un Run, lancement,
reprise, sous-worktree, provisionnement, livraison, geste de session, inventaire, terminal. Les
lectures (diff, refs, fichiers suivis, review) ne voyagent pas : le daemon les fait sur son
**miroir**. Les sondes de vivacité répondent depuis un cache que le battement du Runner nourrit
(`SessionsProbe`) ; sans battement au-delà du délai, une session est « inconnue », jamais morte,
et le balayage ne déclare aucune `session_died` sur un lien coupé. Un pair qui ne parle que le
protocole 1 est refusé à l'ouverture, les deux listes nommées.

**13. Un registre route chaque opération vers le Runner de son Run.** `RunnerRegistry` implémente
le port `Runner` : une Tentative par sa clé, une session par son nom, un worktree par son chemin
(`…/.pdo/runs/<id>/…`). La décision garde un seul port, un seul lien et un seul registre de
livraison ; l'acquittement d'un événement retourne au Runner qui l'a émis (`Runner::ack_event`).
Les ~70 appels de `Runs::runner()` ne changent pas. Le contexte session reçoit un tmux routé par
session (`RoutedTmux`) et un port `RemoteTerminals` pour le pont PTY : le message à un agent, le
texte d'un terminal, la levée d'une attente et le pont fonctionnent tels quels sur un Runner fourni ;
les rôles pilote et spectateur restent décidés par le daemon.

**14. L'Affectation est demandée à la création, inscrite, relue.** Après le gel de la cible et
de la Sandbox, avant toute mécanique, `start_run` demande l'Affectation. Un Run en Sandbox, ou
dont le dépôt n'a pas d'`origin`, reste embarqué (un Runner fourni n'implémente pas `Sandboxes`).
Une fois le clone fait, `RunAssigned { runner, workspace_root }` est ajouté ; sans fournisseur,
rien n'est ajouté et le journal reste celui d'avant. La boot recovery relit le dernier
`RunAssigned` ; un journal qui n'en a pas est embarqué. Un Run garde son Runner pour tous ses
NodeRuns et son Pipeline Manager.

**15. L'espace de travail est cloné ; le daemon garde un miroir.** Le daemon coupe son worktree du
Run comme avant, pousse `pdo/run-<id>` vers l'`origin` (identifiants de `git_env` pour le créateur
du Run, dans son Projet), et le Runner le clone sous sa racine avec la même disposition relative
au dépôt. Chaque chemin de la Commande de nœud, du prompt et de l'environnement est réécrit vers cette racine à
l'envoi (`domain/placement.rs`) : le prompt est vrai sur le disque du Runner. Avant chaque
lancement, le daemon envoie ce qu'il a écrit (artefacts du Run, `_input`, skills livrés, fichiers
provisionnés hors git). La livraison se fait chez le Runner, qui pousse ; la Fin de nœud rapporte
les outputs de l'itération et le transcript compressé de `claude`, que le daemon écrit dans le
miroir avant de l'avancer sur la branche poussée. Validation, inspecteur, coût et review lisent le
disque du daemon comme avant. Le transcript d'un autre harnais n'est pas rapporté : son coût reste
à zéro pour un Run sur un Runner fourni.

**16. L'API de l'agent et le terminal sont relayés.** `pdo runner` sert l'API du daemon sur sa
boucle locale (`PDO_DAEMON_URL` de ses sessions) ; chaque appel devient un `AgentCall` que le daemon
rejoue sur son propre routeur (identification, admission, autorisation inchangées) et dont la
réponse revient telle quelle, codes de sortie compris. Un `pdo complete` devient un
`CompletionRequested` fiable, avec les outputs : renvoyé jusqu'à acquittement, statué sans être
inscrit, inscrit seulement une fois accordé (une complétion refusée laisse la Tentative libre de
recompléter), une copie pendant son application laissée pour plus tard. Faute de réponse dans le
délai, l'agent reçoit `202` « accepted, applied when the link is back ».

**17. Runner perdu.** *(Amendé par ADR-0133 : une relance après la perte d'un Runner reprend la conversation quand le daemon la détient.)* Sur `Host::runner_lost`, chaque Tentative vivante des Runs de ce Runner reçoit
`NodeInterrupted { reason_code: "runner_lost" }`, et chacun de ses Runs, même sans nœud vivant (un
Run entre deux nœuds), reçoit un `RunAssigned { lost }` qui inscrit la perte au journal ; le Runner
ne prend plus de commande. Le lancement suivant d'un nœud ou du Pipeline Manager d'un tel Run le
déplace d'abord (nouvelle Affectation), y compris après un redémarrage du daemon. Rien n'est
relancé seul (ADR-0049). `recover_node`, `restart_node` et la relance d'un nœud de ce Run
demandent une nouvelle Affectation (`relaunch_of`), ramènent le miroir au dernier commit poussé,
clonent le Run sur le nouveau Runner (ou gardent le miroir comme worktree du Runner embarqué),
inscrivent `RunAssigned`, puis redémarrent le nœud : jamais de reattach, la conversation est restée
sur la machine perdue. Le travail non poussé de ce nœud est perdu (même sur le même Runner revenu,
point 21).
Un nœud interrompu sur un Runner fourni **encore assigné et joignable** (sa session est morte, le
Runner non) se reprend sur place (CORE-401) : `recover_node` demande à ce Runner où est la
conversation (requête `conversation`, chemins traduits vers son clone), puisque le miroir du daemon
ne reçoit le transcript qu'à la Fin de nœud ; s'il l'a, la session du harnais y est reprise
(`ResumeNode`), dans le même clone ; s'il ne l'a pas, ou ne sait pas répondre (injoignable, build
plus ancien qui ignore la requête), le nœud redémarre avec ses artefacts et la réponse dit pourquoi.

**18. Le processus `pdo runner` survit à une coupure ; il ne fait pas confiance au daemon, ni
l'inverse.** Quand son lien se ferme, il redemande un lien à ses extensions pendant `--reconnect-ms`
(10 min par défaut), ses sessions, ses clones et sa boîte d'envoi intacts, puis renvoie ce qui n'est
pas acquitté ; faute de lien, il termine ses sessions avant de s'arrêter. Le daemon n'écrit ce
qu'un Runner lui envoie que sous les artefacts du Run (`.pdo/runs/<id>/worktree/.pdo/artifacts`) et
sous le dossier de ses transcripts, jamais au travers d'un lien symbolique, et ignore les liens
envoyés. Une copie de Fin de nœud renvoyée par le minuteur du Runner avant que le nœud soit réglé
n'est ni inscrite ni acquittée : la livraison l'applique. L'URL du daemon dans un prompt ou un
environnement est réécrite vers le relais du Runner.

## Amendement CORE-391 : une création sûre sur un Runner fourni

**19. Attendre un Runner fourni ne tient pas un worker du runtime.** Un appel synchrone qui attend
la réponse d'un Runner fourni (création du worktree, provisionnement, `Hello` du lien…) ne se fait
pas depuis un worker du runtime tokio du daemon : la création d'un Run passe par
`spawn_blocking`, et l'attente du `RemoteRunner` quitte le worker (`block_in_place`) pour un
appelant qui l'aurait oublié. Un `FrameLink::send` qui réveille une tâche de ce runtime (un
écrivain nourri par un canal) voit sa tâche tourner pendant l'attente, au lieu de rester derrière
le worker bloqué jusqu'au délai.

**20. Une Affectation oubliée est dite au fournisseur.** `RunnerProvider::forget(run_id)`
(méthode par défaut vide, rétrocompatible) est appelée quand le core abandonne l'Affectation que
le fournisseur a donnée : création échouée après elle, relance qui n'a pas pu prendre le Run, ou
Runner nommé que le core ne garde pas (Run sandboxé, dépôt sans `origin`, Runner injoignable).
Pas d'événement au journal : le Run n'existe pas, ou garde son Runner perdu. Le refus porte la
chaîne complète des causes (`{e:#}`).

**21. Une relance sur le même Runner repart du commit poussé.** *(Amendé par ADR-0133 : le travail de la dernière fin de tour, poussé sur une ref cachée, survit à la relance.)* `PrepareRun` porte `reset_to` :
à la relance, le commit au bout duquel le daemon a remis son miroir. Un Runner revenu avec son
disque remet son clone à ce commit (`reset --hard`, puis `clean` hors `.pdo`), et le commit qu'il
n'avait pas poussé disparaît, comme les fichiers non suivis laissés par le nœud : le Runner et le daemon repartent du même état. Champ optionnel : un pair qui l'ignore
garde l'ancien comportement, sans changer de protocole.

## Amendement CORE-399 : la mort d'une session sur un Runner fourni

**22. Le Runner dit la mort d'une session de nœud, avec sa cause.** Les sessions de `pdo runner`
gardent leur pane après la sortie de leur processus (`remain-on-exit`, armé sur son socket dans la
même commande tmux que la session ; jamais sur celui du daemon, ADR-0032), et leur shell inscrit le
code de sortie du script dans une option du serveur (tmux peut fermer un pane avant de connaître le
statut de son processus). tmux 3.4 rate parfois le `SIGCHLD` du processus d'un pane, qui reste
zombie : le pane se lit mort sans statut (CORE-404). L'option notée par le shell suffit : un
`run-shell true` qui ferait récolter le serveur avant chaque relecture a été écarté. À chaque battement, un
pane mort est lu (code de sortie ou signal, ~20 dernières lignes sans échappements), sa session
fermée, et la session qui porte une Tentative émet `SessionEnded` (fiable, avant la sonde). Une
session est suivie une fois lancée, jamais avant ; elle ne l'est plus quand le daemon la tue, la
récolte ou libère sa Tentative, ni quand son agent a demandé à compléter (un script qui sort après
`pdo complete` ne meurt pas). Le daemon l'applique comme le balayage de vivacité (ADR-0049) :
`NodeInterrupted { reason_code: "session_died" }` avec la cause du Runner, session récoltée,
nœuds en attente relancés, une fois par Tentative (une copie, une tentative plus ancienne ou un
nœud déjà réglé ne change rien ; une mort dite pendant l'application de sa complétion attend).
Un pane mort que personne ne lit (Runner tué) ne retient pas le serveur tmux : le shell de la
session, une fois son code noté, ferme son propre pane après un délai de grâce (60 s, ou douze
battements s'ils sont plus lents), en arrière-plan, s'il est encore ce pane-là et mort (un serveur
relancé numérote de nouveau ses panes depuis `%0`). Un hook `pane-died` a été écarté : tmux ne le
déclenche pas quand il a perdu le statut du processus.

**23. Le harnais est vérifié sur le Runner.** `Runner::harness_binary_available` prend le Run :
le registre le route vers son Runner. Un Runner fourni répond « oui » et `pdo runner` vérifie le
binaire sur son propre `PATH` au lancement : absent, il refuse (`LaunchError::HarnessMissing`,
« harness `X` not found on Runner Y ») et le nœud passe `Interrupted` sous le code
`harness_binary_missing`, comme une image de Sandbox sans le binaire.

**24. Une mort rapportée après le lancement compte.** Le cache des sondes ne jette plus un rapport
`alive: false` d'une session lancée depuis moins du délai : il le garde quand la session s'est
fermée après le lancement (heure de fermeture de tmux, à la seconde près) ou qu'il n'en porte pas,
et la session reste morte quand les rapports suivants ne la listent plus.

## Amendement : les fichiers d'un nœud sur un Runner fourni rejoignent le daemon

Le daemon lisait de son côté deux choses qu'un nœud sur un Runner fourni écrit sur le disque du
Runner : ses artefacts live (le dossier `live/` de son itération, ADR-0089), qui restaient « not
produced » jusqu'à la Fin de nœud, et les chemins que nomment ses commandes (`pdo page mount`, un
fichier passé à `pdo ext <id>`), qu'il ne trouvait pas.

**25. Les artefacts live sont relayés au battement.** À chaque battement, `pdo runner` liste le
dossier `live/` de chaque Tentative vivante et envoie ce qui a changé depuis le dernier envoi
parti (taille, date, inode : un renommage compte) dans l'événement au mieux `live_artifacts` :
les fichiers entiers et compressés, au plus 4 Mo par Tentative et par battement (un fichier plus
gros part seul) et 8 Mo par fichier (au-delà : journalisé, jamais envoyé), et ceux qui ont disparu.
Un fichier réécrit pendant sa lecture attend le battement suivant. Un envoi que le lien refuse est
refait au battement suivant ; tout est renvoyé après une reconnexion. Un envoi ne croise jamais la
complétion de sa Tentative : passé la demande de complétion, qui emporte toute l'itération, plus
rien ne part, et un fichier ancien ne remplace pas le dernier. Le daemon
écrit chaque fichier à côté puis le renomme dans le `live/` du miroir, seul endroit où il accepte
d'écrire pour cet événement : un lecteur ne voit jamais un fichier à moitié écrit. Les fichiers
brouillons (`.x`, `x.tmp`, `x~`) ne partent pas. Un daemon plus ancien ignore l'événement ; un
Runner plus ancien n'envoie rien.

**26. Une commande envoie les fichiers qu'elle nomme.** Le relais de l'API sur le Runner joint au
corps de `POST /pages` les fichiers du dossier à monter, et à celui de `POST /ext-cli/<id>` les
fichiers réguliers que nomment ses arguments (relatifs au répertoire de travail ou absolus), sous
leur chemin absolu sur le Runner, au plus 50 Mo par commande : au-delà, la commande ne part pas et
l'agent lit le nom du fichier ou du dossier et sa taille. Le daemon monte sa propre copie de la
page (sous `.pdo/pages/` de son dépôt, supprimée au démontage de la page ou à l'archivage de son
Run), servie après la fin du nœud ; il exécute la ligne de commande de l'extension dans une copie
du répertoire de travail de l'appelant qui contient ces fichiers, un argument absolu déplacé vers
elle, copie supprimée une fois la commande finie. Une extension lit le chemin qu'on lui passe
comme avant : rien ne change pour elle. Une commande lancée sur la machine du daemon n'envoie rien.

### Conséquences

- Une extension peut exécuter des Runs ailleurs sans toucher au core ; l'utilisateur du core seul
  ne voit rien (pas de fournisseur, pas de push, pas d'événement nouveau).
- Pour un Runner fourni, la branche du Run est **poussée** après chaque nœud, et les identifiants
  git voyagent jusqu'au Runner.
- Le relais du terminal ne fait pas suivre `ignore-size` côté Runner : un spectateur ne pèse pas
  sur la taille par le daemon, mais le client `tmux attach` du Runner ne la bascule pas.
- Hors périmètre (story CORE-386) : gestion de plusieurs Runners (inscription, liste, jetons),
  Sandbox sur un Runner fourni, politique automatique d'Affectation.

## Amendement CORE-397 : protocole 3, négocié

**27. Le protocole 3 ajoute le disque ; le 2 reste parlé.** Le daemon offre `[3, 2]` à l'ouverture
et le Runner répond la plus haute version qu'il parle ; chaque trame porte ensuite la version
négociée (l'ouverture elle-même, la plus ancienne), pour qu'un pair de protocole 2 les lise
toutes. Le protocole 3 ajoute la requête `purge_caches` et l'événement au mieux `disk_report`,
envoyé avec le battement ; un lien négocié en 2 s'en passe (ADR-0112, points 6 à 8). Un pair qui
ne parle que le protocole 1 reste refusé.

**28. Version et révision se négocient indépendamment.** La révision additive (ADR-0123, le relais
de transcript) vaut quelle que soit la version négociée : `Hello` offre `[3, 2]` à la révision
courante, le Runner répond la version la plus haute et la révision la plus basse des deux. Les trames
du relais portent elles aussi la version négociée.

## Amendement CORE-504 : aucune trame au-delà de 16 Mio

Avant chaque lancement ou reprise sur un Runner fourni, le daemon envoyait tous les artefacts du
Run et les skills livrés dans **un seul** `Seed`, encodé en base64. Passé environ 12 Mo
d'artefacts, la trame dépassait les 16 Mio qu'un transport WebSocket porte par défaut
(`max_frame_size` de tungstenite) : le lecteur du Runner échouait, le transport fermait le lien
**entier** du Runner, chaque Run qui s'y trouvait perdait son lien, et le nœud passait
`Interrupted` (`spawn_aborted`). Chaque nouvel essai reconstruisait le même `Seed`.

**29. Aucune trame au-delà de 16 Mio.** Le core n'envoie jamais une trame de plus de 16 Mio
(`MAX_FRAME_BYTES`, dont 64 Kio laissés à l'enveloppe du transport) : un transport doit en porter
au moins autant (`FrameLink::send`). Trois règles le tiennent :

- le `Seed` part **par lots** d'au plus 4 Mo encodés, l'un après l'autre, chacun attendu ; un
  fichier plus gros que le lot part seul, comme un artefact live (§25). Le registre des artefacts
  injectés (§15) n'est vidé qu'une fois **tous** les lots acceptés ; un lot refusé le garde. La
  provision des fichiers que git ne suit pas passe par les mêmes lots ;
- un fichier de plus de **8 Mio** ne traverse plus le lien (au lieu de 64 Mio) : journalisé avec
  sa taille et la limite, jamais envoyé, et le lancement continue. En base64, 8 Mio tiennent dans
  une trame. Un tel fichier produit **sur** le Runner y est déjà ; un artefact injecté ou une
  entrée écrite côté daemon de plus de 8 Mio n'atteint pas le Runner, qui garde sa copie
  précédente s'il en a une (le registre l'oublie quand même : seul le journal le signale). Dans
  l'autre sens, une sortie de nœud de plus de 8 Mio reste sur le Runner et **n'atteint plus le
  daemon** (avant, une sortie de 8 à 12 Mo passait si la Fin de nœud tenait dans une trame) : la
  demande de fin (`pdo complete`) et la Fin de nœud envoient à sa place une note
  `<fichier>.not-shipped.md` qui nomme le fichier, sa taille, la limite et son chemin sur le
  Runner. La note **tient lieu** du fichier pour une sortie déclarée : le port est écrit (une
  image par la note d'une image, un markdown ou un html par la note de son `output.*`), la
  validation passe et le nœud se termine ; les nœuds suivants du Run, sur le même Runner, lisent
  le fichier lui-même. Seule exception : un markdown dont le port déclare un frontmatter est
  refusé en nommant la limite, car ce frontmatter, que le routage lit, n'est pas sur le disque du
  daemon ; un `when:` évalué sur rien prendrait la mauvaise arête sans le dire. Le panneau du nœud montre la note dans
  le port (« Stayed on the Runner » pour une image). Un fichier non déclaré, lui, n'est pas plus
  affiché que les autres fichiers non déclarés : sa note n'est lisible que dans les artefacts du
  daemon (`pdo run artifact`). La note peut revenir sur le Runner par un `Seed` suivant, à côté
  du fichier, sans effet ;
- toute trame est mesurée avant `link.send` : au-delà de la limite, la requête échoue en nommant
  la taille et la limite, **rien** ne part, et le lien reste ouvert pour les autres Runs. Une
  réponse à un appel de l'agent trop grosse devient une réponse 502 qui le dit, pour que l'appel
  se termine.

**Amendement (CORE-545) : le sens Runner -> daemon est borné à son tour.** Une demande de fin
(`pdo complete`) de 18 Mo de vidéos dans `live/` cassait le lien du Runner, puis le recassait à
chaque ouverture : l'événement, fiable, est renvoyé tant qu'il n'est pas appliqué. Trois règles :

- les fichiers d'un message qui ne se découpe pas (la demande de fin, la Fin de nœud) tiennent
  **ensemble** dans 12 Mio encodés (`SHIPPED_TOTAL_BUDGET_BYTES`), 4 Mio restant au message
  autour. Ils passent dans cet ordre, les plus petits d'abord dans chaque rang : les sorties hors
  de `live/` (ce que lisent les nœuds suivants) et les notes déjà là, la transcription principale,
  celles des sous-agents, puis les fichiers de `live/` (le relais live les a déjà apportés, §25).
  Une sortie laissée sur le Runner y laisse sa note `.not-shipped.md`, qui dit la limite du
  message, et les notes comptent dans le budget ; une transcription laissée est journalisée par
  le Runner. Le daemon n'écrit pas la note d'un fichier qu'il a déjà (apporté par le relais
  live ou par la demande de fin, dont le budget n'a pas les transcriptions) : il garde le
  fichier, tel qu'il l'a reçu ;
- le Runner mesure toute trame avant de l'envoyer (`CurrentLink::send`) : au-delà de la limite,
  rien ne part, l'erreur est journalisée, le lien reste ouvert ;
- une réponse du Runner trop grosse devient l'erreur qui le dit, pour que la requête du daemon se
  termine ; un appel de l'agent trop gros (sa demande de fin, ou les fichiers qu'une commande
  joint, jusqu'à 50 Mo, §26) n'est pas relayé : l'agent lit `413 too_large`, avec ce qu'un
  Runner envoie à la fois (environ 9 Mo de fichiers, encodés deux fois en base64) et quoi faire,
  et le Runner le journalise ;
- un dossier `live/` compte les fichiers arrivés au daemon et liste à part, sous « Stayed on the
  Runner », les notes de ceux restés sur le Runner. La note donne la taille en Mo, sans référence
  interne.

**Amendement (CORE-715) : un fichier importé en cours de Run part par `Seed`, session vive.** Un
fichier qu'une personne importe dans un nœud qui tourne était écrit dans le miroir du daemon
seulement : l'agent recevait un chemin absent de son Runner. L'opération `send_files` du port
Runner (sans effet sur le Runner embarqué) envoie les fichiers de cet import, et le `.gitignore`
de leur dossier, par les mêmes lots. Trois règles :

- l'import attend chaque lot au plus le délai d'une commande (60 s, au lieu des 10 min d'un
  lancement) et s'arrête au premier lot en échec ; il ne répond qu'une fois tout pris ;
- **tout ou rien côté daemon** : Runner injoignable, muet ou qui refuse, la copie du daemon est
  retirée et l'import refusé avec la cause (`runner_unreachable`), sans file d'attente ni renvoi.
  Un lot déjà pris reste sur le Runner ; les fichiers partent avec `overwrite`, un nouvel import
  du même nom le remplace ;
- un fichier de plus de 8 Mio n'est pas laissé de côté en silence, comme au `Seed` d'un
  lancement : l'import entier est refusé **avant toute écriture**, en nommant le fichier et la
  limite (`file_too_large_for_runner`).

Le protocole ne change pas : plusieurs `Seed` pour un même Run étaient déjà légaux, le Runner
applique chacun indépendamment. Pas de nouvelle version ni de nouvelle révision ; un Runner plus
ancien reste compatible.

### Risques restants (hors périmètre)

- ~~Le sens Runner -> daemon n'est pas borné~~ : borné depuis CORE-545 (amendement ci-dessus).
  Une commande peut toujours joindre jusqu'à 50 Mo (§26) : au-delà d'une trame (environ 9 Mo de
  fichiers), elle est refusée (`413`) au lieu d'être découpée.
- Le transport de la Distribution (`WebSocketConfig` explicite, refuser une trame sans couper le
  lien entier) relève de son dépôt.
