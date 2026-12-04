# Le Runner relaie les transcripts en direct, par deltas d'offset vers le miroir

> Statut : draft (CORE-439). Vocabulaire : CONTEXT.md § « Contrat runner », termes *Relais de
> transcript*, *Runner fourni*, *Espace de travail cloné* (le **miroir**), *Fin de nœud*,
> *Tentative*. Prolonge ADR-0114 (le contrat runner, sa version de protocole).

## Contexte

Sur un Runner fourni, le transcript d'une Tentative s'écrit sur le disque du Runner. Le daemon ne
le recevait qu'avec la Fin de nœud, dans le miroir des transcripts du Run, où le panneau
Transcript, `pdo node transcript`, la recherche dans les Transcripts et le coût le lisent. Un
nœud qui tournait encore, et surtout un nœud interactif qui attend la personne, restait donc
vide de transcript jusqu'à sa fin : un Runner fourni perdait ce que le Runner embarqué donnait.

## Décisions

**1. Le Runner pousse, le daemon ne sonde pas.** Le Runner suit le fichier de transcript de
chaque Tentative vivante (celui que le harnais résout, sous le dossier de conversation de son
répertoire de travail) et envoie ce qu'il gagne en **deltas par offset**, compressés (gzip), au
plus un par intervalle (`--transcript-ms`, 2 s par défaut) et par Tentative, 1 Mio au plus par
delta avant compression. Le daemon les ajoute au miroir des transcripts, là où il lit déjà : les
lecteurs (Transcript, recherche, coût, Plafond) n'ont rien à changer.

**2. L'offset fait la cohérence.** Un delta n'est ajouté que si son offset est la longueur du
miroir ; sinon il est refusé et la réponse (`TranscriptLength`) donne cette longueur, d'où le
Runner reprend. Un delta rejoué est donc sans effet (idempotent), une coupure du lien ne laisse
ni trou ni doublon. Chaque delta reçoit sa réponse ; un delta sans réponse après trois intervalles
est renvoyé depuis la dernière longueur confirmée. Un fichier plus court que ce que le Runner a
envoyé, ou remplacé sous le même nom (autre inode), est renvoyé depuis son début, en **reprise**
qui remplace la copie du miroir par un nouveau fichier : le lecteur incrémental du daemon le
réindexe au lieu d'y voir un ajout.

**3. La Fin de nœud fait foi.** Elle garde son lot complet de transcripts ; il remplace la copie
du miroir quand elle diffère. Le Runner cesse de suivre une Tentative avant de la livrer, et le
daemon ignore tout delta d'une Tentative dont la Fin de nœud est appliquée (une reprise de session
le rouvre).

**4. Une révision négociée, pas une nouvelle version.** Le relais est un ajout compatible du
protocole 2 : `Hello` et `Welcome` portent une **révision** (`PROTOCOL_REVISION`, 1 ici), absente
chez un pair plus ancien (lue 0) ; les deux côtés emploient la plus basse. Le Runner ne relaie
que si le daemon du lien courant parle la révision 1, et redemande à chaque ouverture du lien. Un
Runner plus ancien ne relaie rien : le comportement d'avant reste, transcript à la Fin de nœud.

**5. Le daemon ne fait pas confiance au Runner.** Le fichier nommé reste sous le dossier de
conversation du miroir (ni `..`, ni chemin absolu, ni lien symbolique traversé), un delta
décompressé au-delà de 1 Mio est refusé, et seul un Run placé sur ce Runner est écrit.

## Options écartées

- **Sonde du daemon à chaque lecture** : un aller-retour par lecture, alors que le coût et le
  Plafond se lisent souvent ; et rien à lire quand le lien est coupé.
- **Un événement fiable par delta** : l'outbox garderait tout le transcript jusqu'à
  l'acquittement ; la Fin de nœud, fiable, suffit à garantir le résultat final.
- **Incrémenter `PROTOCOL_VERSION`** : un daemon et un Runner de builds différents ne
  s'ouvriraient plus le lien ; le relais est facultatif, une révision suffit.

## Conséquences

- Le trafic du lien grandit avec les transcripts, borné par l'intervalle et la taille d'un delta.
- Seuls les harnais dont le transcript vit sous le dossier de conversation du répertoire de
  travail sont relayés (`claude`, et `pi` depuis CORE-440) ; un harnais rangé ailleurs garde la
  Fin de nœud seule.
- Le coût et le Plafond d'un Run sur un Runner fourni se lisent sur ce miroir pendant le nœud :
  draft « le coût d'un Run distant se lit sur le miroir » (CORE-440).
