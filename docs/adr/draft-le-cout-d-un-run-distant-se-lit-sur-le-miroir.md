# Le coût d'un Run sur un Runner fourni se lit sur le miroir, pendant ses nœuds et après

> Statut : draft (CORE-440). Vocabulaire : CONTEXT.md, termes *Relais de transcript*, *Miroir
> des transcripts*, *Plafond de coût*, *Coût dérivé / coût rapporté*. Prolonge le draft « le
> Runner relaie les transcripts en direct » et ADR-0102 (le Plafond de coût se vérifie à la
> re-entry), sans le changer.

## Contexte

Le Relais de transcript remplit, pendant un nœud, le miroir des transcripts d'un Run sur un Runner
fourni. Trois trous restaient entre ce miroir et ses lecteurs de coût :

- le chemin du miroir ne se lisait qu'à travers le Runner qui connaît le Run ; un Run terminé
  (que le Runner oublie) ou relu après un redémarrage du daemon retombait sur les transcripts de
  l'hôte, vides : son coût disparaissait. Stats, qui ne passe pas par le Runner, lisait toujours
  l'hôte ;
- `pi` n'était ni relayé ni livré avec la Fin de nœud : son dossier de sessions ne suit pas
  l'encodage de `claude` ;
- après une coupure du lien, un delta resté sans réponse attendait sa patience (jusqu'à 60
  intervalles) avant d'être renvoyé.

## Décisions

**1. Le miroir est lu là où il est, quel que soit le Runner.** Le miroir d'un Run est
`<dépôt>/.pdo/runs/<run>/transcripts` (le dossier des projets de `claude`, la racine des stores des
autres harnais). Quand il existe, le détail du Run (coût, Plafond, Bilan envoyé à la télémétrie),
le panneau Transcript et Stats le lisent avant de demander au Runner. Un seul chemin, une seule
fonction (`TranscriptLocations::mirrored`) ; rien n'est persisté de plus.

**2. Le pli du coût ne change pas.** Il lit un transcript partiel comme un complet : une ligne
coupée à la fin d'un delta est ignorée jusqu'à ce que le delta suivant la complète, et la
déduplication `(message.id, requestId)` vaut pour le Run entier, donc un message rejoué compte une
fois. La Fin de nœud remplace la copie relayée par le fichier du Runner : le coût final est celui
du transcript complet.

**3. Chaque harnais a son dossier de conversation.** `claude` : le répertoire de travail encodé ;
`pi` : son dossier de sessions (`--<chemin>--`). Le Runner relaie et livre le fichier que le harnais
résout dans ce dossier, le daemon l'écrit dans le même dossier du miroir. La demande de livraison
porte le harnais du nœud (champ additif ; absent : `claude`). Un harnais dont le store ne suit pas
le répertoire de travail (`copilot`) n'est ni relayé ni livré : son coût reste « — » avec sa
raison, jamais `$0`. Un message `pi` sans coût lisible rend « — » comme sur l'embarqué.

**4. À la reprise du lien, le daemon dit où en est le miroir.** À chaque ouverture du lien en
révision 1, le daemon envoie, pour chaque Tentative vivante dont il a reçu un delta, la longueur de
son fichier dans le miroir, sous la forme d'un refus (`TranscriptLength`, `accepted: false`) : le
Runner reprend de là. Le Runner, de son côté, renvoie dès le premier intervalle ce qui était resté
sans réponse sur l'ancien lien, sans attendre sa patience. Un daemon redémarré, qui n'a plus cette
mémoire, reçoit le renvoi et répond par la longueur du miroir.

**5. Le Plafond de coût reste vérifié à la re-entry (ADR-0102).** Comme sur le Runner embarqué :
aucun nœud n'est tué en cours. La re-entry lit le miroir ; le nœud qui la déclenche a déjà livré son
transcript complet (la Fin de nœud précède la décision), un autre nœud encore vivant de la boucle
compte ce qui a été relayé. **Retard documenté** : ce qu'un nœud vivant a écrit depuis son dernier
delta (au plus un intervalle de relais, 2 s par défaut) n'est pas encore compté ; après une coupure,
au plus un intervalle de plus après la reprise du lien.

## Options écartées

- **Interroger le Runner à chaque lecture de coût** : écartée par le draft du relais, et rien à
  lire une fois le Runner parti.
- **Persister le coût par nœud** : contraire à ADR-0022/0102 (dérivé à la lecture).
- **Vérifier le Plafond en direct et arrêter le nœud** : écartée par ADR-0102 (non déterministe,
  détruit du travail) ; un Run sur un Runner fourni se comporte comme sur l'embarqué.

## Conséquences

- Le coût, Stats et le Transcript d'un Run sur un Runner fourni survivent à la fin du Run et au
  redémarrage du daemon.
- Le miroir d'un Run est un dossier de son dossier de Run : l'archivage qui supprime ce dossier
  supprime aussi son coût, comme les transcripts de l'hôte le feraient s'ils étaient supprimés.
- La Fin de nœud livre le transcript tel qu'il est au moment de la livraison, avant que la
  session soit tuée. Ce que le harnais écrit en s'arrêtant (un enregistrement d'état, sans usage)
  n'atteint pas le miroir. Aucun message assistant ne s'écrit dans cette fenêtre : l'agent attend
  la réponse de `pdo complete`, et la session est tuée juste après. Le coût final n'en dépend pas.
- L'interface relit le détail d'un Run vivant sur son filet de sécurité (30 s, ADR-0084), comme
  sur l'embarqué : aucun événement n'annonce qu'un coût a monté. `pdo run status` et l'API lisent
  le miroir à chaque appel.
