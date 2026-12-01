# PDO — Glossaire métier

Glossaire vivant : définitions, volonté produit, vocabulaire à éviter. Le contrat détaillé d'une
décision vit dans `docs/adr/` (renvois « ADR-NNNN »), l'implémentation dans le code, l'historique
dans git. Ce fichier ne porte que la vérité courante — jamais de changelog ni de détail
d'implémentation (voir `docs/agents/domain.md`).

---

## Pipeline

Un **Pipeline** est un DAG nommé, à **orchestration déterministe**, qui décrit l'enchaînement de rôles d'agents pour accomplir une tâche d'ingénierie.

- **Orchestration déterministe** : aucun *LLM-router*. Le routage entre nœuds suit des prédicats mécaniques portés par les edges conditionnelles (`when:`/`else`) et les régions de boucle du bloc `loops:` (ADR-0011). Aucun LLM ne décide à l'exécution quel nœud activer.
- **Pas de routage probabiliste** : le déterminisme porte sur la *structure d'orchestration* (qui appelle qui dans quel ordre), pas sur le contenu produit par chaque nœud (les LLM aux feuilles restent stochastiques).
- **Graphe modifiable pendant l'exécution** : la topologie n'est pas immuable. En mode *Éditer pour ce Run*, l'utilisateur peut éditer le graphe pendant qu'un Run tourne (ADR-0007, ADR-0085) et le scheduler se réajuste au prochain tick. Les nœuds en cours d'exécution restent immutables (cf. *Édition pendant un Run*).
- **Multiples pipelines plutôt qu'embranchements** : pour gérer des trade-offs coût/complexité (ex. *quick-fix* vs *feature-with-adversarial-review*), on définit plusieurs pipelines distincts. Pas un seul pipeline avec des branches.

- **Pipeline validé** : Pipeline rendu disponible au lancement pour un ou plusieurs **Projets**, ou pour **tous les Projets** (actuels et futurs). Un Pipeline que PDO crée, duplique ou importe naît **non validé** — c'est un **Pipeline de test** : il n'est proposé au lancement (New Run, Trigger) que derrière « Afficher les Pipelines de test ». Un Pipeline sans validation enregistrée vaut « tous les Projets ». Un Pipeline validé pour tous peut être **mis en tête pour des Projets** : ces Projets le voient parmi leurs Pipelines, avant ceux de tous. La validation est une donnée de l'instance, pas du YAML : un export n'emporte pas ses Projets. _Éviter_ : « favori », « accès rapide », « publié », « recommandé ».

Contrairement à : Liza (pipelines YAML), Langgraph (conditional edges + LLM-router), TPM workflow (orchestrateur LLM qui décide quand spawner).

---

## Node

Unité atomique d'un Pipeline. Un **Node** représente un rôle. Un Node **`agent`** lance un **harnais agentique** (cf. §*Harnais agentique*) à qui on confie un prompt système qui définit sa mission (Implementer, Planner, Reviewer, etc.). Un node **`script`** exécute du **bash déterministe fourni par l'auteur**, sans LLM (ADR-0017).

Un Node se définit par :

- **Nom** — identifiant lisible affiché dans le canvas.
- **Prompt système** — le rôle, écrit dans la zone de texte qui s'ouvre à l'édition.
- **Ports de sortie — déclarés.** Un ou plusieurs documents produits, chacun un port nommé : c'est le **contrat de production** du Node (avec son schéma de frontmatter optionnel, cf. *Blackboard*). Multi-fan-out supporté. Un port de sortie se résume à **nom + type + frontmatter** (plus son contenu attendu) : il n'a **ni côté** (où un fil part appartient à l'edge, cf. *Ancre d'edge*) **ni accumulation** (portée par l'edge, cf. ci-dessous). Un fichier qui porte encore `side` ou `repeated` sur un port se lit converti (le `side` d'un output devient une `source_anchor` sans offset, celui du `result` d'un End un `target_side` ; le `repeated` d'un port est ignoré) et n'est réécrit qu'à la sauvegarde ou par `pdo migrate`. Rendu : les ports sont listés sur la carte ; une edge se démarre depuis le bord du node et porte le premier output par défaut (cf. *Edges — structure*).
- **Ports d'entrée — émergents.** Un Node ne **déclare pas** ses entrées : elles sont *dérivées des edges entrantes*. Connecter `debugger.repro_steps` vers un Node y crée de facto une entrée `repro_steps`. Plusieurs edges de même nom **poolent** dans une seule entrée-liste — pooling **sémantique**, jamais un groupement visuel des flèches. Sur collision de noms *distincts*, on qualifie par source. L'accumulation cross-itérations est un flag `repeated` porté par l'**edge**, pas par l'entrée.

- **Nœud à la demande** *(terme, YAML `on_demand: true`)* : option d'un Node `agent` ou `script` — comme `interactive` et `orchestrator`, ce n'est pas un type de node. Le runtime ne le lance jamais de lui-même et ne le skippe jamais : il attend que l'utilisateur clique ▶, tant que le Run n'est pas archivé (sur un Run terminé, le clic le ré-ouvre). Ses inputs ne sont pas requis : à son lancement il reçoit la dernière itération terminée de chaque amont connecté, et le préambule dit qu'un input est absent. Ses edges sortantes ne retiennent pas l'aval, qui ne l'attend pas ; une fois terminé, elles partent normalement vers un aval pas encore lancé, et un aval déjà terminé n'est pas relancé. _Éviter_ : « nœud manuel », « nœud optionnel » ; ne pas confondre avec le **Pipeline Manager on demand**.

Asymétrie assumée : le Node *connaît* ses sorties, *découvre* ses entrées au câblage. Conséquence sur la bibliothèque : un Node réutilisable porte ses **outputs + rôle + type**, pas ses inputs (purement pipeline-spécifiques).

Distinct de :

- **NodeRun** — l'exécution d'un Node au sein d'un Pipeline Run précis. Un NodeRun = une session tmux d'un harnais agentique, avec un statut (pending/running/done/failed). Son isolation de travail dépend du Node.

### Isolation de Node

L'**isolation de Node** choisit où un NodeRun travaille : dans un sous-worktree propre, ou directement dans le worktree partagé du Run. Un Node partage le worktree du Run par défaut ; l'isolation est un choix explicite de l'auteur (ADR-0108, qui amende ADR-0060). Ce défaut vaut pour un `agent` comme pour un `script` : l'isolation par Run suffit le plus souvent, et un sous-worktree par Node duplique le dépôt. L'auteur coche l'isolation pour un Node qui tourne en parallèle d'un autre ou dont l'attribution des commits doit être fiable. Le choix reste écrit dans les deux cas : le Document de pipeline dit toujours où le Node travaille, sans le déduire de son type ou de son livrable attendu.

Un Node isolé peut travailler en parallèle sans partager son arbre de travail. Un Node non isolé évite le coût d'un sous-worktree ; s'il s'exécute en même temps qu'un autre Node non isolé, l'auteur accepte qu'ils partagent leurs modifications. PDO ne sérialise pas ce choix à sa place. À la complétion, PDO commite tout changement que Git n'ignore pas, hors les fichiers qu'il a lui-même posés (`.pdo/artifacts/`, `.pdo/prompts/`, le provisionnement) ; le dépôt cible porte la responsabilité d'ignorer les autres fichiers qu'il ne veut pas versionner. Deux Runs ne partagent jamais leur worktree, même lorsqu'ils exécutent la même Pipeline (ADR-0060).

Le Node ne porte aucune responsabilité Git particulière : il modifie les fichiers nécessaires. PDO livre les commits existants et crée un commit déterministe s'il reste des changements, avant que le Node soit déclaré terminé et que l'aval démarre. Ce commit, le merge d'un sous-worktree et le commit de résolution en faveur du Node portent l'**identité git du Node** quand une extension la lui donne (les quatre variables `GIT_AUTHOR_*` / `GIT_COMMITTER_*` de son environnement, figées dans son `NodeStarted`, et elles seules) ; sinon celle du daemon (CORE-43, ADR-0081).
_Éviter_ : « doc-only » et « code-mutating » ; « worktree par pipeline » pour le worktree partagé d'un Run.

### Harnais agentique

Le **harnais agentique** est le programme qui fait tourner l'agent d'un NodeRun (`claude`, `opencode`, …). PDO le lance, l'attache, le tue ; il n'en embarque et n'en fournit aucun.
_Éviter_ : « CLI » comme terme — réservé au binaire `pdo` (cf. *Prompt augmentation*, « capacités CLI ») ; « modèle » (le harnais est le programme, le modèle est ce qu'il appelle) ; « provider ».

- **Résident, jamais one-shot** : un harnais éligible reste vivant après la fin de son tour, dans une session attachable où l'utilisateur peut reprendre la main — c'est le principe même de PDO (ADR-0012). Un harnais qui sort en fin de travail est **inéligible** : sa mort de session serait indiscernable d'un échec (ADR-0032). Contrat d'éligibilité et forme du descripteur → ADR-0045. _Pour `copilot`, c'est le mode `-i <prompt>` (interactif, prompt auto-exécuté) qui tient ce contrat : `-p` sortirait en fin de tour (inéligible), et le prompt positionnel est refusé par le binaire (slot réservé aux sous-commandes, #615)._
- **Précédence à quatre tiers** : `node` → Run → Projet → Configuration d'instance → plancher (`claude`). Résolue une fois **au spawn** et gelée dans l'événement de démarrage du nœud : une édition de YAML ou de Projet n'atteint jamais une itération vivante (ADR-0007). Contrat → ADR-0046.
- **Épinglage ≠ paramétrage** : épingler un harnais sur un node dit « ce rôle exige ce harnais » et le soustrait à un changement de tier supérieur ; la carte des réglages par harnais dit seulement *comment* le node tourne sur chacun.
- **Instrumentation inégale, jamais silencieuse** : coût, résolution de transcript, substrat de fin de tour, détection de menu de limite, staging set, usage de contexte sont des **capacités** écrites harnais par harnais. Absente, la capacité rend la feature absente et le **dit** (« — », jamais `$0`) — ADR-0045.
- **Une capacité est un point de dispatch, pas une case à cocher** : elle nomme *quelle* implémentation PDO appelle, jamais seulement *si* on appelle celle de `claude` (ADR-0051). Un marqueur de capacité qui ne sert que de garde est un piège : ajouter une variante compile et ne change rien. Corollaire : `None` est une **valeur explicite** — l'absence est déclarée, pas déduite d'un dispatch manquant.
- **First-party ≠ déclaré** : un **harnais first-party** a ses capacités implémentées en code et embarquées dans le binaire ; un **harnais déclaré** n'a qu'un descripteur sur disque, donc il se lance, s'attache, se reprend, et se complète à la main — sans coût ni fin de tour. Les deux sont légitimes. La différence est **publiée** dans le *tableau de support* de `docs/reference/harnesses.md`, **généré depuis le code** pour qu'il ne puisse pas mentir, avec la dernière version validée de chaque binaire. _Éviter_ : « harnais supporté » sans dire quelles capacités ; « non supporté » pour un harnais déclaré (il tourne).
- **Prérequis de harnais** *(terme)* : ce que PDO **suppose configuré** et ne configure pas — authentification, dossier de travail approuvé, version installée. PDO ne met en scène le home d'aucun harnais hors sandbox : c'est un prérequis documenté dans `docs/reference/harnesses.md`, pas du code. _Éviter_ : traiter un prérequis absent comme un bug de PDO ; « PDO installe le harnais » (il ne l'embarque ni ne le fournit).
- **Identité de session imposée** *(terme, #702)* : un harnais qui accepte un id de session **au lancement** et le **crée s'il n'existe pas** laisse PDO nommer la session avant qu'elle existe ; le transcript se résout alors par cet id, jamais par répertoire de travail, et deux nœuds concurrents dans le même worktree ne se confondent plus. `claude` et `copilot` le font ; `pi` aussi (`--session-id`, créé-ou-repris, même flag pour la reprise) ; `opencode` non (ADR-0045, limites). La reprise d'un tel harnais est **toujours par identité**, jamais aveugle (`--continue` rouvrirait la dernière session du cwd, la collision qu'on supprime). _Éviter_ : « session par cwd », « résolution par répertoire » pour un harnais qui impose l'identité.
- **Extension de fin de tour** *(terme, `pi`, ADR-0043 appliqué)* : l'équivalent pour `pi` du hook `Stop` de `claude` — une extension éphémère écrite par le daemon par nœud, chargée par `-e`, qui exécute `pdo complete --auto` sur l'événement `agent_settled`. Elle passe par le **trou `{settings}`** du descripteur (un « fichier de réglages injecté », même sens que pour `claude`), pas par un nouveau trou. Régie par le **même** réglage `autocomplete_turn_end`, **décoché par défaut** : décoché, aucun fichier n'est écrit, le token `-e` disparaît, l'agent fait `pdo complete` lui-même. Repli : balayage du tail de la session JSONL (`stopReason`). _Éviter_ : « mode json » comme substrat (mode driver, non résident) ; un second interrupteur propre à `pi`.
- **Coût rapporté en dollars** *(précision d'ADR-0052)* : quand le harnais calcule lui-même un coût **déjà en dollars** par message (`pi` : `usage.cost.total`), c'est un coût **rapporté** de constante de conversion **1.0**, sans `~`. Un message qui porte des **tokens sans coût** (catalogue absent du home : `pi` prévient et tourne) rend le total du nœud **indisponible** (« — »), jamais `$0` ; la ventilation reste (ADR-0052 §3). _Éviter_ : recalculer depuis les tokens ; lire `0` comme gratuit.
- **Sessions d'infra** (Pipeline Manager) : elles suivent le harnais **du Run**, sans modèle ni effort propres.
- **Le binaire se résout dans le `PATH` de l'utilisateur, pas dans celui du service** : un harnais installé par un gestionnaire de paquets utilisateur (Homebrew, nvm) est invisible d'un daemon lancé par systemd. PDO enrichit son `PATH` depuis le shell de login plutôt que d'exiger un symlink (ADR-0055). _Éviter_ : « le binaire n'est pas installé » pour un binaire absent du `PATH` du daemon.

**Transcript** *(terme)* : le journal de session qu'un harnais écrit (messages échangés avec le modèle, appels d'outils). PDO le lit (coût, stats) et le montre dans le détail d'un nœud : questions et réponses visibles, le reste replié, la pensée du modèle jamais affichée, une recherche sur tout le Run. _Éviter_ : « logs », « scrollback » (c'est le terminal).

### Modèle et effort (par node, conditionnés par le harnais)

Le **modèle** dit *quel agent* tourne, le **niveau d'effort** *combien il réfléchit* : orthogonaux entre eux, mais **aucun des deux n'a de sens hors d'un harnais** — un slug Anthropic ne veut rien dire pour `opencode`. Ils vivent donc dans une carte du node, une entrée par harnais, et se lisent dans l'entrée du **harnais gagnant** ; ils n'ont pas de précédence propre (ADR-0046).

- **Texte libre, pass-through, aucune validation** : alias ou id complet, transmis verbatim. Pas d'enum fermé qui périmerait à chaque sortie de modèle — *sharp tool* (ADR-0001).
- **Le mode d'échec d'un modèle appartient au harnais, pas à PDO** : `claude` sort non-zéro sur un id invalide, donc le designer le voit ; `opencode` **retombe en silence sur son défaut** quand le modèle demandé est injoignable, et le nœud tourne *vert* avec un autre modèle que celui écrit. L'asymétrie « le modèle échoue fort, l'effort échoue en silence » (#268) n'est donc pas une propriété du produit — elle se vérifie harnais par harnais (ADR-0045).
- **Un harnais peut n'avoir aucun axe d'effort** — `opencode` ne l'expose pas au lancement. L'UI grise alors le picker : c'est une absence déclarée, pas un défaut.
- **Catalogue déduit, jamais écrit en dur** *(terme, ADR-0053)* : les modèles et les niveaux d'effort **offerts** pour un harnais sont **déduits du binaire installé** par le daemon, puis publiés dans `GET /settings` ; le client les affiche au lieu de les connaître. Un catalogue en dur périme à chaque release du harnais et fait proposer le vocabulaire de `claude` à tous les autres. La **valeur** reste du texte libre pass-through (ci-dessus) : on déduit ce qu'on **offre**, on ne valide pas ce qu'on **reçoit**. _Éviter_ : « liste des modèles supportés » (c'est la liste offerte par ce binaire, à cette version) ; dupliquer le catalogue côté client.
- **Le catalogue se lit d'abord dans la source *générée*** *(terme, ADR-0056)* : un binaire n'énumère pas forcément là où on regarde. Le catalogue a quatre sources, par préférence décroissante — le **script de complétion** (`<binaire> completion bash`, généré à partir des choix que le CLI déclare, donc préféré), la **liste de modèles** (`<binaire> --list-models`, table générée depuis le catalogue embarqué, avec la fenêtre de contexte par modèle — `pi`, #702), le **sujet d'aide des réglages** (`<binaire> help config`), puis `--help`. Chaque axe (modèles, efforts) appartient à la **source la mieux placée qui répond pour lui**. `--help` tourne en premier quand même, parce que c'est là qu'un CLI **déclare ses sous-commandes** : on n'exécute que celles qu'il annonce (`claude` n'a pas de `completion` et lit l'argv comme un prompt — la lancer à l'aveugle coûterait un timeout de cinq secondes dans une réponse `/settings`). Mesuré : le `--help` de copilot 1.0.80 énumère ses efforts mais décrit `--model` en prose — le lire seul faisait conclure « copilot n'a pas de catalogue » alors qu'il en a un (#629). _Éviter_ : « la source du catalogue » au singulier ; choisir la source par nom de harnais (l'échelle est harnais-agnostique).
- **Effort demandé ≠ effort obtenu** : le flag exprime une **intention** — un niveau non supporté retombe en silence, un plafond d'organisation peut clamper, un skill/sous-agent peut surclasser le niveau de session. À lire comme un levier de déterminisme et de latence, pas un cadran de coût. _Éviter_ : « effort garanti », « effort du run », « mode économique », « modèle global », « modèle du run ».
- **Sémantique, pas layout** : la carte entre dans le **diff sémantique** et le `content_hash` de la bibliothèque.
- **S'applique aux nodes qui lancent un agent** (`agent`), jamais à un node `script`.
- **Ce que la reprise conserve dépend du harnais** : sur `claude`, le modèle survit, l'effort non — PDO le re-pose depuis l'événement de démarrage, jamais depuis le YAML courant, qui a pu être édité entre-temps (#424, ADR-0007). Le YAML est la vérité au *spawn*, l'event log au *resume*.
- **Modèle observé / effort observé** *(termes, ADR-0065)* : la valeur que la **source du harnais** rapporte pour une exécution (modèle par message, effort quand la source le porte : `pi`, `copilot`), par opposition au **modèle demandé / effort demandé**, l'intention gelée dans l'événement de démarrage. Stats lit l'observé d'abord, le demandé en repli, et dit toujours la provenance. Un modèle est son **id verbatim**, une seule ligne quel que soit le harnais ; un alias épinglé et un id observé font deux lignes, que seule une **Absorption** posée par l'opérateur peut réunir. _Éviter_ : « modèle du node » sans dire lequel des deux ; « modèle réel » (observé) ; normaliser des ids.
- **Défaut d'instance** (#347) : un modèle par harnais peut être posé daemon-wide (Configuration d'instance, ADR-0015).

### Profil agentique

Un **profil agentique** est un réglage d'instance nommé et réutilisable qui associe un harnais agentique obligatoire à un modèle et un niveau d'effort facultatifs. Son identité ne dépend pas de son nom, qui peut changer sans casser ses référents.

Là où PDO choisit aujourd'hui un harnais, avec ou sans modèle et effort, l'utilisateur choisit **Inherit**, un profil agentique nommé, ou **Custom**. Inherit poursuit la précédence `Node → Run → Projet → Configuration d'instance → Default` ; un profil nommé fournit sa combinaison complète ; Custom porte à ce tier une combinaison complète non réutilisable. Le pipeline distingue visuellement les nodes qui suivent un profil de ceux qui utilisent Custom.

Le profil **Default** est le plancher modifiable et renommable de l'instance, avec une identité réservée et sans suppression possible ; il vaut initialement `claude`, sans modèle ni effort. La référence à tout profil reste vivante jusqu'au démarrage du node, qui en gèle alors les valeurs pour cette exécution. Un profil référencé puis supprimé produit un avertissement et reprend la précédence au tier suivant.

Les noms de profils sont uniques sans distinction de casse. Un picker affiche le nom puis la combinaison `harnais - modèle - effort`, en signalant les valeurs absentes. Avant une suppression, PDO liste toutes les références encore vivantes ; les NodeRuns déjà démarrés n'en font pas partie.

Modifier un profil ne modifie ni ne salit les pipelines qui le référencent ; leur affichage reflète sa valeur vivante. Un profil absent apparaît dans l'avertissement global du pipeline et dans le picker qui porte la référence cassée.
_Éviter_ : « profil » seul (ambigu avec le profil de staging), « preset », « template », « copie du profil », « override manuel », « ancien mode » pour Custom.

### Node `script` — exécution déterministe (ADR-0017)

Un node **`script`** exécute le bash de l'auteur au lieu de lancer Claude, dans une **session tmux** attachable comme tout NodeRun (ADR-0005) : exit 0 ⇒ `completed`, non-zéro ou timeout ⇒ `failed`. Il partage le worktree du Run par défaut, comme un `agent`, et porte le même choix d'isolation (cf. *Isolation de Node*).

- **I/O par variables d'environnement** (`PDO_INPUT_<PORT>`, `PDO_OUTPUT_<PORT>`, `PDO_ARTIFACTS_DIR`, `PDO_VAR_<NAME>`…) : un script ne lit pas le préambule prose. Un tour de collection reçoit son item dans `PDO_ITEM` et le nombre de tours dans `PDO_ITEM_TOTAL` (son rang est `PDO_NODE_ITER`), ce qu'un agent lit sous « Collection Context ». Il écrit lui-même ses outputs ; la validation d'outputs s'applique en **fail-fast** (pas de retry interactif — la session a quitté). Contrat de refus → ADR-0035.
- **Corps** stocké dans le slot prompt du node. Un corps vide fait échouer le lancement (fail-loud).
- **Ni `model` ni `effort`** (aucun agent lancé).
- **Sharp tool** : même surface de confiance que le guard de Trigger et le bash d'un agent — le bash de l'auteur dans son propre pipeline. Un script non isolé qui commit laisse l'arbre propre : responsabilité de l'auteur.

## Dataflow

Modèle (A) — **document-first, code en side-channel** :

- Les arêtes du DAG transportent **uniquement des documents** (artefacts markdown).
- Le **code** vit dans la branche du Pipeline Run. Quand un NodeRun isolé finit, son sous-worktree est mergé dans cette branche. Quand un NodeRun non isolé finit, ses changements non ignorés y sont committés directement. Un NodeRun isolé lancé ensuite fork depuis cet état.
- Les wires de l'éditeur = dataflow documentaire intentionnel. L'état du code suit en arrière-plan.

---

## Edges conditionnelles — le routage vit sur l'arête

**La condition de routage vit directement sur l'edge**, attachée à l'output port qu'elle quitte (ADR-0011 ; les nœuds `Switch`/`Loop`/`ForEach` sont supprimés). Le `review` d'un Reviewer va directement vers `implementer` (`verdict=FAIL`) ou `end` (`verdict=PASS`), chaque arête gardée, sans nœud intermédiaire.

### Forme

Une edge porte une clause `when:` **optionnelle**. Sans clause, l'edge est inconditionnelle.

**Conditions** *(terme)* : le nom, dans l'UI, de la clause `when:` d'une edge, c'est-à-dire la liste de ses prédicats (AND). Le YAML garde la clé `when:`. Une edge sans condition est **Always** ; une edge `else` n'a pas de conditions. _Éviter_ : « When » comme libellé d'UI, « filtre », « règle ».

### Évaluation — multi-match, pas d'ordre

À l'arrivée d'un artefact sur un output port, **toutes** les edges sortantes dont la clause est satisfaite **firent** — le flux peut fan-out vers plusieurs nœuds simultanément. Pas de `first-match-wins`. Si deux conditions se chevauchent, les deux branches partent : c'est voulu (ADR-0001, *sharp tool*) — le designer écrit des conditions disjointes pour un XOR, ou fait converger le fan-out sur un nœud aval (cf. *Convergence*). Une edge **`else`** fire **uniquement si aucune edge sœur** (même output port source) n'a matché.

Feedback runtime : un nœud qui a firé passe au vert ; les edges déclenchées sont marquées sur le canvas.

### Champs référençables

- Tout champ de frontmatter de l'artefact quittant le port source.
- Toute variable pipeline `$<name>`.
- **`iter`** — le compteur de la région englobante (cf. *Loops*). Sert notamment à câbler une sortie d'épuisement (`iter: { gte: $max }`).

Prédicats : `eq`, `neq`, `lt`, `lte`, `gt`, `gte`, `in`, `not_in`. Pas d'eval libre, jamais de LLM-router. Plusieurs prédicats dans une clause sont **AND'd** ; pour OR, `in: [...]` sur un champ, ou plusieurs edges sœurs vers la même target.

---

## Loops — boucles matérialisées, nommées

Une boucle est une **entrée nommée du bloc `loops:`** du YAML, qui référence un ensemble de nœuds membres. Le mot *région* désigne son **rendu** sur le canvas (boîte translucide autour des membres). Les edges restent uniformes : **aucune edge n'est marquée « back-edge »**, son rôle est *dérivé* de la boucle, jamais stocké.

Pourquoi une identité nommée plutôt qu'une détection de cycle pure : « quelle edge est *la* back-edge » est une propriété topologique globale qui bascule quand on édite le graphe ailleurs. Un **id stable** sort cette identité de la topologie, stabilise la persistance du bound, et ouvre les boucles imbriquées. Cf. ADR-0011.

### Forme

- `members` : **liste explicite d'ids de nœuds, ≥ 1** (jamais spatial — déplacer un nœud hors de la boîte ne le retire pas de la boucle). Une boucle n'est pas nécessairement un sous-graphe : un seul membre est légal et fréquent (`collection` à un membre = un fan-out par item ; `bounded` à un membre = self-edge jusqu'à `max_iter`).
- **Entrée** = le membre ayant une in-edge depuis un non-membre. **Re-entry** = une edge d'un membre vers cette entrée.
- **Rendu** : boîte englobante (≥ 2 membres) ou marqueur compact (1 membre), header `↻ X/Y` ou `⇉ laps/total`, **en lecture seule sur le canvas** — id et `max_iter` se consultent/s'éditent dans l'**inspecteur de région**.

### Deux drivers

- **`bounded`** — driver = compteur `max_iter`. **Naît par auto-détection d'un cycle** (self-edge incluse) : id généré + `max_iter` par défaut, pour qu'un cycle ne soit jamais accidentellement non-borné. L'auto-détection vit **à la frontière du modèle, pas dans le geste** (#396, addendum ADR-0011) : le parse matérialise les régions manquantes, donc tout lecteur — éditeur, snapshot de run, jumeau de bibliothèque — voit la même boucle. Dérivée, jamais écrite : ouvrir un pipeline ne salit pas l'onglet et ne réécrit pas le YAML.
- **`collection`** — driver = `over: <field>`, liste lue dans la frontmatter de l'artefact entrant. **Naît par geste explicite** (clic droit → « Fan out over "<field>" ») : un fan-out parallèle n'a aucune signature topologique à détecter. Câblé live (ADR-0026) — **v1 mono-membre**. **Les laps sont réellement concurrents** : c'est la seule exception à « un nœud a au plus une itération vive » (garde de transition #212), bornée par la projection de région (région ouverte, nœud gouverné, `iter` dans les bornes). Hors de ces bornes le refus tient. _Éviter_ : sérialiser le fan-out pour « respecter » #212, ou élargir le garde à tous les nœuds (mesuré en #453 : la barrière ne firait jamais).

### Compteur d'itération

- **Par-boucle**, keyé sur l'`id`. Tout nœud **membre** estampille ses artefacts avec l'`iter` courant. Un nœud hors boucle n'est **jamais re-spawné par un lap** (#195/#199).
- **Résolution d'inputs** (canonique, #194/#210) : un input se résout vers **la dernière itération complétée** du nœud source — jamais l'artefact d'une itération échouée, jamais un alignement positionnel sur l'`iter` du consommateur.
- `bounded` : le compteur **incrémente quand une re-entry fire**, et l'entrée est re-spawnée **une seule fois par lap** même si plusieurs re-entries firent (coalescées). La barrière de lap dans un body multi-nœuds est le fan-in naturel du nœud de jointure.
- Adressage : `reviewer/iter-2/review/output.md`. L'accumulation (`repeated: true`) suit la même quarantaine : un artefact par lap **complété** du nœud source, ordonné par N — la résolution passe par la projection, jamais par un glob disque brut (#353).

### Sortie de boucle

- **Succès anticipé** : une edge forward conditionnelle quittant un membre (`verdict=PASS → end`).
- **Épuisement** (`bounded`) : à `iter = max_iter`, la re-entry est plafonnée. Le designer **peut** câbler une sortie d'épuisement (`when: { iter: { gte: $max } }`). Sinon, la boucle entre dans un état **bloqué « exhausted — unrouted »** explicite (jamais de stall silencieux), routable par le Pipeline Manager. Pas d'auto-proceed implicite.
- **Plafond de coût** *(terme, `max_cost_usd`, ADR-0102)* : borne **optionnelle**, en dollars, du **coût de boucle** d'une boucle `bounded`, sans défaut, à côté de `max_iter` ; le premier des deux plafonds atteint arrête la boucle. Vérifié **à la re-entry** seulement : le lap en cours finit, le suivant ne démarre pas (dépassement borné à un lap). Atteint, il **ne suit pas** la sortie d'épuisement : le Run passe `AwaitingUser` avec la raison **« budget reached »**, distincte de « exhausted — unrouted ». Éditable à chaud par « Edit for this run », la CLI, le Pipeline Manager et l'API d'extension, y compris **sous le coût déjà dépensé** (le geste « arrête-toi à la fin du lap ») ; relevé sur un Run arrêté, il relance la re-entry. Pas de plafond de coût sur une `collection`. _Éviter_ : « budget de Run » (il est par boucle), « limite de tokens » (l'unité est le dollar estimé).
- **Coût de boucle** *(terme)* : somme des **Coûts (est.)** des exécutions des nœuds **membres** de la boucle (sous-agents compris) depuis l'entrée dans la boucle ; il repart de zéro avec le compteur d'itération. Un nœud membre de deux boucles compte dans les deux. Un membre non chiffrable rend le coût de boucle **partiel** : la part connue compte, jamais `$0` pour l'inconnu, et le partiel est dit. Affiché **toujours** dans le header de région (`↻ 3/5 · ~$1.20`, `/ $5` quand un plafond est posé). _Éviter_ : « coût du lap » (c'est un cumul).
- **`collection`** : **barrière** — les edges quittant la boucle firent **une seule fois, quand tous les items sont terminés**. Liste vide → barrière immédiate. Items isolés → chacun son sous-worktree, fusionné dans la branche du Run à sa complétion ; la convergence se fait sur le nœud aval.

### Imbrication — différée

Le modèle à id autorise de *déclarer* `inner ⊂ outer`, mais la sémantique d'itération imbriquée est **différée** : v1 = itération plate, un seul niveau.

### Édition pendant un Run & intra-Run

Supprimer l'edge qui retire le **dernier cycle** d'une boucle `bounded` déclenche un popup de confirmation ; confirmé, l'entrée `loops:` part avec son état. L'interaction avec un Run actif est régie par ADR-0007 et ADR-0085. Les compteurs `iter` repartent de zéro à chaque Run.

---

## Edges — structure

Une edge câble **un ou plusieurs output ports d'un même node source** vers un node target, et porte une clause `when:` optionnelle. Elle est **une seule edge pour le runtime** : elle fire une fois, à la complétion du node source, et dépose **un input émergent par port porté** sur la cible (ADR-0073). Un port par edge reste la forme courante ; la forme YAML à un port est inchangée, celle à plusieurs ports est additive. La terminaison du Run passe toujours par un edge vers le nœud `End` mandatoire (#39).

- **Output porté** *(terme)* : le ou les ports source d'une edge. À la création, l'edge porte le **premier output déclaré** du node ; le choix se révise dans la section **Outputs** du panneau de détail de l'edge (une case par output déclaré, **au moins une cochée** — décocher la dernière est refusé). _Éviter_ : « port de l'edge » (ambigu avec l'input cible), « edge par port ».
- **Deux formes YAML, additives** : `source: {node, port}` tant qu'un seul port est porté — **inchangée**, et c'est celle **réémise** dès qu'il n'y en a qu'un, donc un pipeline existant se rouvre et se sauve à l'identique ; `source: {node, ports: [a, b]}` au-delà. Le diff sémantique compare l'**ensemble** des ports, pas leur ordre.
- **Nom de l'input émergent** : une edge à un port dépose son input sous `target.port` (ce que veulent une poignée déclarée — le `result` du End — et tous les fichiers antérieurs) ; dès deux ports, chaque input prend le nom **de son propre port**.
- **`when` et multi-port** : une clause `when` **désigne le port** dont elle lit la frontmatter ; le verdict s'applique à l'edge entière, donc à tous ses ports (ADR-0073). Le port se lit dans le **nom du champ** : `has_design_work` tant qu'un seul port est porté (implicite, forme inchangée), `design.has_design_work` dès qu'il y en a plusieurs. `iter`, `$variables` et `any` ne sont jamais qualifiés — ils n'appartiennent à aucun output. Côté daemon, la frontmatter du producteur est publiée sous les **deux** orthographes (fusionnée et qualifiée par port), ce qui est exactement ce qui rend la forme implicite rétrocompatible.
- **Bord = drag-source** : une edge se démarre depuis **n'importe quel point du bord** du node source ; il n'y a plus de dot par output. Elle atterrit **sur le corps** du node cible (`target_side`, ci-dessous). Une edge naît **uniquement d'un drag** (#934) : cliquer un bord puis un autre node ne connecte rien, partout sur le canvas ; un clic simple sur le bord vaut un clic sur la carte. Le bord est une bande fine, de largeur constante à l'écran quel que soit le zoom, pour laisser la carte au drag du node. _Éviter_ : « click-to-connect », « connexion par clic ».

### Routage — `mode` + `waypoints` (#154) et grille de câblage (ADR-0072, ADR-0076)

Le tracé d'une edge est **orthogonal**. La création à la souris est **progressive** : le tracé suit le curseur par incréments sur la **grille de câblage**, chaque cellule franchie ajoutant un segment ; l'edge naît donc en `mode: manual` avec ses `waypoints`. `Shift` enfoncé libère le tracé de la grille (il colle au curseur) ; relâcher `Shift` **ré-origine la grille sur le point courant**. La même sémantique de `Shift` vaut pour le drag d'un segment existant, qui snappe à la grille par défaut ; les autres waypoints ne sont **jamais re-snappés**. « Re-route automatically » efface les waypoints et recalcule un tracé auto-routé, lui aussi aligné sur la grille.

- **Grille de câblage** *(terme)* : le treillis sur lequel un tracé snappe. Son pas est une **taille de grille** (ADR-0076, supersede ADR-0072). La grille décorative du fond est une autre chose, dessinée au même pas. Son **feedback** pendant le geste (`none` / `dots` / `lines`, défaut `dots`) est un réglage de confort par navigateur. _Éviter_ : « snap grid utilisateur », « pas de grille du projet ».
- **Taille de grille** *(terme, `S` / `M` / `L` = 20 / 30 / 40 px, défaut `M`)* : le pas de la grille de câblage d'un pipeline. Le pipeline peut **porter la sienne** (`grid_size`, choisie dans Pipeline info, écrite dans le fichier : un pipeline partagé se rend alors pareil partout). Sinon il suit le **défaut global**, un réglage par navigateur (Settings › Appearance › Interface). Changer de taille ne **re-snappe jamais** les waypoints existants. `grid_size` est du **layout**, comme `mode` + `waypoints`. _Éviter_ : « zoom de grille », « densité ».
- **Pas d'accroche** *(terme, CORE-88)* : le pas sur lequel un geste (tracé, drag de segment) snappe **au zoom courant** : la taille de grille, multipliée par 2, 4, 8… tant qu'une cellule fait moins de 16 px à l'écran ; zoomé, la taille de grille elle-même, jamais une subdivision. Tout point posé reste donc sur la grille de câblage, et rien de persisté ne dépend du zoom. Une pastille au curseur le dit (« snap ×4 · 120px »). _Éviter_ : « demi-pas », « grille du zoom ».
- Supprimer un waypoint = dragger jusqu'à aligner deux segments (fusion). Aucun geste au clic droit sur un segment ; le clic droit sur une poignée de segment **ne fait rien**.
- **Jambe perpendiculaire** *(terme)* : le premier et le dernier segment d'une edge sortent et entrent **perpendiculairement** au côté qu'ils touchent, sur au moins une cellule de la taille de grille en vigueur (plancher 16 px). Ils sont **structurels** : ni poignée de drag, ni waypoint persisté — ils se redérivent des ancres à chaque rendu. Les `waypoints` ne stockent que les points **entre** les deux jambes. _Éviter_ : persister les points d'approche (ils dérivent et le rendu contourne la copie périmée).

`mode` + `waypoints` (comme `view` sur les nœuds, et `grid_size` au niveau du pipeline) sont du **layout, pas de la sémantique** : ils persistent **dans le fichier pipeline** (le routage voyage quand un workflow est partagé) mais sont **exclus du diff sémantique** — deux pipelines ne différant que par leur layout comparent **égaux**. Le partitionnement layout/sémantique a un propriétaire unique côté frontend, miroité côté daemon avec des gardes d'exhaustivité (#154, #355, #395).

### Ancrage de l'edge entrante — `target_side` (#168) et ancres par edge (#844)

Les inputs étant émergents, une flèche entrante atterrit **sur le corps** du nœud cible. `target_side` mémorise de quel côté (le plus proche du point de dépôt). C'est du **layout** : persiste dans le fichier, exclu du diff sémantique. Le nœud `End` atterrit de même sur **n'importe lequel de ses bords** (#840) : son `result` déclaré est le port que l'edge porte, pas un endroit de la carte ; une edge vers `End` sans ancre (fichier antérieur) garde le côté que déclarait `result`, devenu son `target_side` au chargement.

- **Ancre d'edge** *(terme, `{side, offset}`)* : **où** sur le bord d'une carte un fil part (`source_anchor`) ou atterrit (`target_anchor`) — le côté, plus la distance **le long** de ce côté, à au moins 10 px des coins. Le départ comme l'arrivée sont pris **au point visé** : le fil part de là où la souris a saisi le bord, et la flèche atterrit là où on a visé. Absente ⇒ le **milieu** du côté, c'est-à-dire la géométrie d'avant #844 : un pipeline existant se rouvre et se sauve à l'identique. Une ancre **sans `offset`** vaut aussi le milieu de son côté : c'est la forme qu'écrit la conversion de l'ancien côté d'un output. Layout, comme `target_side`. _Éviter_ : « position du port », « côté du port », « output repeated » (l'ancre n'appartient pas à un port, mais à l'edge).

### Labels et ordre de dessin — layout par edge

- **Label d'output** *(terme)* : le nom d'un output porté, affiché **près du départ** de l'edge, discret et visuellement distinct du label de condition. Un label par port ; l'affichage est un **toggle par edge** (tous ou aucun), **actif par défaut si le node source déclare ≥ 2 outputs**. Placement par défaut en alternance autour de la base de la flèche (1er à gauche/au-dessus, 2e à droite/en dessous, puis en s'éloignant), selon que la flèche est verticale ou horizontale ; chaque label est déplaçable librement.
- **Edge cassée** *(terme, CORE-88)* : une edge qui porte un output que son node source ne déclare plus (renommé ou retiré dans le fichier). Elle se dessine en rouge pointillé, nomme le port absent et se supprime d'un clic (Undo la rétablit) ; elle n'est jamais masquée. Le renommage d'un output depuis l'inspecteur, lui, ne casse rien : il s'applique à la validation du champ (↵ ou sortie), ses edges suivent, et l'input émergent nommé d'après lui en aval est renommé avec. Un nom déjà pris sur le node est refusé. _Éviter_ : « edge fantôme ».
- **Label de condition** : la clause `when`/`else` rendue sur l'edge ; au milieu par défaut, **décalé de 15 px hors du trait** (à cheval dessus il masquait la poignée de segment du milieu et bloquait son drag), **déplaçable librement** sur le canvas. Il appartient à l'edge : supprimer l'edge le supprime.
- **Position de label** : **coordonnées absolues** du canvas, par label ; absente = placement par défaut.
- **Ordre de dessin** : une edge se dessine **au-dessus des nodes** par défaut ; un paramètre par edge la passe dessous.

Toutes ces valeurs (toggle, positions, ordre de dessin) sont du **layout** : persistées dans le fichier, exclues du diff sémantique, sans réglage global. Elles s'écrivent sur l'edge en `show_output_labels`, `output_label_pos` (par port porté), `condition_label_pos` et `below_nodes`, chacune **émise seulement si non-défaut** — un pipeline que personne n'a redécoré se rouvre et se sauve à l'identique. `show_output_labels` n'a **pas** de défaut constant : son absence veut dire « suis le nombre d'outputs déclarés », donc une valeur explicite s'écrit même quand elle coïncide avec la dérivation du moment.

---

## Note (note de canvas)

Une **Note** est une annotation de documentation **inerte** posée sur le canvas : un texte libre épinglé près d'un groupe de nœuds pour expliquer une intention. Elle **n'est pas un Node** — aucun type, aucun port, aucune edge, aucune session : le runtime l'**ignore entièrement** (ADR-0018).

- **Persistée dans un bloc racine `notes:`** du YAML (sibling de `loops:`/`edges:`, jamais dans `nodes:`).
- **`content` = texte brut en v1** — pas de markdown, pour ne pas ouvrir une seconde surface de rendu (ADR-0013/0018).
- **`view` = layout, pas sémantique** : deux pipelines ne différant que par leurs notes comparent égaux.
- **Mutable pendant un Run** : inerte, aucune session à orphaner — jamais rejetée sur un Run actif (contraste avec la suppression d'un node non-`pending`, interdite par ADR-0007).

_Éviter_ : « commentaire » (évoque un commentaire YAML `#` ou d'issue), « placeholder annoté » (qui est un **vrai** nœud `agent` produit par l'import de workflow, ADR-0016).

---

## Blackboard

Le **Blackboard** est le store partagé où vivent tous les artefacts d'un Pipeline Run, persistés et adressés par chemin.

- **Localisation** : `<pipeline-worktree>/.pdo/artifacts/`. Suit la branche du Pipeline Run. Part au cleanup **du worktree** — mais est d'abord copié vers le *Blackboard archivé* (cf. §*Cleanup vs archive*, ADR-0020).
- **Format** : markdown brut avec **YAML frontmatter** pour les métadonnées structurées. Le corps reste lisible humainement, le frontmatter est parsable par le runtime.
- **Wires** : un wire de `Node A → Node B` n'est pas un transport ; c'est une **déclaration de dépendance**. Le runtime traduit en : *« avant de lancer B, attendre que A ait posé son artefact ; l'input port de B le lit depuis le Blackboard »*.
- **Cycles** : chaque tour écrit dans un sous-dossier `iter-<N>/`.

**Blackboard archivé** *(terme)* : copie **durable et lecture seule** du Blackboard d'un Run (plus son `pipeline.yaml` + prompts), écrite sous `~/.pdo/runs/<run-id>/` (store global) à l'archivage, **avant** la suppression du worktree. C'est ce qui permet de rouvrir un Run `archived` et d'accéder à ses outputs. Sa suppression relève du `forget` (ADR-0020, ADR-0024).

### Schéma d'adressage

```
<pipeline-worktree>/.pdo/artifacts/<node-id>/iter-<N>/<port-name>.md
```

Résolution des inputs : wire simple → dernière itération **complétée** du nœud source ; wire d'accumulation (`repeated`) → un artefact par itération complétée, ordonné par N. La résolution passe par la projection, pas par un glob disque (#353).

**html** *(type de port de sortie)* : un port dont l'artefact est un `output.html` **rendu** dans une iframe sandboxée — HTML + CSS statiques, **aucun JS exécuté**, jamais servi en `text/html` par le daemon (ADR-0028). Surface de relecture, non consommée en aval en v1. Pour montrer un prototype navigable, on passe par un **Page mount** (ADR-0066), pas par ce port. _Éviter_ : « aperçu HTML interactif ».

**files** *(type de port de sortie)* : un port dont l'artefact est **un fichier ou plus, de tout format**, déposés dans le dossier du port (`<node-id>/iter-<N>/<port>/`). `pdo complete` refuse un dossier sans fichier (`missing_outputs`) ; un ou vingt, peu importe. Il passe sur les edges : l'aval reçoit **le dossier**, pas un fichier (une accumulation, un dossier par itération complétée). Dans la vue du Run, chaque fichier se télécharge, et le port entier en zip (« Download all »). Un seul type, pas de variante « un seul fichier ». _Éviter_ : « pièce jointe » (celle d'un Run ou d'un Node importé), « file » au singulier.

### Frontmatter — minimal

La frontmatter sert au *runtime* (parser un verdict, router) — **pas** à structurer le contenu. Tout ce qui est destiné à être lu par un autre LLM reste dans le **corps** markdown. Pas de structures imbriquées ni de listes lourdes en frontmatter.

### Schéma déclaratif par output port

Un Node peut **déclarer le schéma de frontmatter attendu** sur chacun de ses output ports. Le runtime l'utilise pour (a) injecter une description précise dans le préambule et (b) **valider à la complétion**.

Types supportés v1 : `enum` (avec `allowed`), `int`, `string`, `bool`, `list` (de strings). Si un cas concret force plus, on étend.

**Pas de typage côté input** — l'agent fait du best-effort sur ce qu'il reçoit. Asymétrie volontaire : l'output est un contrat de production mécaniquement vérifiable ; l'input est un contexte que l'agent interprète.

### Artefact live

**Artefact live** *(terme, ADR-0089)* : fichier qu'un Node produit **pendant** le Run pour que les humains suivent son travail, hors de ses outputs. Un Node peut en **déclarer** (nom, type, contenu attendu, schéma de frontmatter), annoncés par le préambule pour guider le modèle mais **jamais exigés**, et peut être autorisé à en publier d'autres de lui-même. `pdo complete` ne les vérifie jamais ; aucune edge ne les porte ; aucun routage ne lit leur frontmatter, affiché tel quel dans la vue du Run. Un contenu utile à l'aval passe par un output. _Éviter_ : « output intermédiaire », « artefact intermédiaire », « running artifact » ; ne pas confondre avec l'**output partiel** d'une tentative `Interrupted` (ADR-0049).

### Validation à la complétion + fallback tmux

Quand un NodeRun signale `pdo complete`, le runtime valide la frontmatter contre le schéma déclaré. Si mismatch : **fallback** — un message est envoyé dans la session tmux du NodeRun (« corrige et retry »), le nœud reste `running` ; **1 retry max**, puis `failed`. Ce mécanisme évite de fail loud sur une erreur que l'agent peut corriger seul, tout en bornant la dérive. Formes de refus exactes → ADR-0035.

### Contrat de refus de la complétion (ADR-0035)

Une tentative de complétion (`pdo complete` ou *Approve*) a **quatre issues** : **Completed** (2xx), **NoOp** (2xx — doublon légal sur un nœud déjà terminal, aucun événement), **Refused** (**jamais 2xx** — slug d'erreur stable + `recoverable` disant si c'est encore le tour de l'agent), panne/cible inconnue (404/500/410). Le point de discrimination est le **slug**, jamais le statut HTTP. Les codes de sortie de `pdo complete` (0/3/4/1) sont un **contrat public** : un refus terminal (exit 4) ne doit **pas** enchaîner sur `pdo fail` (l'échec est déjà enregistré). Détail complet → ADR-0035.

_Éviter_ : « erreur de complétion » pour un refus récupérable (rien n'est cassé, c'est encore le tour de l'agent) ; « échec de `pdo complete` » pour un noop (c'est un succès).

### Avance détachée après transition terminale (ADR-0023)

Le 2xx de `pdo complete` (et `fail`/`skip`) signifie « ton événement terminal est durablement enregistré et l'avance est planifiée », **pas** « le run a avancé » — et, depuis ADR-0035, aussi « ta complétion n'a pas été refusée ». L'avance s'exécute sur une tâche détachée de la requête HTTP (le reap tue la session du client `pdo` lui-même — inline, l'avance était silencieusement perdue). Les erreurs de validation restent renvoyées in-request ; les erreurs d'avance surfacent via `RunFailed` + logs.

---

## Variables pipeline

Une pipeline déclare au niveau racine un bloc `variables:` — paires nom/valeur typées référençables dans toute clause `when:` via `$<name>`.

**Override au lancement d'un Run** : `POST /runs` peut inclure un objet `variables:` qui écrase les valeurs déclarées. Pas d'expressions calculées — uniquement des littéraux ; la logique reste dans les `when:`.

---

## Prompt augmentation — déterministe

Chaque NodeRun voit son prompt construit en deux couches :

1. **Prompt utilisateur** — le rôle, écrit par le designer du pipeline.
2. **Préambule runtime** — généré déterministiquement à partir des ports configurés, écrit par PDO à chaque NodeRun.

Le préambule contient au minimum : les **inputs disponibles** (nom du port + chemin sur disque), les **outputs attendus** (chemin où écrire + schéma de frontmatter requis), les **capacités CLI** (`pdo complete`, `pdo fail --reason` — pas packagées en skills : 100 % systématiques, sans bénéfice de progressive disclosure), l'**itération courante**, et les **variables pipeline résolues**.

**Préambule de base** *(terme, #588)* : le préambule est **identique pour tous les nœuds agentiques** et ne parle ni d'interactivité ni d'orchestration. Ces conduites arrivent par un **Skill de toggle** : activer `interactive` (resp. `orchestrator`) ajoute la référence `pdo-interactive` (resp. `pdo-orchestrate`) aux skills du nœud, retirable avec avertissement, et PDO dépose la ligne d'invocation `/pdo-interactive` (resp. `/pdo-orchestrate`) après le prompt du rôle au spawn. Le préambule dit à **tout** nœud de lancer `pdo complete` ; c'est le **refus** du daemon qui apprend à l'agent qu'il est interactif (ADR-0068), jamais une consigne préalable. _Éviter_ : « préambule interactif », « amendement Orchestration » comme bloc de prose (il ne reste que la ligne d'invocation).

**Contenu attendu** *(consigne d'output)* : consigne optionnelle attachée à tout type d'output produit par un node agentique. Injectée dans le préambule pour guider la production, elle n'est pas validée mécaniquement : la présence de l'artefact et sa frontmatter restent les contrats vérifiables. _Éviter_ : « prompt d'output », qui se confond avec le prompt principal du Node.

Conséquence : le designer n'a pas à se soucier dans son prompt de « où écrire / quoi mettre en frontmatter / comment signaler la fin » — c'est imposé par le runtime. Il se concentre sur le *rôle*.

### Banque de skills — livrés dans le worktree, jamais commités

La **Banque de skills** est le réglage d'instance qui héberge les **Skills** que PDO met à disposition d'un NodeRun. PDO ne gère toujours ni sous-agents, ni plugins, ni MCP d'un harnais : ce qu'un harnais charge depuis son propre home reste hors de PDO. Contrat → ADR-0062.

- **Skill** *(terme)* : un dossier contenant un `SKILL.md` (frontmatter `name` + `description` obligatoires) et d'éventuels **fichiers de référence** (#671 : déposés depuis le poste ou pris dans l'explorateur, **éditables en texte brut** dans le détail, toujours **dans le dossier du skill** — un chemin qui en sort est refusé). Un `SKILL.md` déposé **remplace le texte du skill** après les cinq checks, jamais listé comme fichier. Identifié par un **id stable** ; le **nom** est un libellé unique dans la banque, renommable sans casser ses référents. Créé par collage de texte dans la banque, ou importé. _Éviter_ : « fichiers en lecture seule » (c'était le périmètre initial de #671, abandonné le 2026-09-03).
- **Dossier de skills** *(terme)* : hiérarchie libre de la banque, un skill dans un seul dossier. Cocher un dossier coche ses skills **à cet instant** (instantané, pas un abonnement) ; un dossier n'est jamais référencé par un tier. _Éviter_ : « plugin » (englobe hooks, commands et MCP chez Claude Code, hors périmètre), « catégorie », « pack ».
- **Source** *(terme)* : provenance d'un import — URL d'un dépôt (ou d'un sous-dossier, ou un dossier local), branche, commit, chemin. L'import scanne tout dossier contenant un `SKILL.md`, présente la liste, et range les skills cochés dans un dossier nommé d'après la Source ; un ré-import met ce dossier à jour après confirmation. Un nom déjà pris est refusé : remplacer, renommer ou ignorer. Un `SKILL.md` sans frontmatter valide est listé grisé, non importable.
- **Skills actifs** *(terme, #847 — remplace « skills effectifs », 2026-09-22)* : l'**union** des skills sélectionnés sur les quatre tiers Configuration d'instance → Projet → Run → Node. Additif strict : aucun tier ne retire un skill hérité. Le Node référence les skills par **id** dans le Document de pipeline (nom en libellé) ; c'est de la **sémantique** (diff sémantique, `content_hash`). Un Node `script` n'en porte pas ; les sessions d'infra reçoivent ceux du Run. Le renommage vaut pour le glossaire, l'UI (« active skills »), le code et l'API : aucune dette sous l'ancien nom. _Éviter_ : « skills effectifs » (ancien terme), « skills du run » pour l'union, « skills installés » (installer, c'est importer dans la banque).
- **Sélecteur de skills** *(terme, #847)* : le contrôle, identique aux quatre tiers, qui règle les skills d'un tier et lit les skills actifs. **Replié**, il tient sur une ligne compacte : icône, titre « Skills », sous-ligne discrète « n active skills » — le **compte seul**, jamais les noms (trop nombreux pour servir), et une **icône d'alerte** à droite quand un skill sélectionné n'existe plus dans la banque (le message est en tooltip). **Déplié**, l'arbre de la banque montre les skills cochés ; un skill hérité d'un tier supérieur est coché, grisé, non décochable, son tier d'origine écrit à droite ; un skill propre se retire en le décochant ; les skills disparus de la banque sont listés barrés en tête, décochables. En **lecture seule** (nœud en cours de run, détail de trigger), le sélecteur se déplie quand même, cases figées. _Éviter_ : « liste des skills effectifs » sous le bouton (supprimée : elle doublait le popover), « étiquettes »/« chips » de skills (écartées le 2026-09-22 : une valeur par chip n'apporte rien que l'arbre coché ne dise déjà).
- **Skill seedé** (#722, #588) : au démarrage du daemon, les skills `pdo-orchestrate` et `pdo-interactive` sont écrits dans la banque — créé si absent, son contenu réécrit quand la copie embarquée dans le binaire diffère (le frontmatter porte `skill_version`, versionnée avec PDO) — dans un dossier « PDO », et **verrouillé** : ni édition ni suppression via la surface banque (`SkillError::Locked`, badge « Managed by PDO » côté UI). Deux skills seedés, un par toggle de nœud (cf. *Préambule de base*) — le mécanisme reste minimal (ADR-0064). _Éviter_ : « skill du produit » (il vit dans la banque de l'instance comme tout skill, sélectionnable et livrable), « mise à jour de la banque » (le daemon ne réécrit que ce skill).
- **Complétion de skills** : dans le prompt d'un nœud ou de New Run, `/` en début de mot propose les skills de la banque, ceux que le nœud (ou le Run) reçoit déjà en tête ; en choisir un qu'il ne reçoit pas l'ajoute à sa sélection (nœud, ou tier Run dans New Run), avec une puce « added » sur le Sélecteur et une ligne sous le prompt. L'export d'un skill, d'une sélection (cases de l'arbre, ⇧ pour une plage) ou d'un dossier de la banque produit un zip au format du sidecar (`<nom>.skills/<id>/…`, nommé d'après le dossier, le skill ou `selection`) ; « Add › Upload a zip » le relit avec la politique du sidecar : id inconnu créé (même id) dans un dossier racine nommé d'après le zip, id connu conservé, nom pris suffixé.
- **Résolution et gel** : la sélection se résout au **spawn** du Node comme le harnais (ADR-0046) ; le **contenu** est figé au Run (instantané additif, jamais purgé pendant le Run). Un skill sélectionné puis supprimé produit un avertissement sur le Node et le pipeline, jamais un échec ; la suppression liste d'abord ses référents vivants, comme un profil agentique.
- **Livraison** : les skills actifs sont copiés dans `.agents/skills/<name>/` de chaque worktree que PDO crée, avec un lien `.claude/skills/<name>` par skill, seul emplacement lu nativement par `claude`, `copilot` et `opencode`. Ils sont exclus du contrôle de version au grain du skill : un `.agents/` ou `.claude/` versionné du dépôt cible reste intact, et un skill homonyme d'un skill versionné n'est pas écrasé. _Éviter_ : « plugin-dir » (propre à `claude`), « le harnais charge les skills de PDO » (il ne connaît que le worktree).
- **Voyage par document** (#673) : l'export d'un pipeline embarque le contenu de ses skills dans un **sidecar** `<pipeline>.skills/<id>/…` (`SKILL.md` + fichiers de référence), livré en zip `<pipeline>.skills.zip` à côté du YAML — le YAML ne change pas hors champ `skills`. L'import prend le sidecar dans la même requête ; il **crée** les ids inconnus (même id, dans un dossier « importés avec <pipeline> », nommé d'après le document), **conserve** un id connu tel quel, **suffixe** (`-2`, `-3`…) un nom déjà pris par un autre id avec un avertissement, et signale « skill absent » — jamais un échec — pour un id ni en banque ni dans le sidecar. Amende la frontière d'ADR-0059 : un skill est du contenu, pas une configuration d'instance. _Éviter_ : « le YAML embarque les skills » (il ne porte que les références).

---

## Placement d'un NodeRun

Où travaille un NodeRun est écrit sur le Node (cf. *Isolation de Node*, ADR-0060), jamais déduit de son type. Un Node isolé reçoit un sous-worktree forké depuis la branche du Pipeline Run et le merge dans cette branche à sa complétion. Un Node non isolé travaille directement dans le worktree du Run.

Parallélisation : les Nodes non isolés sont gratis-parallèles et partagent leur arbre de travail ; les Nodes isolés parallèles voient leurs branches mergées séquentiellement à la fin (ordre de complétion).

Le choix est **gelé au spawn du NodeRun** : une édition du Document déplace le prochain lancement, jamais une exécution vivante (ADR-0007).

### Merge-back d'un sous-worktree (ADR-0036)

Le merge-back suppose que le tip de la branche pipeline reste un **ancêtre** de la branche du nœud (fast-forward). Un nœud qui **se rebase** casse l'invariant. Le garde est **structurel**, keyé sur la **base de spawn** (`base_sha`) : si la divergence est l'histoire du Run réécrite par le nœud lui-même, le merge-back se **résout en faveur du nœud** (commit de merge, rien ne devient inatteignable, événement nommé — jamais silencieux) ; si la base est périmée ou inconnue, conflit + échec comme avant (résoudre perdrait du travail arrivé entre-temps). Aucun garde de **contenu** ne marche — mesuré : blobs, chemins et tree-sémantique refusent tous les trois l'occurrence qu'ils devaient sauver (ADR-0036 §3).

**À ne pas confondre** : cette **base de spawn (`base_sha`)** est le fork *sous-worktree ← branche pipeline*, et elle **avance** au fil des merge-backs des nœuds sœurs. C'est un axe distinct du **point de fork du Run (`fork_sha`)** (§*Parallélisation entre Runs*), qui est le fork *branche du Run ← branche source*, **figé** à la création et jamais avancé — la base de la stat LOC / du diff de Run (#417). Réutiliser `base_sha` pour la stat surchargerait silencieusement un terme critique au merge-back : ce sont deux forks, deux durées de vie.

---

## Convergence

**Convergence** *(terme, ADR-0082)* : un nœud qui a plusieurs arêtes entrantes rassemble les branches qui y arrivent. Le designer la dessine explicitement ; le runtime ne l'invente pas. Aucun type n'y est dédié : n'importe quel nœud, `End` compris, est une **barrière edge-centred**. Il est prêt quand chaque arête entrante a **firé** ou est **morte**, et qu'au moins une a firé ; il ne consomme que les branches firées. Une arête gardée qui sort d'une boucle bornée n'est pas morte tant que la boucle peut encore faire un tour : la convergence attend la sortie de la boucle (garde satisfaite ou épuisement). Une arête qui sort d'une `collection` livre la sortie de **chaque** tour, dans l'ordre des items. Il est lui-même mort, et sauté, quand **toutes** ses arêtes entrantes sont mortes. Si la cascade rend `End` inatteignable, le Run fait un halt explicite (« unrouted ») : jamais de stall silencieux. Les arêtes de même nom se regroupent dans une seule entrée-liste (cf. *Ports d'entrée — émergents*). Le code, lui, est déjà sur la branche du Run, car chaque nœud isolé y fusionne son sous-worktree à sa complétion (cf. *Merge-back d'un sous-worktree*). _Éviter_ : « nœud Merge », « nœud de merge » (type retiré), « join ».

---

## Principe — Sharp tool, not safe tool

L'outil ne contraint pas l'utilisateur à dessiner des pipelines « sains ». Pas de validation prescriptive du graphe, pas de warnings paternalistes. Si une pipeline est foireuse, c'est la responsabilité du designer. PDO fournit des primitives nettes ; l'usage est libre. (ADR-0001)

Conséquences :
- Schéma déclaratif côté output uniquement ; pas de typage côté input.
- Pas de « lint pipeline » bloquant. Au max, un lint info-only.
- L'éditeur permet des graphes exotiques. Le runtime se débrouille ou halt explicitement.

---

## Principe — Deliberate, then autonomous (trust-earned)

PDO ne **démarre** pas en *set it and forget it* : la valeur initiale est dans le **temps passé en conception**, et le défaut reste délibéré (humain dans la boucle). Mais l'autonomie est une **cible atteignable, pas un interdit** : une fois qu'un pipeline a gagné la confiance de l'utilisateur, celui-ci **peut** le laisser aller jusqu'au bout — pousser, ouvrir une PR, merger — sans intervention.

Point clé : **l'autonomie est une propriété du *pipeline*, jamais une faveur du runtime ni du Trigger.** Le tool ne court-circuite jamais l'humain de sa propre initiative ; c'est le *designer* qui inscrit les actions durables dans le graphe. Conséquence : un pipeline auto-shippant se comporte à l'identique lancé à la main ou par un Trigger. La confiance se construit et s'audite sur le *pipeline*, pas sur le déclencheur. (ADR-0012)

Conséquences :

- **Tout NodeRun est attachable** en tmux ; l'utilisateur peut intervenir, converser, corriger.
- **Un Node peut être marqué `interactive: true`** : sa complétion est **gardée** jusqu'à ce que l'utilisateur la force (« Approve ») ou la **libère** à l'agent (« Auto-approve when ready », ADR-0068). Il n'est **pas** `awaiting_user` d'office : il le devient quand l'agent le **déclare** (cf. *Attente déclarée*, ADR-0069).
- **Le Pipeline Manager** est conversationnel et permet de débloquer des Runs — pas juste de lire l'état.
- **Aucune action durable auto par le runtime lui-même.** PDO ne merge, ne PR, ne cleanup **jamais de sa propre initiative**. Si ces effets se produisent, c'est qu'un **nœud du pipeline** les exécute — choix explicite du designer, versionné, auditable.
  - **« auto-cleanup » vs « reapable surfacing » (#128)** : faire supprimer worktrees/branches par le runtime de lui-même = interdit (ADR-0012). **Exposer** les candidats sans rien supprimer = autorisé : le runtime *liste* (`GET /runs/reapable`, lecture seule), la suppression reste au pipeline/humain via `cleanup_run`. La recette `docs/recipes/disk-janitor.md` câble ce surfacing à un Trigger cron — l'autonomie reste *dans le pipeline*.
  - **Reapable run** *(terme)* : un Run **terminal** pas encore `archived`, dont le(s) worktree(s) existent encore. Son disque est récupérable via `cleanup_run`.

À distinguer de *Sharp tool* (ADR-0001) : *Sharp tool* parle de l'**éditeur** (on ne contraint pas le design). *Deliberate, then autonomous* parle du **runtime** (on laisse l'utilisateur *choisir* d'inscrire l'autonomie dans son pipeline).

---

## Principe — Tout geste a son équivalent en ligne de commande

Ce que l'UI fait, un agent ou un script le fait avec `pdo`, sans `curl` ni corps de requête écrit à la main (ADR draft « chaque route a sa commande CLI, un test le vérifie »).

- **La logique reste côté serveur** : une commande d'opérateur (`pdo project`, `pdo trigger`, `pdo session`…) est un *client mince* d'une route, qui envoie ce que l'UI envoie et affiche ce que le daemon répond, en texte ou en `--json`. Une règle n'est jamais réécrite dans la CLI.
- **Chaque route a sa commande, ou une exclusion motivée** *(terme)* : écrite avec sa raison quand la ligne de commande n'a rien à y faire (WebSocket, terminal, présence, ressource avec laquelle l'UI dessine, outil que le shell a déjà), ou **provisoire** et datée tant que la commande d'un geste n'est pas écrite. Un test structurel le vérifie.

_Éviter_ : un passe-plat générique (« appelle la route X ») présenté comme la commande d'un geste.

---

## Édition pendant un Run

Suivre un Run et modifier un Pipeline sont deux gestes distincts (ADR-0085, amende ADR-0007).

- **Pilotage** *(défaut d'un onglet de Run)* : le canvas est verrouillé — ni déplacement, ni connexion, ni ajout ; la **Config** d'un nœud (prompt, skills) se lit en lecture seule. Seuls restent les contrôles de Run.
- **Éditer pour ce Run** : geste explicite qui déverrouille l'édition à chaud sur le **snapshot run-scope** ; « Terminer l'édition » revient au pilotage. _Éviter_ : « mode Edit » sans préciser pour qui.
- **Éditer le Pipeline source** : ouvre l'onglet du Pipeline, qui s'édite directement comme hors Run.

### Modèle de mutation

- **Onglet de Pipeline** : l'édition modifie directement le Pipeline partagé (la template en bibliothèque).
- **Éditer pour ce Run** : « Enregistrer pour ce Run » n'écrit **que** le snapshot run-scope. Le watcher émet `PipelineModified` ; le scheduler se réajuste au prochain tick.
- **Écraser le Pipeline par défaut** : geste distinct, après un avertissement qui dit qui sera touché (tous les futurs Runs, les Triggers qui le référencent) ; le snapshot du Run remplace entièrement le Pipeline partagé. Il n'y a plus d'auto-sync montant. _Éviter_ : « sync », « publier ».
- **`PipelineModified` est un signal passif** (#221) : il ne ré-ouvre **aucun** Run terminal (intégrité de l'état terminal). Reprendre un Run terminé est une opération **explicite** (`resume_run`), jamais un effet de bord du watcher.

### Politique de mutation pendant un Run

- **Suppression** : interdiction stricte de supprimer un node de status non-`pending`.
- **Modif config** : le `max_iter` d'une boucle live peut être modifié à chaud.
- **Ajout de node + edge** : libre. Le scheduler pickup au prochain tick ; les nodes completed/running ne re-tournent pas.

### Étanchéité

Modif d'un run-snapshot n'impacte ni le Pipeline partagé ni aucun autre run ; modif d'un Pipeline partagé n'impacte aucun run en cours. Seul « Écraser le Pipeline par défaut » fait passer une modification d'un Run vers le Pipeline partagé.

---

## Pipeline Run — cycle de vie

### Input

Un Run prend un **input unique** : du free-text, une référence d'issue, ou un mélange. Le runtime ne distingue pas : il pose le contenu tel quel dans `<artifacts>/_input.md`. Le nœud d'entrée (un Claude Code avec tous ses tools) se débrouille à partir de là.

L'input peut aussi être **construit interactivement** via un nœud d'entrée `interactive: true` : le user écrit un prompt brut court, attache la session, l'agent grille jusqu'à un input structuré.

- **Ce qui démarre un Run** : les nœuds reliés à Start, les **racines** (un nœud de travail sans aucune arête entrante) et, au ▶ de l'utilisateur, un nœud à la demande. Une pipeline qui n'en a aucun ne démarre rien : le bandeau du canvas le dit (« Start is connected to no node… »), et un Run lancé dessus **échoue aussitôt** avec cette raison au lieu de rester `running` sans nœud vivant (CORE-241). Un nœud nourri seulement par des arêtes conditionnelles ou par d'autres nœuds n'est pas une racine.
- **Saisie persistante de la modale New Run** : le contenu saisi survit à une fermeture/réouverture et n'est vidé qu'après un lancement réussi.
- **Images d'input** : téléversables à côté du prompt, stockées dans `_input/` du Blackboard, listées dans le préambule du nœud d'entrée, affichées dans l'inspecteur du Start (miniatures et lightbox), jamais sur la carte Start du canvas.
- **Fichier importé en cours de Run** : l'utilisateur donne un fichier de son poste à un nœud **à session vive**, en le glissant sur son terminal ou via l'import du terminal — le même geste sur une instance locale ou distante. Le fichier est déposé dans le Blackboard du Run (jamais commité, nettoyé avec le Run) sous le budget de pièces jointes de l'instance ; PDO ne prévient pas l'agent de lui-même : il rend un texte qui donne le chemin, que l'utilisateur copie ou fait **écrire dans le terminal sans le valider** (le geste de l'utilisateur, jamais un envoi). _Éviter_ : « upload » (le geste est un import vers un nœud), « input » (l'input est celui du Run).

### `prompt_required` — pipeline runnable sans prompt

Flag racine du YAML, défaut `true`. Mis à `false`, le pipeline est *self-sufficient* : son nœud d'entrée sait trouver son propre travail (backlog, `git diff`…). Le champ prompt du New Run devient optionnel ; un prompt fourni est passé comme *additional info*.

### Termination

**Attente des nœuds lancés** *(terme, option du Pipeline, désactivée par défaut)* : activée, un Run qui atteint `End` ne se termine qu'une fois **tous les nœuds lancés** aboutis (aucun nœud `running`, `waiting` ou `awaiting_user`) ; d'ici là il reste `Running` et dit combien de nœuds il attend. Un Nœud à la demande jamais lancé ne retient rien. Désactivée, rien ne change : le Run se termine à `End`, et un nœud encore vivant voit sa complétion refusée tant que le Run n'est pas ré-ouvert.

Un Run dont `Start` est relié à `End` atteint `End` dès son lancement : sans nœud lancé, il se termine aussitôt (un seul `RunCompleted`, aucun NodeRun) ; avec une arête `reason:`, il s'arrête aussitôt sur ce motif (CORE-142).

À la fin d'un Run réussi, **niveau 0** par défaut : la branche `pdo/run-<run-id>` reste en l'état, le worktree reste sur disque. PDO ne fait **pas** de PR auto, **pas** d'auto-merge. Si un projet veut ce comportement, il ajoute un nœud « Shipper » dans son pipeline.

### Échec / blocage

**Le runtime ne déclare jamais forfait** (ADR-0032 amendé, ADR-0049) : un incident infra ou un give-up runtime (mort de session, boot recovery, spawn-abort, validation d'output, conflit de merge, `unrouted`) mène à un état **récupérable non terminal** — `Interrupted` au niveau node, `AwaitingUser` au niveau run, avec la **raison** portée dans l'état — jamais à `RunFailed`. `Failed` ne vient que d'un `pdo fail` délibéré d'un agent ou d'un abandon humain. La branche et les sous-worktrees restent vivants pour debug. **Pas d'auto-cleanup, jamais.** L'utilisateur peut : cleanup manuel, reprendre la main sur la branche, débloquer via le Pipeline Manager, éditer le graphe à chaud, ou automatiser la récupération *dans un pipeline* — `GET /runs/reapable` *surface* (lecture seule) les Runs terminaux au worktree résiduel, et le pipeline **`disk-janitor`** (livré) + un Trigger cron exécute `pdo reap` (politique TTL graduée pure, `reap_policy`, ne rate jamais son propre Run sur un lot partiel) via `cleanup_run`. L'origine de la suppression reste *dans le pipeline*, jamais le runtime. Recette : `docs/recipes/disk-janitor.md` (#128, #480).

### Résilience d'un run (retomber sur ses pattes)

**`Interrupted`** *(statut de node, ADR-0049)* : un incident infra (mort de session, boot recovery, spawn-abort) met le node ici — « la session est morte, pas le travail » — sans terminaliser le Run (qui passe `AwaitingUser`). **Pas d'auto-retry** : atteindre cet état réclame un humain. Récupération : reprise de la session dans le worktree (harness-spécifique, ADR-0045) ou restart avec les artefacts partiels fournis en input (défaut). _Éviter_ : « node failed » (une cause infra n'est pas un échec métier).

**`recover_node`** *(terme, ADR-0049 §3)* : la commande **ciblée** qui récupère un node `Interrupted`. Elle choisit son mécanisme sur le harnais **gelé** du node : **ré-attache** de la session en place (`claude --continue`) si le harnais le déclare (`can_resume()`, ADR-0045) **et** que la conversation du node existe sur disque, sinon **repli automatique** sur le **restart-avec-artefacts** (agent frais, la sortie partielle survivante fournie en input, jamais réécrite). Le repli dit pourquoi (`reason` de la réponse et de l'événement d'audit : pas de conversation à reprendre, ou harnais sans reprise). La mécanique de reprise est partagée avec `GET …/pane` (`reattach_node_session`). _Éviter_ : `restart_node` (qui, lui, respawn toujours frais, sans essayer la ré-attache).

**Ré-ouverture** *(terme, ADR-0032 amendé)* : `terminal ≠ verrouillé`. Tout Run terminal — `Completed`/`Skipped` inclus — se ré-ouvre par une **re-projection** qui gèle les `(node, iter)` satisfaits et interdit leur re-spawn (anti-#221). Geste explicite de l'humain, jamais du runtime ni du watcher (`PipelineModified` reste passif). Le label terminal précédent reste dans l'event log. _Éviter_ : « reprendre = relancer » (on ne refait jamais le satisfait).

**`cancel_run`** *(terme)* : l'**annulation** d'un Run vivant (`pdo run cancel`) : plus aucun node n'est lancé, chaque node qui tient une session est arrêté (`stopped`, jamais `failed`, ADR-0009), et le Run finit `halted` avec la raison `cancelled`. Terminal, donc relançable en entier (`retry_all`) ou rouvrable (`reopen_run`, qui relance les nodes que l'annulation a arrêtés). Refusée sur un Run qui n'est pas vivant. _Éviter_ : « kill du Run » (un `kill_node` fait échouer le node), « pause » (un Run en pause reste vivant et reprend par `resume_run`).

**`reopen_run`** *(terme)* : la commande **globale** de ré-ouverture (« re-projette + drive le nouveau »), surfacée par un bouton Play dans la toolbar de niveau Run ; la seule qui ne cible aucun node (utile sur un Run halted-`unrouted`). Ce qui est fait reste fait ; un node `interrupted` ou `stopped` est relancé (sauf un membre `stopped` d'une collection, qui garde ses tours faits et attend un Retry) (sans quoi un Run annulé, ou parqué `run_stalled` derrière un node arrêté, se reparquerait aussitôt). Les commandes ciblées (retry/restart/start/complete/inject) embarquent leur propre ré-ouverture, **en un temps** (atomique, plus de course de re-fail). _Éviter_ : `resume_run` (renommé), `retry_all` (archive + Run neuf, run-id différent).

**Skip local** *(terme)* : sauter un node **sans terminer le Run** ; output vide par défaut, surchargeable via `overrides` ; compte comme satisfait pour la re-projection ; l'aval avance. _Éviter_ : `pdo skip` / `RunSkipped` (no-op **run-level** qui termine tout, #245).

**Nœud élagué** *(terme, ADR-0082)* : un node que le runtime a sauté parce que la branche qui le nourrit n'a pas été prise (auto-skip, jamais lancé). Il s'affiche `Skipped` comme un skip local, mais il est **mort** pour le routage : ses arêtes ne firent jamais, la convergence en aval ne le consomme pas (entrée « not taken », `PDO_INPUT_<PORT>` vide), et un `End` qu'il était seul à nourrir reste inatteint, donc le Run reste « unrouted ». Un **Skip local** d'un node jamais lancé, au contraire, nourrit l'aval comme s'il avait tourné. Projeté `pruned` sur le node ; son ▶ le ranime. _Éviter_ : « nœud skippé » pour ce cas seul (le skip local l'est aussi).

**Forcer un nœud skipped** *(terme)* : le ▶ d'un node `Skipped` (auto-skip ou skip local) le relance avec la sémantique de **Retry** : itération suivante, aval invalidé puis réévalué, Run ré-ouvert. La branche skippée s'exécute comme si elle avait été prise. Un Run qui se termine marque `Skipped` les branches qu'il n'a pas prises, au lieu de les laisser en attente : elles gardent ainsi leur ▶. _Éviter_ : « Start » pour ce geste (Start ne touche pas l'aval, qui resterait skippé).

**`force_route`** *(terme)* : sortie explicite d'une région ou d'un node vers une cible qui **court-circuite les `when:`** des edges — débloque un verdict non-`PASS` (CI verte, MR mergeable) qui n'atteindrait jamais `End`. _Éviter_ : `end_region` (qui, lui, respecte les `when:`).

**`auto_fail`** *(réglage, ADR-0015/0046, ADR-0032 amendé)* : opt-in résolu **global < projet < run < node** qui laisse un `pdo fail` d'agent terminaliser directement en `Failed`. Décoché (défaut), un `pdo fail` d'agent parke le Run en `AwaitingUser` (l'humain confirme l'échec). Ne concerne **que** le `pdo fail` d'agent ; les give-up runtime parkent toujours. _Éviter_ : « autonomie » tout court (c'est un axe précis, pas un mode global).

### Parallélisation entre Runs

Plusieurs Runs peuvent tourner simultanément sur le même repo. Conventions anti-collision :

- Branche : `pdo/run-<run-id>`.
- Worktree pipeline : `<repo>/.pdo/runs/<run-id>/worktree/`.
- Sous-worktrees : `<repo>/.pdo/runs/<run-id>/nodes/<node-id>/iter-<N>/`.
- `<run-id>` = slug `<timestamp>-<short-uuid>`, lisible et unique.

**Point de fork du Run (`fork_sha`)** *(terme, #417)* : le commit d'où `pdo/run-<run-id>` est **coupé** à la création, **gelé** dans l'événement `RunStarted` (résolu contre le ref local, sans fetch — même posture d'immuabilité que `source_branch`, le harnais gelé et `RepoPin.sha`, ADR-0042/0030). C'est la **base stable en trois-points** de la stat LOC et du diff de Run : figé à la création, il ne peut plus être déplacé par un `HEAD` du checkout partagé qui erre ensuite (le bug #417). Absent (Run d'avant #417) ⇒ repli sur `source_branch`, puis `HEAD`. _Éviter_ : le confondre avec **`base_sha`** (la base de spawn *sous-worktree ← branche pipeline*, ADR-0036 — un autre fork, qui **avance** au fil des merge-backs) ; « HEAD » comme base (c'est précisément l'ancre errante que #417 supprime) ; « checkout partagé » comme référence de diff ; le `source_branch` **vivant** comme cible de diff (même classe d'instabilité que le bug — l'opérateur peut le rebaser/supprimer).

**Nom placeholder** *(terme)* : nom lisible posé par le daemon au spawn, déterministe et immédiat, garanti présent même pour un Run prompt-less. _Éviter_ : nom temporaire, titre par défaut.

**Nom descriptif** *(terme)* : nom posé best-effort par le Pipeline Manager dans son propre tour, une fois qu'il sait ce que fait le Run ; remplace le placeholder s'il aboutit, sans jamais le supprimer (un Run a toujours un nom). **Désactivable par-Run et par-Trigger** (défaut d'instance `default_auto_name`, résolu `stored → env PDO_DEFAULT_AUTO_NAME → true`, ADR-0015, #338) : désactivé, le Run garde son nom placeholder et le manager n'est pas instruit de renommer. _Éviter_ : nom final, rename automatique.

### Statistiques de Run

Quatre métriques dans le panneau d'info (#100, #272) ; « Sessions de nœud lancées » y est **masquée par défaut** (élément masquable de l'Apparence, bloc Run info tab) :

- **Durée** : wall-clock entre `started_at` et `completed_at`, dérivée à l'affichage (jamais persistée), live tant que le Run est vivant. Un Run `Paused` continue de compter.
- **Sessions de nœud lancées** : compte **cumulatif** des démarrages de session, re-spawns inclus, manager exclu. À distinguer de la gauge « sessions vivantes » du cap.
- **LOC** : `git diff --numstat` en **trois-points** depuis le **point de fork du Run (`fork_sha`)** — jamais depuis le `HEAD` du checkout partagé (#417) —, stable même si `main` avance **et** si le checkout est garé sur une branche divergente, **exclut `.pdo/`**. Live-only : « — » pour un Run archivé (branche supprimée), à distinguer de « 0 » (diff vide).
- **Coût (est.)** : **estimation** — pas une facture — dérivée à la lecture des transcripts Claude Code locaux, jamais persistée. Le même fold attribué alimente le total du Run, l'en-tête du Node et Stats ; sa déduplication `(message.id, requestId)` porte sur le Run entier (ADR-0058). Un modèle non tarifé ⇒ borne basse signalée « † » (`partial`), et `unpriced_models` (#425) nomme les familles concernées. Survit à l'archivage (les transcripts restent). Table de prix → ADR-0034.

**Coût dérivé / coût rapporté** *(termes, ADR-0052)* : un coût **dérivé** est recalculé par PDO (tokens × table de prix résolue) — c'est le chemin de `claude` et il porte `~`. Un coût **rapporté** est celui que le harnais **compte lui-même** dans son unité de facturation, que PDO convertit par une **constante publiée** et **sans passer par la table de prix** ; il ne porte donc pas `~`. Les deux formes s'additionnent en dollars, mais un total de Run est **ventilé par harnais**. Un total **indisponible** n'efface pas la ventilation : c'est la **somme** qui est refusée, pas la connaissance (ADR-0052 §3, FP #617). _Éviter_ : recalculer un coût rapporté depuis ses tokens ; convertir en euros ; sommer des unités natives entre harnais ; lire une tranche comme une fraction de total.
**Table de prix embarquée / fetchée / manuelle / résolue** *(termes, ADR-0034)* : l'**embarquée** est le plancher compilé dans le binaire ; la **fetchée** est écrite par le daemon seul depuis models.dev, hors du chemin de lecture ; la **manuelle** est écrite par l'humain seul ; la **résolue** est la fusion **par clé de famille** avec précédence `manuel → fetché → embarquée`. Un écrivain par fichier ; rien n'est jamais seedé. Depuis #528, la **résolue** est aussi **exposée en lecture** sur `GET /stats/cost` (tableau `resolved` : tier gagnant + `$/MTok` par famille, rendu dans l'onglet Stats → Cost à côté de « Sync costs ») — additif, lecture seule, même `PriceTable` que le fold de coût, donc jamais divergente du tarificateur (#373). _Éviter_ : « surcharge de prix », « merge des tables », « prix seedés », « prix live » (la lecture est toujours locale).

**Message de pilotage** *(terme, #790 — steering message)* : tour **humain** tapé dans la session vivante d'un NodeRun **après son lancement**. N'en sont pas : le **prompt de lancement** (premier tour utilisateur de la session principale, exclu par position, y compris après une reprise), et un **message runtime**. Compté par exécution réussie, dérivé à la lecture des transcripts résolus par le fold de coût, jamais persisté (ADR-0029) ; couverture harnais par harnais (ADR-0045), un harnais non instrumenté dit « — ». Lisible dans Stats › Performance (métrique **Steering**) par Pipeline → Node et par Modèle → effort → Pipeline → Node (ADR-0065), même périmètre que le pic de contexte et la durée (scripts exclus, sous-agents non comptés, Infrastructure en « — »). C'est la mesure d'**autonomie réelle** d'un rôle. _Éviter_ : « message utilisateur » (ambigu avec le `type:"user"` des transcripts, qui inclut les résultats d'outils), « intervention », « relance ».

**Message runtime** *(terme, #790)* : texte que le **daemon** colle lui-même dans la session d'un harnais (relance frontmatter ADR-0035, envoi au manager). Toujours **préfixé `[pdo-runtime]`**, posé au point unique d'écriture et jamais par les appelants ; c'est ce préfixe qui le distingue d'un message de pilotage dans un transcript, où les deux sont sinon indiscernables. _Éviter_ : « message système » (c'est le vocabulaire du harnais), un message runtime sans préfixe.

**Taux d'exécutions pilotées** *(terme, #790 — steered executions)* : part des exécutions réussies d'un Node (ou d'un couple modèle × effort) ayant reçu **au moins un** message de pilotage ; affiché avec sa couverture (« 23 % · 7/30 »). Ne porte que sur les exécutions au transcript lisible.

### Statistiques d'instance (cockpit, #377)

Surface **Stats** en pleine fenêtre sous la barre du haut, avec navigation latérale et période commune aux sections (30 jours à l'ouverture, le défaut de `pdo stats` aussi) : agrégats **transverses** filtrables par période (runs/erreurs/sessions, fires par pipeline, coûts), à distinguer des Statistiques de Run. Sessions et Cost ventilent les harnais dans des barres empilées par période et dans un tableau hiérarchique Pipeline → Nodes ; Cost affiche total et **médiane** par exécution, tandis que Sessions porte les nombres d'exécutions. Les noms visibles suffisent, l'interface n'expose pas leurs identifiants techniques. Une lecture secondaire reprend la même hiérarchie par Projet → Pipelines → Nodes, et une troisième **par Modèle → effort → Pipelines → Nodes** (Cost et Performance, ADR-0065), le drill d'un Node se terminant par ses couples modèle × effort ; un Run sans Projet nommé porte le nom de son dépôt primaire. Les sessions propres au Run forment la ligne **Infrastructure**, tandis que les subagents appartiennent au Node parent (ADR-0058) ; un coût impossible à rattacher reste dans **Non attribué**, jamais dans une catégorie inventée. Une exécution de Node est un démarrage, donc chaque tour de boucle et chaque redémarrage compte séparément dans la distribution. La période sélectionne les Runs démarrés dans sa fenêtre et inclut toutes leurs exécutions et leur coût complet. Une médiane de coût ne porte que sur les exécutions au coût lisible ; elle garde le préfixe `~`, et son détail donne la couverture. Le marqueur `†` reste réservé à une borne basse incomplète. Un harnais n'est absent du tableau que s'il n'a aucune exécution sur la période ; un coût inconnu reste visible comme « — », jamais comme `$0`. Les événements antérieurs au multi-harnais sont attribués à `claude`, seul harnais agentique alors disponible ; les Nodes `script` restent hors compte. Les couleurs sont stables par nom de harnais. Le calcul ne se rafraîchit pas en arrière-plan : l'utilisateur déclenche **Refresh** et voit l'heure du dernier calcul. Les tarifs vivent dans le panneau secondaire **Pricing details**, avec leur synchronisation, la table résolue et ses avertissements. Les agrégats sont dérivés à la lecture, **jamais matérialisés** (ADR-0029), et restent exprimés en USD.

**Surface sous la barre du haut** *(terme)* : Settings, Stats et les Pages des emplacements `topbar/start` et `topbar/end` s'ouvrent dans la coquille pleine fenêtre commune, **sous** la barre du haut : le Champ de commande, les icônes et le compte restent visibles et utilisables. Une seule surface est ouverte à la fois, et en ouvrir une autre depuis la barre du haut la remplace. L'entrée de la surface ouverte (icône ou entrée de texte) est **sélectionnée** (fond `--selected`, trait `--primary` de 2 px, `aria-pressed`) et **bascule** : un second clic ferme la surface, comme son ✕ ou Échap. Settings se ferme par la même garde que son ✕, y compris quand une autre surface le remplace : un brouillon non enregistré demande d'abord, et « Keep editing » annule la bascule. Un Run ou un Trigger ouvert depuis le Champ de commande ferme la surface, puisqu'il s'affiche dans le Workbench. _Éviter_ : « overlay » ou « modale » (la barre du haut n'est pas recouverte).

**Panneau secondaire** *(terme — drawer)* : panneau latéral droit de la coquille pleine fenêtre commune à Stats et Settings (**Pricing details**, **Banque de skills**). Il s'ouvre **sous le header**, qui reste visible et utilisable, et porte toujours son titre, l'indication Échap et un **✕** de fermeture. On le quitte par ce ✕, par Échap (le panneau d'abord, la surface ensuite) ou par le bouton qui l'a ouvert quand celui-ci est dans le header : ce bouton **bascule** le panneau. Un clic hors du panneau ne le ferme pas, on lit la surface à côté. Le cadre appartient à la coquille, chaque surface n'en fournit que le contenu, pour que Stats et Settings ne divergent plus (Notion #4). _Éviter_ : « modale » (la surface reste active dessous), « onglet pricing » (Pricing details n'est pas un onglet du rail).

**Clic sur le fond** *(règle, CORE-285)* : une modale (et le Terminal agrandi) ne se ferme sur son fond que si l'appui **et** le relâchement y tombent tous deux. Une sélection de texte commencée dans la modale et relâchée sur le fond, ou un appui sur le fond relâché dans la modale, la laisse ouverte : le navigateur envoie alors le `click` au fond, ancêtre commun, et il ne compte pas. Un seul hook porte la règle pour toutes les modales (`useBackdropDismiss`, `shared/ui/kit/backdropDismiss.ts`), Modal du kit et modales des extensions comprises ; le Terminal agrandi applique la même règle par son propre code. Échap et le ✕ ne changent pas. _Éviter_ : « clic à l'extérieur » (un menu se ferme sur un appui hors de lui, ce n'est pas la même règle).

**Médiane, jamais la moyenne** *(règle, #808)* : partout où Stats résume une distribution (tri, libellé, carte, box-plot, Cost par exécution), la valeur centrale est la **médiane** (R-7). La moyenne n'apparaît que dans le tooltip d'une distribution, comme sixième valeur. _Éviter_ : « avg », « moyenne » dans une carte ou un tri.

**Runs terminés seulement** *(terme, #808 — completed only)* : filtre de **cohorte** qui restreint une section de Stats aux Runs arrivés à `completed`. **Par onglet**, avec son propre défaut : activé sur Performance, désactivé sur Runs, Sessions, Triggers et Cost (Runs affiche alors zéro erreur, rien n'est masqué). Cohorte par défaut = tous les Runs démarrés dans la période, quel que soit leur statut final, où un Node réussi dans un Run `failed` compte. _Éviter_ : « runs réussis » (un Run `completed` peut contenir des nœuds échoués puis relancés), « filtre de statut », « bascule de la coquille » (il n'y a plus de filtre commun aux onglets hors la période).

**Mode de durée** *(terme — Total / Active / Waiting)* : lecture à trois positions de la durée d'une exécution de Node sur Performance, une distribution par mode, toujours calculées ensemble par le daemon d'un seul fold. **Total** : durée murale `NodeStarted → NodeCompleted`. **Active** (défaut) : Total moins l'**attente déclarée**. **Waiting** : l'attente déclarée seule, autrement dit le temps de cerveau humain qu'une exécution a consommé. L'attente déclarée mesurée = intervalles entre un `NodeAwaitingUser` de cause `declared` ou `completion_not_released` et le premier `NodeResumed`, `NodeCompletionReleased` ou événement terminal du même `(node, iter)`. La ligne Infrastructure porte la somme des attentes des Nodes du Run. Ne comptent **pas** comme attente : la cause `children_pending` (un orchestrateur sur `pdo run wait` travaille) et l'attente **dérivée** d'un parent dont un enfant attend (rien n'est écrit dans l'event log, ADR-0069 §4 : non mesurable, assumé) ; rien n'est jamais inféré d'un transcript ni d'un silence. Une **couverture** (« n exécutions sur N ont déclaré au moins une attente ») est disponible derrière un « i » survolable en Active et Waiting : pour les exécutions sans attente déclarée, Active = Total et Waiting = 0, ce qui est le cas de tout l'historique antérieur à l'attente déclarée. Le **panneau de nœud** lit les mêmes modes sur l'itération affichée, de la même règle (l'état d'itération porte l'attente déclarée close, `waited_ms`, et le début de celle encore ouverte, `open_wait_since`) : sa ligne méta montre Total (défaut) ou Active, la bascule se fait d'un clic sur la durée et se mémorise dans le navigateur, le menu des itérations la suit ; pendant une attente déclarée ouverte, Active est figée et Total continue. _Éviter_ : « exclude user wait » (l'ancienne bascule binaire), « temps de travail », « durée nette », « durée active » comme nom du mode.

**Nœud structurel** *(terme, CORE-322)* : Start ou End, les deux nodes d'un Pipeline qui ne font aucun travail ; leur **type de node** est `start` ou `end`. Sur le canvas, un marqueur plutôt qu'une carte ; leur inspecteur n'a que des sections (Input, Files ; Termination reasons), sans onglets. Une Extension y contribue par les emplacements `marker/item` (une Décoration sur une rangée de hauteur fixe, en lecture d'un Run seulement) et `marker/detail` (une Section de l'inspecteur), ADR-0081 amendement CORE-322 ; les cartes des nodes de travail restent sans Décoration. _Éviter_ : « kind » pour start/end (réservé au Genre de nœud), « nœud spécial », « marker » dans la prose française.

**Genre de nœud** *(terme, #808 — node kind)* : lecture transverse d'un Node pour les filtres de Stats : **Interactive** (`interactive: true`), **Orchestrator** (`orchestrator: true`), **Standard** (ni l'un ni l'autre). Un Node peut être Interactive et Orchestrator à la fois et matche alors les deux. Les deux drapeaux sont **gelés dans l'événement de démarrage** du Node (ADR-0007), avec repli sur le snapshot du Pipeline pour l'historique antérieur. Le filtre de Performance est une multi-sélection, tout coché par défaut ; il porte sur les lignes Node des trois arbres, jamais sur Infrastructure ; les sous-agents suivent leur Node. À ne pas confondre avec le **type de node** (`agent` / `script` / structurels). _Éviter_ : « type de nœud » pour ce sens, « catégorie », « rôle » (= le prompt).

**Niveau de zoom d'un box-plot** *(terme, #808)* : réglage à trois positions, commun à tous les box-plots de Performance : **Full** (moustaches min–max, défaut), **Fenced** (moustaches aux **bornes de Tukey** : plus petite et plus grande observation dans `[Q1 − 1,5 IQR ; Q3 + 1,5 IQR]`, calculées par le daemon, les outliers sortent du cadre), **Box** (boîte Q1–Q3 et médiane seules). Aucun point individuel : le daemon ne renvoie jamais les observations. **Axe partagé / échelles indépendantes** *(terme)* : avec **« independent scales »** (défaut) chaque ligne d'un tableau a son propre max d'axe X ; désactivé, l'axe est commun à toutes les lignes visibles et se cale sur le max du niveau de zoom choisi. _Éviter_ : « outliers masqués » (ils sont hors cadre, pas retirés de la distribution), « échelle log ».

**Réglages de Stats éphémères** *(règle)* : tout réglage de la surface Stats (période, cohorte par onglet, mode de durée, genres de nœud, zoom, échelles, axe, interrupteur Uncombined, tri) revient à son **défaut à chaque ouverture** de Stats ; s'en écarter est un geste manuel et volontaire, conservé seulement tant que Stats reste ouvert (changer d'onglet ne remet rien). Aucune pastille ne signale un écart aux défauts : la bande de filtres de l'onglet est la seule source de vérité. _Éviter_ : « préférence par navigateur » pour un réglage de Stats (réservé aux préférences d'interface de ce navigateur : UI scale, Child runs, Wiring grid…), « filtres sales / dirty ».

**Absorption** *(terme, #888 — UI « Combine »)* : décision de l'opérateur, enregistrée dans l'instance, qu'une ligne de Stats (un Pipeline, un Node d'un Pipeline ou un Modèle) **absorbe** d'autres lignes du même niveau. L'**absorbant** garde son nom et cumule les exécutions, le coût et les fires de ses **absorbés** dans tous les onglets qui ont cette dimension. Il n'y a qu'un niveau : un absorbé n'absorbe rien, et absorber un absorbant lui prend ses membres. Sous un Pipeline absorbant, les Nodes de même id se réunissent d'eux-mêmes ; une absorption de Nodes ne traverse jamais deux Pipelines distincts, et retirer un Pipeline absorbé fait sortir ses Nodes de l'absorption de Nodes de son ancien absorbant. Une absorption de Modèles se pose sur l'axe « By model » de Cost et de Performance et s'applique partout où le modèle apparaît, couples modèle × effort des Nodes compris ; ses couples s'y réunissent par effort. Sur ce même axe, une **absorption d'efforts** réunit des efforts d'un seul modèle (typiquement *not set* dans un effort explicite) et s'applique elle aussi aux couples des Nodes. Dans le détail d'un Node, une **absorption de couples** réunit des couples modèle × effort quelconques en une ligne ; elle reste locale à cette ligne Node (arbres Pipeline et Projet) et ne remonte jamais sur l'axe « By model ». Le global s'applique avant le local ; un couple touché par une absorption globale le montre, grisé, sans pouvoir la défaire depuis le Node. Une absorption d'efforts ou de couples reste collée aux exécutions de la ligne où elle a été posée, quoi qu'il arrive ensuite à cette ligne (ADR-0078). Renommer un Pipeline crée l'absorption ancien → nouveau. L'absorption est propre à l'instance (elle ne voyage pas avec l'export d'un Pipeline), survit à la suppression d'un Pipeline et se défait membre par membre ; l'interrupteur éphémère **Uncombined** montre les lignes d'origine. Elle s'applique à la lecture, jamais dans l'event log (ADR-0077). _Éviter_ : « regroupement » (déjà l'axe de Stats et la définition du Projet), « fusion », « merge » (Merge node, merge-back), « alias » (réservé aux modèles épinglés), « normaliser l'effort » (rien n'est réuni sans geste).

**Roll-up des Runs enfants** *(terme, ADR-0101, UI « Roll up child runs »)* : réglage éphémère de Stats › Cost, désactivé par défaut et absent de l'axe « By model », qui range le coût de chaque descendant sous le Pipeline et le Projet de sa **racine**, ventilé « Parent run » / « Child runs » › profondeur › Pipeline enfant › Nodes. L'arbre entier suit la **période de démarrage de la racine** et l'état de la racine pour « Runs terminés seulement » : les totaux de la période peuvent donc différer réglage activé, et l'interface le dit. _Éviter_ : « agrégation », « regroupement » (déjà l'axe), « Combine » (= Absorption).

**Pas de référence de décision dans l'interface** *(règle)* : un texte visible (libellé, tooltip, en-tête, carte) dit la règle en mots ; les numéros d'ADR et d'issue restent dans le code, les docs et les commits. _Éviter_ : « (ADR-0069) » et consorts dans une chaîne affichée.

### Relecture de diff (Review)

**Onglet Diff** *(terme, #746)* : onglet de niveau Run — il remplace l'ancienne section repliable d'Info — qui montre, à la façon d'un terminal Warp, le **diff de Run** (trois-points depuis le **point de fork du Run (`fork_sha`)**, jamais depuis le `HEAD` du checkout partagé — #417 —, exclut `.pdo/`, mêmes bornes que LOC pour que « compté » et « montré » coïncident) en liste de fichiers repliables. Vue rapide, sans choix de refs ; le bouton **Review page** (icône flèche, en haut à droite) mène à la page de Review. Le diff se calcule dans le **dépôt effectif du Run**, jamais dans le cwd du daemon (le bug qui le rendait invisible). Un Run archivé affiche « Diff not preserved for archived runs », à distinguer de « No changes ». _Éviter_ : « diff de nœud » comme surface (il n'y en a plus ; un nœud n'offre qu'un raccourci vers la Review avec sa livraison présélectionnée), « section Diff ».

**Page de Review** *(terme)* : page dédiée, à sa propre URL, qui rend un diff **entre deux refs du Run** à la façon d'une PR GitHub : fichiers à gauche en arbre de dossiers repliables, side-by-side par défaut (bascule unifiée), expansion du contexte entre hunks, et **commentaires de review** inline. Le rendu s'appuie sur un composant de diff tiers ; la valeur du produit est dans la conversation, pas dans le parseur de hunks. _Éviter_ : « vue expanded », « PR » (rien n'est poussé nulle part).

**Ref de Run** *(terme)* : un point git persistant connu du Run, proposé comme source ou destination de la Review : le **point de fork**, le **tip du Run**, et pour chaque nœud livré ses SHA **before/after** de livraison, libellés par le nom du nœud et son `iter`. Un nœud en cours y ajoute sa branche de sous-worktree vivante. Tant que le worktree partagé du Run existe, le ref **`worktree`** (« Working tree ») pointe sur son arbre de travail — commits *et* modifications non commitées, fichiers non suivis inclus, `.pdo/` exclu — et son « SHA » est l'id d'un **arbre instantané** (snapshot, pas un commit) que les commentaires de review ancrent (#835). Les branches de sous-worktree ne survivent pas au merge-back, donc la Review ne raisonne jamais « par branche de nœud » (ADR-0067). Défaut : point de fork → `worktree` tant que le worktree existe (aucun commit requis pour voir le travail d'un Run en cours), point de fork → tip du Run ensuite ; les deux coïncident sur un arbre propre. _Éviter_ : « branche du nœud » comme identité stable ; « il faut commiter pour voir la diff ».

**Commentaire de review** *(terme)* : remarque ancrée sur une ligne d'un fichier (`path`, côté old/new, ligne, refs source et destination). États : **`draft`** (éditable, supprimable) → **`sent`** (envoyé au manager, immuable, événement du Run) → **`resolved`**, avec **`reopen`** possible. Quand la destination affichée a bougé, le commentaire est **reporté** si sa ligne est inchangée, sinon marqué **`outdated`** avec son hunk d'origine conservé — le comportement GitHub. Tout ce qui suit `sent` vit dans l'**event log** du Run et se lit post-mortem (ADR-0067). L'envoi, chaque réponse, la résolution et la réouverture gardent deux auteurs : le **rôle** (`user`, `manager`, id du Node) et l'**Acteur** de la requête, que l'interface montre par son nom quand une Extension le nomme ; un commentaire écrit avant n'a pas d'Acteur et s'affiche comme avant. _Éviter_ : « annotation », « note » (= note de canvas), « issue ».

**Envoi au manager** *(terme)* : geste qui passe un ou plusieurs commentaires en `sent` et remet au Pipeline Manager **un seul message** contenant, par commentaire, son id, l'ancre, l'extrait du hunk, le texte, et la consigne de répondre via `pdo review reply`. Le manager est démarré à la demande s'il ne tourne pas ; l'envoi est grisé, raison affichée, quand la branche du Run n'existe plus. Un manager démarré par l'envoi lit le lot à la fin de son prompt de lancement ; dans un manager qui tourne déjà, le lot n'est tapé qu'une fois son écran prêt à le prendre, jamais dans une invite que seule une personne peut trancher (la confiance du dossier). La **livraison** suit le lot jusqu'à sa réponse : le fil dit qu'il est **retenu** (`blocked` : l'invite, et comment la trancher dans l'onglet Manager) ou que le manager est **sorti avant de répondre** (`exited`), et « Send again » le remet, tel qu'écrit, à un nouveau manager. _Éviter_ : « perdu » (rien ne l'est : le commentaire est un événement, seul son acheminement a échoué). _Éviter_ : « notifier », « inject » (`inject_artifact` écrit un artefact, pas un message).

**Réponse de review** *(terme)* : réponse d'un agent — manager **ou** nœud du Run, auteur enregistré — à un commentaire, via `pdo review reply`, lue et affichée inline en temps réel ; l'onglet Diff porte une pastille des réponses non lues. Une réponse peut porter une **résolution proposée** : par défaut **l'humain résout** et l'agent propose (« Resolution proposed », boutons Resolve / Reopen) ; le réglage d'instance **`review_agent_can_resolve`** (défaut `false`, résolu stocké → env → défaut comme `default_auto_name`) autorise l'agent à résoudre directement, l'humain gardant le `reopen`. _Éviter_ : « l'agent ferme le commentaire » (il ne le peut que sous réglage explicite).

**Accès rapide Review** *(terme)* : bouton de la toolbar du canvas qui ouvre la page de Review du Run et porte une pastille du nombre de commentaires **en attente** (`sent` non résolus, réponses non lues incluses) — pour que la relecture se voie depuis le canvas. Il prend la place du bouton « Run repositories », et la vue **Repositories** devient un onglet du panneau info du Run (`Info | Diff | Repositories | Manager | YAML`), comme le demandait déjà #566. _Éviter_ : « sidebar Repositories » (elle n'existe plus comme surface propre).

### Contrôles de Run (niveau Run)

Trois commandes agissent sur le **Run entier** — `pause_run`, `resume_run`, `retry_all` — à ne pas confondre avec le niveau **nœud** (boutons Start/Stop/Retry du canvas, et commandes du manager).

> **Amendé (spec résilience, ADR-0032 amendé / ADR-0049).** Le verrou « refus `409` sur un Run non vivant » est levé : `terminal ≠ verrouillé`, une action de reprise **humaine** ré-ouvre le Run **en un temps** (re-projection sûre), y compris sur un `Completed`/`Skipped`. `resume_run` devient `reopen_run` (levier global « re-projette + drive le nouveau », bouton Play) ; les commandes ciblées embarquent leur ré-ouverture. Voir § *Résilience d'un run*. Les bullets ci-dessous décrivent l'état pré-résilience.

- `retry_node` (UI) et `restart_node` (manager) ne sont **pas** synonymes : seul `retry_node` invalide l'aval (et se ré-itère à `iter+1`, table-rase) ; `restart_node` re-spawne le seul nœud au **même `iter`**. `stop_node` (UI) laisse le nœud `stopped` ; `kill_node` (manager) le marque `failed`.
  - **`retry_node` est conscient des boucles.** Dans une boucle bornée, l'`iter` d'un membre EST son index de lap, donc la table-rase générique se scinde : (1) un membre se ré-exécute **au même lap** (`current_iter`), pas à `iter+1` — sinon il forge un lap fantôme qui pousse la région vers son `max_iter` ; (2) la marche aval **saute les arêtes de ré-entrée** (member → entrée de région), pour ne réinitialiser que la tranche *avant* du lap et ce qui sort réellement de la boucle, jamais un membre amont du **même lap** déjà validé. Un nœud hors boucle garde la sémantique `iter+1` / aval complet.
- **Les deux surfaces de spawn par nœud refusent en `409` sur un Run non vivant** (#487) : `retry_node` comme `force_spawn_node` (bouton Start) répondent « resume the run first » plutôt que de spawner sur un Run terminal/pausé — un bouton de nœud ne flippe jamais le `RunStatus` (ADR-0009), le levier Run-level reste `resume_run`. Le refus prend la forme ADR-0035 §3 (`error` = slug, `recoverable`, prose dans `message`, plus `session_killed`), et `retry_node` route désormais son (re)spawn par la primitive de référence `spawn_node` (addendum #236 d'ADR-0009), qui porte garde/ cap/ sandbox et rend un `SpawnOutcome` véridique — fini le `200 {"ok":true}` inconditionnel. La sonde de refus est le **premier geste** du handler, avant le stop et l'invalidation, pour ne laisser **aucun** effet de bord (sinon l'auto-invalidation gèle le nœud en `pending`).
- **Pause / Resume** : `pause_run` fait passer un Run vivant en `Paused` (aucun nouveau spawn, l'horloge continue). Un node déjà lancé finit : sa complétion (comme un « mark done » ou un skip) est acceptée pendant la pause, ce qu'elle lancerait attend la reprise (un `script` n'appelle `pdo complete` qu'une fois, en sortant : refusée, sa complétion était perdue). `resume_run` est **dual-purpose** : sur un Run `Halted`/`Failed` il **relance** depuis l'état courant. C'est le seul levier qui ré-ouvre un Run failed ; il ne réanime jamais un `completed`.
- **Geste de nœud confirmé** *(terme, CORE-206)* : un geste de nœud qui détruit quelque chose demande d'abord une confirmation, la même sur toutes les surfaces (panneau, bandeaux, ▶ du canvas, palette). **Stop**, **Restart clean** et l'arrêt d'un nœud stale (qui le fait échouer) la demandent toujours ; **Retry** seulement s'il tue une session vivante (`running` / `awaiting_user`) ou s'il réinitialise un aval qui a des artefacts. Un Retry qui ne détruit rien part sans question. Arrêter un nœud ne reprend pas sa conversation : un Retry repart d'un agent neuf ; selon le harnais, la conversation se reprend à la main dans le worktree du Run tant qu'il n'est pas archivé. Les gestes de niveau Run (Retry-all) et l'arrêt du manager ont leur propre confirmation. _Éviter_ : « popup d'avertissement » (rien n'est averti, le geste attend un oui).
- **Retry-all** *(terme canonique)* : sur un Run terminal, archive l'original puis crée un Run **neuf** avec les mêmes paramètres — sans référence de filiation ni de Trigger, indiscernable d'un lancement manuel, sauf qu'il garde la **Provenance** de l'original (cf. *Extensions*). _Éviter_ : « retry » tout court (réservé au niveau nœud), « relancer le même Run » (le run-id change).

### Orchestration récursive — arbre de runs (#709, ADR-0064 ; #783)

Un run créé depuis la session d'un nœud porte une **filiation** posée par le daemon (`parent_run_id`, jamais déclarée par l'appelant). La liste de runs la rend en **arbre**, pas en liste plate.

- **Run racine** *(terme)* : run sans parent **dans sa section** (actifs ou archivés) — soit il n'a pas de parent, soit son parent a été oublié ou se trouve dans l'autre section. Il s'affiche au premier niveau ; s'il a un parent, la ligne porte un lien vers lui.
- **Run enfant** *(terme)* : run dont le parent est présent dans sa section. La section des archivés rend l'arbre comme celle des actifs. Il ne s'affiche **jamais** au premier niveau : il se replie sous son parent, indenté, ouvert par la **flèche** du parent (chevron sous le dot de statut). Un enfant suit son parent partout : même section actifs/archivés, même groupe Projet, quels que soient son propre statut ou son propre repo. Un enfant qui a des enfants porte sa propre flèche.
- **Arbre de runs** *(terme)* : une racine et tous ses descendants. Un filtre (Projet, Pipeline, Trigger) garde un parent dès qu'un descendant matche, et l'ouvre sur les enfants qui matchent. Sélectionner un run masqué (onglet Orchestration, retour arrière) ouvre ses ancêtres.
- **Nœud parent** *(terme, ADR-0064)* : nœud (agent ou `script`) dont la session a créé au moins un Run enfant ; la filiation est posée par le daemon, jamais par le toggle. Tout nœud parent porte la **même** UI d'orchestration (compteurs d'enfants sur sa carte, onglet *Orchestration* de son panneau) et la même **liaison forte** : sa complétion attend que tous ses enfants soient terminaux, et son refus dit à l'agent d'attendre par `pdo run wait`. Le toggle **Orchestrator** n'ajoute que le skill `pdo-orchestrate` et sa ligne d'invocation ; il **annonce** un nœud parent, dont l'onglet *Orchestration* s'affiche alors dès le départ, enfants ou non. Le genre de nœud *Orchestrator* des Stats reste lu sur le toggle. _Éviter_ : « orchestrateur » pour un nœud sans toggle qui a des enfants (dire nœud parent).
- **Compteurs d'enfants** *(terme)* : quatre pastilles à nombre — **finished** (terminal non failed), **failed**, **stale** (vivant et `stalled`, orange), **running** (vivant non stalled : running, awaiting_user, paused) — quatre ensembles disjoints dont la somme est le nombre de descendants. Sur une ligne de la liste ils agrègent **tout le sous-arbre** ; sur un nœud parent ils portent sur les enfants de ce nœud. Une pastille à zéro ne s'affiche pas. `stalled` d'un enfant est dérivé par le daemon à la lecture, comme sur la liste (#180).
- **Déplié / replié par défaut** : préférence d'interface **par navigateur** (comme l'UI scale), déplié par défaut. Elle fixe l'état au chargement et celui du bouton global **déplier tout / replier tout** (chevron haut quand tout est déplié) ; les bascules par ligne ne sont pas mémorisées.
- **Attente d'enfants** *(terme, #588, ADR-0069)* : `pdo run wait [--all] [--timeout <s>]`, **pull bloquant** depuis la session du nœud parent : rend la main quand un enfant de ce nœud (tous, avec `--all`) atteint un état **terminal** après le début de l'appel, et imprime son verdict ; un délai écoulé sort par un code dédié qui n'est pas un échec ; aucun enfant actif à l'appel ⇒ `noop` honnête (ADR-0025). Le daemon ne **pousse jamais** de message dans le pane du parent (ADR-0051/0068). Un enfant `awaiting_user` ne réveille pas l'appel : son attente est **propagée au nœud parent par dérivation à la lecture** (comme `stalled`, #180 : rien n'est écrit dans l'event log du parent, la levée est automatique, la profondeur de l'arbre est gratuite), avec la raison « child run <nom> is awaiting you » en bannière. Le skill `pdo-orchestrate` décrit cet usage : l'appel n'a pas de `--timeout` et tourne en tâche de fond du harnais quand celui-ci en offre une, sinon avec un délai au plus égal au timeout de l'outil ; « suivre ses enfants » ne se fait plus par sondage périodique. L'état d'un Run se lit en une ligne par `pdo run status <id>`. _Éviter_ : « notification », « push », « canal » (c'est un long-poll sur l'event log, l'enfant n'émet rien de particulier).
- **Coût du Run parent** *(terme)* : le Coût (est.) des seules sessions d'un Run (ses nœuds, Infrastructure, Non attribué), **hors descendants**. Il ne se distingue du Coût de l'arbre que pour un Run qui a des enfants. Libellé d'interface : « Parent run ». _Éviter_ : « coût propre », « budget ».
- **Coût de l'arbre** *(terme, ADR-0101)* : Coût du Run parent **plus** celui de tous ses descendants, récursivement : le coût réel d'une orchestration, celui qu'on lit d'abord pour un Run qui a des enfants ; le sous-total des descendants se libelle « Child runs (N) ». Dérivé à la lecture, jamais persisté. _Éviter_ : « budget » (rien n'est plafonné), « coût total » (ambigu avec le total d'un Run sans enfants).
- **Cycle de vie** : inchangé (ADR-0064) — stop, archive et forget du parent ne touchent pas l'enfant, qui remonte alors racine. Une garde interdisant d'archiver un parent aux enfants vivants est une décision **reportée**, hors #783.

_Éviter_ : « run orchestré » pour désigner un enfant (le badge « orchestrated » de #725 disparaît, l'indentation dit la filiation) ; « dropdown » ; « racines seules » comme filtre (remplacé par déplier/replier tout).

## Repo cible (`target_repo`)

Le **repo cible** d'un Run ou d'un Trigger est le dépôt git dans lequel il travaille. Chemin absolu, stocké **verbatim** — jamais canonicalisé.

- **Obligatoire à l'écriture, replié à la lecture** (ADR-0033) : requis à toutes les frontières d'écriture (400 nommant le champ, avant tout effet) ; à la lecture, les enregistrements historiques sans cible sont résolus vers le `repo_root` du daemon. **L'asymétrie est volontaire et permanente** — ne jamais « symétriser » le côté lecture.
- **Racine du daemon (`repo_root`)** *(terme)* : le répertoire de travail du daemon. Racine de **stockage** (bibliothèque, pipelines, `pdo.db`) et **valeur de repli à la lecture** — plus jamais une cible de Run implicite (ADR-0033).
- **Un Trigger à dépôt nul est une référence pendante, pas un défaut** : refus en amont du guard (jamais lancé), Trigger **dormant**, « Run now » répond 409 avec la raison.
- **`effective_repo` (résolu) ≠ `target_repo` (brut)** : le brut reste la valeur saisie (badge, détail, pré-remplissage) ; le résolu ne sert qu'à la clé de regroupement des listes. On ne réécrit jamais le brut côté serveur. Le regroupement par repo (listes Runs/Triggers) n'apparaît que si ≥ 2 repos distincts ; sinon liste plate.
- **Repos récents** : projection à la lecture des cibles portées par les Runs, comparaison verbatim.
- **Branche source** *(terme, #571, #800)* : le point de coupe d'un Run — la réf de branche depuis laquelle sa branche `pdo/run-<id>` est créée. Une branche **locale** (`feature-x`) ou une **branche de suivi remote** (`origin/feature-x`), stockée **verbatim** — on ne réécrit jamais ce que l'utilisateur a choisi. Optionnelle : absente, le HEAD du repo cible fait défaut. La coupe elle-même ne fetch pas : une réf de suivi vaut ce que le dernier fetch en a fait (même contrat que la base des secondaires, ADR-0042). La **fraîcheur est visible et actionnable** au moment de choisir (formulaire : fetch à l'ouverture, écart amont affiché, geste de synchro explicite) et **assurée avant la coupe d'un Trigger** (fetch, jamais de fast-forward) — contrat → ADR-0070. _Éviter_ : « branche distante » au sens « réf vivante côté serveur », « pull automatique » (PDO ne merge ni ne rebase jamais une branche locale), « sync » comme nom d'une mesure (c'est le geste).
- **Écart amont** *(terme, #800)* : pour une branche locale qui a une branche de suivi, le couple `n↑ m↓` — `n` commits que la locale a en plus, `m` que la branche de suivi a en plus — **tel qu'au dernier fetch**. Une branche sans suivi ou une réf de suivi n'ont pas d'écart amont. Un fetch impossible (hors ligne, sans remote, clé absente) rend l'écart **inconnu**, daté du dernier fetch réussi ; il ne bloque jamais un lancement.
- **Synchro de la branche source** *(terme, #800)* : le geste explicite du formulaire de lancement : fetch de toutes les remotes (avec élagage des réfs disparues), puis **fast-forward** de la branche locale choisie si et seulement si c'est sans perte (arbre du checkout propre, pas de divergence, branche non checkoutée ailleurs) ; sinon la personne se voit proposer de **couper sur la branche de suivi** (`origin/<branche>`) à la place. PDO ne pousse jamais. _Éviter_ : « pull », « sync » au sens VS Code (pull + push).
- **Dérive de la source** *(terme, #800)* : pour un Run, le couple `n↑ m↓` entre sa branche et sa branche source depuis le point de fork — `n` commits faits par le Run, `m` commits arrivés sur la source (locale, et sa branche de suivi si elle en a une). Recalculée à chaque affichage sur les réfs locales, rafraîchie côté distant par le même geste de fetch ; jamais de fetch implicite à l'affichage. Non nulle côté `m`, elle annonce le merge ou rebase à venir au retour du Run.

### Multi-repo par Run (#465, ADR-0042)

- **Dépôt primaire** *(terme)* — celui sur lequel le Run écrit et mène ses MR ; `target_repos[0]`, sémantique de l'ancien `target_repo` (ADR-0033), reste dans `target_repo` (pas matérialisé en `RepoPin`).
- **Dépôt secondaire** *(terme)* — dépôt associé au Run en plus du primaire, offert aux nœuds via un snapshot figé à un SHA **au moment de l'ajout**. **Modifiable par défaut** (ADR-0047) : un nœud peut y écrire, y committer et l'y livrer (`gh pr create`, `git merge`) exactement comme dans le primaire — PDO ne livre jamais lui-même, c'est le nœud (cf. *Nœud `Ship It`*, ADR-0036) qui ship chaque dépôt indépendamment. La liste des secondaires est un **ensemble par-Run éditable en cours de Run** (ajout/retrait ; le primaire reste immuable). Ni worktree pipeline, ni archive/coût côté PDO ; en list/cost, le Run se range sous le primaire.
- **Read-only opt-in** *(terme, ADR-0047)* — case à cocher **par dépôt secondaire** (défaut **décoché** ⇒ modifiable). Cochée, elle rétablit l'ancien comportement : le dépôt n'est que du **contexte en lecture**, et écrire un fichier *suivi* dedans fait échouer la complétion (garde `secondary_repo_dirtied`, 409). Porté par le flag `read_only` de `RepoPin`/`TargetRepoInput` (défaut `false`). _Éviter_ : « secondaire read-only » comme s'il n'y avait qu'un mode — c'est désormais un axe par dépôt.
- **Visibilité au spawn** *(terme)* — contrat d'une édition mid-run de la liste : elle affecte les nœuds lancés **après** elle ; les nœuds déjà vivants gardent leur contexte (préambule + `PDO_SECONDARY_REPOS`) figé à leur spawn. Un ajout matérialise le snapshot à l'édition ; un retrait le sort de la projection mais laisse le snapshot sur disque jusqu'au cleanup (ne casse pas un lecteur vivant).
- **Snapshot secondaire** *(terme)* — worktree détaché pinné au SHA de `RunStarted` (ou d'un `RunReposEdited` pour un ajout mid-run), sous `<primaire>/.pdo/runs/<id>/repos/<alias>/` (**3e frère** de `worktree/` et `nodes/`). Injecté aux nœuds par **chemin absolu** (préambule + env `PDO_SECONDARY_REPOS`). Sur un secondaire **read-only** (opt-in), la garde `secondary_repo_dirtied` (409 sur fichiers *suivis*) fait respecter la lecture seule ; sur un secondaire **modifiable**, la garde est passée et le `.git` du dépôt est monté rw en sandbox pour que `git` y fonctionne (ADR-0047, étend ADR-0030). Récupéré au teardown par un **balayage disque** de `repos/*` (`worktree remove --force` **+ `prune`** ; sans le prune : registration dangling, classe #498), couvrant aussi les snapshots retirés-mais-persistants et orphelins.

### Explorateur de fichiers (générique, `GET /fs/browse` + `FsExplorerModal`)

La brique **unique** de sélection de chemin à la souris : un listing à **un niveau**, un composant, plusieurs consommateurs (sélecteur de repo, sélecteur de Dockerfile). Jamais de récursion, jamais de **contenus** renvoyés (noms seulement) ; liens cassés et fichiers spéciaux invisibles ; mode fichier = select-then-confirm. Surface non authentifiée comme tout le HTTP du daemon — portée LAN assumée (#260 closed). _Éviter_ : « repo browser » (généralisé en #431, sans alias).

---

## Page mount

**Page mount** *(montage de page)* : liaison explicite d'un **nom** à un **répertoire du disque**, servi en lecture seule et en vrai HTML (scripts exécutés) sous `/pages/<nom>/` — c'est ainsi qu'un agent ou un opérateur montre un prototype, un rapport ou un mockup à travers l'instance, sans rebuild (le contenu est celui du disque à la requête). Le geste est **délibéré** (`pdo page mount|unmount|list`, `POST/DELETE/GET /pages`) : c'est ce qui l'autorise à déroger à la sandbox des artefacts `html` (ADR-0066 amende ADR-0028). Un fichier absent sous `/pages/` est un **vrai 404**, jamais la coquille SPA ; le Blackboard n'est pas montable. Monté depuis un node, il porte le `run_id` et tombe à l'archivage du Run ; monté hors Run, il vit jusqu'au `unmount`. Il a un **propriétaire** et un **Projet** : monté depuis un node, le créateur du Run et le **Projet du Run** de la session ; monté hors Run, celui qui monte et le Projet qu'il nomme (`--project`), sinon aucun. Sa lecture (la liste, la page, ses fichiers) se juge `page_mount` × `read` dans son Projet, et la liste ne montre que les pages lisibles ; son démontage revient à son propriétaire, sinon se juge `page_mount` × `delete` dans son Projet. Un montage plus ancien prend au démarrage le Projet et le créateur de son Run, s'il les a. _Éviter_ : « static server », « artefact HTML » (ça, c'est le port `html`), « upload » (le répertoire existe déjà sur disque).

**Guide de page** *(terme)* : ce qu'un montage peut porter pour guider la lecture de la page : une liste d'entrées (titre, texte, lien) affichée dans un panneau latéral quand PDO ouvre la page, dont chaque lien mène à un endroit de PDO ou de la page. Écrit par qui monte la page ; une page sans guide est servie comme avant. _Éviter_ : « popup », « tour » (= parcours guidé de l'UI).

## Projet

Un **Projet** est un regroupement **nommé** de dépôts qui se travaillent ensemble (un front et un back, par exemple). Il porte un nom éditable et une liste de chemins **membres**, comparés verbatim comme partout ailleurs (cf. *Repo cible*).

- **Un dépôt peut appartenir à plusieurs Projets.** Le **Projet d'un Run** est choisi au lancement et enregistré sur le Run, jamais recalculé (ADR-0087). Une création qui n'en nomme pas est lancée dans **le** Projet qui tient son dépôt ; si plusieurs le tiennent, elle doit en nommer un ; si aucun, le Run est hors Projet et sa création demande la lecture du disque. Un Run créé depuis une session de nœud reste dans le Projet de son parent et n'y cible qu'un de ses dépôts (ADR-0106).
- **Dépôt primaire par défaut** *(terme)* : le dépôt qu'un Projet présélectionne comme primaire au lancement ; ses autres dépôts sont proposés comme secondaires, en lecture seule par défaut.
- **Créé explicitement** (Settings › Projects, où le crayon d'un en-tête de groupe mène aussi) ; tant qu'aucun n'existe, les listes se groupent sur le libellé dérivé du chemin. Un dépôt s'y ajoute par un chemin local, un dépôt récent, un dépôt d'un autre Projet, un dossier neuf (initialisé) ou une **URL distante**, clonée en entier dans le **dossier des clones** de l'instance.
- **Ajouter un dépôt à un Projet se juge dans ce Projet**, sans toucher au disque : cloner une URL ou créer un dépôt vide (dans le dossier des clones) pour le Projet y demande la création d'un dépôt ; un dépôt d'un autre Projet y entre pour qui peut le lire dans l'un de ses Projets. Un chemin hors de tout Projet, un dossier choisi pour y cloner ou y créer, demandent la lecture du disque. Un clone est suivi (lu, annulé) par qui l'a demandé ; tous les clones, par qui lit le disque.
- **Supprimé**, un Projet reste celui de ses Runs : les listes les rangent sous un Projet marqué supprimé. Ses dépôts restent sur le disque et dans les autres Projets.
- **Pipelines validés** : un Projet propose au lancement les Pipelines validés pour lui et ceux mis en tête pour lui, avant les Pipelines validés pour tous les Projets (cf. *Pipeline validé*).
- **Réglages portés** : le harnais agentique, dont il est le tier intermédiaire (ADR-0046), et ses skills sélectionnés (cf. *Banque de skills*).

_Éviter_ : « projet » pour un dépôt seul (c'est le *repo cible*) ou pour le `projects/` d'un home stagé.

---

## Trigger

Un **Trigger** est une liaison nommée et persistée entre une **condition de déclenchement** et un **template de Run**. Quand la condition se réalise, PDO crée un Pipeline Run *ordinaire*.

- **Template de Run** = exactement la charge utile d'un `POST /runs`.
- **Start-only.** Un Trigger sait *quand* déclencher et *quel input* passer — rien de plus. Il ne décide jamais de la terminaison du Run. L'autonomie de bout-en-bout est une propriété du **pipeline** visé, pas du Trigger (ADR-0012).
- **Déclenché.** Un Run créé par un Trigger porte `triggered_by` ; à part ça c'est un Run ordinaire. Ce n'est pas une **Provenance** (celle d'un Run qu'une Extension crée, cf. *Extensions*).
- **Pas de chaînage interne.** Un Trigger ne déclenche pas un autre Trigger. Les pipelines se couplent par le **monde extérieur** (labels GitHub, etc.), jamais par un wiring interne PDO.

### Condition de déclenchement

Un Trigger porte un **heartbeat cron** (obligatoire) et un **guard script optionnel** :

- **Sans guard** : à chaque tick cron, le Trigger fire.
- **Avec guard** : le script tourne d'abord (cheap, avant tout spawn). Contrat : **exit 0 ⇒ fire ; non-zéro ⇒ skip**. **Le stdout du guard devient l'input du Run.** Exécuté avec CWD = repo cible, timeout dur configurable, hors du thread de tick (un guard qui hang ne gèle jamais le scheduler), dans son propre groupe de processus, tué en entier à la fin du guard quelle qu'elle soit : rien de ce qu'il a lancé ne lui survit.
- **Le guard agit pour qui répond du Trigger** : il reçoit, en plus de `PDO_TARGET_REPO`, l'environnement que les extensions donnent à son **dernier éditeur** dans le **Projet du Trigger** (hors argv), et les extensions apprennent sa fin (passé, sauté, échoué, timeout) pour révoquer ce qu'elles lui ont remis. Le dry-run agit pour qui le lance. Sans extension, rien ne change.

**Un firing = un Run.** PDO ne fan-out jamais un Run par work-item : si le guard ramène N issues, c'est *un* Run dont l'input les liste ; la multiplicité est gérée *dans le pipeline* par une boucle `collection`.

**Références cassées** : un Trigger dont le pipeline ou le repo a disparu ne fire plus et affiche un `last_outcome` d'erreur — pas d'auto-suppression, pas de pourrissement silencieux.

**Résolution de l'input**, dans l'ordre : stdout du guard → `input_template` statique → rien. Input vide + pipeline `prompt_required` ⇒ Trigger **rejeté à la création** (échec loud au config-time plutôt qu'un nœud d'entrée paumé toutes les 15 min).

### Idempotence — déléguée au monde extérieur

**PDO ne tient aucun état de dedup.** L'idempotence est une responsabilité de l'utilisateur (*Sharp tool*), naturellement satisfaite quand le pipeline **mute l'état qu'il poll** (relabel/fermeture d'issue) : le label GitHub *est* le registre de dedup. Risque assumé : un pipeline qui ne mute pas l'état qu'il poll ⇒ Runs dupliqués, bornés seulement par la politique de recouvrement.

### Politique de recouvrement — skip

Un Trigger **ne fire pas** si son propre Run précédent est encore vivant : le tick est sauté, pas mis en file. Ferme la fenêtre de course du dedup-par-label. Surchargeable en `allow` par-Trigger, avec plafond optionnel `max_concurrent` (#239) : les trois modes se ramènent à un plafond effectif unique (`skip` = 1, `allow` = illimité ou m). Le guard ne tourne jamais sur un tick qu'on sauterait. **Pas d'empilement de Runs en attente** — la seule attente possible est au niveau nœud (cap de sessions), dans un Run déjà admis.

### Mécanisme cron & cycle de vie

- **Cron 5 champs, interprété en UTC** (#222). Presets UI + expression brute.
- **Fires manqués = forward-only, pas de backfill** : daemon down pendant 50 slots ⇒ `next_fire` recalculé depuis *now*. Correct par construction : le dedup étant externe, un seul poll forward voit tout le travail accumulé. La ré-activation d'un Trigger saute le slot manqué (#372) ; la dé-pause globale rattrape le slot courant une fois, comme le boot (#348).
- **Résilience** : un panic de tick est isolé, la boucle survit ; `GET /triggers/health` rend le scheduler observable (pause ≠ mort).
- **Un fire est une Opération** (`trigger` × `fire`, #927) : un tick la demande avec l'**Acteur Trigger**, « Run now » avec l'Acteur de la requête. Décider qu'un Trigger est dû ne demande rien à personne. Un fire refusé par une Extension ne crée aucun Run : « Run now » répond `403`, un tick consomme le slot (le prochain est recalculé, comme un skip) et laisse une ligne `error` dans `trigger_fires` avec la raison.
- **Daemon best-effort par défaut, persistant sur demande** : `pdo service install` installe une unité OS (ADR-0019) ; la status-bar signale un daemon éphémère.

### Persistence

Les Triggers vivent dans une table SQLite (`~/.pdo/pdo.db`), pas en YAML : un Trigger est de la **config + état de scheduling**, réécrit à chaque tick — mauvais fit YAML. Ne viole pas l'event-sourcing : l'event log reste la vérité du **Run** ; un Trigger *produit* des Runs.

**Table `trigger_fires`** (audit) : un enregistrement horodaté par tick significatif (`fired` / `skipped-overlap` / `skipped-suspended` / `guard-exit-nonzero` / `guard-error`), keyé par Trigger. Répond à la question #1 du debug : « pourquoi mon Trigger n'a pas firé cette nuit ? ». Sur un skip de guard, PDO conserve stdout/stderr/exit code (plafonnés, queue conservée — l'erreur s'imprime en dernier) : purement diagnostiques, ils n'altèrent pas le contrat d'input. La provenance (`manual` vs `cron`) est une dimension orthogonale à l'outcome (#341).

**Trois journaux, trois questions.** PDO tient trois journaux disjoints, chacun pour une question de debug distincte : l'**event log** (« qu'est-il arrivé *dans ce Run* ? » — vérité event-sourced du Run, `run_id` obligatoire) ; **`trigger_fires`** (« pourquoi mon Trigger a-t-il firé, ou pas ? » — les évaluations de scheduling) ; et l'**`audit_log`** (« qui a changé la config de l'app, et quand ? » — les mutations *hors-Run* : create/patch/delete de Trigger et pause globale). L'audit log est le seul sans `run_id` : un geste de config n'appartient à aucun Run. Origine best-effort (`actor_hint`, falsifiable, jamais un gate — bind 0.0.0.0 sans auth). Contrat : ADR-0044.
_Éviter_ : « le log » sans qualifier lequel des trois.

### UI — onglet Triggers

- **Run now** (ADR-0027) = un **fire de première classe** partageant verbatim le chemin cron : guard exécuté, overlap honoré, ligne d'audit écrite, `next_fire_at` intact (le heartbeat possède le planning). Un skip guard/overlap est un 200 honnête (ADR-0025).
- **Tester le guard (dry-run)** (#350/#351) : exécute la commande de guard **sans aucun effet de bord** — aucun Run, aucune ligne d'audit. À distinguer de Run now (fire réel).
- **Trigger désactivé** (par-ligne) : grisé, ne fire pas ; la ré-activation repart au prochain slot.
- **Trigger suspendu** (par une Extension, CORE-4) : interrupteur éteint, puce ambre « suspended », raison en infobulle et dans le détail ; ne fire pas tant que l'Extension le suspend. Le Dernier éditeur s'affiche dans le détail.
- **Pause globale** (#348, canal **daemon-wide**, à ne pas collapser avec le `disabled` par-ligne) : un master switch court-circuite le tick sans muter le `enabled` de personne — à la reprise chaque Trigger retrouve son état gratuitement. « Run now » manuel fire quand même pendant la pause (chemin disjoint, derrière confirmation). Kill-switch opérationnel : quota API, vacances, debug.

---

## Pipeline Manager

Agent conversationnel attaché à un Pipeline Run. Permet de **lire l'état** et d'**émettre des commandes** sur le Run.

### Cycle de vie

- **Un manager par Run**, session tmux dédiée `pdo-mgr-<run-id>`, spawn au démarrage du Run, persiste jusqu'au cleanup (interrogation post-mortem).
- **Pas de polling actif.** Le manager ne tourne que quand l'utilisateur lui parle.
- **Nommage descriptif dans son propre tour** : quand un Run porte un nom placeholder, le manager pose un nom descriptif best-effort — jamais réveillé par le daemon (#184).

### Implémentation

Le manager **est** une instance standard du harnais du Run, prompt augmenté par le runtime (identité du Run, endpoints HTTP documentés en clair + exemples curl). **Pas de MCP custom** : on possède le prompt de la session, autant documenter les endpoints. Pour la lecture brute, bash complet — tout l'état du Run est sur disque.

### Commandes disponibles (v1)

Exposées comme `POST /runs/<id>/commands` :

| Commande | Effet |
|---|---|
| `bump_region` | Accorde N itérations de plus à une région bornée et relance |
| `end_region` | Complète une région bornée sans itération supplémentaire |
| `extend_cycle` | (Legacy, cycles hors région) — refusé sur un membre de région : utiliser `bump_region` |
| `resume_run` | Relance le Run depuis l'état actuel (post-conflit résolu, etc.) |
| `kill_node` | Tue un NodeRun en cours (le marque `failed`) |
| `restart_node` | Re-spawn un NodeRun au **même `iter`** ; sur un nœud isolé, le sous-worktree est réutilisé en place — le travail non commité survit (#489). Préconditions et refus → ADR-0037 |
| `mark_node_done` | Force la complétion (nœud `interactive`, ou récupération d'un failed corrigé à la main). Même corps que `pdo complete` : refus 409 nommé → ADR-0035 |
| `release_node_completion` | **Libère la complétion** d'un nœud `interactive` : lève la garde qui refuse `pdo complete` ; le nœud repasse `running`. Idempotent ; refus 409 nommé sur un nœud non interactif ou sans session vivante → ADR-0068 |
| `inject_artifact` | Pose un artefact à la main dans le Blackboard |
| `cleanup_run` | Supprime branches, worktrees, artefacts (archive d'abord — ADR-0020) |
| `rename_run` | Donne au Run un nom descriptif |
| `start_node` | Spawne un NodeRun immédiatement, hors ordre de dépendance (force-spawn). Refus `409` sur un Run non vivant / au cap / sandbox non prête → forme ADR-0035 §3 |

> La route UI jumelle `POST /runs/<id>/nodes/<node>/retry` (bouton Retry/Play) n'est **pas** une commande `/commands`, mais partage la même discipline de refus (#487) : sonde de tête « resume the run first » (`409`), puis (re)spawn par `spawn_node` avec un `SpawnOutcome` véridique — cf. § *Contrôles de Run*. Sa résurrection sœur `GET …/pane` d'une session morte passe elle aussi désormais par la porte d'admission et laisse une trace `NodeStarted` (#487 §3) — un clic ne contourne plus le cap de sessions.

L'effet de la plupart des commandes est l'**append d'un événement**. Trois font davantage — `inject_artifact` écrit un fichier, `cleanup_run` démonte du disque, `retry_all` archive et **crée un Run neuf** : rejouer l'event log ne défait aucune des trois.

### Contrat de réponse des commandes (ADR-0025, ADR-0035, ADR-0037)

Les commandes disent **la vérité sur leur effet** : cible inconnue ⇒ 400 avant tout append ; mauvais mécanisme ⇒ 409 orientant vers le bon ; valide mais sans effet ⇒ `200 {noop: true, reason}` honnête. La convention noop ne couvre que le *sans-effet* : un **refus** de complétion n'est jamais un 2xx (ADR-0035), et un **spawn demandé mais non advenu** non plus (ADR-0037) — le throttle d'admission répond `waiting`, pas `noop`. _Éviter_ : discriminer sur le statut HTTP plutôt que sur le slug d'erreur.

**Opération git interrompue** *(terme, #516)* : les marqueurs qu'une session tuée laisse dans le gitdir d'un sous-worktree (`index.lock`, `MERGE_HEAD`, `rebase-merge/`, `rebase-apply/`). Sur une réutilisation, `restart_node` les **inventorie tous** dans `interrupted_git_ops` (corps de réponse **et** préambule du nœud re-spawné, consigne différenciée) et n'en supprime **aucun** — PDO ne peut pas prouver l'écrivain mort (#485), l'agent frais résout. _Éviter_ : « verrou git périmé » / `stale_git_lock` (faux pour 3 marqueurs sur 4, et le nom masquait le second marqueur → `pdo complete` prenait un merge à 2 parents silencieux).
### Ce que le manager ne peut **pas** faire

**Spawner des sous-agents ad hoc hors-DAG.** Pas d'orchestration probabiliste émergente. Il peut force-spawn un nœud **déjà déclaré** dans le DAG (`start_node`). Pour une investigation profonde, l'utilisateur attache directement la session du nœud.

---

## Architecture runtime — event-sourced

### Source de vérité = event log

Toutes les transitions d'état d'un Pipeline Run sont des **événements append-only** dans une SQLite locale (`~/.pdo/pdo.db`). L'état courant d'un Run = projection des événements. Pas de « state.yaml » stocké en plus.

**Résumé de Run** *(terme, ADR-0084)* : la projection persistée de ce que les listes et les contrôles d'accès lisent d'un Run (statut, nom, pipeline, parent, dépôt principal, Projet, activité), écrite dans la même transaction que l'événement qui la change. Jamais en retard sur l'event log, qui reste la seule source de vérité et le reconstruit entièrement. Le détail d'un Run, lui, projette toujours ses événements. _Éviter_ : « cache » (rien ne l'invalide, il n'est jamais périmé), « état du Run » (c'est la projection complète).

**Activité d'un Run** *(terme)* : les moments où il s'est passé quelque chose dans le Run (un nœud lancé ou fini, une réponse, sa fin). Le filtre de date des listes retient un Run **actif** dans la plage (défaut) ou **démarré** dans la plage. _Éviter_ : « dernière modification » (un Run actif mercredi puis vendredi l'est aussi mercredi).

### Daemon PDO

Process local qui héberge le **serveur HTTP** (REST + WebSocket), est l'**ordonnanceur** (lit l'event log, spawn les sessions tmux + sous-worktrees, écoute les complétions), et sert d'**API surface** unique pour le manager, l'UI et tout futur client.

**Ouverture sondée** *(terme, ADR-0083)* : un client de l'interface n'ouvre, ni ne rouvre, un WebSocket vers le daemon qu'après une requête HTTP réussie vers ce même daemon ; tant qu'elle échoue, c'est la **sonde** qui se répète, espacée, jamais le socket, et un onglet caché ne sonde pas. Raison : le navigateur n'admet qu'un WebSocket en cours de connexion par hôte, tous onglets confondus, et retarde ceux qui échouent ; un socket tenté en boucle vers un daemon arrêté retarde tous les autres. Vaut pour le flux d'événements, les terminaux et les sockets des Extensions, qui la reçoivent du module partagé `@pdo/extension-ui`. _Éviter_ : « reconnexion » seule (ce qui se répète, c'est la sonde), « heartbeat » (le battement d'un flux déjà ouvert), « multiplexage » (écarté).

**Opération en cours** *(terme)* : une mutation que l'interface a envoyée au daemon (POST, PUT, PATCH, DELETE) et qui n'est pas terminée, nommée par un libellé court au présent (« Archiving run »), ou d'après sa méthode à défaut (« Saving… »). Le client HTTP du front suit chacune de son début à son issue ; une Extension nomme les siennes par `trackOperation` du module partagé `@pdo/extension-ui`. Son bouton passe « en cours » ; l'indicateur du daemon, dans la barre de statut, la compte au-delà de 300 ms ; son issue se dit dans un toast : l'échec toujours (le message du daemon), le succès au-delà de 2 s. Les lectures, le rafraîchissement et une requête déclarée `silent` (un POST qui ne fait que lire) n'en sont pas. Une confirmation qui attend la sienne (le `ConfirmDialog` du kit) reste ouverte et verrouillée pendant l'opération, se ferme à son succès et dit elle-même son échec, sans toast en plus. Le suivi est côté front : le daemon n'émet aucun événement « opération commencée ». À ne pas confondre avec l'**Opération** de l'Autorisation d'opération (ressource × verbe), que le daemon construit pour chaque mutation. _Éviter_ : « loading », « busy », « job ».

### Contrat runner (ADR draft « l'exécution passe par un contrat runner »)

**Contrat runner** *(terme, CORE-387)* : la frontière, versionnée, entre la **décision** d'un Run (ordonnanceur, event log, routage, cas d'usage HTTP et CLI) et son **exécution** (processus, worktrees, merges, conteneurs). La décision ne parle à tmux, git ni Docker qu'à travers lui. Il se compose de la **Commande de nœud**, des événements de progression, de la **Fin de nœud**, du battement et d'une ouverture qui négocie la **version de protocole**. Ses garanties : un événement fiable (dont la Fin de nœud) est renvoyé jusqu'à son acquittement et appliqué une fois par Tentative ; une Tentative n'est jamais lancée deux fois. _Éviter_ : « API d'exécution », « driver », « backend ».

**Runner embarqué** *(terme, CORE-387)* : la première implémentation du contrat runner, dans le daemon, par un transport en mémoire : tmux sur le socket privé du daemon, les worktrees et merges git, le conteneur Docker d'un Run en Sandbox. C'est l'exécution par défaut ; un utilisateur du core ne voit aucune différence. Les sessions hors Run (Session hébergée, Assistant de bibliothèque, Agent de support) ne passent pas par le contrat. _Éviter_ : « runner local » (ambigu avec un Runner sur la même machine hors du daemon), « exécuteur ».

**Tentative** *(terme, CORE-387)* : un lancement d'une itération d'un nœud, désigné par (Run, nœud, itération, tentative). Chaque `NodeStarted` d'une itération ouvre la tentative suivante et l'inscrit dans sa charge (`attempt`) ; un redémarrage du nœud en ouvre une nouvelle, une reprise de sa session (reattach) garde la sienne. Un journal antérieur se lit en tentative 1. _Éviter_ : « essai », « retry » (un retry ouvre une itération ou une tentative selon le geste), « run » (c'est le Pipeline Run).

**Commande de nœud** *(terme, CORE-387)* : ce que la décision donne à un Runner pour lancer une Tentative, déjà résolu : dépôt et branche, dépôts secondaires, profil, harnais, modèle et effort, skills, prompt rendu, Sandbox, environnement de session. Un Runner ne lit jamais le pipeline. _Éviter_ : « job », « spec de nœud ».

**Fin de nœud** *(terme, CORE-387)* : ce qu'un Runner rapporte d'une Tentative terminée : son issue, ce que la livraison a fait de la branche du Run (livrée, résolue en faveur du nœud, en conflit), ses outputs, son commit, ses références de transcript. Événement fiable : la décision l'applique une fois, l'inscrit quand le nœud est réglé, l'acquitte. _Éviter_ : « résultat », « callback ».

**Fournisseur de Runners** *(terme, CORE-388)* : une extension qui fournit des Runners hors du daemon (API 0.41). Elle répond à l'**Affectation** de chaque Run et transporte, par son propre moyen, les trames du contrat runner entre le daemon et le processus `pdo runner`, sans les lire. Le premier fournisseur enregistré répond pour tous. _Éviter_ : « backend d'exécution », « cloud runner ».

**Runner fourni** *(terme, CORE-388)* : un Runner qu'un fournisseur désigne par son nom (`RunnerId`), qui exécute les Runs qu'on lui affecte dans un autre processus : le mode `pdo runner` du binaire, avec ses mécaniques sur son propre disque. Le daemon le pilote par des commandes grossières (lancement, livraison, geste de session) ; il ne lui demande aucune lecture. Un Runner fourni que son fournisseur déclare **perdu** interrompt chaque nœud vivant de ses Runs (`runner_lost`). _Éviter_ : « runner distant » au sens de « sur une autre machine » (il peut être sur la même), « worker ».

**Affectation** *(terme, CORE-388)* : où un Run s'exécute, le Runner embarqué ou un Runner fourni. Demandée au fournisseur une fois à la création du Run, après le gel de sa cible et de sa Sandbox, puis à chaque relance d'un nœud dont le Runner a été perdu ; inscrite au journal (`RunAssigned`), relue au boot. Un Run garde son Runner pour tous ses NodeRuns et son Pipeline Manager. Un Run en Sandbox, ou dont le dépôt n'a pas d'`origin`, reste embarqué. Sans `RunAssigned`, un Run est embarqué. _Éviter_ : « placement », « scheduling ».

**Espace de travail cloné** *(terme, CORE-388)* : ce qu'un Runner fourni fait d'un Run : un clone de la branche du Run poussée par le daemon (et des dépôts secondaires à leur pin), sous sa propre racine, avec la même disposition relative au dépôt que chez le daemon. Il pousse la branche du Run après chaque nœud. Le daemon garde son **miroir** : son propre worktree du Run, ramené sur la branche poussée après chaque nœud, avec les outputs et le transcript que la Fin de nœud rapporte ; toutes les lectures (diff, review, coût) s'y font. _Éviter_ : « checkout distant », « copie ».

### Conséquence pour la prompt augmentation

Le préambule inclut **l'URL de base du daemon** pour les nœuds qui en ont besoin. Cette URL **n'est pas une constante** : elle dépend du côté où l'agent s'exécute (hôte vs conteneur) et passe par le résolveur d'URL du daemon — cf. *Sandbox*.

---

## Configuration d'instance (instance-wide config)

Réglages **daemon-wide** (ADR-0015), à distinguer d'une variable *pipeline* ou d'un override de Run. _Éviter_ : « préférences globales », « config » tout court.

- **Store** : table SQLite singleton (même justification que les Triggers : config + état mutable, mauvais fit YAML).
- **Réglages** : cap de sessions, reaper TTL, timeout du guard de Trigger, `default_model`, `default_sandbox`, la Banque de skills et les skills sélectionnés au tier instance.
- **URL publique** *(terme)* : l'adresse à laquelle les humains ouvrent l'instance ; par défaut celle de la machine (`http://<nom>:<port>`, `http://localhost:<port>` pour un daemon qui n'écoute qu'en local), remplacée par un réglage derrière un proxy (ADR-0109, qui amende ADR-0015). Elle a toujours une valeur : PDO la donne aux agents (`PDO_PUBLIC_URL`, section du préambule) et aux liens qu'il imprime (`pdo page mount`, lien copié d'un Page mount, URL de `/metrics`). _Éviter_ : déduire l'adresse du dernier navigateur (plusieurs postes, plusieurs adresses) ; qualifier le défaut de « déduit » dans l'interface.
- **Export de télémétrie** *(terme, ADR-0090)* : les métriques et traces de l'instance envoyées à l'organisation (OTLP), ou exposées pour être lues (`/metrics`), chacune par son interrupteur, éteintes par défaut. Chaque mesure se rattache au Projet, au dépôt et à git ; **l'Acteur n'y figure pas** sauf réglage explicite. _Éviter_ : « tracking », « monitoring des utilisateurs ».
- **Précédence `stored → env → default`** : la valeur **stockée (UI) gagne**, l'env est un bootstrap. _Éviter_ : « l'env gagne » (rendrait la page no-op pour ses propres opérateurs).
- **Prise d'effet sans redémarrage** : tous les réglages sont lus frais — aucun `PUT` n'est no-op jusqu'au redémarrage.
- **Frontière** : « le manager vérifie périodiquement le pipeline » reste exclu — réveiller le manager depuis le runtime renverse *Pas de polling actif* et l'origine-de-l'autonomie d'ADR-0012.
- **Surface Settings** (#688) : pleine fenêtre, même coquille que Stats — un **rail** de **catégories** (General, Appearance, Agents, Sandbox & worktrees, Projects, Telemetry, Diagnostics) et, par catégorie, une page défilante découpée en **sous-catégories** listées dans une deuxième colonne qui sert d'ancre (scroll-spy). Les anciens drill-downs (profils agentiques, profils de staging, provisionnement) sont des sous-catégories inline dont chaque édition est écrite aussitôt (icône « Saved at once » dans le titre de la sous-catégorie, hors du Save du formulaire) ; **exception (#691, décision du 2026-09-04)** : la **Banque de skills** reste une surface à part, ouverte depuis la sous-catégorie Skills (« Open skill bank »), parce que parcourir, lire, importer et mettre à jour des skills est un parcours en soi, pas un champ de réglage. **New Run** ouvre Settings directement sur Sandbox & worktrees › Staging profiles (« Manage staging profiles… »), la section étant pulsée une fois ; New Run reste monté dessous et recharge ses profils à la fermeture. Un seul **Save** explicite pour le formulaire d'instance, dans une barre qui paraît dès qu'une modification attend, sur toutes les catégories ; changer de catégorie ne perd jamais une modification. Chaque réglage est une rangée, nom à gauche, contrôle à droite, l'aide et la source de la valeur dans l'infobulle du nom ; une ligne de recherche trouve un réglage dans toutes les catégories, ou seulement les modifiés. Les sections des extensions sont sous l'entrée Extensions du rail, chaque page d'extension a sa propre entrée. Diagnostics est en lecture seule, hormis sa première section, Bug report, qui ouvre la fenêtre du **Rapport de bug**. **Appearance** suit General : Theme (Thème et Mode sombre, portée « Your account » ; UI scale, portée « This device »), Appearance (un bloc par surface, interrupteurs à gauche et aperçu à côté, « Reset to defaults · N » dans le titre) et Interface (Single-tab mode, Child runs, Wiring grid) ; chaque choix y est écrit aussitôt, hors du Save du formulaire d'instance. _Éviter_ : « onglet » (c'est le vocabulaire de Stats, dont le rail n'a pas de second niveau), « modale de settings » (ce n'est plus une boîte de dialogue), « page de sous-catégorie » (une sous-catégorie est une section, pas un écran).

### Règles de provisionnement

Les **règles de provisionnement** sélectionnent, avec la syntaxe de patrons de `.gitignore`, les chemins du dépôt primaire à rendre présents lorsqu'ils manquent dans les worktrees d'un Run. Elles sont facultatives et additives selon la chaîne Configuration d'instance → Projet → Run → Node ; une règle plus précise remplace le mode hérité, et `!` exclut entièrement un patron hérité. Deux modes visant le même chemin au même niveau sont un conflit nommé, jamais une précédence implicite. Contrat → ADR-0061.

Trois listes distinctes rendent le mode explicite : **copie** indépendante, **lien physique** aux inodes de la source, ou **lien symbolique** vers la source. Un patron commençant par `/` est ancré à la racine du dépôt ; aucun chemin ne peut sortir du dépôt. Le worktree du Run reçoit les trois premiers niveaux et le sous-worktree d'un Node reçoit aussi le sien. Un patron sans correspondance est un résultat vide normal.

La recette Instance + Projet + Run est résolue et gelée à la création du Run ; celle du Node l'est pour son itération. Le niveau Node ne s'applique qu'à un Node isolé, qui possède son sous-worktree. Le provisionnement n'a lieu qu'à la création physique d'un worktree : une réutilisation préserve strictement son contenu. Il fusionne récursivement les dossiers mais n'écrase rien : seuls les chemins absents sont ajoutés, un chemin déjà matérialisé par Git ou par une règle précédente reste intact, et une exclusion n'enlève jamais un chemin versionné. PDO ne déduit aucune invalidation d'un changement du dépôt ; une erreur de copie ou de lien refuse le spawn avant toute session plutôt que de livrer un environnement partiel.

La recette est gelée, pas les octets : chaque worktree lit la source courante au moment de sa création. Les liens symboliques déjà présents dans la source sont reproduits sans jamais être déréférencés. Une prévisualisation sans effet résout les règles contre un dépôt explicitement choisi, montre leur niveau, leur mode et le nombre d'entrées, et signale exclusions, conflits et patrons sans correspondance ; elle ne se rabat jamais sur le cwd du daemon.

_Éviter_ : « fichiers obligatoires » ; « `.gitkeep` » (ce fichier conventionnel n'a aucune sémantique Git) ; « chemin absolu » pour un patron ancré au dépôt.

---

## Sessions tmux

### Modèle d'exécution

Chaque NodeRun = **une session tmux détachée** créée par le daemon, contenant le harnais du nœud en mode interactif avec le prompt augmenté. Nommage :

- NodeRun : `pdo-<run-id>-<node-id>-iter-<N>`.
- Manager : `pdo-mgr-<run-id>`.
- Shell de run : `pdo-shell-<run-id>`.
- Assistant de bibliothèque : une par Acteur (CORE-61) ; `pdo-libassist-shared` pour l'opérateur local, `pdo-libassist-a<empreinte de l'Acteur>` pour tout autre.
- Agent de support : un par Acteur ; `pdo-support-operator` pour l'opérateur local, `pdo-support-a<empreinte de l'Acteur>` pour tout autre.

Les sessions sont invisibles par défaut, survivent au crash de l'UI ou du daemon (récupération au redémarrage).

### Shell de run — « Open session » (ADR-0021)

**Shell de run** *(terme)* : un **bash interactif ad-hoc** (pas une REPL Claude Code) spawné à la demande dans `pdo-shell-<run-id>`, cwd = worktree pipeline. Sert à inspecter/déboguer un Run post-mortem. _Éviter_ : « session » tout court (= NodeRun), « manager » (= REPL conversationnelle), « terminal » (= le pont d'attache).

Visible uniquement sur les Runs terminaux non-archivés dont le worktree existe (*reapable*). **Un seul shell par Run**, create-if-absent, persistant (sans TTL), tué par `cleanup_run`. Exempt du cap. `resume_run` le tue best-effort avant de ré-armer le scheduler (un writer concurrent casserait le merge). Détails → ADR-0021.

### Assistant de bibliothèque — copilote d'authoring (ADR-0048, amendé ADR-0051)

**Assistant de bibliothèque** *(terme, #302)* : une **REPL `claude`** design-time, **une par Acteur** (CORE-61), spawnée à la demande dans la session de l'Acteur qui l'ouvre (`pdo-libassist-shared` pour l'opérateur local). L'ouvrir est l'Opération `pipeline` × `open_assistant`. L'utilisateur **décrit** un changement en langage naturel ; l'agent produit/édite le YAML (+ `<id>.prompts/`), montre un diff, et **écrit au save** via `POST /sessions/libassist/save` — sans id ni scope, le focus désignant la template (validation `POST /nodes/parse`). Il lit et écrit le **brouillon partagé** de la template (`GET /sessions/libassist/draft`), en participant de son Acteur, jamais le fichier (ADR-0088). _Éviter_ : « manager » (= REPL attachée à un **Run**, `POST /runs/<id>/commands`) — l'assistant n'est attaché à **aucun Run** et n'émet **aucune** commande ; son seul effet est de modifier le brouillon partagé de la template.

Keyé sur son Acteur (pas un Run, pas une pipeline) : chaque Acteur a **le sien**, partagé par toutes ses templates, donc son historique survit à un aller-retour entre deux pipelines, et deux Acteurs ne partagent jamais une conversation. Exempt du cap. Prompt système primé (format YAML + endpoints), sans id de pipeline. Détails → ADR-0048, amendé par ADR-0051.

**Focus de l'assistant** *(terme, #594)* : la template que l'UI de son Acteur est en train d'éditer (id + scope), déclarée en continu au daemon et horodatée ; chaque Acteur a le sien (CORE-61). Elle sert deux fois : injectée dans le contexte de l'assistant à **chaque message** de l'utilisateur (il se resitue sans qu'on le lui rappelle), et lue par le sweep comme **preuve de présence** de l'humain. _Éviter_ : « pipeline courante » (ambigu avec le Run sélectionné), « session active ».

Cycle de vie : spawné à l'ouverture de l'onglet **Assistant**, reapé quand l'utilisateur quitte **toute** vue d'édition de pipeline — au sens strict : quand plus **aucun** onglet de template n'est ouvert, pas quand l'onglet actif cesse d'en être un (aller voir un Run ne coûte pas la conversation). Le reap vide le focus par le même geste. Trois garde-fous, dans l'ordre : une session **attachée** n'est jamais tuée ; un **focus frais** n'est jamais tué (on édite, même sans l'onglet affiché) ; sinon le sweep la tue sur une TTL d'inactivité courte. Un reload ou une fermeture d'onglet ne peut donc plus la laisser vivre indéfiniment.

Le save de l'assistant **ne nomme ni id ni scope** : le daemon l'applique au brouillon partagé de la template que le focus désigne (ADR-0088). Le mot *scope* signifie deux choses dans le code — `repo`/`user` sur un onglet d'édition pointent `.pdo/pipelines/`, le même mot dans le *library store* pointe `.pdo/library/pipelines/` — et faire porter ce mot par l'assistant lui faisait écrire un doublon dans le mauvais arbre en annonçant « Sauvé » (FP-6 de #594).

### Session hébergée (ADR-0092)

**Session hébergée** *(terme, CORE-121)* : une Session d'agent (harnais, modèle, effort, prompt initial) ou un shell qu'une Extension fait **tenir par le core hors de tout Run**, désignée par une clé de l'Extension. Elle travaille dans un dossier donné (un chemin, le dépôt principal d'un Projet, le home) que le core **ne modifie jamais** : son amorce, ses hooks et ses Artefacts live vivent dans un dossier d'état sous `~/.pdo/`, et elle ne reçoit aucun skill. Le core l'**enregistre** (configuration, dossier, Projet, Acteur qui la démarre, conversation à reprendre, zoom du terminal) : elle survit au redémarrage du daemon, n'a ni TTL ni balayage, et ne s'arrête que sur « terminer » ou à la sortie de son processus. États : `starting`, `running`, `awaiting_user` (déclaré par `pdo wait-user`, levé par une réponse : au moins un caractère tapé dans son terminal, puis Entrée), `ended` ; se **relance** (reprise de la conversation quand le harnais le permet et qu'elle est écrite là où la relance la cherchera : sous le `CLAUDE_CONFIG_DIR` que la Contribution au lancement de la relance lui donne, sinon sous `~/.claude`) et ne se **complète** jamais (`pdo complete` y est refusé). Le core n'y ajoute **aucun préambule** : l'agent ne lit que le texte de l'Extension et son prompt initial. Comptée par le Cap de sessions concurrentes. Elle tient un **journal**, ses 50 derniers changements (ouverte, en cours, en attente et sa question, répondue, terminée, sortie, relancée, configurée) et qui les a faits. Son **détail**, l'Extension le compose des **briques** que `@pdo/extension-ui` exporte (en-tête, gestes, attente, onglets, Artefacts live, Zoom du terminal, informations, configuration, journal) ; les autres Extensions y ajoutent des onglets (`session/detail`). _Éviter_ : « session d'extension », « session libre », « node hors run ».

**Zoom du terminal** *(terme, CORE-121)* : la taille du texte du terminal d'une Session hébergée, de 50 % à 200 %, réglée pour la session et la même pour tous ses Postes et partout où son terminal s'affiche ; enregistrée avec elle, modifiable par l'Hôte, l'API et le contrôle du terminal exporté (Opération `session` × `zoom`). Un zoom que l'hôte d'une Extension impose à l'affichage s'y multiplie. _Éviter_ : « taille de police » (réglage d'un Poste), « zoom » seul.

### Agent de support

**Agent de support** *(terme ; UI : « Support agent »)* : une session d'agent interactive que le **core** tient **hors de tout Run**, **une par Acteur**, avec les **Droits de cet Acteur** : sa Contribution au lancement (le jeton d'une Extension d'identité) est demandée avec lui comme Acteur qui démarre la session ; sans Extension d'identité, c'est l'Opérateur local. On l'ouvre sur un **Profil agentique** ou une combinaison **Custom** (harnais, modèle, effort ; jamais « Inherit »), sur un harnais **installé** sur la machine (un harnais absent est refusé avec sa raison), avec une **question** facultative qui devient son premier message. Le dernier choix de l'Acteur est retenu et proposé à l'ouverture suivante. Il répond sur l'instance et sur l'usage de PDO à partir d'un **prompt embarqué** dans le binaire (une page au plus : son rôle, la confirmation demandée avant toute mutation, chercher dans `pdo help` et `pdo ext <id> help`), écrit comme ses instructions dans son dossier (`AGENTS.md`, et `CLAUDE.md` qui l'importe) et jamais recopié dans la conversation ; il travaille dans un dossier par Acteur sous le répertoire d'état de PDO. À chaque ouverture, ce dossier reçoit les **skills que PDO gère** (les Skills seedés et les Skills d'extension de la Banque, verrouillés), livrés comme dans un worktree de Run (`.agents/skills/<nom>`, lien `.claude/skills/<nom>`) : le skill d'une Extension, même closed source, est la façon dont il apprend à s'en servir. Il lit aussi le **code du core au tag de l'instance** (`v<version>`) : un clone peu profond du dépôt public, fait à la première demande (`pdo support source`) sous le répertoire d'état, puis réutilisé ; pour une version sans tag public, aucun clone n'est tenté, et ses instructions le disent. La fin de ses instructions (« This instance ») nomme les skills livrés et dit où en est ce code. Une question suivante, posée depuis Ctrl+K, est tapée dans sa session vivante. Choisir un autre agent ferme le premier, après confirmation. Il survit au rechargement de la page et s'arrête sur « End session » (`DELETE /sessions/support`, `pdo support close`) ou après une **inactivité confirmée** ; le balayage ne le tue pas. Réduit, il vit dans l'entrée de la barre de statut, à son extrémité droite (le logo de son harnais, une pastille ambre quand il a répondu depuis la réduction ; « ? » sans agent). **Inactivité** : aucune saisie de son Acteur (frappe dans son terminal, question, « Keep ») pendant le délai d'instance « Support agent idle timeout » (1800 s par défaut, distinct de celui de l'Assistant de bibliothèque) ; chaque onglet de l'Acteur demande alors « Still there? », « Keep » relance le délai, et sans réponse en 60 s le daemon ferme la session, même sans onglet ouvert. Il s'affiche dans le **Terminal agrandi**. Ouvrir, interroger, fermer et lui donner le code du core sont des Opérations sur sa session (`session` × `create`, `ask`, `delete`, `source`) ; « Keep » est une saisie, donc l'Opération d'une question (`session` × `ask`). La CLI est `pdo support open|ask|status|keep|close|source`. _Éviter_ : « assistant » (réservé à l'Assistant de bibliothèque), « chat », « copilot », « conversation ».

### Cap de sessions concurrentes (admission control)

Borne globale sur le nombre de **sessions NodeRun et Sessions hébergées vivantes** — la ressource qui s'effondre réellement (tmux-collapse, #77/#78). _Éviter_ : « admission » pour le contrôle d'une Extension sur une mutation (c'est l'**Autorisation d'opération**).

- **« Session vivante »** (#215) : un nœud `Running`/`AwaitingUser` dans un **Run lui-même vivant**. Un nœud session-holding dans un Run terminal est un artefact de projection, pas une session.
- **Admission par spawn de nœud**, pas par Run : au cap, le nœud passe **`waiting`** jusqu'à libération d'un slot. Le Run est admis immédiatement ; ce sont les nœuds qui s'étranglent.
- **Les sessions Manager ne comptent pas** (légères ; les compter risquerait un soft-deadlock).
- **Configurable** (Configuration d'instance), gauge dans la status-bar (ambre à l'approche du cap) — à ne pas confondre avec la stat cumulative « sessions lancées » d'un Run.
- **Admission atomique** (check-and-reserve sous verrou, #213), et **le slot qu'un spawn reprend ne compte pas contre lui** (ADR-0037 §8 — sinon un `restart_node` à cap plein se throttlait contre lui-même, gel définitif). Libérer un slot (`kill_node`) réveille les `waiting`.

### Cycle de vie process — résilience (fail-fast)

Posture **fail-fast pour ce que le runtime sait** : toute divergence constatée est rendue visible (`Failed` avec cause lisible), et le runtime **refuse de conclure sur ce qu'il ne sait pas** (ADR-0032).

- **Le seul verdict terminal de liveness est la mort de session** (ADR-0032) : la session tmux d'un nœud `Running`/`AwaitingUser` n'existe plus ⇒ `Failed` avec cause nommant la session. Exact par construction (le process agent est le leader du pane : il sort, la session meurt). Il n'existe **plus aucun seuil d'idle** : le proxy « sans progrès » (mtime, seuil 120 s) tuait des agents sains dès qu'un appel d'outil dépassait deux minutes — un faux positif coûtait un Run entier, un slot occupé est un coût borné et visible. Conséquence assumée : un agent **vivant mais wedgé** (prompt interactif, menu de limite, retries épuisés) garde son slot indéfiniment ; les leviers sont humains (`kill_node`, `restart_node`, stop). Le mot « stale » ne décrit plus qu'un statut historique.
- **Complétion automatique sur fin de tour** (ADR-0032 §2, **opt-in, décoché par défaut**) : le seul chemin par lequel le runtime peut terminer l'itération d'un nœud *vivant*. Un agent qui a fini sans appeler `pdo complete` reste dans le REPL, vivant et immobile, avec une signature positive dans son transcript. Deux gardes obligatoires : tour terminé **et** outputs valides (couvre l'agent qui termine son tour pour *poser une question*). Signal illisible ⇒ « au travail », on ne touche à rien. Passe par le même chemin que `pdo complete` (merge du sous-worktree compris) ; l'événement dit que la complétion est automatique. Application directe d'ADR-0012 : une action durable initiée par le runtime se mérite. Livrée par **deux substrats** gatés sur le même réglage — un hook `Stop` côté agent (`pdo complete --auto`, primaire) et le balayage daemon (repli), idempotents entre eux (ADR-0043).
- **Reap sur état terminal** (#205) : à l'entrée d'un état terminal, un **snapshot du pane** est persisté (il survit à la suppression du sous-worktree), **puis** la session est tuée. Invariant : au plus une itération live par nœud côté tmux.
- **Balayage d'orphelins** (ADR-0038) : périodiquement et au boot, le daemon tue les sessions de son socket dont le Run est **absent** du log, **archivé**, ou dont l'itération a complété au-delà du reaper TTL (nœuds seulement : ni Manager ni shell n'ont de TTL). Le verdict « absent » est rendu sur un log lu **après** l'inventaire — l'ordre inverse a tué des sessions fraîchement spawnées sous un `session_died` crédible. L'ordre repose sur un invariant qui appartient au **spawn** : aucune session n'existe avant que l'événement qui la réserve soit durablement enregistré ; tout nouveau chemin de spawn doit réserver avant de spawner. Le sous-worktree d'une session tuée **survit** (collision au respawn → #498).
- **Recovery au boot** : réconciliation de l'état persisté avec le monde process réel — nœud vivant sans session ⇒ `Failed` avec cause ; branche mergée sans complétion correspondante ⇒ divergence signalée, jamais complétée en silence ; nœud session-holding dans un Run terminal ⇒ réconcilié (#215).
- **Réconciliation run-level** (#214) : un Run `Running` sans aucun nœud vivant ni action possible est un **stall silencieux**, réconcilié vers `Failed` avec une cause nommant le(s) nœud(s) bloquant(s) — au boot et à chaque balayage. Garde-fous : une région de boucle ouverte n'est jamais auto-failée ; `AwaitingUser` attend un humain. **Nuance à ne jamais collapser** : le « nœud vivant » du *stall* inclut `Waiting` (un throttlé avancera) ; la « session vivante » de l'*admission* l'exclut (un `Waiting` ne tient pas de session). Deux prédicats distincts : « tient une session » ≠ « peut encore progresser ».
- **Blocage sur menu de limite d'usage** (#290) : la session est vivante mais coincée sur un menu interactif — invisible pour la sonde de liveness. Le détecteur lit le pane et émet un événement **informationnel** (le nœud reste `Running`), best-effort (l'ancre textuelle dérive avec les versions de CC). La récupération automatique reste une décision humaine différée (ADR-0012).

### Pont UI ↔ tmux : terminal inline xterm.js

ADR-0005. **Terminal interactif inline** dans le panneau de détail du nœud (WebSocket ↔ PTY ↔ `tmux attach`), bidirectionnel, temps réel. **Détacher** vers une fenêtre OS native reste un fallback opt-in (escape hatch), jamais le chemin principal.

- **« Agrandir » est toujours un geste utilisateur explicite** (#270) : ni la sélection d'un nœud ni l'auto-snap n'agrandit d'eux-mêmes.
- **Trois états d'affichage** (#346) : `split` (défaut d'une node vivante), `agrandi` (geste), `réduit` (défaut au clic sur une node à session terminée — les outputs priment). Défaut au **montage**, pas de repli réactif.
- **Terminal agrandi** *(terme)* : le terminal de nœud passe **au-dessus de toute l'application**, en quasi plein écran (une fine marge, le fond assombri), et non plus seulement sur la hauteur du panneau de droite. C'est le même terminal, il n'est ni rouvert ni reconnecté. Une barre discrète y garde l'identité du nœud (nom, itération, statut, porté aussi par la couleur du cadre) et, quand le nœud attend l'utilisateur, les gestes de complétion : on libère l'agent sans quitter l'agrandi. On en sort par le bouton qui l'a ouvert, par Échap quand le focus n'est pas dans le terminal (Échap appartient à l'agent), ou par un clic sur le fond : contrairement au Panneau secondaire, rien n'est lisible à côté. Une fin de session sous les yeux ne le referme pas. Concerne le terminal de nœud et celui de l'Agent de support, ni le Manager ni l'Assistant. _Éviter_ : « plein écran » (il reste une marge, et ce n'est pas le plein écran du navigateur), « modale » (rien n'est ouvert, le terminal change de place).
- **Une itération reapée se lit, elle ne s'attache pas** (#617) : sur une itération terminale (`completed` / `failed` / `stopped` / `stale` — le même ensemble que le `iter_is_terminal` du daemon), le terminal **n'ouvre aucun socket**. Il lit `GET …/pane`, écrit le **snapshot** figé au reap dans le même xterm, l'annonce comme tel et retire « détacher » (il n'y a plus rien à quoi s'attacher). Attacher un PTY sur une session déjà reapée, c'était mettre le `can't find session:` de tmux en surface principale de toute node terminée, pendant que l'endpoint servait le snapshot à personne. L'itération lue est **celle affichée** par l'IterSelector, pas le rollup du nœud : une vieille itération d'un nœud reparti est reapée elle aussi. Décidé au montage et à chaque **changement de nom de session** — une node qui se termine sous les yeux garde son buffer live (le snapshot peut n'être pas encore figé), un retry rebascule sur le chemin live.
- **Quitter un terminal n'y écrit rien** (Notion #1) : changer de node, fermer le Shell de run ou recharger la page détache le client tmux du pont, et **aucun octet** ne doit atteindre la pane à cette occasion. Seules les frappes d'un pilote y entrent. Le pont injectait `\n` + `^D` à chaque détachement : une ligne vide de plus dans la saisie de Claude Code à chaque aller-retour, et un shell tué net. _Éviter_ : « bug d'affichage » (le caractère est réel, Backspace l'efface).

**Terminal partagé** *(#867, ADR-0075)* : quand deux **postes** affichent le même terminal (nœud, Manager, Assistant de bibliothèque, Shell de run), un seul le **pilote** ; les autres sont **spectateurs**. Seul, ou avec deux onglets d'un même navigateur, il n'y a ni rôle ni friction.

- **Poste** *(terme)* : un navigateur, identifié durablement côté client — pas une personne (pas d'auth), pas une IP, pas un onglet. Deux onglets du même navigateur sont le même poste. _Éviter_ : « utilisateur », « client » (= client tmux), « origine » (= l'en-tête `Origin` du contrôle WS).
- **Pilote** *(terme)* : le poste dont la taille fixe celle du terminal et le seul dont les frappes passent. Le premier arrivé pilote ; quand il part, la main revient au seul poste restant, ou au premier arrivé parmi les restants. _Éviter_ : « contrôleur », « owner ».
- **Spectateur** *(terme)* : un poste qui voit le terminal en temps réel, en lecture seule, sans peser sur sa taille ; le daemon refuse aussi le texte qu'il enverrait dans la saisie. Un envoi qui ne vient d'aucun poste (CLI, extension) passe. _Éviter_ : « viewer » seul (le pilote regarde aussi), « observateur ».
- **Prise de main** *(terme)* : le geste explicite (icône main au-dessus du terminal) par lequel un spectateur devient pilote ; l'ancien pilote devient spectateur. Jamais automatique entre deux postes présents. _Éviter_ : « takeover » dans l'UI, « focus ».
- **Lecteur d'un terminal** *(terme)* : une connexion dont l'Acteur peut lire la session (`session` × `read`) sans s'y attacher (`session` × `attach`). Elle regarde en spectateur, même seule sur le terminal (elle en fixe alors la taille), ne pilote jamais et ne prend jamais la main ; l'UI dit « Watching », « Take control » grisé avec la phrase du refus. Ses Droits se relisent à la connexion suivante. _Éviter_ : « invité », « observateur ».

Hors du pont, un `tmux attach` direct ou « Détacher » restent des clients tmux ordinaires, hors de ces rôles. Sécurité : un contrôle d'`Origin` garde **les deux** WebSockets (le terminal PTY *et* le flux d'événements du dashboard) contre le DNS-rebinding / CSWSH. L'allowlist par défaut est loopback (`localhost`/`127.0.0.1`) et **s'étend** par configuration pour un déploiement derrière reverse-proxy / domaine public — posture « Mono-user, local » inchangée (le daemon reste sans auth ni TLS ; le proxy les porte).

### Nœuds interactifs — attente déclarée et signal de complétion

**Attente déclarée** *(terme, #588, ADR-0069 — declared wait)* : l'état `awaiting_user` d'un nœud à session vivante est **déclaré par l'agent** (`pdo wait-user [--message "<question>"]`, le message devient la raison en prose de la bannière du run — une **notification** qui dit à l'utilisateur que c'est son tour, jamais le message lui-même : la question ou le résultat complet est écrit dans la conversation du terminal) et **levé par la frappe humaine** (une touche Entrée qui suit au moins un caractère tapé, l'une et l'autre traversant le pont PTY de l'UI ; une Entrée seule ne lève rien, et ce que le terminal du navigateur répond de lui-même à une requête du programme — ses couleurs, sa version — n'est pas tapé) ou par la libération de la complétion. Jamais inféré : ni au spawn d'un nœud interactif, ni d'un silence. Accepté sur tout nœud à session vivante, interactif ou non (un nœud coincé sur une question devient visible) ; refus nommé sur un nœud `script` ou sans session. Un `tmux attach` direct contourne le pont : le clic reste le second chemin. _Éviter_ : « attente interactive » pour désigner l'état (c'est la *cause*, pas le signal), « wait for user » (le nom CLI est `wait-user`), « détection d'inactivité ».

**Question native** *(terme, CORE-329, ADR draft « l'outil de question natif… »)* : une question posée par l'**outil de question natif** d'un harnais, un dialogue qui la rend en pick-list et auquel l'utilisateur répond aux flèches et à Entrée, sans taper de texte. Sous un harnais qui déclare cet outil au catalogue, les hooks du harnais **déclarent** l'attente à l'ouverture du dialogue (la 1re question en bannière) et la **lèvent** à la réponse ; un dialogue annulé garde l'attente. L'agent déclare toujours son attente avant de poser une question, native ou en texte. _Éviter_ : « popup », « AskUserQuestion » comme nom du concept (c'est l'outil d'un harnais).


Un Node `interactive: true` spawn une session normale et **n'auto-complète jamais tant que sa complétion n'est pas libérée**. Deux gestes, **depuis l'UI**, réunis dans un seul bouton **Approve ▾** à droite de la barre des onglets du panneau de nœud, à l'écart des gestes de cycle de vie (Retry, Start, Restart, Stop) (pas de slash-command in-session : le bouton reste accessible sans être attaché) :

- **Approve** (`mark_node_done`, ex « Mark complete ») : **force** la complétion ; les artefacts présents sur disque sont pris tels quels. Passe par la même garde des sorties que `pdo complete` : tant qu'un **port de sortie déclaré** n'a pas son artefact (tous sont requis), le bouton est grisé et nomme au survol les sorties manquantes ; le frontmatter reste vérifié au clic. Disponible aussi après libération, sur tout nœud qui accepterait une complétion, interactif ou non. _Éviter_ : « Mark complete » (ancien libellé), « échappatoire inconditionnelle ».
- **« Auto-approve when ready »** (`release_node_completion`, ex « Mark ready for completion », l'entrée du menu ▾ d'Approve) : **libère** la complétion — l'utilisateur a fini d'interagir et **pré-autorise** l'agent à appeler `pdo complete` quand il le juge bon, pour faire avancer le run. Offerte seulement sur un nœud interactif à session vivante, même quand des sorties manquent (l'agent les écrira) ; irréversible pour l'itération, l'entrée reste alors cochée. _Éviter_ : « Mark ready » (ancien libellé).

**Libération de la complétion** *(terme, ADR-0068 — release completion)* : événement sur `(node, iter)` qui lève la **garde de complétion** : tant qu'il est absent, **toute** complétion d'un nœud interactif (`pdo complete` explicite, hook Stop, fin de tour) est refusée — 409 `completion_not_released`, *recoverable* (exit 3 : l'agent garde la main et attend le mot de l'utilisateur). Après libération le nœud repasse **`running`** (l'attente n'est plus sur l'humain). Un retry ou un `restart_node` **réarme** la garde. Le runtime **n'injecte rien** dans le pane (ADR-0051) : l'utilisateur attaché dit lui-même à l'agent qu'il a fini ; le préambule interactif décrit ce contrat à l'agent. _Éviter_ : « débloquer » (= `AwaitingUser` sur incident), « auto-complétion » (ADR-0032 §2 ; « Auto-approve when ready » est le libellé d'UI de la libération, pas ce réglage d'instance, réglage d'instance — la libération ne l'arme pas), « autoriser pdo complete » sans dire par qui (c'est un geste humain, jamais du runtime).

Le bouton **n'est pas une garantie** : il est gaté sur le seul statut, et le garde autorise explicitement « mark complete sur un nœud failed corrigé à la main » comme chemin de récupération. Le clic peut donc être **refusé** (409 nommé, affiché au niveau du bouton) — cf. ADR-0035.

---

## Sandbox (exécution isolée d'un Run)

Modèle d'exécution (conteneur, mounts, réseau, uid) → **ADR-0030**. Profils de staging et garanties → **ADR-0031**. Ici : le vocabulaire.

**Sandbox** :
Propriété **par Run**, **immuable après création**, gelée dans l'événement de création. Valeur `off` **ou un nom de profil de staging** (`minimal` et `full` en sont les deux défauts virtuels) : `off` = sessions sur l'hôte (défaut) ; tout autre nom ⇒ toutes les tails du Run s'exécutent dans un conteneur dédié. C'est une propriété de l'**environnement d'exécution**, jamais de la sémantique du pipeline (le YAML reste intouché). Un nom de profil inconnu **échoue fort** partout, jamais de retombée silencieuse. La source du mode suit la précédence **choix explicite du Run → défaut par-Trigger → défaut d'instance** ; `off` reste le plancher.
_Éviter_ : « mode conteneur », « isolation » seul ; « copy »/« pure » (vocabulaire mort, aucun alias) ; confondre avec l'attribut `sandbox=""` de l'iframe du port `html` (ADR-0028) — sans rapport.

**Staging dir** :
Répertoire par Run sous `~/.pdo/sandbox/<run-id>/`, créé au démarrage d'un Run sandboxé, purgé à `cleanup_run`. Héberge le *staged Claude home*, un `.claude.json` sibling et les exceptions `$HOME` du profil. Le vrai `~/.claude` n'est **jamais** monté — ce sont toujours des **copies** qui sont montées. _Éviter_ : « home copié », « sandbox dir » (collision avec la racine `~/.pdo/sandbox/`).

**Staged Claude home** :
Le sous-répertoire du staging dir qui tient lieu de `.claude` aux sessions du Run. _Éviter_ : « fake home », « home miroir ».

**Profil de staging** (ADR-0031) :
Liste **nommée** de ce qu'un Run sandboxé stage dans son home **en plus des staging sets** des harnais qu'il lance — plus son **env** et sa **source d'image** : un profil décrit le home, l'env **et** le conteneur, et il est **harnais-agnostique** (il ne sait pas ce qu'est un harnais, ADR-0063). Ce qui est stocké est un **diff** d'intention (`disabled`/`extras`), jamais un instantané — sinon une install ne verrait plus les évolutions futures du défaut. Le nom **et** la liste résolue sont **gelés au lancement du Run** : la préparation lit l'état du Run, jamais le réglage vivant. Pas de rename en v1 (le nom est aussi la valeur stockée par ses trois consommateurs). _Éviter_ : « allowlist » seul, « preset », « template » ; croire que le profil ne décrit que le home.

**Staging set** *(terme, par harnais, ADR-0063)* :
La liste, déclarée **en code par chaque harnais first-party**, des entrées de `$HOME` et des variables d'env qui font qu'une session dans le conteneur se comporte comme sur l'hôte : authentification, réglages, catalogue de modèles, extensions, skills (`claude` : l'allowlist de `~/.claude` ; `pi` : `.pi/agent/` sauf `sessions/`, plus `PI_SKIP_VERSION_CHECK=1`, `PI_TELEMETRY=0`). Une entrée marquée **transcripts** est exclue à l'aller et **rapatriée** au merge-back. C'est une **capacité** au sens d'ADR-0045/0051 : `None` est une valeur déclarée, publiée dans le tableau de support. Le set d'un harnais se copie **au spawn du premier nœud du Run qui le résout** — jamais au `RunStarted`, jamais pour un harnais que le Run ne lance pas ; la racine de home de chaque harnais first-party est montée **vide** à la création du conteneur pour le permettre. _Éviter_ : « plancher de staging » (l'ancien terme, qui ne désignait que les gestes de `claude`) ; « profil `pi` » (le profil est par Run, un Run lance plusieurs harnais) ; « home stagé de claude » comme synonyme (c'est un staging set parmi d'autres) ; croire qu'un staging set contient l'image (l'image n'est pas l'affaire de PDO).

**Autonomy fixups** *(terme, par harnais, ADR-0063)* :
Les écritures qui **désarment un dialogue bloquant** une fois le staging set copié : pour `claude`, confiance pré-accordée à la racine du Run, bypass permissions accepté, managed settings de l'org consentis — chacune satisfaite par une **copie** de l'hôte ou une **synthèse de repli**, ce qui rend le décochage d'une entrée sûr sans l'interdire. `pi` et `copilot` n'en ont **aucun** : leur argv porte le flag (`-a`, `--allow-all`). Trois fixups de `claude` ne sont pas des entrées du tout : affichés en lecture seule, refusés même en extra. _Éviter_ : « garanties » sans dire de quel harnais ; « fichiers obligatoires », « liste verrouillée ».

**Entrée de profil / exception `$HOME`** :
Un chemin **relatif à `$HOME`** (`.claude/skills`, `.gitconfig`, `.config/gh`). Une entrée hors `.claude` est **copiée puis montée** — jamais un bind direct du fichier hôte (un agent ferait `git config --global` et réécrirait le fichier de l'utilisateur). Une entrée absente de l'hôte est loggée et sautée : l'échec dur ferait dépendre la politique de qui a tapé le chemin, et sur une instance à Triggers horaires, désinstaller un outil tuerait chaque tir. _Éviter_ : « fichier monté » (c'est une copie qui est montée), « exclusion » pour un décochage.

**Cycle de vie du staging** :
`prepare` seede le staged home depuis la liste gelée du profil (symlinks échappants déréférencés ; walk best-effort) et monte vide la racine de home de chaque harnais first-party, puis pose en dernier un **marqueur de complétion** ; un staging sans marqueur (walk interrompu par un daemon tué) est re-préparé, et ses marqueurs de staging set sont effacés pour que le spawn suivant re-pose set et fixups → au **spawn** d'un nœud, le staging set et les autonomy fixups du harnais résolu sont posés s'ils ne l'ont pas encore été dans ce Run, et l'existence du binaire dans le conteneur est vérifiée (absent : dit une fois, nœud `Interrupted`) → les sessions tournent → **merge-back** : à la transition terminale du Run **et** à `cleanup_run`, seuls les **transcripts** (entrées marquées *transcripts* des staging sets : `*.jsonl` de `.claude/projects/`, `.pi/agent/sessions/`) sont recopiés vers l'hôte, sous le même dirname encodé (le worktree est monté au même chemin absolu, donc `pi` nomme le répertoire pareil dedans et dehors), de façon **idempotente** — aucune autre écriture ne revient vers l'hôte → `teardown` purge le staging dir. Le coût et la veille lisent les transcripts **du staging** tant qu'un Run sandboxé est vivant. Le staging n'est purgé qu'au `cleanup_run` (dette disque à surveiller). _Éviter_ : « sync », « flush » pour le merge-back ; « cleanup » pour le teardown (réservé au niveau Run).

**Image sandbox (`pdo-sandbox:h-<hash>`)** :
L'image Docker d'un Run sandboxé. Identité **adressée par contenu** : le tag est le hash du contenu du Dockerfile (pas une version), le nom celui de la **variante**. C'est ce qui rend une image tirée d'un registry et une image buildée localement **interchangeables sous le même nom**. Le provisionnement est **build-si-absent, pull-d'abord** quand la source est le registry (fallback build si le pull rate). _Éviter_ : « image latest », « tag de version », « image du conteneur » (l'image n'est pas le conteneur).

**Variante d'image** :
Un nom d'image distinct pour un Dockerfile outillé différemment, dérivé de son nom de fichier (`Dockerfile.chrome-dev` → `pdo-sandbox-chrome-dev`). Une variante est **autonome** (steps dupliqués, jamais un `FROM` de la base — le tag doit rester le hash de ses propres octets) ; l'image de base reste minimale ; la sélection se fait **par profil**. _Éviter_ : « image chrome » (c'est une variante nommée), ajouter du tooling à la base.

**Dockerfile embarqué / seedé / résolu** :
L'**embarqué** vit dans le binaire ; il est **seedé** au premier usage à `~/.pdo/sandbox/Dockerfile` puis **jamais écrasé** (copie de référence éditable) ; le **résolu** est celui réellement hashé et buildé — le seedé par défaut, ou celui qu'un profil (ou l'env) désigne. Un Dockerfile pointé doit être **auto-porteur, sans `COPY`/`ADD`** (contexte de build vide). _Éviter_ : confondre les trois.

**Source d'image d'un profil** (ADR-0031 §9) :
Ce qu'un profil peut poser pour décider quel conteneur ses Runs obtiennent : un **Dockerfile choisi** (adressage par contenu) ou un **ref registry libre** tiré tel quel. Un ref explicite sort de l'adressage par contenu : pas de repli build, un pull raté = erreur dure nommant le ref. Gelée par Run. PDO **ne vérifie pas** que l'image contient `claude` : responsabilité de qui la fournit. Ne rien poser ⇒ le défaut (registry sur le Dockerfile seedé), l'env pouvant l'override (échappatoire headless). _Éviter_ : « override d'image » (c'est un tier de précédence), « le réglage d'image » (retiré de l'écran Settings — un axe par écran).

**Conteneur sandbox (`pdo-sbx-<run-id>`)** :
Le conteneur **unique et long-vécu** d'un Run sandboxé, nommé d'après le run-id, dormant ; toutes les tails y entrent par `docker exec`. Naît au premier nœud, meurt au `cleanup_run` — un nom par-Run rend kill et destruction ciblés. _Éviter_ : « la sandbox » (= la feature), « VM ».

**Identity mounts** :
Les bind-mounts qui **répliquent l'identité de l'hôte** : repo cible monté rw à son chemin absolu hôte, staged home → `$HOME/.claude`, `.claude.json` sibling, binaire `pdo` ro dans le PATH — plus l'uid/gid hôte adoptés par le process. C'est ce qui garantit le **même chemin de travail des deux côtés**, donc le même dirname de transcripts pour le merge-back. _Éviter_ : « volumes » seul.

**Injection d'identité** :
Le geste post-démarrage qui donne à l'uid hôte une **identité nommée** dans le conteneur (append à `/etc/passwd`/`/etc/group` derrière une garde, idempotent, best-effort). Ferme le défaut mesuré : en `--user` numérique inconnu de l'image, `sudo` abandonne avant NOPASSWD (« you do not exist in the passwd database ») et l'agent perd `apt install`. La prescription initiale (bind-monter des fichiers passwd générés) est **mesurée cassante** en `:ro` comme en `:rw` (ADR-0030). _Éviter_ : « créer un utilisateur » (le conteneur tourne toujours en `--user` numérique), « identity mount » (pas un mount).

**Résolveur d'URL du daemon** :
La fonction **unique** qui rend l'URL du daemon telle qu'elle est joignable **depuis le côté où l'agent s'exécute** (`localhost` côté hôte, la gateway côté conteneur). Ses deux consommateurs sont l'env du conteneur **et** le texte du préambule manager — c'est ce qui interdit la dérive « env résolu, prose en dur » (un manager sandboxé qui déclare le daemon mort, #447). _Éviter_ : « unifier les occurrences de localhost » (certaines sont légitimes côté hôte).

**Marqueur de session (`PDO_SBX_SESSION`)** :
Variable d'environnement posée sur chaque `docker exec`, héritée par toute la descendance : la clé du **kill ciblé** — arrêt du seul arbre de process porteur du marqueur, dans le conteneur partagé ; les sessions sœurs du même Run survivent. Nécessaire car tuer le client `docker exec` côté tmux ne tue pas le process conteneur. _Éviter_ : « tag » (réservé à l'image), « label ».

**Précédence du mode (`effective_sandbox`)** :
Résolution **pure**, une fois, au point où tous les chemins de création de Run convergent : choix explicite du Run → défaut par-Trigger → défaut d'instance → `off`. Le défaut par-Trigger est clearable (revient à l'héritage). Le sélecteur du New Run propose « Use instance default » qui **nomme** le défaut résolu au lieu de le recopier dans le champ (un prefill async ratait sa fenêtre et posait un `off` explicite jamais choisi, #452). _Éviter_ : « merge des modes » ; dire que le dialogue « choisit toujours » un mode.

**Sonde Docker** :
Check de disponibilité Docker côté hôte, TTL-caché, **advisory** : grise les options de profil et refuse le Launch quand le mode effectif en demande un — mais ne **clampe jamais** la valeur (écrire un verdict métier dans le champ le rendait indistinguable d'un choix utilisateur). Le fail-fast du run-advance reste le gate autoritaire. _Éviter_ : « sandbox available » (ambigu avec le mode).

**Préparation du sandbox (`sandbox_prep`) et précondition de spawn** :
État additif projeté sur le Run (`pending`|`ready`) rendant visible la fenêtre de prep eager (bannière + badge). Porte la **précondition de spawn** : un Run sandboxé dont la prep n'est pas `ready` n'est **pas schedulable** — le refus n'écrit rien, ce qui permet le **rejeu** par l'avance qui suit la fin de prep. Sans elle, tout chemin d'avance concurrent lançait un `docker exec` sur un conteneur inexistant → faux `session_died` (#445). Une grâce couvre la durée de prep dans la détection de stall ; une prep dont le Run est devenu terminal est abandonnée. _Éviter_ : « statut preparing » (pas un état de la machine à statut) ; « événement purement informationnel ».

### Ambiguïté signalée

« sandbox » désigne deux choses : (1) cette feature (exécution conteneurisée d'un Run) ; (2) l'attribut `sandbox=""` de l'iframe du port `html` (ADR-0028). Le contexte tranche ; ne jamais fusionner.

---

## UX — un seul mode d'édition unifié

PDO est un **atelier de production de code** ; la conception de pipelines est un *moyen*, pas le centre de gravité. Un seul mode, le canvas est toujours interactif (ADR-0007). Source visuelle de référence : les choix retenus du prototype Acogni (ADR-0091).

### Identité et densité

**PDO** *(nom du produit)* : le nom affiché par le core, avec le logo PDO : le mot « PDO » et un pictogramme dessiné dans le design system Acogni. C'est la version open source, sous licence Apache 2.0, publiée par Acogni ; elle ne cache pas Acogni (le Thème Acogni reste le défaut). La CLI, les variables d'environnement et les identifiants gardent `pdo`. _Éviter_ : « Acogni Driver » pour le core vanilla ; « PDO v2 » une fois la v1 remplacée.

**Marque** *(terme, ADR-0103)* : ce qu'un binaire déclare de lui-même pour l'affichage : son nom et son logo. Le core en connaît deux : **PDO** (le défaut du vanilla) et **Acogni Driver** ; la Distribution choisit la sienne à la compilation, comme son Canal de mise à jour, et jamais par une Extension (elle décrit le binaire, deux extensions pourraient se contredire). Tout texte qui nomme le produit lit la Marque ; les Thèmes n'en dépendent pas. Chaque Marque a son logo ; l'engrenage est le logo d'**Acogni** (la structure), jamais celui d'un produit : il signe « by Acogni » dans la modale de bienvenue et dans Version & update, et sert d'icône à Settings. _Éviter_ : « thème » ou « skin » pour la Marque (le Thème ne porte que des couleurs) ; l'engrenage comme logo de PDO ou d'Acogni Driver.

**Acogni Driver** *(nom du produit entreprise, ADR-0104)* : la Distribution d'Acogni : le core et les extensions privées (droits, gestion de projet…), avec la Marque « Acogni Driver ». PDO reste pleinement utilisable seul ; Acogni Driver y ajoute ce que portent ses extensions. **Acogni** est la structure qui publie les deux et porte le core : son logo et le Thème Acogni vivent dans le dépôt du core, la licence Apache 2.0 ne donnant aucun droit sur la marque. _Éviter_ : « Acogni Driver » pour le core vanilla ; « fork » pour la version entreprise (c'est une Distribution, ADR-0081) ; « pdo-dist » dans un texte affiché.

**Densité** *(règle)* : l'interface montre le plus d'information possible par écran, comme un IDE : icônes plutôt que libellés, nombres en chasse fixe, un nom sur une ligne puis ellipsis. **Aucune phrase d'explication** : un tooltip porte un nom et un raccourci, un état vide une icône, deux à quatre mots et une action, une bannière une icône, un fait court et une action. Si un élément demande une explication, c'est lui qu'il faut revoir. La lecture longue (corps markdown d'un artefact, guide de page) garde sa taille de lecture. Les tours et la modale de bienvenue restent. _Éviter_ : « texte d'aide » sous un champ.

**Thème** *(terme, ADR-0093)* : le jeu de couleurs de l'interface, choisi dans Settings › Appearance : **Acogni** (accent rubis, par défaut) ou **Classic** (les couleurs historiques de PDO, accent émeraude). Les deux sont proposés quelle que soit la Marque. Un Thème ne porte que des couleurs : police, Densité, rayons et logo ne changent pas. Chaque Thème existe en sombre et en clair (voir **Mode sombre**). Le core définit les Thèmes ; une Extension les suit par les tokens du Design system partagé, sans rien déclarer. Préférence **par Acteur**, partie de l'**Apparence** (ADR-0096) ; le navigateur en garde une copie pour le premier affichage. _Éviter_ : « palette » pour le choix de l'utilisateur (la palette est la couche de couleurs brutes des tokens), « thème clair / sombre », « skin ».

**Mode sombre** *(terme, ADR-0093)* : l'interrupteur **Dark mode** de Settings › Appearance, indépendant du Thème, activé par défaut. Préférence **par Acteur**, partie de l'**Apparence** ; l'interface ne suit pas le système d'exploitation. _Éviter_ : « thème sombre », « mode clair » comme réglage distinct.

**Palette daltonienne** *(terme)* : la palette des statuts écartée pour un daltonisme rouge-vert (deutan, protan), avec une variante sombre, dans chaque Thème. C'est l'interrupteur **Colour-blind friendly status colours** de Settings › Appearance, désactivé par défaut, partie de l'**Apparence** (préférence **par Acteur**) et posée avant le premier affichage comme le Mode sombre. Elle ne change que la couleur des statuts, jamais la forme du Status icon. _Éviter_ : « mode daltonien » pour la forme du Status icon, qui n'est pas optionnelle ; « thème daltonien » (ce n'est pas un Thème).

**Nodes compactes** *(terme)* : le réglage **Compact nodes** de Settings › Appearance, en tête du bloc « Run canvas » (préférence **par Acteur**, partie de l'**Apparence**, désactivé par défaut), interrupteur maître des Éléments masquables d'une carte, qui réduit chaque carte de node d'un canvas de Run à une ligne : icône du harnais, nom, statut et, pour une node qui orchestre, ses pastilles d'enfants. La mise en page enregistrée ne change pas : la compaction est **calculée localement**, comme si les détails de chaque node poussaient vers le bas le reste de la pipeline ; rien n'est écrit dans la pipeline. Elle part de la **hauteur réelle de chaque carte** : désactivé, une carte d'un canvas de Run a la hauteur de ses Éléments masquables visibles (par défaut le temps écoulé et le coût, sur une rangée), et le canvas remonte d'autant. Le décalage ne dépend que de la hauteur dans le canvas, de sorte qu'aucune arête ne gagne d'angle ; étiquettes de sortie et conditions restent visibles. L'éditeur de pipeline, comme un Run édité pour lui-même, garde les cartes détaillées ; une Start, une End ou une note à hauteur d'une rangée de cartes la retient. _Éviter_ : « vue simplifiée », « mode compact » (le mode est le Mode sombre).

**Apparence** *(terme, ADR-0096)* : l'ensemble des choix de présentation d'un Acteur (Thème, Mode sombre, Palette daltonienne, Nodes compactes, Éléments masqués), réglés dans Settings › Appearance. Préférence **par Acteur**, gardée par le daemon (`GET` / `PUT /actors/me/appearance`) : l'utilisateur la retrouve sur tous ses postes ; sans Extension d'identité, l'Opérateur local en a la seule, partagée par l'instance. Seuls les écarts aux défauts sont enregistrés, de sorte qu'un défaut changé plus tard atteint ceux qui n'y ont pas touché. Le navigateur en garde une copie, pour poser Thème, Mode sombre et Palette daltonienne avant le premier affichage ; la première fois, les valeurs du navigateur deviennent celles de l'Acteur. Les autres onglets suivent tout de suite, les autres postes au chargement et au resync. L'UI scale n'en fait pas partie : elle reste par navigateur. _Éviter_ : « préférences d'affichage », « profil d'affichage », « layout ».

**Élément masquable** *(terme)* : une information d'une surface (ligne de Run, de Trigger ou de Pipeline, carte de node d'un Run, onglet Info d'un Run) qu'un interrupteur de l'Apparence cache. Son identifiant est stable : `<surface>.<élément>`, ou `<surface>.ext.<extension>:<contribution>` pour une contribution d'Extension, affichée par défaut sauf si elle se déclare masquée par défaut (ADR-0111) : ce défaut déclaré vaut un défaut du core. Un écart sur un élément inconnu (Extension retirée) est conservé. L'identité de l'élément (nom, statut, contrôle de sélection) et les alertes ne sont jamais masquables. Les défauts des éléments du core sont une table du core, par surface. Une ligne de Run, de Trigger ou de Pipeline dont toute la seconde ligne est masquée tient sur une ligne (la marque du dernier résultat d'un Trigger passe alors à côté de son interrupteur d'activation) : la hauteur des lignes d'une liste se calcule depuis l'Apparence, jamais depuis les données d'une entité. De même, la hauteur des cartes d'un canvas de Run se calcule depuis l'Apparence seule. Dans l'onglet Info d'un Run, une section dont tous les éléments sont masqués disparaît ; ses bannières d'alerte restent. _Éviter_ : « champ », « colonne », « vue simplifiée ».

**Champ de commande** *(terme)* : le champ central de la barre du haut, ouvert aussi par Ctrl+K, qui déroule la **palette** : navigation (Settings, Stats…), Runs, Pipelines, commandes du core, Actions des Extensions et résultats de leurs Sources de recherche. Les Actions viennent de l'Emplacement d'Action global `palette` et, pour l'élément sélectionné, des Emplacements d'Action contextuels qui le concernent. La palette ne montre que ce que l'Acteur a le droit de faire ou de voir. _Éviter_ : « barre de recherche », « omnibox », « commande » seul (réservé aux commandes de Run).

**Rapport de bug** *(terme)* : le signalement d'un bug du core, et la fenêtre qui le rédige (« Report a bug… », dans le groupe Support de la palette et dans Settings › Diagnostics). Il porte une description, une capture facultative et, cochés par défaut et préremplis par la sélection, les détails d'un Run (statut du Run et de chaque Node, raisons d'échec, durées) et la structure d'un Pipeline (Nodes, types, harnais, isolation, edges). Une case cochée sans son choix bloque l'envoi. La version de PDO, l'OS du daemon et les harnais installés avec leurs versions sont toujours joints. Jamais d'artefact ni de sortie d'agent ; les prompts seulement si l'utilisateur le demande et que la Destination les accepte. L'aperçu (onglet Preview) est modifiable, et c'est ce texte qui part. _Éviter_ : « ticket », « feedback ».

**Destination de bug report** *(terme)* : où part un Rapport de bug, choisie dans « Send to ». Celle du core est toujours présente et première : une nouvelle issue du dépôt public, ouverte préremplie dans le navigateur sur le template « Bug report », avec le compte GitHub de l'utilisateur (PDO ne tient aucun jeton) ; la capture est copiée dans le presse-papiers, puisqu'une URL ne porte pas de fichier. Elle n'accepte pas les prompts (tracker public). Une Extension peut déclarer d'autres destinations (un id, un libellé, une icône, accepte ou non les prompts), éventuellement selon l'Acteur : « Send to » les liste après celle du core, sous le nom de l'Extension, et le daemon n'envoie un rapport qu'à une destination offerte à son auteur. Vers elles, « Include prompts » est cochable si la destination les accepte ; l'envoi passe par le daemon (`POST /bug-report`, `pdo bug-report send`), qui remet à l'Extension le texte, les champs, la capture et les prompts cochés, et l'Extension rend la référence et le lien de l'élément créé, que donne le toast. Le dernier choix est retenu par Acteur, par le daemon. _Éviter_ : « tracker » seul, « canal ».

### Layout 3 panneaux

Liste (Runs / Triggers / Library) à gauche, canvas au centre, détail du nœud sélectionné à droite. La section « Archived » de la liste des Runs est un regroupement de **vue**, jamais un delete.

**Panneau de droite replié** *(terme, Notion #6)* : sans contenu à montrer (template sans sélection, accueil sans onglet, Pipeline info fermé), le panneau de droite est **replié** et le canvas prend la largeur ; il se déplie, à la dernière largeur choisie, dès qu'un contenu le réclame (sélection, `i`, Trigger). Le repli est **automatique seulement**, jamais un geste utilisateur. Exception : sur un Run, la sélection vide montre le panneau du Run (supervision). _Éviter_ : « panneau vide », « état vide » (il n'y a rien à afficher, donc rien n'est affiché).

### Toolbar — bouton info pipeline

L'icône `i` ouvre **Pipeline info**, la **seule** surface des métadonnées d'un pipeline — il n'y a plus de « Pipeline Inspector » distinct (Notion #6). Son onglet **Info** porte l'identité (nom, `prompt_required` ; plus de champ libre « version », ADR-0088), les variables, la taille de grille et les stats du graphe : **éditables sur une template**, en **lecture seule sur un Run** (les métadonnées d'un pipeline run-scoped ne s'éditent pas depuis ce panneau). Sur une template, seul `i` l'ouvre : une sélection vide ne l'affiche pas. _Éviter_ : « Pipeline Inspector », « inspecteur de pipeline » (« inspecteur » est réservé au nœud, à l'edge, à la région, à la note). Si la pipeline tourne, le terminal manager y prend la place dominante ; sur une **template** de bibliothèque, un onglet **Assistant** héberge le copilote d'authoring (ADR-0048 / ADR-0051), et un glyphe « agent » dans la toolbar y saute directement (côté run, le même chemin mène au Manager — #302). Les deux boutons sont **mutuellement exclusifs** et reflètent l'onglet **affiché** (pas celui d'ouverture) : le glyphe « agent » est actif ssi l'onglet Assistant est affiché, `i` ssi le panneau est ouvert sur un autre onglet. Chacun ferme le panneau quand il est déjà actif, et bascule sur son onglet sinon (story Notion PDO-3). Realtime via WebSocket : chaque événement de l'event log push une update vers l'UI.

### Status icon par Run

Le point ne peut pas être **tout** le signal (#503) : un Run non vert projette la **raison** de son événement terminal, qui titre le point dans la liste et s'affiche dans le panneau du Run — le premier endroit où l'on arrive en cliquant un point rouge.

**Status icon** *(terme)* : le glyphe qui dit le statut d'un Run, d'un nœud ou d'un Trigger, partout où il s'affiche (listes, panneaux, sélecteur d'itération, enfants, canvas, tour *Overview*). Sa **forme** porte le statut ; la couleur ne fait que le renforcer. Une **seule** correspondance statut -> glyphe vaut pour toutes les surfaces. La forme n'est pas réglable ; seule la palette des statuts l'est (*Palette daltonienne*). _Éviter_ : « pastille de couleur », « point vert / rouge » pour nommer un statut.

**Contrôle de sélection d'une liste** *(terme)* : le rond qui remplace le Status icon d'une ligne de liste (Runs, Triggers, Pipelines) au survol, au focus ou pendant une sélection multiple : un **anneau** de la couleur du statut au survol, un **rond plein** d'accent une fois coché. Il reste rond, comme le Status icon qu'il remplace. _Éviter_ : « checkbox », « case » (il n'est pas carré).

### Cleanup vs archive

Le bouton « Cleanup » sur un Run terminé supprime la branche et les worktrees, **après copie** des sorties vers le *Blackboard archivé* (ADR-0020) — c'est ce qui rend un Run `archived` consultable (canvas en lecture seule + outputs). **L'event log n'est pas touché** : le Run reste interrogeable post-mortem. Pas d'auto-cleanup, jamais. Le seul reclaim du Blackboard archivé est le `forget`.

### Forget durable

Le `forget` (`DELETE /runs/<id>`, autorisé sur un Run `archived`) est **durable** (ADR-0024) : tombstone + purge des events en une transaction. Un écrivain tardif ne peut plus ressusciter le run ; les commandes sur un run oublié répondent **410 Gone** ; un run_id oublié n'est jamais réutilisable.

### Alertes d'attente (ADR-0100)

**Alerte d'attente** *(terme, UI « waiting alert »)* : signal du navigateur, une notification et/ou un son, émis à chaque transition **live** d'un nœud vers une attente humaine (attente déclarée, complétion non libérée, parking sur incident) d'un Run de la **Portée d'alerte**, enfants compris. Émise seulement si **aucun onglet PDO n'est visible** dans ce navigateur, et par **un seul onglet**. Réglée dans **Settings › Notifications**, **par navigateur**, avec deux bascules indépendantes (notification, son) désactivées par défaut. N'alertent pas : `children_pending` (le nœud parent travaille), l'attente dérivée d'un parent (l'enfant alerte pour lui-même), une attente déjà en cours au chargement ou rattrapée après une reconnexion. Le clic sur la notification ramène à l'onglet, sur le Run et son nœud. _Éviter_ : « notification » tout court (la bannière d'attente déclarée en est déjà une), « push », « notification système » (le daemon n'émet rien).

**Portée d'alerte** *(terme)* : les Runs dont les attentes alertent ce navigateur : **Runs I launched** (défaut : les Runs dont l'Acteur du navigateur est le Créateur, et leurs descendants), **Projects** (les Runs des Projets cochés) ou **All I can see**. Elle ne fait que restreindre ce que le flux livre déjà selon les Droits de l'Acteur, jamais l'élargir. Un descendant suit la portée de sa racine. _Éviter_ : « abonnement », « watch ».

### Tours guidés — onboarding (#816, #909, ADR-0071)

**Tour** : parcours guidé nommé, en anglais dans l'UI, composé d'**étapes de tour** ; il pilote la vraie UI de l'instance et observe son vrai état, jamais une maquette ni un état simulé. Trois tours : *Overview*, le **tour préface** (visiter l'écran — canvas, panneaux, node, edge, Start/End, onglets, pastilles, archivage — sur un Run déjà terminé, sans harnais), *First run* (lancer un Run sur une pipeline à un node interactif, **puis lire sa vie jusqu'à l'output**) et *First pipeline* (implémenteur + testeur en boucle sur `verdict`). Le **full tour** les enchaîne dans cet ordre : entre deux tours, une **carte intermédiaire** dit où en est l'enchaînement et pose le choix explicitement — *Finish here* ou *Continue*. Un tour qui **s'arrête proprement** (cible absente, lancement refusé) ne perd pas l'enchaînement : sa carte propose le tour suivant, sans pour autant être marqué terminé. _Éviter_ : « tutoriel » pour désigner un parcours (c'est le nom du mode), « walkthrough », « démo ».

**Étape de tour** : une cible dans l'UI, une instruction (un impératif + deux phrases max), une condition d'avancement observée sur l'état réel (jamais un délai), et un drapeau *skippable* décidé étape par étape. Une saisie libre est validée par un bouton Next et propose un bloc à copier-coller. Une étape que l'app satisfait elle-même (le lancement ouvre l'onglet du Run) demande un Next elle aussi, et dit ce qui vient de se passer : une étape jamais affichée n'enseigne rien. Une cible absente au-delà de quelques secondes arrête le tour proprement, jamais de saut silencieux — **sauf une étape d'attente**, qui n'a aucune limite de temps (un agent met le temps qu'il met) et le dit à l'écran. Le tour n'agit jamais à la place de l'utilisateur ; il ne lui prend pas non plus ses touches : Échap appartient au terminal du node tant qu'il a le focus.

**Rejeu d'étape** : `Previous` (ou ←) **rejoue** l'étape précédente : elle redevient l'étape courante, avec ses règles normales, jamais une relecture à part. Sa condition tient déjà : elle se réaffiche et attend un `Next`. Elle ne tient plus mais sa cible est à l'écran : l'utilisateur refait le geste. Ni l'un ni l'autre : l'étape n'est **pas rejouable** et `Previous` est grisé ; le tour ne rouvre rien et ne défait rien (ADR-0071). Une étape dont la consigne n'a de sens que sur un écran disparu exige sa cible même quand sa condition tient. Pas de `Previous` sur l'étape 1, la carte d'intro, la carte d'arrêt ou de fin, ni d'un tour à l'autre du full tour. Les flèches ← / → n'appartiennent au tour que si personne d'autre ne tient le focus (champ, terminal, canvas). _Éviter_ : « retour arrière », « undo » (le tour ne défait pas l'état de l'app), « mode relecture ».

**Projecteur** : l'overlay qui grise tout l'écran sauf la cible de l'étape et bloque les clics hors cible ; quitter (le `✕ quit` du popover) et Échap restent toujours accessibles. Dans un menu ouvert, il se recentre sur l'option attendue. Une **zone souple** — pointillés, grisé plus clair — remplace la cible quand l'étape désigne un espace où circuler plutôt qu'un contrôle à viser : le menu d'une option, le panneau du node pendant une attente, ou l'artefact qu'on vient d'ouvrir — une même étape passe de la cible à la zone quand ce qu'elle désigne devient une page à lire. _Éviter_ : « spotlight » (nom UI, pas glossaire), « highlight », « coach mark ».

**Scène dégagée** : un tour démarre en congédiant les **surfaces flottantes** — les modales à fond plein écran qui bloquent l'app tant qu'elles sont là (la modale d'artefact). Le Projecteur peint au-dessus d'elles et désigne l'app *en dessous* : une modale oubliée resterait invisible et continuerait d'avaler les clics de la première étape. Une surface flottante se déclare congédiable sans rien savoir des tours (`lib/overlays.ts`) ; les Settings, eux, se ferment d'eux-mêmes puisque le clic vient de là. _Éviter_ : faire fermer une modale nommément par le tour.

**Cible atteignable** : une cible éclairée que le lecteur ne peut pas atteindre ne vaut pas mieux qu'une cible absente — le Projecteur lui possède la molette et le glissé, il ne reste que quitter. D'où deux règles. Une carte que l'app *crée* naît dans la **zone visible du canvas** : l'évitement de superposition raisonne en unités de canvas, la visibilité en pixels, et le cadrage automatique ne grossit jamais au-delà de 1:1 (`lib/nodePlacement.ts`). Une carte déjà là mais hors cadre se *montre* : le canvas se déclare capable d'amener un node au centre (`lib/canvasReveal.ts`, même patron que `lib/overlays.ts`), une fois par visée, jamais si elle est déjà à l'écran — le `scrollIntoView` du canvas, puisque faire défiler la page ne déplace pas une carte dans un viewport transformé. _Éviter_ : une étape non skippable dont la cible peut naître hors écran.

**Refus dit à voix haute** : une étape qui attend un geste que l'app vient de refuser attend pour toujours. Toute surface où un tour fait cliquer affiche donc le refus du daemon plutôt que de l'avaler (la modale New Pipeline sur un nom déjà pris), et l'étape correspondante s'arrête sur sa carte de refus en citant cette phrase. _Éviter_ : un `catch` silencieux sur un chemin qu'un tour emprunte.

**Préparation / rangement** : ce qu'un tour installe derrière sa carte d'intro avant la première étape (dépôt, pipeline, et pour *Overview* un vrai Run de nodes `script` et un Trigger d'exemple), idempotent ; et ce qu'il retire à **toute** sortie — fin, quitter, arrêt propre. Le rangement ne retire que ce qui a été posé pour être montré (le Trigger d'exemple, inoffensif par construction) ; ce que l'utilisateur garderait (pipeline, Run) reste à lui. La préparation ne réutilise et le rangement ne retire que les objets de l'**Identité de tour** du navigateur. La préparation n'est pas une étape : pendant les étapes, le tour n'agit jamais à la place de l'utilisateur (ADR-0071 §4). _Éviter_ : « setup »/« teardown » (noms de code, pas glossaire), « données de démo ».

**Identité de tour** *(terme)* : quatre caractères `[0-9a-z]` tirés une fois par **navigateur**, qui suffixent les Runs, pipelines et Triggers qu'un tour prépare (`tour-overview-<id>`, `my-first-run-<id>`…). Elle rend un tour jouable par plusieurs personnes sur la même instance, avec ou sans Extension d'identité : un tour ne désigne, n'avance et ne range que ce qui porte son identité ; le lancement ou la suppression faits par un autre joueur ne le font pas avancer. Un objet de tour hérité sans suffixe : le Trigger est rangé, le Run reste en place. _Éviter_ : « session de tour », « joueur » comme terme (c'est un navigateur).

**Dépôt d'entraînement** : dépôt git jetable créé par le daemon sous `/tmp` pour un Tour, via un verbe générique de création de dépôt (dossier parent, nom, fichiers initiaux, commit sur `main`) ; réutilisé s'il existe encore. Le daemon ignore la notion de tour. _Éviter_ : « faux repo », « sandbox repo » (collision avec *Sandbox*).

**Modale de bienvenue** : proposée au premier lancement quand le navigateur ne porte pas la clé « tutoriel proposé » **et** que l'instance n'a aucun Run ; choix full tour / un tour / plus tard, jamais de démarrage forcé. Les tours restent relançables depuis la section *Tutorials* des Settings, qui marque les tours terminés (mémoire navigateur).

---

## Stack technique

Choix et pourquoi → ADR-0003. Daemon **Rust**, frontend **React + Vite** (canvas **xyflow**) **embarqué dans le binaire du daemon**. Le daemon est un **monolithe modulaire** : un crate par bounded context, hexagonal à l'intérieur (ADR-0079) ; le frontend suit les mêmes contextes.

### Service unit persistant (ADR-0019)

**Service unit** : l'unité OS qui fait démarrer le daemon au boot et survivre au logout (systemd `--user` sous Linux, LaunchAgent best-effort sous macOS) — la différence entre « les Triggers ne tournent que tant que tu es loggé » et un orchestrateur autonome fiable. CLI `pdo service {install|refresh|uninstall|status}`. Garde de conflit de port à l'install (deux daemons ne partagent jamais un port) ; `refresh` (l'Update) ne la fait pas. La status-bar affiche une pastille `ephemeral` quand le daemon ne survit pas au reboot — le seul signal que le dot de connexion ne peut pas exprimer (joignable ≠ persistant). Lignes load-bearing de l'unité et pourquoi → ADR-0019.

- **Adresse d'écoute (bind)** *(terme, #766)* : l'interface réseau sur laquelle le daemon accepte des connexions TCP — `0.0.0.0` (toutes) par défaut, restreignable à `127.0.0.1` derrière un reverse proxy (`--bind` / `PDO_BIND`, propagé dans l'unité par `pdo service install --bind`, préservé par la mise à jour de l'unité lors de l'Update). À distinguer de l'**origine WS** (`PDO_ALLOWED_WS_ORIGINS`), qui filtre *quel site* le navigateur affiche, pas *qui* peut ouvrir un TCP ; les deux étages se complètent. _Éviter_ : « host » (ambigu avec le nom de domaine du proxy), « adresse du daemon » (c'est l'URL annoncée).
- **Le PATH de l'unité n'est pas celui des harnais** : les harnais se résolvent dans le PATH du shell interactif de l'utilisateur (ADR-0055) ; l'unité générée le dit en commentaire, pour qu'un lecteur ne conclue pas à un harnais introuvable. _Éviter_ : enrichir le PATH de l'unité pour « trouver » un harnais.
- **Drop-in** *(terme)* : le fichier `pdo.service.d/override.conf` où l'opérateur pose durablement les variables env-only (`PDO_ALLOWED_WS_ORIGINS`) — il survit à chaque réécriture de l'unité, y compris celle de l'Update. Documenté en une phrase dans la table des commandes de `docs/reference/cli.md`, pas davantage.

### Versioning (#139)

**Source de vérité unique : le `version` du `Cargo.toml` workspace.** `frontend/package.json` reste à `0.0.0` en permanence — intentionnel. Le daemon expose sa version compilée via `GET /sessions` (l'endpoint de la status-bar — pas de route dédiée : un champ JSON additionnel est rétro-compatible et évite une entrée de whitelist proxy). En prod le binaire embarque le frontend, donc daemon et UI ne divergent pas.

### Mise à jour depuis l'app (#695)

**Mise à jour** : remplacer le binaire installé par la dernière **version publiée** (GitHub Releases) et relancer l'instance, depuis l'UI. PDO **délègue à la méthode d'installation** détectée (Homebrew via le tap, script cargo-dist) : il n'embarque pas de self-updater qui remplacerait le binaire lui-même, ce qui casserait Homebrew. La mise à jour ne fait rien de plus que la commande que l'utilisateur taperait — sharp tool (ADR-0001).

- **Méthode d'installation** *(terme)* : ce que PDO déduit du chemin de son propre binaire et des reçus d'installeur — `homebrew`, `script`, ou `inconnue`. Inconnue = pas de bouton Update, seulement la commande manuelle affichée avec la raison (absence déclarée, ADR-0045). Une distribution ne se détecte pas : sa méthode est `déclarée` par son canal de mise à jour. _Éviter_ : « essayer brew puis le script » ; deviner.
- **Canal de mise à jour** *(terme, #24 — release channel)* : ce qu'un binaire déclare de lui-même pour la mise à jour : son nom, la version comparée aux releases, la source de ces releases (format GitHub `releases/latest`, ou aucune) et la commande qu'exécute Update (ou aucune). Une **distribution** (binaire tiers qui appelle `serve` avec ses extensions, ADR-0081) le déclare à la compilation par `Config::with_release_channel` : la détection brew/script n'est alors jamais consultée, pour qu'un clic n'installe jamais le `pdo` vanilla à la place d'un binaire qui porte des extensions. Sans commande, pas d'Update ; sans source, pas de check. L'UI nomme une distribution « `<nom> <version> (core <version du core>)` ». Le vanilla s'appelle `PDO`, à la version du core ; sa source est la page des releases du dépôt public `Loulen/prompt-driven-orchestrator`, sa commande la mise à jour de la formule `pdo` du tap. `PDO_UPDATE_SOURCE_URL` garde la priorité sur la source du canal ; `PDO_INSTALL_METHOD` ne vaut que pour le vanilla. Le canal peut aussi porter un **identifiant**, présenté en `Bearer` à sa source : le binaire le fournit à l'exécution par `Config::with_release_credential` (un fournisseur relu à chaque check, pour qu'un identifiant changé serve au check suivant sans redémarrage ; une réponse vide : pas d'en-tête), sinon c'est le `PDO_GITHUB_TOKEN` de l'opérateur. La commande d'Update reçoit le même identifiant dans son environnement (`PDO_GITHUB_TOKEN`), jamais par le plan : ni le script, ni le journal de la tentative, ni l'API ne le montrent, et le démon redémarré n'hérite pas de celui du binaire. _Éviter_ : un canal déclaré par une Extension (il décrit le binaire, et deux extensions pourraient se contredire) ; lire la version de `/sessions` comme celle de la distribution (c'est celle du core).
- **Exécutant de mise à jour** *(terme)* : processus **détaché du daemon** qui enchaîne upgrade → mise à jour de l'unité de service si son rendu a changé (`pdo service refresh`, sans vérification du port) → redémarrage (service) ou relance du daemon manuel avec ses arguments d'origine → **vérification** → succès ou Retour automatique. Détaché parce que le daemon meurt au redémarrage : celui qui met à jour n'est jamais celui qui s'arrête. Il tient un journal consultable après coup (`pdo update log`, « View log »), une ligne horodatée par étape. La tentative ne passe `succeeded` qu'une fois que le daemon redémarré **répond dans une autre version que celle de départ**, dans un délai borné (90 s) ; un code retour ne suffit jamais. Le daemon le sait par son **marqueur de disponibilité** (`~/.pdo/update/daemon-<port>.json` : version et pid, écrit une fois qu'il sert), pas par une requête HTTP qui dépendrait de l'admission.
- **Instantané de mise à jour** *(terme)* : ce que le daemon garde **avant** de lancer l'Exécutant : une copie cohérente (`VACUUM INTO`, WAL compris) de ses bases SQLite (la base du core et toutes celles du dossier de données des extensions) et une copie du binaire en place, sous `~/.pdo/update/snapshot/`. Un seul à la fois : l'Update suivante le remplace, un succès le supprime. Sans instantané possible, l'Update ne démarre pas. Ce qu'on écrit pendant la commande d'Update est perdu si le Retour automatique a lieu.
- **Retour automatique** *(terme)* : quand le daemon redémarré ne répond pas dans le délai (ou revient dans la même version), l'Exécutant arrête ce qui tourne, remet le binaire et les bases de l'instantané (en supprimant leur WAL), redémarre, attend la réponse et marque la tentative `failed`, `rolled_back`, avec sa raison lisible (« vX did not answer within 90 s after the restart. The previous version and its data were restored. »). Sous service, le binaire restauré réécrit lui-même son unité (`service install`) ; sous launchd, le job est d'abord retiré (`bootout`), sinon `KeepAlive` relancerait la version cassée pendant la restauration. Le binaire est recopié **à travers** le chemin stable : derrière le lien `bin/pdo` de Homebrew, c'est le fichier du nouveau Cellar qui reçoit l'ancien binaire, et Homebrew croit la nouvelle version installée jusqu'à la release suivante. Sans geste de personne ; l'UI montre « Update failed · back on vY » et le journal. Une commande d'Update en échec (code non nul) ne déclenche **pas** de Retour automatique : le daemon tourne encore sur l'ancien binaire, rien n'est restauré. _Éviter_ : « rollback manuel », « downgrade ».
- **Check de version** : le **daemon** (jamais le navigateur) interroge la source de son canal de mise à jour au boot, périodiquement et à la demande, avec cache. Désactivable dans la Configuration d'instance, activé par défaut. Hors ligne, désactivé ou sans source : « — » avec la raison, jamais un faux « à jour ». Le cache n'est une réponse que pour la source qui l'a écrit : `~/.pdo/update/check.json` est partagé par tous les binaires d'un même home. Egress opt-in et tolérant à l'échec, comme les autres (cf. *Mono-user, local*).
- **Update offert** : le bouton n'est actif que si une version plus récente est connue **et** que le daemon accepterait l'apply ; jamais de « réinstallation » sur une supposition. La commande reste affichée, copiable, pour qui veut la lancer à la main.
- **Changelog** : au clic sur la version, les release notes des versions **postérieures à l'installée**, rendues comme un artefact markdown, repli sur le `CHANGELOG.md` embarqué (une entrée par version, en anglais). Propose la mise à jour au même endroit.
- **Runs actifs** : avertir (« le daemon redémarre, les sessions tmux survivent »), jamais bloquer.
- **Chemin stable dans l'unité de service** : l'unité pointe le binaire par son chemin **non résolu** (le lien `bin/pdo` de Homebrew, pas `Cellar/pdo/<version>/`), sinon l'upgrade supprime la cible et le service ne redémarre plus. Le flux de mise à jour ré-écrit l'unité pour rattraper celles déjà installées. _Éviter_ : « désinstaller/réinstaller le service après upgrade » comme procédure normale.

### Mono-user, local

Le daemon bind **`0.0.0.0:<port>`** par défaut — joignable depuis le LAN, c'est **délibéré** (#260 est closed, pas différée) ; `--bind 127.0.0.1` est l'opt-out derrière un reverse proxy (#766, cf. *Adresse d'écoute*). Pas d'auth, pas de TLS, pas de multi-user : single-user local par design, sur un réseau de confiance.

**Le chemin de lecture ne dépend jamais d'Internet.** Les egress du produit sont tous **opt-in et tolérants à l'échec** : `docker pull`, guards de Trigger shellés, sync de la table de prix. Chaque nœud est par ailleurs une session `claude`, donc le produit ne fonctionne pas hors ligne — « pas de dépendance réseau » n'a jamais été littéral.

### Persistance, brouillon partagé et versions (ADR-0088)

- **Brouillon partagé** *(terme)* : l'état en cours d'édition d'un Pipeline du registre, **commun** à tous ceux qui l'ont ouvert : chaque modification s'applique aussitôt chez les autres, sans conflit, et chacun voit qui est là. Le daemon le conserve. L'assistant de bibliothèque y écrit comme un participant. Il n'est **jamais lancé**. L'onglet de run (snapshot run-scope) n'en a pas. _Éviter_ : « auto-save », « pipeline non sauvé ».
- **Version de pipeline** *(terme)* : un état du brouillon figé par **Save**, numéroté (entier croissant) et titré (`vN` par défaut). Le fichier du registre est toujours la **dernière version** : c'est elle que lancent New Run et les Triggers, elle qu'on exporte. Save peut aussi remplacer la version courante, ou garder la version enregistrée comme Pipeline distinct. Un Run retient la version qu'il a lancée. Lancer depuis l'éditeur un brouillon qui diffère de la dernière version demande d'en enregistrer une ou de lancer la dernière. L'onglet **Versions** de Pipeline info en tient l'historique : voir une version en lecture seule, la restaurer dans le brouillon (pour tous, d'un seul Undo, sans créer de version). _Éviter_ : « révision », « commit ».
- **Écriture externe** : une modification du fichier faite hors de PDO (éditeur, agent, `git pull`) devient une version « external edit » et se fusionne dans le brouillon, champ par champ ; rien n'est perdu, aucun conflit à résoudre.
- **Undo/redo** (#226, ADR-0014) : pile **par onglet**, scopée à l'**édition** (exclut l'état de Run et les prompts), in-memory, plafonnée ; elle n'annule que **ses propres** changements, jamais ceux d'un autre participant.
- **Pas de git intégration v1.**

### Onglets de pipeline (canvas)

Un **onglet de pipeline** = un document ouvert dans la zone centrale (un `PipelineDef` + prompts + historique d'undo). À ne pas confondre avec les onglets de **liste** du panneau gauche ni l'onglet **info** de la toolbar.

- **Onglet de run** : contexte = un Run, édite le snapshot run-scope. Un onglet de **pipeline** édite le registre d'instance.
- **Mode mono-onglet** *(préférence UI, #342)* : ouvrir une pipeline **remplace** l'onglet courant. Préférence par-poste (`localStorage`), hors Configuration d'instance (ADR-0015 ne couvre pas la présentation locale). _Éviter_ : « mode document » (collision avec *document* = artefact).

### Création d'un nouveau nœud

La création **depuis un YAML** (#345) est le round-trip natif de l'*Export as YAML…* — à ne pas confondre avec l'*Import de workflow*, format étranger avec perte (ADR-0016). **Pas de library de templates PDO-shipped** (ADR-0001 : pas d'opinion vendor sur « à quoi ressemble un Implementer »).

---

## Extensions

PDO s'étend sans modifier son core, par une **API d'extension** versionnée à part et composée à la compilation (ADR-0081). Le core ne nomme aucune extension ; sans extension installée, il se comporte exactement comme avant.

**Extension** *(terme)* : module tiers enregistré au démarrage du daemon, qui se branche sur les hooks génériques du core (identité, autorisation, attributs, événements, routes, emplacements d'UI). _Éviter_ : « plugin », « module » (le mot désigne le rangement du code), « feature » (une extension n'est pas une option du core).

**Acteur** *(terme)* : qui déclenche une mutation. **Opérateur local** par défaut (sans extension, tout appel vient de lui), un **Agent** (un NodeRun, via `pdo complete`/`fail`…), un **Trigger**, ou un acteur identifié par une Extension. Une chaîne falsifiable (`actor_hint`) tant qu'aucune Extension ne l'établit. _Éviter_ : « utilisateur » (le core n'a pas d'utilisateurs), « user ».

**Opération** *(terme)* : la description générique d'une mutation que le core s'apprête à exécuter : ressource × verbe (créer, modifier, supprimer, action nommée), plus la cible et les **Projets de l'Opération**. Toute mutation a son Opération, et toute **Lecture autorisée** aussi (verbe `read`). _Éviter_ : une Opération nommée d'après un besoin (« UpdateProfileAsAdmin ») ; « commande » (réservé aux commandes de Run, `/commands`).

**Projets de l'Opération** *(terme, CORE-3)* : la liste des Projets dans lesquels une Opération a lieu ; vide, elle est **hors Projet**. Le core la remplit dans ses use cases : un Run, ses nodes, ses sessions et ses commentaires de Review sont dans le **Projet enregistré sur le Run** à son lancement (ADR-0087 ; une création : le Projet qu'elle nomme, sinon celui de son Run parent) ; un Projet est dans lui-même ; un dépôt dans chacun des Projets dont il est membre ; un Trigger dans le Projet où il lance ses Runs ; Pipelines, réglages, skills sont hors Projet. Une Extension la remplit pour ses Ressources d'extension (une de ses entités peut avoir plusieurs Projets). Une Extension ne recalcule jamais dépôt -> Projet. _Éviter_ : « scope », « portée ».

**Lecture autorisée** *(terme, CORE-5)* : une lecture que le core soumet à l'Autorisation d'opération, avec le verbe `read` : lister et voir un Run (détail, nodes, artefacts, diff, flux `/ws`), lister et voir un Trigger et ses tirs (dans le Projet où il lance ses Runs, flux `/ws` compris), lister et voir un Projet, **parcourir le disque** (la loupe, `repository` × `read`, hors Projet), lire le **paramétrage partagé** (pipelines, bibliothèque, profils agentiques, skills et dossiers de skills, réglages d'instance, journal d'audit ; hors Projet). Les **Stats** ne comptent que les Runs et les Triggers lisibles. Refusée, l'entité **disparaît d'une liste** et du flux `/ws` de la connexion, et son détail répond `403` (ou comme une entité inconnue, sur un **Refus dissimulé**). Jamais annoncée comme appliquée. _Éviter_ : « visibilité », « filtre » (réservé au Filtre de liste d'UI).

**Refus dissimulé** *(terme)* : un refus que l'Extension marque `concealed` pour qu'il ne révèle pas l'existence de l'entité. Sur la lecture d'**une** entité (un Run et ses nodes, un Trigger, une Session hébergée), le core répond alors exactement comme pour un id qu'il ne connaît pas : même statut, même corps. Ailleurs (une liste, une mutation, le paramétrage partagé), c'est un refus ordinaire. _Éviter_ : « 404 de refus », « masquage » (réservé à l'ancien retrait des gestes refusés, CORE-42).

**Question d'autorisation** *(terme, CORE-5)* : demander au core si des Opérations seraient permises à l'Acteur, sans les exécuter (`POST /authorize`, une décision par Opération). L'UI du core s'en sert pour **griser** ce qui serait refusé, l'infobulle disant la Phrase de refus (ADR-0099, qui revient sur le masquage de CORE-42) : les gestes d'un Run et de ses nodes, la loupe, « New Run » quand aucun Projet ne le permet ; les Projets où créer un Run n'est pas permis restent hors de la liste. _Éviter_ : « permission check », « dry-run » (réservé à la garde d'un Trigger).

**Phrase de refus** *(terme, CORE-205)* : ce qu'une personne lit d'un refus de l'Autorisation d'opération : ce qu'elle ne peut pas faire et qui peut le lui accorder (« You can't change Runs in Project P. Ask an administrator of P. »), jamais le vocabulaire propre de l'Extension. L'Extension qui refuse la fournit avec le refus ; sans elle, le core dit une phrase générique. Elle se distingue de la **raison**, la cause technique destinée à un programme ou au diagnostic d'un agent : l'UI n'affiche que la phrase, la CLI la phrase suivie de la raison entre parenthèses. Une Extension qui pilote une Session hébergée reçoit le refus avec sa phrase et y répond comme le core (CORE-208). _Éviter_ : « message d'erreur », « raison » (la cause technique).

**Autorisation d'opération** *(terme)* : le point où les Extensions acceptent ou refusent une Opération avant son exécution. Elle couvre ce qui entre par l'UI, la CLI, les agents et les Triggers, **jamais les transitions internes du scheduler**. Une Extension en panne refuse. _Éviter_ : « admission » (réservé au cap de sessions), « permission ».

**Admission d'une requête** *(terme, 0.8)* : ce que les Extensions font d'une requête qu'**aucune** n'a identifiée : la servir (défaut), la refuser (`401`), ou la renvoyer vers la page de connexion d'une Extension, que l'interface suit en revenant ensuite au lien profond demandé. Elle garde toutes les routes, `/ws` et les terminaux compris, jamais les fichiers de l'interface. Toujours qualifiée « d'une requête » : « admission » seul reste le cap de sessions. _Éviter_ : « authentification » (le core n'authentifie personne), « login ».

**Nom d'affichage** *(terme, 0.8)* : le nom et l'avatar qu'une Extension donne à un Acteur (« Alice »), que le core (journal d'audit, ligne d'un Run) et les autres Extensions affichent sans connaître celle qui l'a identifié. Sans Extension qui le nomme, l'Acteur s'affiche comme avant. _Éviter_ : « profil », « utilisateur ».

**Jeton de la CLI** *(terme, 0.8)* : la valeur de `PDO_TOKEN`, que toute commande de la CLI qui parle au daemon envoie en `Authorization: Bearer` ; le core ne l'interprète pas, une Extension la lit pour identifier l'appelant. _Éviter_ : « clé d'API ».

**Attribut d'entité** *(terme)* : paire clé/valeur préfixée par l'id de l'Extension qui l'a posée sur une entité (Run, Projet, Profil…). Le core la stocke et filtre les listes dessus **sans l'interpréter**, comme un label Kubernetes ; sur l'entité d'une Ressource d'extension, c'est l'Extension propriétaire qui la stocke et la renvoie. Hors de l'event log : c'est une métadonnée ajoutée, pas un fait du Run. _Éviter_ : « étiquette », « label » (déjà pris par les labels d'edge), « tag ».

**Donnée d'extension** *(terme, CORE-29)* : valeur JSON libre qu'une requête de création d'un Run porte pour **une** Extension, sous son id (`extensions.<id>`). L'Extension la valide avant que rien ne soit créé (un refus est un `400` avec sa raison) et la reçoit au marquage du Run, avant son premier Node ; le core la fige dans `RunStarted` sans jamais l'interpréter. À distinguer de l'Attribut d'entité : la donnée vient de la requête et appartient à l'Extension, l'attribut est ce que l'Extension pose en retour. _Éviter_ : « paramètre d'extension », « payload » seul.

**Ressource d'extension** *(terme, #34)* : une sorte d'entité qu'une Extension possède et mute elle-même (la note de l'extension de test), nommée `<extension>/<sorte>` (`test/note`). Ses Opérations passent par la même Autorisation d'opération que celles du core, par l'**Hôte**. _Éviter_ : « ressource custom », « type d'extension ».

**Catalogue des Ressources** *(terme, CORE-3)* : la liste de toutes les Ressources sur lesquelles porte une Opération : les 19 du core (`run`, `node`, `project`…) puis celles que chaque Extension déclare dans son Manifest (`<id>/<sorte>`), chacune avec son libellé, une ligne d'aide et ses verbes. Le core l'expose par HTTP (`GET /resources`) et par l'Hôte ; une Extension de droits y lit sur quoi régler des droits sans connaître les autres. _Éviter_ : « registre », « liste des types ».

**Hôte** *(terme, #34)* : ce que le core remet à chaque Extension au démarrage pour faire passer **ses** mutations par ses mécanismes : autoriser une Opération auprès de **toutes** les Extensions (l'émettrice comprise), publier un **événement d'extension** sur `/ws` et vers les autres Extensions, annoncer l'`OperationApplied` d'une mutation réussie, obtenir les Attributs d'entité que les autres Extensions posent sur ses entités (qu'elle stocke elle-même), lire le Catalogue des Ressources, créer un Run au nom d'un Acteur (CORE-29), lire le **nom d'un Projet** à partir de son id, de façon synchrone (0.11), et signaler que **les suspensions des Triggers ont changé** (0.11), ce qui fait relire leur liste à l'interface. Deux Extensions interopèrent ainsi sans se nommer. _Éviter_ : « host » dans la prose française, « bus » (le bus est interne au core).

**Provenance** *(terme)* : d'où vient un Run qu'une Extension crée par son Hôte, telle qu'une personne la lit : un **libellé** court et un **lien**, un lien profond de l'interface (`#/ext/…`, `#/runs/…`) vers ce qui l'a lancé. Seule l'Extension la pose (`NewRun::from_source`), jamais un `POST /runs` ; le core la refuse (`400`) pour un libellé vide ou trop long, ou un lien qui n'est pas un lien profond. Il la **fige** dans `RunStarted` avec l'id de l'Extension, et une relance (*Retry-all*) la garde. L'interface la montre comme une **External source** : une puce après le nom du Run dans la liste (un clic suit le lien), une valeur du filtre « Launched by » à côté de « By hand » et des Triggers (un tel Run n'est plus « By hand »), une ligne de l'onglet Info. Distincte de `triggered_by` : l'onglet Triggers ne la voit pas. _Éviter_ : « source » seul (la *Source* d'un Run est sa branche de départ), « déclenché par » (réservé aux Triggers).

**Emplacement d'UI** *(terme)* : un point nommé de l'interface où les Extensions ajoutent des éléments, avec un identifiant stable (`topbar/end`, `run/detail`…) tiré du **catalogue** des emplacements (ADR-0081, amendement #29, `docs/reference/extension-ui.md`). Un emplacement accepte certains types de Contribution d'UI et transmet à chacune un contexte : au minimum le Run sélectionné et son Projet. **Un emplacement est une liste** : les contributions de toutes les Extensions s'y ajoutent dans l'ordre d'enregistrement, aucune n'est exclusive. _Éviter_ : « slot » dans la prose française (le mot reste le nom de la forme 0.1, `Slot`).

**Emplacement d'Action** *(terme)* : un Emplacement d'UI qui accepte des Actions, et seulement elles hormis `review/file` qui prend aussi des Décorations et `palette` qui prend aussi des Sources de recherche : une barre d'outils (`runs/header`, `run/toolbar`, `review/file`…), un menu (`run/item/menu`, `canvas/node/menu`, `tab/menu`…) du core (ADR-0081, amendements #30 et #31), ou le Champ de commande (`palette`, l'emplacement global, API 0.18). Dans une barre, une Action est un bouton icône ; dans un menu et dans la palette, les Actions d'une Extension forment un groupe titré de son nom, avant l'entrée destructive. L'emplacement transmet ce qui est en jeu chez lui : l'élément (`entity`), la sélection (`selection`), l'élément sélectionné dans l'interface (`selected`, la palette), la pipeline du canvas, la paire de la Review. Une Action refusée par l'Autorisation d'opération est grisée, sa Phrase de refus en infobulle (dans un menu, une ligne en pied de menu) ; elle n'est plus absente (CORE-205).

**Menu « ⋯ »** *(terme)* : le menu d'une ligne de Run, de Trigger ou de Pipeline, ouvert par un déclencheur `MoreHorizontal` après les icônes de survol : les verbes de la ligne, les groupes d'Extension, puis l'entrée destructive. _Éviter_ : « menu kebab » (celui de l'arbre des skills est vertical, « ⋮ »).

**Compteur de Page** *(terme, CORE-121)* : un nombre sur l'icône d'une Page de `topbar/end`, que l'Extension répond pour l'Acteur courant (un chemin qu'elle sert, déclaré par la Contribution d'UI), avec un drapeau d'**accent** quand quelque chose attend l'Acteur ; le core le relit à chaque événement de l'Extension. À 0, rien ne s'affiche. _Éviter_ : « badge » seul (réservé aux Décorations).

**Emplacement hébergé** *(terme)* : un Emplacement d'UI qu'une Extension déclare dans sa propre interface, d'identifiant `<id de l'extension>/<nom>` (`a/panneau`), avec le type de Contribution d'UI qu'il accepte et la forme du contexte qu'il transmet (ADR-0081, amendement #32). Les autres Extensions y contribuent comme au catalogue du core ; l'hôte rend leurs éléments par le **module partagé** `@pdo/extension-ui`, que le front déclare dans son import map à côté de React. Une contribution à l'emplacement d'une Extension absente est ignorée. _Éviter_ : « slot » d'une extension, « point d'extension » seul.

**Contribution d'UI** *(terme)* : un élément qu'une Extension ajoute à un Emplacement d'UI : une **Page** (plein écran, joignable par lien profond), une **Action** (une entrée qui appelle une Commande d'extension), un **Onglet**, une **Section**, une **Décoration** (une petite marque sur un élément : ligne de liste, carte, barre d'état), un **Filtre de liste**, une **Source d'autocomplétion** (un caractère déclencheur qui ouvre, dans un champ de texte du core, la liste des suggestions qu'une fonction de l'Extension répond ; la suggestion choisie insère son texte, que le core n'interprète pas, et l'Extension peut dessiner ce texte une fois rendu ; API 0.14, `review/composer`), une **Source de recherche** (une fonction de l'Extension qui répond, pour la requête tapée dans le Champ de commande, des résultats déjà filtrés selon les droits de l'Acteur : libellé, méta, icône, lien profond ; le core les groupe sous le nom de l'Extension, n'attend pas une source lente et isole une source en erreur). Elle peut porter une **clause `when`**. Une **Section** placée dans un formulaire (`project/edit`, `run/new`) garde ses changements en brouillon et les applique au Save de son hôte, une fois l'entité enregistrée (ADR-0081, amendement #31). Une **Page** peut poser une **Garde de fermeture** (API mineure, ADR-0081 amendement IIP-11) : une fonction que le core consulte, et attend, avant tout geste de l'utilisateur qui la quitte (✕, Échap, barre du haut, autre surface) ; refusée, la Page reste ouverte et montre sa propre confirmation ; acceptée, le geste reprend. Le Précédent du navigateur n'y passe pas. L'UI d'une Extension peut **ouvrir New Run prérempli** (API 0.22, `openNewRun`) : Projet, dépôts, nom et entrée apparaissent dans la fenêtre du core, modifiables, et seule la Section `run/new` de l'Extension appelante reçoit sa donnée dans son contexte ; le Pipeline reste au choix de l'opérateur. _Éviter_ : « plugin UI », « widget ».

**Design system partagé** *(terme, ADR-0091)* : les tokens de l'interface (couleurs de chaque Thème en sombre et en clair, échelle typographique, hauteurs, rayons, polices) et ses primitives (bouton, bouton icône, liste déroulante, menu, tooltip, popover, modale, champ, pastille, touche, icône de statut, toast, onglets, section) que le core sert aux UI d'Extension par le module partagé, plus une feuille de tokens à adresse stable pour une page servie hors de l'interface. Une Extension ne recopie ni token ni primitive : elle suit le Thème, le Mode sombre et les évolutions du core sans être recompilée. _Éviter_ : « thème d'extension », « kit UI ».

**Commande d'extension** *(terme)* : une fonction qu'exporte le bundle d'une Extension, déclarée avec un id, un titre, une icône et, depuis l'API 0.18, l'Opération qu'elle fait (ressource et verbe) ; une Action la référence, et le core l'appelle avec le contexte de l'emplacement de l'Action. Quand elle déclare son Opération, le core pose la question d'autorisation, visée sur l'élément de l'emplacement, avant d'afficher l'Action. _Éviter_ : « commande » seul (réservé aux commandes de Run, `/commands`), « callback ».

**Clause `when`** *(terme)* : condition déclarative (`has`, `eq`, `not`, `all`, `any`) sur le contexte d'un Emplacement d'UI, évaluée par le core ; fausse, la Contribution d'UI n'est pas rendue. _Éviter_ : « condition d'affichage » codée par l'Extension dans son composant.

**Lien profond d'extension** *(terme)* : une adresse `#/ext/<id>/<emplacement>/<chemin>` qui ouvre la Page de l'Extension à cet emplacement et lui transmet le chemin ; cliquable dans tout rendu markdown du core. Une Extension absente donne un message d'erreur, jamais une page blanche. _Éviter_ : « URL d'extension » (les routes HTTP `/ext/<id>/…` sont autre chose).

**Lien profond vers un Node** *(terme, CORE-203)* : l'adresse `#/runs/<run>/nodes/<node>`, ou `…/nodes/<node>/iter/<n>` pour une itération, qui ouvre le Run, y sélectionne le Node (à cette itération) et montre son détail, son terminal compris ; un Node que le Run ne tient pas ouvre le Run seul. Le démon l'écrit (`node_link` de l'API d'extension), l'interface aussi (`nodeLink` de `@pdo/extension-ui`) : c'est le lien qu'une Extension met dans un texte, une action ou un lien copié. _Éviter_ : « permalien », « URL du Node » (les routes HTTP `/runs/<run>/nodes/<node>/…` sont autre chose).

**Réponse au nom d'un Acteur** *(terme, CORE-203, API 0.23)* : un texte qu'une Extension fait taper par le core dans la session d'un Node qui **attend une personne** (attente déclarée, complétion non libérée), comme si l'Acteur l'avait tapé puis validé (`Host::write_to_node`). Elle demande le Droit de **prendre la main** sur la session (`session` × `take_control`) ; le Node reprend, sa reprise nomme l'Acteur, et l'Acteur est annoncé comme prenant la main (`session_taken_over`). Un Node qui n'attend plus (en cours, terminé, en attente de ses enfants, inconnu) la refuse avec la raison stable `not_waiting` (« the node no longer waits ») et rien n'est écrit. _Éviter_ : « injection », « Copy & send to terminal » (qui pose un texte sans le valider).

**Acteur d'un geste** *(terme, CORE-202)* : l'Acteur qui a fait un geste sur un Run, celui dont l'autorisation a été demandée, gardé sur les événements que le geste écrit (`payload.actor`) : commande de l'opérateur ou du Pipeline Manager, retry, stop, skip, complétion, fail, libération de complétion, reprise par saisie, et les événements du Run que le geste cause pendant qu'il est traité (l'arrêt et la relance d'un retry, un Node aval qu'un mark done démarre). Ce que l'ordonnanceur fait de lui-même n'en a pas, ni les événements écrits avant. Se lit par `pdo run events` (son Nom d'affichage, sinon son id) et l'API des événements : c'est l'audit d'un Run, sans écran. _Éviter_ : « auteur » (réservé aux commentaires), « utilisateur ».

**Prise de main et prise de parole** *(termes, CORE-202)* : sur le terminal d'un Node, la **prise de main** est le moment où un Acteur en devient le pilote (il s'attache le premier, prend la main au pilote, ou une Extension répond en son nom), un événement `node_taken_over` quand le pilote change ; la **prise de parole** est sa première saisie après une prise de main ou une attente, un seul événement `node_typed` quelles que soient les touches qui suivent. La réponse à une attente est la reprise (`node_resumed`) que son Entrée écrit, pas une prise de parole de plus. _Éviter_ : « frappe », « input » pour l'événement.

**CLI d'extension** *(terme, #33)* : la ligne de commande qu'une Extension déclare, lancée par `pdo ext <id> <args…>`. La CLI du core ne l'exécute pas : elle relaie au daemon les arguments, l'entrée standard (un pipe ou un fichier, jamais un terminal ni la socket ouverte d'un outil shell d'agent) et l'identité de la session de node ; l'Extension voit l'**Agent** depuis une session de node, l'**Opérateur local** sinon. Sortie et code de sortie reviennent tels quels ; `127` dit « pas d'extension, ou pas de CLI ». _Éviter_ : « plugin CLI », « sous-commande » (une sous-commande appartient au core).

**Créateur du Run** *(terme, CORE-4)* : l'Acteur de l'Opération `run` × `create` d'un Run, figé dans son `RunStarted` (`created_by`) : l'appelant de `POST /runs`, ou le Trigger lui-même pour un Run déclenché. Un Run déclenché porte en plus le **Dernier éditeur** du Trigger au moment du fire (`trigger_editor`). Un retry (`retry_all`) garde ceux de l'original. Absent sur un Run créé avant qu'on l'enregistre. Le core ne le dessine nulle part (CORE-62) : ni sur la ligne du Run ni dans son onglet Info ; une Extension le montre si elle veut (emplacement `run/item/people`, section `run/info`). _Éviter_ : « propriétaire », « auteur » (le core ne nomme personne ; un Responsable est un concept d'extension).

**Présence** *(terme, CORE-62)* : un Acteur qui a un Run ouvert dans un navigateur, c'est-à-dire montré par l'un de ses onglets (le Run sélectionné), d'après ce que chaque connexion du flux d'événements (`/ws`) déclare montrer. Une par Acteur, quel que soit son nombre d'onglets ; elle commence à l'arrivée du premier onglet (`since`) et finit quand le dernier montre un autre Run, aucun, ou se ferme. Une connexion se ferme aussi quand une nouvelle connexion du même onglet la remplace (l'onglet se nomme à l'ouverture de `/ws`), ou quand elle reste muette (sans Pong) une dizaine de secondes : derrière un proxy, une connexion à moitié ouverte ne garde plus l'Acteur sur un Run. Un Run que l'Acteur ne peut pas lire ne compte pas. Le core annonce chaque arrivée et chaque départ (`presence_arrived`, `presence_left`), et les rend lisibles par le `Host` d'une Extension et par le contexte de l'emplacement `run/item/people`. _Éviter_ : « en ligne », « connecté » (une Présence porte sur un Run, pas sur l'instance), « spectateur » (réservé au terminal partagé).

**Dernier éditeur** *(terme, CORE-4)* : l'Acteur de la création ou de la dernière modification d'un Trigger (tout `PATCH`, une bascule `enabled` comprise), stocké sur la ligne du Trigger (`last_editor`). C'est lui qui répond des Runs qu'il déclenche.

**Contribution au lancement** *(terme, CORE-4)* : ce qu'une Extension ajoute au lancement d'un NodeRun, sachant le Run, le Node, son Créateur, le Trigger et son Dernier éditeur, le Projet : des **variables d'environnement** (agent comme script, hôte comme sandbox, reprise comprise) et, pour un agent, un **texte en tête du préambule**, avant `# PDO Runtime Preamble`. **Une variable du core n'est jamais écrasée** (identité de session, `PATH`, `HOME`, variables du harnais, catalogue d'un script, env du profil de sandbox) : elle est ignorée avec un avertissement ; entre deux Extensions, la première enregistrée gagne. Un `CLAUDE_CONFIG_DIR` fourni est figé sur le `NodeStarted` : le coût et la liveness de ce NodeRun se lisent sous `$CLAUDE_CONFIG_DIR/projects/`. _Éviter_ : « injection » seule, « hook de spawn ».

**Session d'agent** *(terme, CORE-61)* : toute session tmux qui fait agir un agent : un NodeRun, le Manager d'un Run, l'Assistant de bibliothèque, une Session hébergée de genre agent, l'Agent de support. Les hooks de lancement (`session_env`, `session_preamble`) sont demandés pour chacune : la Contribution au lancement vaut pour toutes, avec le genre de session, le Run et ses Projets s'il y en a, et l'**Acteur qui démarre la session**. Par défaut, une Extension qui ne connaît que les hooks d'un Node ne contribue qu'aux Nodes. _Éviter_ : « session » seule quand on parle du Manager ou de l'Assistant.

**Acteur qui démarre une session** *(terme, CORE-61)* : pour un NodeRun, le Créateur du Run ; pour le Manager, le Créateur quand il naît avec le Run, sinon l'Acteur du geste qui le démarre (son Start, l'envoi de commentaires de Review qui le démarre à la demande) ; pour l'Assistant de bibliothèque et l'Agent de support, l'Acteur qui l'ouvre ; pour une Session hébergée, l'Acteur du geste qui l'ouvre ou la relance. Une Extension lui remet ce qu'elle veut (un jeton, une identité) par la Contribution au lancement : la session agit en son nom, quel que soit le Pilote de son terminal ensuite.

**Événement de session** *(terme, CORE-61)* : ce que le core publie sur une session, aux Extensions (`on_event`) et, pour une session d'un Run, sur `/ws` aux connexions qui peuvent lire le Run : `session_started` (avec l'Acteur qui la démarre), `session_taken_over` (un Acteur prend la main sur son terminal : premier poste attaché, ou Prise de main d'un spectateur ; regarder en spectateur ne publie rien) et `session_ended` (la session a disparu, de quelque façon que ce soit, observé en quelques secondes ; c'est là qu'une Extension révoque ce qu'elle a remis au lancement). _Éviter_ : « takeover » hors du code.

**Trigger suspendu** *(terme, CORE-4)* : un Trigger qu'une Extension suspend, avec une raison. Il ne fire plus (un tick consomme le slot et écrit `skipped-suspended` avec la raison, « Run now » répond `409`), et l'UI l'affiche interrupteur éteint avec une puce ambre « suspended » dont l'infobulle donne la raison. Demandé à chaque lecture et à chaque tick, jamais stocké : la suspension se lève dès que l'Extension cesse de la poser, et le Trigger repart à son prochain slot. Distinct de `enabled`, que l'opérateur bascule. _Éviter_ : « désactivé » (réservé au `enabled` par ligne), « en pause » (réservé à la pause globale).

**Skill d'extension** *(terme, #33)* : un skill qu'une Extension embarque et que le core amorce dans la Banque de skills à chaque démarrage, comme ses skills natifs : verrouillé, rangé dans le dossier de l'Extension, marqué comme fourni par elle, mis à jour avec sa version. Livré aux worktrees comme tout skill sélectionné. _Éviter_ : « skill importé » (un import vient d'une Source).

---

## Bibliothèque

La **bibliothèque de nodes** contient les nodes réutilisables qu'un utilisateur peut ajouter à une Pipeline. La réutilisation reste une aide à l'édition : un Document de pipeline transportable développe chaque node partagé en node ordinaire, sans recréer son appartenance à la bibliothèque sur l'instance cible.

Une entrée `agent` ou `script` **énonce son isolation** (cf. *Isolation de Node*) comme elle énonce son harnais et ses ports : l'entrée porte le choix, l'instanciation le restitue tel quel, et une entrée écrite avant que le champ existe se lit au défaut de son type — jamais comme un silence. L'isolation entre donc dans l'**identité sémantique** de l'entrée : deux Nodes identiques au worktree près ne sont pas le même contenu, et l'étoile de synchronisation le dit. Une entrée `start` ou `end` ne porte aucune ligne.

_Éviter_ : « pipeline de bibliothèque » — les Pipelines appartiennent au registre d'instance, pas à la bibliothèque.

### Registre de pipelines

Le **registre de pipelines** est l'ensemble des Pipelines possédées par une instance PDO. Une Pipeline n'appartient ni à un dépôt ni à une bibliothèque ; le dépôt est choisi comme contexte d'un Run.

**Duplicate (pipeline)** — clone indépendant dans le registre : identité fraîche, nom suffixé `(copy)` puis `(copy N)`, contenu possédé par la Pipeline conservé au maximum. À distinguer du duplicate de node sur canvas.

### Document de pipeline transportable

Un **Document de pipeline transportable** est la représentation YAML versionnée et interprétable qui permet de copier une Pipeline entre instances. Il conserve au maximum le graphe, les boucles, le routage, la présentation, les notes, les prompts, les déclarations et valeurs par défaut de variables, et développe les nodes partagés en nodes ordinaires.

Il ne transporte ni secrets, ni environnement, ni valeurs d'exécution, ni configuration d'instance. Un choix agentique lié à un profil d'instance redevient **Inherit** ; l'identité de la Pipeline est recréée à l'import. L'import est atomique, et un document invalide ou d'une version non prise en charge est refusé avec diagnostics.

**Un document produit par PDO est importable par PDO** : l'export ne peut pas émettre ce que l'import refuse, sinon la panne tombe sur la machine de destination — celle qui ne peut rien corriger. Les prompts vivent en fichiers annexes nommés par identifiant de node, et un node supprimé y laissait le sien : la clé morte rendait la Pipeline non transportable. L'invariant *clés ⊆ nodes* se tient donc partout où les prompts franchissent une frontière — sauvegarde, export, écriture au registre — et, à l'import, un prompt sans node est un **reliquat** qu'on écarte avec un avertissement, jamais un motif de refus. Reste fatale la seule clé qui ne peut pas être un nom de fichier : elle désigne un chemin, pas un node.
_Éviter_ : « YAML canonique » — le format interne peut séparer des contenus que le document rassemble ; le contrat est la fidélité maximale du round-trip, pas l'identité avec le stockage interne. « Document corrompu » pour un reliquat de prompt — un reliquat se jette, une corruption se refuse.

---

## Import de workflow (Claude Code → pipeline)

**Import de workflow** :
Décompilation **avec perte** d'un workflow Claude Code (`.claude/workflows/*.js`) en un **brouillon de Pipeline** déposé dans le registre (jamais lancé). But = **onboarding**, pas fidélité — « importe le câblage, signale le reste ». Parsing par AST statique, **jamais d'exécution du `.js`** (ADR-0016 — le daemon bind `0.0.0.0`, exécuter du JS étranger serait un RCE).
_Éviter_ : « conversion », « migration » — la **migration** réécrit du YAML PDO d'un ancien schéma vers le courant (même format) ; l'**import** traduit un format étranger.

**Placeholder annoté** :
Nœud `agent` dont le corps explique un idiome de workflow que l'import v1 ne matérialise pas. L'annotation **est** le tutoriel d'onboarding : elle nomme ce qu'un utilisateur PDO n'écrirait jamais à la main (gestion worktrees, boucle budgétaire — remplacés par des features plateforme) et le traduit en interaction délibérée. Distinct du *nom placeholder* d'un Run.

**Extraction verbatim** :
Règle de récupération des prompts : string-literal sans interpolation → verbatim ; template-literal avec `${…}` → texte statique verbatim + marqueurs câblables ; prompt sans texte statique → placeholder annoté.

### Relations

- Un **Import de workflow** produit un **brouillon de Pipeline** dans le registre.
- L'**import de Pipeline PDO** interprète un Document de pipeline transportable et crée une Pipeline indépendante ; il partage la même modale que l'Import de workflow, mais constitue un mode distinct et fidèle.
- Idiomes mappés : `agent()` → **Node**, `pipeline()` → boucle **`collection`**, `for`/`while` autour d'un `agent()` → boucle **`bounded`**, `if`/`return` gardé → **edge conditionnelle**, schémas JSON → **frontmatter de port de sortie**.
- Un idiome hors sous-ensemble → **placeholder annoté**. Un `git merge` scripté → Node `agent` annoté.
- Tout rôle importé — placeholder annoté compris — devient un Node `agent` **isolé**, et le brouillon écrit la ligne. L'import ne déduit jamais l'isolation du prompt, du nom du rôle, de ses sorties ni de son appartenance à une région `collection` : un workflow étranger n'a pas d'avis sur les worktrees, et en inventer un est précisément la devinette qu'ADR-0060 supprime. L'auteur arbitre ensuite sur le canvas.

---

## Médias du README

**Instance de démo** :
Daemon PDO jetable, étanche à l'instance de l'utilisateur (son propre répertoire courant, son propre `HOME`, son propre port), sur laquelle `make readme-media` enregistre les médias du README. Les scènes live y tournent avec de vrais agents ; l'historique (Stats, fires, runs terminés) y est **moqué** (ADR-0074).
_Éviter_ : « mode démo » (PDO n'a pas de mode démo, ADR-0071), « instance de test ».

**Scène** :
Un geste du produit enregistré de bout en bout sur l'instance de démo et monté en un GIF + poster : le hero ou une ligne du tableau de features. Une scène a deux **variantes** ; le **fichier de sélection**, versionné, dit laquelle est publiée.
_Éviter_ : « vidéo », « démo », « capture » pour une scène.

**Pipeline de démo** :
`implement-review` (`implementer → reviewer`, bouclé sur `verdict = fail`, sortie sur `verdict = pass`), le pipeline que les médias du README montrent **se construire puis tourner** : Visual pipelines le construit (`Start → implementer → End`), Routing & loops y ajoute le reviewer et sa boucle, le hero et les scènes live le lancent sur le dépôt fixture avec `claude` / `claude-opus-5-5`. Un second pipeline, `prod-check`, n'apparaît que derrière le trigger (ADR-0074 §6).
_Éviter_ : « pipeline de test ».

**Pipeline cible** :
Le YAML d'un pipeline de démo **dessiné par le mainteneur** dans l'éditeur PDO, à l'état où une scène doit le laisser. L'outil l'installe **tel quel** (positions, ancres, tracés, labels) : il n'invente aucune mise en page. Une scène qui construit à l'écran part de la cible privée de ce qu'elle dessine, et son dernier plan est la cible exacte (ADR-0074 §6).
_Éviter_ : « layout généré », « pipeline source » (ambigu avec la source d'un edge).

**Config des médias** :
Le module qui déclare, pour un repo consommateur de l'outillage des médias du README, ce que l'instance de démo démarre et ce qu'elle filme : le binaire PDO, le dossier des Scènes, la fixture (dépôt et pipelines), le fichier de sélection, le dossier de revue, la destination des médias publiés, l'**amorçage** et d'où se résout Playwright. Une par repo consommateur : le core est le premier (`scripts/readme-media/readme-media.config.mjs`) ; un autre repo lance l'outil depuis un checkout du core avec la sienne (`make readme-media CONFIG=<fichier>`, ADR-0074 §7).
_Éviter_ : « profil », « preset » (déjà pris par PDO).

**Amorçage** :
Ce que la config des médias fait sur l'instance de démo démarrée, avant chaque Scène (champ `seed`). Celui du core pose l'historique moqué pour les Scènes qui le demandent ; celui d'un autre repo crée ses données par la CLI ou l'API de l'instance de démo (`instance.exec("pdo", …)`, `instance.api(…)`).
_Éviter_ : « fixture » (la fixture est le dépôt et les pipelines copiés, l'amorçage ce qu'on joue ensuite).
