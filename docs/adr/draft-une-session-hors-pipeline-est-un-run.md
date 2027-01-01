# Une session ouverte hors d'un Pipeline est un Run, le Run de session

> Statut : draft (grilling du 2026-12-30, CORE-702). Remplace ADR-0092 (§1 à 3) et ADR-0107 (§1, 5)
> sur la nature de la session. Amende ADR-0114 (§3, 14) et ADR-0119 (Projet obligatoire, Runner
> embarqué seul). Vocabulaire : CONTEXT.md, *Run de session*, *Session hébergée*, *Agent de support*.

La Session hébergée (ADR-0092) et l'Agent de support (ADR-0107) sont tenus par le daemon hors de
tout Run. Le contrat runner (ADR-0114) ne les connaît pas : ils tournent toujours sur la machine du
daemon, sans Sandbox, sans Affectation, sans Mise de côté, et le Plancher imposé (ADR-0151) ne les
couvre pas. Une instance qui a des Runners garde donc des agents sur la machine qui décide, et les
deux objets portent chacun leur copie du lancement, de l'attente, de la relance et du journal.

Nous décidons qu'**une session ouverte hors d'un Pipeline est un Run** : un seul agent interactif,
que personne n'a dessiné, et qui ne se complète pas. Tout ce qui place, isole, met de côté, reprend et
compte un Run vaut pour elle, par le même chemin de code.

1. **L'API d'une Extension ne change pas de sens.** Une Extension ouvre, relance, termine et lit
   toujours sa session par sa clé ; ce qui l'exécute est un Run de session. Le genre « shell » est
   refusé avec sa raison : un Run fait agir un agent.
2. **Où elle travaille.** Sans Plancher imposé, dans le dossier choisi, par défaut le dépôt principal
   du Projet : le core n'y écrit rien, comme avant. Une branche à part devient un choix possible.
   Sous un Plancher imposé, ou sur un Runner fourni, un dossier de la machine du daemon ne se donne
   pas : la session travaille dans la **copie d'un dépôt** (dépôt et branche de départ), ou sans dépôt
   dans un dossier vide à elle.
3. **Un Run sans dépôt s'affecte comme les autres**, et peut attendre ou être refusé. Le Projet reste
   obligatoire pour qui lance un Run ; un Run de session peut n'en avoir aucun, comme la session
   d'avant.
4. **Elle est mise de côté comme un Run** : une session dont le tour est fini attend la personne,
   sans qu'elle ait à le déclarer. Elle reprend sa conversation à la réponse ou sur « Resume ». Sans
   dépôt, son dossier n'a pas de Point de reprise : il est vide si elle reprend sur un autre Runner,
   et l'agent l'apprend, au lancement puis à la reprise.
5. **L'Agent de support est un Run de session**, sans Projet, un par Acteur, avec les Droits de cet
   Acteur. Il ne tient aucune place : on l'ouvre quand l'instance est pleine, c'est là qu'on en a
   besoin.
6. **On ne la voit pas sans la chercher** : la liste des Runs la cache, un filtre « Sessions » la
   montre, et les Stats donnent son coût à part.
7. **Aucun agent hors d'un Run, y compris ceux d'avant.** Les convertir en place demanderait au
   contrat runner d'adopter un processus qu'il n'a pas lancé. Au premier démarrage qui suit la mise à
   jour, le daemon arrête donc ceux que la version d'avant tenait encore, reconnus par leur nom et
   leur enregistrement ; celui-ci devient une session terminée, que sa relance ouvre en Run sous la
   même clé. Un contrôle de structure (`crates/tidy/tests/session_launches.rs`) refuse tout lancement
   d'agent hors du contrat runner ; seul le shell d'un Run ouvre une session tmux sans agent.

## Limites connues

- Sur le Runner embarqué, une session n'est pas mise de côté (ADR-0133) : elle tient sa place, et
  l'Agent de support s'y ferme encore après son délai d'inactivité.
- Un harnais qui ne reprend pas une conversation par son identifiant garde sa place.
- Les sessions ouvertes par une version d'avant s'arrêtent à la mise à jour, un agent au travail
  compris ; relancées, elles commencent une nouvelle conversation. Un shell d'avant ne se relance pas.

## Options écartées

- **Apprendre un second objet au contrat runner**, la session sans Run : chaque commande, événement,
  Affectation, Mise de côté et reprise aurait deux formes, dans le core, chez chaque fournisseur, et
  pour tout Runner futur (un Runner éphémère par Run compris).
- **Refuser ces sessions sous un Plancher imposé** : retire la fonction aux instances qui ont le plus
  besoin d'isoler leurs agents.
- **Toujours travailler dans une copie**, sans Plancher compris : la personne seule sur son poste
  perdrait l'agent qui travaille dans son dossier, avec ses fichiers non commités.
- **Garder le shell** : un accès direct à la machine n'est pas le travail d'un agent, et qui
  l'administre y accède sans PDO.

## Conséquences

- ADR-0092 écartait le Run parce qu'il exigeait un dépôt et remplissait la liste. Le Run sans dépôt
  existe depuis ADR-0119 ; la liste, le coût et les Stats apprennent ici le Run de session, une fois.
- Tout ce qui énumère les Runs doit dire s'il compte les Runs de session.
