# Une release sort pour Linux d'abord, l'archive Mac la rejoint

> Statut : draft. Suit ADR-0095 (les publications se suivent dans l'ordre des tags).

## Contexte

GitHub abandonne un job qui a attendu 15 minutes une machine Mac. Le 23 décembre 2026, 11 demandes
sur 24 ont été servies, et aucune image de Mac n'a fait mieux que les autres. La release entière
attendait ce job, et la suivante attendait la release : Linux, prêt en une dizaine de minutes, ne
recevait rien.

## Décision

1. **`release.yml` ne construit et ne publie que Linux.** Les publications restent dans l'ordre des
   tags (ADR-0095), et aucune n'attend de Mac.
2. **`release-mac.yml` part du même tag**, construit l'archive Mac et l'ajoute à la release. Sans
   machine, il finit en rouge et le dit ; la release reste valide, et relancer ses jobs en échec
   suffit.
3. **Rien de publié ne nomme une archive absente.** Entre les deux, l'installeur prévient un Mac et
   ne change rien. Il n'est jamais remplacé, car GitHub efface un fichier avant d'en recevoir le
   nouveau : l'archive Mac arrive avec son propre installeur, que le premier lance sur un Mac. Dans la formule Homebrew, chaque plateforme garde la dernière version dont
   l'archive existe : la formule porte alors une version par système.
4. **Une archive Mac en retard ne fait rien reculer.** Elle va dans sa propre release. Celle-ci ne
   redevient pas « Latest », et la formule ne fait qu'avancer, plateforme par plateforme.

Conséquence acceptée : entre les deux, l'app d'un Mac annonce une version qu'il ne peut pas encore
installer, car le Check de version ne lit que le numéro de la dernière release.

## Options écartées

- **`continue-on-error` sur le job Mac** : il ne couvre pas un job qu'aucune machine n'a pris. Son
  résultat est `abandoned`, et les jobs qui en dépendent sont sautés.
- **Le job Mac dans `release.yml`, sans que la publication l'attende** : le run resterait en cours
  tant que le Mac attend, et retiendrait la release suivante.
- **Une autre image de Mac** : `macos-26` et `macos-latest` ne sont pas servies plus souvent.
- **Laisser dist nommer l'archive Mac d'avance** : la formule et l'installeur enverraient un Mac
  vers un fichier absent.
