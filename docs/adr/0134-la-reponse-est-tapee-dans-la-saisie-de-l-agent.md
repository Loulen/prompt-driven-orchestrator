# La Réponse est tapée dans la saisie de l'agent, selon le Profil de saisie de son harnais

> Statut : proposé (CORE-460, troisième lot). Vocabulaire : CONTEXT.md, termes *Réponse*, *Brouillon*, *Profil de saisie*. Modifie la livraison de la Réponse (CORE-354), jusqu'ici collée.

La **Réponse** était livrée en un *bracketed paste* puis Entrée. Sur Claude Code, un collage arrive à l'agent entouré de balises `<pasted_content>` : l'agent le lit comme un contenu collé, d'origine incertaine, et non comme la parole de la personne ; une validation humaine a même vu une balise fermante d'un envoi précédent finir à la fin du message suivant. Nous décidons que le daemon **tape** la Réponse (touches littérales), les sauts de ligne avec la touche de nouvelle ligne du harnais, puis la soumet : l'agent reçoit exactement le texte visible.

Taper exige de connaître, par harnais, la touche qui passe à la ligne sans soumettre et celle qui vide la saisie, et le **Brouillon** du mode Chat exige de relire la saisie à l'écran quand on revient du terminal. Ces connaissances forment le **Profil de saisie** du harnais, déclaré dans son descripteur : chaque harnais intégré (Claude Code, opencode, Copilot, pi) en a un, un harnais déclaré par fichier peut en déclarer un. Sans profil, la Réponse reste collée et le Brouillon n'est pas repris du terminal.

## Considered Options

- **Garder le collage et retirer les balises** : impossible, elles sont ajoutées par le harnais après la livraison.
- **Synchro continue du Brouillon avec la saisie du TUI** : écartée. Chaque modification rejouée (vider puis retaper) se heurterait à la personne qui pilote le terminal partagé, et la relecture d'écran en continu multiplie le coût d'une méthode fragile. Le lien joue seulement aux bascules entre fil et terminal, gestes de la personne elle-même.

## Consequences

- Relire la saisie à l'écran dépend de l'interface de chaque harnais : une refonte de celle-ci casse la relecture, ce que les tests du profil doivent détecter.
- Un texte long tapé vite peut encore être reconnu comme collage par un harnais : le profil le vérifie sur un vrai agent.
