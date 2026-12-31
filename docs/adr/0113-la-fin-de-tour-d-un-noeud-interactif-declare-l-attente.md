# La fin de tour d'un nœud interactif déclare l'attente, sauf travail en arrière-plan

**Status** : accepted — amende ADR-0069 (« l'attente est déclarée par l'agent, jamais inférée ») et
ADR-0043 (garde de plus sur la complétion sur fin de tour).

Sur un nœud `interactive: true` dont le harnais **first-party** signale la fin de tour (`claude`,
`pi`, `copilot` : tout harnais doté d'un substrat de fin de tour), cette fin de tour **déclare
l'attente** (cause `turn_ended`), sans jamais remplacer une attente déjà déclarée (`pdo wait-user`,
question native d'ADR-0110), **à condition qu'aucun travail en arrière-plan ne soit ouvert**. Le
**mode Conversation** ouvre le nœud à des Acteurs qui ne lisent pas un terminal : un agent qui pose
sa question en prose et oublie `pdo wait-user` laisserait le Run « Running » sans que personne sache
que c'est son tour. Ce n'est pas l'inférence qu'ADR-0069 écartait (un silence, une heuristique
d'inactivité) : c'est un signal explicite du harnais.

Une fin de tour ne veut pourtant pas dire que l'agent attend l'humain : un agent qui a lancé un
**travail en arrière-plan** (commande en arrière-plan, moniteur, sous-agent en arrière-plan) rend son
tour en attendant que la fin de ce travail le réveille. Mesuré en réel sur deux Runs : le nœud
affichait « Awaiting you » pendant 8 minutes de travail de l'agent, et rien ne levait l'attente.

## Décisions

1. **Garde.** Le daemon, pas le hook, décide qu'un travail en arrière-plan est ouvert, avec une
   capacité écrite harnais par harnais qui lit le transcript ou le journal du harnais (ADR-0045 :
   instrumentation inégale, jamais silencieuse). `pi` n'en a jamais : son événement de fin de tour
   garantit que rien ne continue tout seul. Un travail sans fin prévisible (un serveur de dev lancé
   en arrière-plan) empêche toute attente inférée : limite acceptée, `pdo wait-user` reste le chemin
   de l'agent qui attend l'humain.
2. **Même garde sur la complétion sur fin de tour** (ADR-0043, hook et balayage) : un nœud dont les
   outputs sont valides n'est jamais complété tant qu'un travail en arrière-plan est ouvert. La
   complétion tuerait ce travail.
3. **Levée à la reprise.** Quand l'agent reprend seul (réveillé par la fin d'un travail en
   arrière-plan), l'attente `turn_ended`, et elle seule, se lève : le balayage du daemon constate que
   le tour n'est plus fini. Une attente déclarée par l'agent (`pdo wait-user`, question native) garde
   sa question et ses options jusqu'à la réponse d'un humain : l'agent a dit qu'il attend.
4. **Sens de l'erreur.** Les transcripts et journaux des harnais ne sont pas des contrats documentés.
   Un lancement non reconnu ne compte pas (on retombe sur une fausse attente, levée à la reprise) ;
   une fin non reconnue laisse le travail ouvert (seul `pdo wait-user` déclare alors l'attente). Ainsi
   une dérive de format ne fait jamais compléter un nœud au travail. Un lancement reconnu compte où
   qu'il soit dans le transcript.
5. **Sur un Runner fourni** (CORE-532), le daemon lit le travail en arrière-plan dans le Miroir des
   transcripts, que le Relais de transcript remplit par intervalles. Le Runner envoie donc tout ce
   que le transcript a gagné **avant** de relayer l'appel de fin de tour d'un agent (son attente,
   son auto-complétion), et le daemon applique un delta avant les appels qui le suivent. Une
   attente `turn_ended` déclarée malgré tout sur un transcript en retard (Runner plus ancien) se
   lève au balayage dès que le Miroir montre, écrit après elle, un travail en arrière-plan ouvert.
   La **Mise de côté** d'un Run (ADR-0133) refuse un nœud en attente dont le travail en
   arrière-plan est ouvert, comme un nœud au travail (`node_working`) : arrêter sa session tuerait
   ce travail ; le Drain à son échéance le coupe et le dit.
6. **Reprise de la session.** Une reprise ferme le travail en arrière-plan lancé avant elle : l'arrêt
   de la session l'a tué, et sa fin peut ne jamais être écrite. Une session restée vivante pendant la
   perte de son Runner n'est pas une reprise.
7. **Dialogue du harnais.** L'attente `harness_dialog`, que le daemon déclare en lisant l'écran, est
   la seule qu'une fin de tour remplace : un harnais bloqué sur un dialogue ne finit pas de tour, la
   personne a donc répondu avant que le daemon relise l'écran. Gardée, cette attente se lèverait à la
   lecture suivante et la fin de tour serait perdue. Pour la même raison, le daemon n'écrit
   ni la déclaration ni la levée de cette attente si le journal du Run a bougé depuis sa lecture : il
   relit au passage suivant.

## Considered Options

- **Garder ADR-0069 tel quel** (seul l'agent déclare) : rejeté, un oubli de l'agent rend le nœud
  muet, ce que la vue Conversation ne peut pas compenser.
- **Déclarer à chaque fin de tour, nœud non interactif compris** : rejeté, un nœud autonome finit
  ses tours sans attendre personne ; il fausserait les Alertes d'attente (ADR-0100).
- **Déclarer à chaque fin de tour, sans garde** (la première version) : rejeté sur la mesure
  ci-dessus. Toute décision prise sur `awaiting_user` (Alertes d'attente, ou ce qu'une extension
  décide d'un Run qui n'attend que des humains) traitait un agent en plein travail comme inactif.
- **Plafonner la durée d'un travail en arrière-plan** : rejeté, il rend la fausse attente pendant
  les longs builds, le cas même qu'on corrige.
- **Lever toute attente à la reprise de l'agent** : rejeté, une question déclarée perdrait sa
  bannière et ses boutons alors qu'elle reste sans réponse.
- **Détecter la reprise par des hooks** (un appel par outil) : écarté au profit du balayage, qui vaut
  pour tous les harnais avec la sonde de fin de tour existante ; 30 s de retard sur la bannière ne
  changent rien aux décisions prises sur l'attente.

## Consequences

- Un harnais déclaré (sans fin de tour) garde le seul chemin `pdo wait-user`.
- Un harnais sans hook de fin de tour reçoit l'attente du balayage, après sa fenêtre de calme.
- La fin de tour qui suit une complétion refusée (garde non libérée) déclare elle aussi l'attente :
  c'est voulu, l'agent attend le mot de l'utilisateur.
- Un nœud en attente dont le travail en arrière-plan n'a pas de fin prévisible (serveur de dev)
  empêche la Mise de côté de son Run, même quand l'agent a déclaré son attente (`pdo wait-user`) :
  le Run garde sa place sur le Runner jusqu'à la fin du travail ou la coupe d'un Drain. C'est voulu,
  arrêter la session tuerait ce travail (§5).
- Avec un Runner plus ancien (sans envoi du transcript avant la fin de tour), une Mise de côté
  demandée dans l'intervalle du Relais peut ne pas voir encore un travail lancé juste avant.
