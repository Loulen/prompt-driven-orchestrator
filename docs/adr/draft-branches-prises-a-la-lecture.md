# Les branches prises se recalculent à la lecture

> Statut : accepted (grilling CORE-749, sur CORE-718). S'appuie sur ADR-0022 et ADR-0058 (dérivé à la lecture, jamais matérialisé).

**Le daemon dit, pour chaque arête et chaque tour, si elle a été prise et la valeur lue. Il le recalcule à la lecture avec la fonction de routage du scheduler, à partir des artefacts et du journal, et n'enregistre aucun événement de plus.** L'interface le déduisait de l'état du nœud cible : une arête non prise s'affichait « fired » dès que sa cible avait tourné par un autre chemin.

- **Une seule règle de routage** : l'affichage et le scheduler ne peuvent pas diverger, puisqu'ils appellent la même fonction.
- **Les Runs passés sont couverts**, archivés compris : leurs artefacts et leur pipeline sont gardés.
- **Par arête, pas par nœud** : deux arêtes entre les mêmes nœuds ont chacune leur réponse.
- **Le prix** : un artefact modifié après coup, ou un pipeline édité en cours de Run, change la réponse affichée. Une arête qu'on ne peut plus juger le dit, au lieu de deviner.

## Considered Options

- **Enregistrer un événement par arête évaluée** : rejeté. Le journal grossit d'une ligne par arête et par tour, les Runs passés restent faux, et une seconde vérité peut contredire la première.
- **Corriger la déduction dans l'interface** : rejeté, les dates et les statuts ne suffisent pas à dire par où une cible a été atteinte.
