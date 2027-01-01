# Une extension peut imposer le Sandbox

> Statut : draft. Amende ADR-0030 pt 8 (précédence du mode de Sandbox). Vocabulaire : CONTEXT.md,
> *Précédence du mode*, *Plancher imposé*. ADR draft-une-session-hors-pipeline-est-un-run :
> le plancher vaut aussi pour les sessions, devenues des Runs.

Le mode de Sandbox d'un Run se résolvait par le choix explicite du Run, puis le défaut du Trigger,
puis celui de l'instance, avec `off` pour plancher : un `off` explicite l'emportait toujours.
Une extension qui garde des données sur la machine du daemon n'avait donc aucun moyen de tenir
les agents d'un Run à l'écart de ces fichiers.

Nous décidons qu'**une extension peut poser un Plancher imposé** : un mode minimal de Sandbox pour
les Runs que le Runner embarqué exécute. Il s'applique **au placement**, pas à la création : un
Run en Sandbox reste embarqué (ADR-0114), donc relever le mode de chaque Run dès sa création les
garderait tous sur le Runner embarqué et les Runners fournis n'en recevraient plus.

- Un Run sans choix explicite est placé comme aujourd'hui ; s'il revient au Runner embarqué, son
  mode est relevé au plancher à ce moment-là.
- Un choix explicite plus bas n'est ni surclassé en silence ni refusé : le Runner embarqué ne
  prend pas ce Run, qui attend un Runner fourni. New Run le dit (« Off » devient « Runners
  fournis seulement ») et nomme l'extension qui pose le plancher.
- Quand Docker manque, la règle d'ADR-0030 tient : un Run placé sur le Runner embarqué échoue, il
  ne retombe pas sur l'hôte.

Le mode reste gelé à la création (ADR-0030) pour le choix de la personne ; le mode effectif d'un
Run sans choix explicite se fixe au placement.

## Ce que l'implémentation a tranché

- **Un seul échelon, « en Sandbox »** (`SandboxFloor::Sandboxed`). Les profils de staging disent ce
  qu'un Sandbox contient ; aucun n'isole plus qu'un autre, donc tous satisfont le plancher. Le type
  est ordonné et ouvert : si un second échelon apparaît, le plus haut des planchers posés vaut.
- **Un `off` relevé reçoit le profil `full`**, le défaut virtuel d'ADR-0031, présent sur toute
  instance et le plus proche de ce que le Run aurait trouvé sur l'hôte. Un défaut d'instance ou de
  Trigger qui nomme déjà un profil est gardé.
- **Le mode effectif est gelé dans l'événement qui place le Run** : `RunStarted` quand il va droit
  au Runner embarqué, `RunAssigned` quand il quitte la file pour lui. Profil, entrées, variables et
  image y sont écrits ensemble, avec les extensions qui imposent (`sandbox_imposed_by`). Placé sur
  un Runner fourni, un Run garde `off`, et c'est réglé : ce Runner perdu, le Runner embarqué ne
  peut pas le reprendre tant que le plancher tient (la relance est refusée avec sa cause). Relever
  le mode à ce moment changerait le chemin des transcripts, ce qu'ADR-0030 interdit.
- **Un `off` explicite s'écrit dans `RunStarted`** (`"sandbox": "off"`) ; son absence veut dire que
  personne n'a choisi. C'est ce que la file relit après un redémarrage.
- **Le provider est prévenu** (`AssignmentRequest::embedded_excluded`) : sans cela il répondrait
  « embarqué » à un Run que ce Runner ne prend pas. Répondu quand même, le Run attend.
- **Un Run que le plancher fait attendre ne retient pas les suivants** : la file s'arrête d'habitude
  au premier Run qui attend encore, et un `off` peut attendre indéfiniment. Lever le plancher, ou
  retirer l'extension, redemande le placement des Runs en attente.
- **Le plancher se pose par un appel** (`Host::impose_sandbox`), à chaque `start`, et tient jusqu'à
  ce que l'extension le lève ou soit retirée. Une Extension installée répond après le démarrage du
  daemon, qui place déjà des Runs : le daemon garde donc son plancher sur disque
  (`extension-bin/sandbox-floors.json`) et le remet avant tout placement, comme il enregistre
  l'extension depuis son dernier handshake pour que son `authorize` refuse aussitôt. Il tient aussi
  quand le process est tombé ou ne revient pas. Un `start` qui n'en dit rien ne le lève pas : un
  `start` qui échoue ferait sinon partir sur l'hôte les Runs qu'il retient. Suspendre les
  placements jusqu'au démarrage des extensions a été écarté : une seule en panne bloquerait tout.

Le plancher ne vaut que pour les Runs. Une session hors Run n'a pas de Sandbox (ADR-0092), et un
Runner fourni n'en implémente pas (ADR-0114).

## Options écartées

- **Un réglage d'instance « Sandbox obligatoire » dans le core** : le core ne sait pas quand il
  est nécessaire ; l'extension qui garde les données le sait, et peut laisser son Administrateur
  le lever.
- **Surclasser un `off` explicite en silence** : la personne croirait son Run sur l'hôte.
- **Un hook que le core interroge à chaque placement** : une Extension installée lente ou absente
  bloquerait la création d'un Run, ou laisserait passer sans rien dire.
- **Appliquer le plancher à la création** (première version de cet ADR) : tous les Runs restaient
  sur le Runner embarqué ; écarté au design du 2026-12-24.
