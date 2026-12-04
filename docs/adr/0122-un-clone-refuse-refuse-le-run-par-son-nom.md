# Un clone refusé refuse le Run, par son nom

> Statut : draft (seams du refus git et des harnais d'une Affectation, API 0.47). Vocabulaire : CONTEXT.md § « Runners », termes *Refus git*, *Refus d'Affectation*, *Affectation*. Prolonge ADR-0121 (le refus d'une Affectation).

Sur un Runner fourni, la création d'un Run clone son dépôt et ses dépôts secondaires avec les identifiants de la personne qui le lance (ou ceux du daemon) et pousse sa branche. Quand l'hôte les refusait, la création échouait en `500` (« secondary snapshot creation failed… could not read Username ») ou en `502` : la personne ne savait ni quels identifiants étaient en cause, ni quoi faire. Et une extension qui sait où ranger un jeton n'avait aucun moyen de le dire quand c'étaient les identifiants du daemon qui étaient refusés.

Nous décidons :

- Un clone (ou la poussée de la branche) dont l'hôte refuse les identifiants **refuse le Run** comme un Refus d'Affectation : `409` `run_refused`, `refusal.code` `git_credentials_refused`, `pdo run create` en code `5`, déclenchement de Trigger `refused`, rien de créé, le fournisseur prié d'oublier l'Affectation. La raison nomme **l'hôte**, **les identifiants refusés** (ceux fournis pour la personne, avec leur libellé, ou ceux du daemon) et **le geste** (le clone de quel dépôt) ; le remède suit.
- Un **seul constructeur** de ce refus (`GitCredentials::refused_run`) : la création asynchrone d'un Run, quand elle fera échouer un Run dont le clone est refusé en préparation, reprend ces mêmes mots.
- Une extension peut joindre à sa réponse de `git_env`, **même sans variable**, une **suite de phrase** (`GitEnv::hint`) : le core la place après les mots de git dans tout message de refus d'une opération git, et en fait le remède d'un Run refusé. La première extension enregistrée qui en donne une non vide l'emporte, comme pour le libellé. Sans suite, le message est celui d'avant, et le remède d'un Run refusé est celui du core.
- La demande d'Affectation porte **tous les harnais que les nœuds du Run peuvent lancer** (`AssignmentRequest::harnesses`) : le harnais du Run d'abord, puis ceux que ses nœuds agents résolvent (leur Agent, leur harnais épinglé) sur les mêmes couches, une fois chacun. Un fournisseur peut ainsi écarter un Runner qui n'en porte pas un, ou refuser le Run.

## Options écartées

- **Un `502` nommé, comme le refus d'un Runner** : le Runner n'y est pour rien, c'est l'hôte du dépôt qui refuse ; et un `502` ne fait ni sortir `pdo run create` en code `5`, ni inscrire le Trigger `refused`.
- **Reconnaître le refus côté Runner** et le renvoyer typé dans le contrat runner : le Runner ne sait pas à qui sont les identifiants qu'il reçoit ; le daemon, si. Le daemon lit donc les mots de git que la réponse du Runner porte (git y parle anglais, `LC_ALL=C`).
- **Un remède générique du core seul** : le core ne sait pas où une extension range ses jetons ; la suite de phrase le lui laisse dire.
- **Les seuls harnais épinglés par `pin_harness`** : un nœud qui nomme son propre Agent (un profil, un choix personnalisé) lance aussi un autre harnais ; la résolution par nœud, la même qu'au lancement, les couvre tous.

## Conséquences

- Un fournisseur qui ignore `harnesses` se comporte comme avant ; une extension qui ne donne pas de suite garde les messages d'avant.
- Le dépôt secondaire ajouté à un Run vivant dont l'hôte refuse les identifiants est refusé avec la même phrase (raison et remède), sans les mots de git.
- Les clones d'un Run qui sort de la file d'attente ou qui change de Runner après une perte gardent leur message d'avant ; la création asynchrone reprendra ce vocabulaire.
- Le daemon reconnaît le refus d'un hôte aux mots de git (identifiants illisibles ou refusés, clé publique refusée, `401`, `403`), jamais à un « Permission denied » seul, qui vient aussi bien du disque.
- Le Pipeline Manager, lancé à la demande, résout son propre harnais ; il n'est pas compté dans la demande.
