# Une extension peut imposer le Sandbox

> Statut : draft. Amende ADR-0030 pt 8 (précédence du mode de Sandbox). Vocabulaire : CONTEXT.md,
> *Précédence du mode*, *Plancher imposé*.

Le mode de Sandbox d'un Run se résolvait par le choix explicite du Run, puis le défaut du Trigger,
puis celui de l'instance, avec `off` pour plancher : un `off` explicite l'emportait toujours.
Une extension qui garde des données sur la machine du daemon n'avait donc aucun moyen de tenir
les agents d'un Run à l'écart de ces fichiers.

Nous décidons qu'**une extension peut poser un Plancher imposé** : un mode minimal de Sandbox pour
les Runs que le Runner embarqué exécute. Il passe avant toute la précédence. Un choix explicite
plus bas n'est ni surclassé en silence ni accepté : la création du Run est **refusée avec sa
cause**, et New Run ne propose pas les modes sous le plancher. Sans choix explicite, le mode
résolu est relevé au plancher. Quand Docker manque, la règle d'ADR-0030 tient : le Run échoue, il
ne retombe pas sur l'hôte.

Le plancher ne vaut que pour les Runs. Une session hors Run n'a pas de Sandbox (ADR-0092), et un
Runner fourni n'en implémente pas (ADR-0114).

## Options écartées

- **Un réglage d'instance « Sandbox obligatoire » dans le core** : le core ne sait pas quand il
  est nécessaire ; l'extension qui garde les données le sait, et peut laisser son Administrateur
  le lever.
- **Surclasser un `off` explicite en silence** : la personne croirait son Run sur l'hôte ; un
  refus dit ce qui se passe.
