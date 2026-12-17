# L'archivage garde le Transcript, masqué, et le miroir vaut pour tous les Runners

> Statut : draft. Amende ADR-0020 (ce que le stockage durable garde) et ADR-0124 (l'archivage ne
> supprime plus le coût ; la Fin de nœud est complétée par un dernier delta). Vocabulaire :
> CONTEXT.md, *Transcript gardé*, *Miroir des transcripts*, *Archivage incomplet*.

## Contexte

Le stockage durable d'un Run (`~/.pdo/runs/<run>/`, ADR-0020) gardait le Blackboard et la pipeline,
pas les transcripts. Deux pertes en découlaient, mesurées sur une instance le 14/12/2026 :

- l'archivage supprimait le dossier du Run, donc le miroir des transcripts d'un Run sur Runner
  fourni : 190 des 197 Runs exécutés sur Runner (3/12 au 14/12) n'avaient plus de Transcript une
  fois archivés, ni de coût. Le Trigger de nettoyage en effaçait une journée chaque nuit. Les deux
  Runs `pi` sans Transcript relevés le même jour étaient archivés, sur Runner fourni : la même
  cause, plutôt qu'un défaut du relais `pi` (présent depuis la v2.111.0, avant ces Runs) ;
- sur le Runner embarqué, PDO lisait le Transcript en place, là où le harnais l'écrit ; Claude Code
  supprime ses fichiers de plus de 30 jours (`cleanupPeriodDays`) : 8 des 10 Runs locaux du 6 au
  10/11 n'avaient plus de Transcript le 14/12, Run archivé ou non.

La rétro des Runs du 13/11 au 13/12 a aussi trouvé 22 secrets en clair dans des transcripts
(jetons collés, environnements affichés), et la dernière ligne d'une session (souvent le résultat de
`pdo complete`) manquante au miroir.

## Décisions

1. **Le miroir des transcripts vaut pour tous les Runners.** Sur un Runner fourni, il reste rempli
   par le relais et la Fin de nœud (ADR-0123, ADR-0124). Sur le Runner embarqué, les conversations
   du Run (ses fichiers, sous-agents compris, tels que le harnais les résout) y sont copiées à la
   fin de chaque Tentative, session arrêtée, à chaque lecture d'un Run qui ne vit plus, puis à
   l'archivage ; chaque copie rattrape ce qu'une précédente a manqué. Tant que le Run est vivant,
   une lecture prend la source vivante ; ensuite, le miroir : le Transcript d'un Run ne dépend plus
   de la rétention du harnais.
2. **La Fin de nœud est complétée par un dernier delta.** Après l'arrêt de la session, le Runner
   relit le fichier et envoie ce qui s'y est ajouté ; le daemon l'accepte une fois pour la
   Tentative, puis la clôt. Rien de ce que le harnais écrit en s'arrêtant n'est perdu.
3. **L'archivage copie le miroir dans le stockage durable** (`~/.pdo/runs/<run>/transcripts`, même
   disposition que le miroir), **avant** toute suppression. Les lectures d'un Run archivé prennent
   cette copie, sinon le miroir resté.
4. **Le Transcript gardé est masqué.** À l'écriture de la copie durable, les secrets reconnus sont
   remplacés par un marqueur : préfixes connus (Anthropic, GitHub, GitLab, PDO, Runner, AWS, clés
   privées, JWT, en-têtes d'autorisation) et valeurs des variables secrètes déclarées du Run. Le
   miroir vivant reste brut : le relais compare des offsets, un masquage en changerait la longueur.
   Le coût n'en dépend pas (il lit l'usage, pas le texte).
5. **Une copie en échec ne fait rien perdre.** Contrairement aux artefacts (best-effort, ADR-0020),
   une copie des transcripts qui échoue laisse le dossier du Run en place : le Run est archivé,
   marqué **Archivage incomplet** (ADR draft-l-archivage-repond-avant-le-demontage), et la lecture
   retombe sur le miroir resté. Le `forget` supprime la copie durable avec le reste.

## Options écartées

- **Copier seulement à l'archivage, sur l'embarqué aussi** : un Run non archivé depuis plus de 30
  jours perdait toujours son Transcript.
- **Relais continu sur l'embarqué** : plus de code, aucune garde de plus que la copie de fin de
  Tentative.
- **Poser `cleanupPeriodDays` dans chaque configuration** : contournement en place sur l'instance,
  dépendant de chaque machine et de chaque dossier ; hors du produit.
- **Masquer le miroir vivant** : casse le protocole par offset du relais.
- **Copie best-effort puis suppression** : refait la perte que cette décision corrige.

## Conséquences

- Le coût, Stats et le Transcript d'un Run survivent à son archivage et à la rétention du harnais.
- Le stockage durable croît du poids des transcripts ; aucune durée de conservation n'est décidée
  ici (`forget` reste le seul reclaim). `pdo disk` compte le miroir dans l'empreinte d'un Run.
- Le Transcript d'un Run archivé peut différer du brut sur les secrets masqués ; un faux positif
  masque un texte inoffensif, jamais l'inverse n'est garanti.
- Les Runs archivés avant cette décision n'ont pas de copie : un script jetable, hors du produit,
  remplit leur stockage durable depuis les fichiers encore présents sur les Runners.
