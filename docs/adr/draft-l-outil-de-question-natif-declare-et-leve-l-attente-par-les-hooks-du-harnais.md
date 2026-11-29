# L'outil de question natif du harnais déclare et lève l'attente par les hooks du harnais

> Statut : accepted (grilling CORE-329). Vocabulaire : CONTEXT.md § « Nœuds interactifs — attente
> déclarée », terme *Question native*. Amende ADR-0069 (levée de l'attente déclarée ; hooks de
> harnais écartés comme substrat primaire).

## Contexte

Un harnais peut avoir un **outil de question natif** : un dialogue qui rend une question en
pick-list, auquel l'utilisateur répond aux flèches et à Entrée, sans taper de texte. Sous PDO,
la réponse passe par le terminal de l'UI, mais la règle de levée d'ADR-0069 exige au moins un
caractère tapé avant Entrée. Les flèches sont des séquences d'échappement ignorées, et une
Entrée seule ne lève rien. Un agent qui déclarait son attente puis ouvrait le dialogue laissait
donc son nœud `awaiting_user` après la réponse, pendant qu'il retravaillait.

Mesuré sur Claude Code 2.1.330 (`AskUserQuestion`) : `PreToolUse` reçoit la question entière
(`tool_input.questions[].question`) avant l'ouverture du dialogue ; `PostToolUse` reçoit la
réponse après un choix aux flèches ; Échap interrompt le tour, sans `PostToolUse` ni `Stop`.

## Décisions

**1. Les hooks du harnais encadrent l'outil de question natif.** Un harnais déclare dans le
catalogue son outil de question et les hooks qui l'encadrent ; seul `claude` est renseigné.
Sur tout nœud lancé sous un tel harnais, interactif ou non, PDO arme deux hooks :
- avant l'outil, il déclare l'attente (cause `declared`). La bannière porte la 1re question,
  tronquée à 100 caractères, suivie de « (+N) » quand le dialogue en compte plusieurs ;
- après l'outil, il lève l'attente du nœud (`NodeResumed`, source `harness_answer`).

Les hooks sont armés indépendamment de l'auto-complétion de fin de tour (ADR-0043).

**2. La levée par le hook n'est pas une commande de l'agent.** `pdo wait-user --lift` n'est pas
documentée aux agents. Elle ne lève que l'attente `declared` du nœud de son jeton ; une attente
`completion_not_released` ou `children_pending` ne bouge pas.

**3. Avec l'outil natif branché, l'agent ne déclare pas lui-même.** Sous un harnais dont PDO
encadre l'outil natif, l'agent ouvre le dialogue sans lancer `pdo wait-user` avant : le hook
déclare l'attente à l'ouverture. Une déclaration de l'agent en plus ferait passer le nœud
« Awaiting you » quelques secondes avant le dialogue, et le message du hook écraserait le sien
(retour du FP de CORE-349, CORE-350). Le préambule ne donne cette consigne qu'au nœud dont le
harnais déclare la capacité au catalogue, lue au lancement ; ailleurs, l'agent déclare son
attente, puis pose sa question par l'outil natif de son harnais s'il en a un (le nœud passe en
attente, la levée attend la prochaine frappe humaine), sinon en texte. Une question posée en
texte se déclare toujours. Le skill `pdo-interactive`, statique, décrit les deux cas et renvoie
au préambule. Les énoncés restent génériques sur les harnais.

**4. Échap garde l'attente.** Un dialogue annulé laisse le nœud `awaiting_user` : l'agent est à
l'arrêt et attend une saisie, que la frappe humaine lève comme avant.

## Options écartées

- **Élargir la règle de levée** (Entrée après des flèches lève) : vaut pour tous les harnais,
  mais une Entrée après une navigation dans l'historique d'une REPL lèverait l'attente sans
  réponse.
- **Skills seuls** (`wait-user` puis dialogue) : le nœud reste `awaiting_user` à tort après chaque
  réponse.
- **Le hook comme substrat unique** : un harnais sans hooks n'aurait plus aucun signal ; la
  commande `pdo wait-user` reste la déclaration commune (ADR-0069 §1).

## Conséquences

- ADR-0069 §1 reste vrai pour la frappe ; s'y ajoute une source de levée, la réponse au dialogue
  natif, observée par le harnais.
- Brancher un autre harnais revient à déclarer son outil et ses hooks dans le catalogue, puis à
  tester son dialogue.
- Limites assumées : une réponse « Type something » tapée puis validée sur la 1re question d'un
  dialogue qui en compte plusieurs lève l'attente par la frappe (ADR-0069) alors que le dialogue
  reste ouvert sur les suivantes ; un outil qui échoue, ou qu'un autre hook bloque, n'émet pas
  `PostToolUse` et laisse l'attente déclarée jusqu'à la prochaine frappe. Le manager d'un Run, qui
  n'est pas un nœud, reçoit les mêmes hooks : sa déclaration est refusée et le `; exit 0` la tait.
