# La Réponse est tapée dans la saisie de l'agent, selon le Profil de saisie de son harnais

> Statut : proposé (CORE-460, troisième lot). Vocabulaire : CONTEXT.md, termes *Réponse*, *Brouillon*, *Profil de saisie*. Modifie la livraison de la Réponse (CORE-354), jusqu'ici collée.

La **Réponse** était livrée en un *bracketed paste* puis Entrée. Sur Claude Code, un collage arrive à l'agent entouré de balises `<pasted_content>` : l'agent le lit comme un contenu collé, d'origine incertaine, et non comme la parole de la personne ; une validation humaine a même vu une balise fermante d'un envoi précédent finir à la fin du message suivant. Nous décidons que le daemon **tape** la Réponse (touches littérales), les sauts de ligne avec la touche de nouvelle ligne du harnais, puis la soumet : l'agent reçoit exactement le texte visible.

Taper exige de connaître, par harnais, la touche qui passe à la ligne sans soumettre et celle qui vide la saisie, et le **Brouillon** du mode Chat exige de relire la saisie à l'écran quand on revient du terminal. Ces connaissances forment le **Profil de saisie** du harnais, déclaré dans son descripteur : chaque harnais intégré (Claude Code, opencode, Copilot, pi) en a un, un harnais déclaré par fichier peut en déclarer un. Sans profil, la Réponse reste collée et le Brouillon n'est pas repris du terminal.

Taper suppose que la zone de saisie est à l'écran : le daemon la relit avant chaque Réponse. Quand elle y est, il la vide puis tape le texte, y compris pendant un tour de l'agent (la Réponse est mise en file). Quand **un autre poste pilote** le terminal, il colle, pour ne pas effacer ni entremêler le texte en cours du pilote. Quand la zone de saisie **n'est pas à l'écran**, deux cas (CORE-630) :

- une **question native** de l'agent est ouverte (son transcript n'a pas encore de réponse) : la Réponse est collée, comme avant, et **se perd** : Claude Code ne la lit pas comme la réponse à sa question, qu'il clôt comme refusée (« Declined to answer »), alors que la route répond `200`. Défaut connu, à refuser comme sur un dialogue du harnais (CORE-631) ; la question garde sa propre route de réponse, la seule qui lui parvient ;
- sinon, un **dialogue du harnais** occupe l'écran (demande de permission, menu) : la Réponse est **refusée**, raison `harness_dialog_on_screen` (`409`, récupérable), et rien n'est envoyé, ni texte ni Entrée, l'attente du nœud reste. Coller puis valider choisirait l'option par défaut du dialogue sans que la personne la voie, surtout depuis une page montée. La zone Réponse le dit et propose d'ouvrir le terminal ; une page qui appelle la route reçoit le même refus.

La veille du **Dialogue bloquant du harnais** (CORE-400) ne couvre que le démarrage d'une Tentative : la relecture d'écran du profil est la seule à voir un dialogue en cours de session.

## Considered Options

- **Garder le collage et retirer les balises** : impossible, elles sont ajoutées par le harnais après la livraison.
- **Synchro continue du Brouillon avec la saisie du TUI** : écartée. Chaque modification rejouée (vider puis retaper) se heurterait à la personne qui pilote le terminal partagé, et la relecture d'écran en continu multiplie le coût d'une méthode fragile. Le lien joue seulement aux bascules entre fil et terminal, gestes de la personne elle-même.

## Consequences

- Relire la saisie à l'écran dépend de l'interface de chaque harnais : une refonte de celle-ci casse la relecture, ce que les tests du profil doivent détecter.
- Un texte long tapé vite peut encore être reconnu comme collage par un harnais : le profil le vérifie sur un vrai agent.
