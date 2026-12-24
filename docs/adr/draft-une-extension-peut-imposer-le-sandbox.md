# Une extension peut imposer le Sandbox

> Statut : draft. Amende ADR-0030 pt 8 (précédence du mode de Sandbox). Vocabulaire : CONTEXT.md,
> *Précédence du mode*, *Plancher imposé*.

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
Run sans choix explicite se fixe au placement. Où le geler, et quel profil reçoit un `off` relevé,
reste à décider à l'implémentation.

Le plancher ne vaut que pour les Runs. Une session hors Run n'a pas de Sandbox (ADR-0092), et un
Runner fourni n'en implémente pas (ADR-0114).

## Options écartées

- **Un réglage d'instance « Sandbox obligatoire » dans le core** : le core ne sait pas quand il
  est nécessaire ; l'extension qui garde les données le sait, et peut laisser son Administrateur
  le lever.
- **Surclasser un `off` explicite en silence** : la personne croirait son Run sur l'hôte.
- **Appliquer le plancher à la création** (première version de cet ADR) : tous les Runs restaient
  sur le Runner embarqué ; écarté au design du 2026-12-24.
