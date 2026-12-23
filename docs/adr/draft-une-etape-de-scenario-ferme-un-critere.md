# Une étape ajoutée à un scénario existant ferme un critère d'acceptation

> Statut : draft. Amende ADR-0080 : ses six étages restent, ce texte dit ce qu'est un test à chaque
> étage et ce qui suffit à fermer une AC. Numéro attribué à la fusion vers `main` (ADR-0095).

## Contexte

ADR-0080 dit qu'une AC ne se ferme pas sans un test contre le vrai système. Chaque ticket ajoutait
donc ses tests à côté des autres. La suite est passée de 11 271 à 14 866 tests en 31 jours, et
beaucoup rejouent le même chemin pour en regarder une seule étape : douze tests lançaient chacun un
daemon et un Run pour suivre la vie d'une seule copie de pipeline.

Deux essais ont comparé l'ancienne suite et une suite réécrite sur les mêmes défauts, introduits au
hasard dans le code. Sur `frontend/src/workspace`, 80 tests en détectent 521 sur 607, les 325
d'origine 367. Garder les meilleurs des 325 ne donne pas ce résultat : en retirer la moitié perd 13 %
des détections.

Ce score ne suffit pas à juger une réécriture. Remis dans le code, 25 bugs réels corrigés dans cette
zone en trois mois ont été vus à 20 par les tests d'origine et à 14 par les scénarios, pourtant bien
meilleurs sur les défauts introduits au hasard. Les scénarios les voient tous depuis qu'on y a ajouté
les étapes manquantes, sans test de plus.

## Décision

1. **Un scénario suit un chemin réel** et compare tout ce qui en sort : l'état, l'affichage, les
   appels envoyés, les annonces. Il voit donc aussi ce qui est en trop.
2. **Une AC se ferme par une étape ou une ligne.** Une étape ajoutée au scénario qui passe déjà par ce
   comportement, ou une ligne dans la table de la règle, vaut un test, à condition d'échouer sans le
   changement. Le vrai système reste exigé quand l'AC porte sur lui : l'étape va dans un scénario de
   l'étage 4.
3. **Un nouveau scénario** se justifie par un autre point de départ ou un autre chemin. Une route a son
   passage sur le vrai daemon, une adversité (mort de session, kill, fuite de slot) garde le sien.
4. **Une règle pure est une table** : une ligne par cas. Un document (pipeline, réglages) se vérifie
   entier, avec toutes ses options puis sans aucune.
5. **Un comportement se vérifie à un seul étage**, le plus bas qui le voit.
6. **Réécrire une zone demande deux preuves** : au moins autant de défauts introduits détectés
   qu'avant, et chaque bug corrigé dans la zone depuis trois mois, remis dans le code, fait échouer
   la nouvelle suite.
7. **Le nombre de tests par zone a une limite** (`crates/tidy/test_limits.txt`), qui ne peut que
   baisser. Une ligne de table n'est pas comptée.

## Alternatives écartées

- **Retirer les tests en double sans réécrire.** Mesuré : un facteur 1,4 au mieux dans les zones les
  plus répétitives, et les détections baissent au-delà.
- **Une limite sur la durée.** Elle dépend de la machine et ne dit pas quoi faire.
- **Un seul grand scénario par écran.** Ce qui suit le premier échec n'est pas exécuté. On coupe un
  scénario quand son échec ne dit plus quel comportement est cassé.
