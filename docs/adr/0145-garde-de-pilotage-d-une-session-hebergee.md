# Une Extension réserve la conduite du terminal d'une Session hébergée par une Garde de pilotage

> Statut : accepted. Vocabulaire : CONTEXT.md § « Session hébergée », terme *Garde de pilotage*. Amende ADR-0092 : le terminal d'une Session hébergée ne s'ouvre plus en lecture seule à qui sa garde refuse.

Une Session hébergée agit avec les Droits de l'Acteur qui la démarre (sa Contribution au lancement, son jeton), quel que soit ensuite le Pilote de son terminal. Le core ne garde ce terminal que par `session` × `attach` et `session` × `take_control`, avec un repli en lecture seule sur `session` × `read`. Ces Opérations portent sur la session, pas sur ce que l'Extension y fait tourner : une personne qui ne pourrait pas ouvrir la session elle-même conduit celle qu'un autre a ouverte, avec ses Droits.

Nous décidons :

- **L'Extension nomme une Garde de pilotage à l'ouverture** (`OpenSession::guarded_by`, `pilot_guard` sur le fil) : une Opération à elle, enregistrée avec la session, qui survit au redémarrage du daemon. Le core la demande **telle qu'elle est écrite** (ressource, verbe, cible, Projets) ; il ne la réécrit jamais.
- **Elle est demandée avant l'Opération du core**, à chaque geste qui conduit le terminal : l'ouvrir (`/pty`), le détacher dans une fenêtre (`POST /sessions/<id>/attach`), en prendre la main, y déposer un texte, changer sa configuration, la relancer. Une configuration suivie d'une relance conduit l'agent, et une relance le démarre sous les Droits de qui relance.
- **Elle est demandée aussi pour la terminer** (par l'Hôte et par `POST /sessions/<id>/terminate`) : arrêter la session interrompt ce que son Acteur de démarrage y fait tourner, une décision qui revient à qui peut la conduire. Refusée, la session continue.
- **Refusée, elle ne laisse rien du terminal** : pas de repli en lecture seule, même à qui `session` × `read` est permis. Ce que le terminal affiche vient de la session qui agit avec les Droits d'un autre.
- **Elle ne cache pas la session** : oublier (une session déjà terminée) et zoomer ne la demandent pas, et les lectures (l'enregistrement, son journal, ses Artefacts live, `hosted_session_changed`) restent gardées par `session` × `read` seul.
- **Sans garde, rien ne change** : les sessions ouvertes avant, et celles d'une Extension qui n'en nomme pas.

## Alternatives écartées

- **Une Opération du core dédiée** (`session` × `pilot`) : elle porterait sur la session, pas sur la Ressource de l'Extension qui décide qui peut ouvrir ce terminal ; l'Extension devrait refaire, dans sa décision d'autorisation, le lien entre la session et sa Ressource.
- **Garder le repli en lecture seule** : la sortie du terminal montre ce qu'un agent fait avec les Droits d'un autre ; la lire est déjà un accès que l'Extension veut réserver.
- **Laisser terminer sans la garde** : terminer ne montre rien du terminal, mais laisse quiconque a `session` × `terminate` arrêter le travail de qui a ouvert la session, que l'Extension lui réserve.
- **Cacher aussi la session à qui la garde refuse** : une décision distincte, que rien ne demande encore ; `session` × `read` y suffit déjà.
