# Une route forcée remplace la condition, pas l'attente

> Statut : accepted (grilling CORE-749, sur CORE-674). Vocabulaire : CONTEXT.md « `force_route` », « Convergence ». S'appuie sur ADR-0082 (convergence) et ADR-0086 (attente des nœuds lancés).

**`force_route` court-circuite les `when:` d'une arête et rien d'autre. Sa cible, `End` compris, attend les branches encore au travail qui y mènent, exactement comme après un verdict normal. La réponse nomme les nœuds attendus.** Jusqu'ici, la cible partait tout de suite, sans le résultat des autres branches, et vers `End` le Run se terminait en arrêtant des agents dont le travail était perdu.

- **Un geste, un sens** : forcer une route dit « ce verdict ne compte pas », `start_node` (le ▶) dit « pars sans attendre », `cancel_run` dit « j'arrête ». Une route forcée qui faisait les trois à la fois surprenait dans le cas courant : la revue se trompe, le reste est bon.
- **Une branche morte n'est jamais attendue**, et un nœud à côté, qui ne mène pas à la cible, non plus.
- **Une route qui arrive trop tard est refusée** (décision du 31 décembre 2026, CORE-768). Quand un nœud suivant de la cible a déjà tourné, ou travaille, dans le tour en cours, il est parti sans elle et ne la lira pas : la route répondait « run completed » et la cible ne partait jamais. Le refus nomme ce nœud et renvoie au ▶ de la cible, sans promettre ce que ce ▶ rejoue, qui dépend de l'état de la cible. Rien n'est écrit : ni événement, ni nœud réinitialisé, ni Run rouvert. Ne refusent rien : `End`, un nœud qui n'a tourné qu'à un tour précédent, un nœud sauté, échoué ou arrêté, et un nœud qui mène lui-même à la cible.
- **`cancel_run` gagne une place dans l'interface** : sans elle, qui veut arrêter tout de suite n'aurait que la ligne de commande.

## Considered Options

- **Partir tout de suite et prévenir** (« work travaille encore, son résultat ne sera pas lu ») : rejeté, un avertissement ne rend pas un travail perdu.
- **Attendre une `collection` seulement** : rejeté, deux règles à retenir au lieu d'une, alors que le rejeu montre la même perte avec un nœud ordinaire.
- **Attendre, sauf vers `End`** : rejeté pour la même raison ; attendre se rattrape, un agent arrêté non.
- **Rejouer les nœuds suivants** quand la route arrive trop tard, comme le fait un Retry : rejeté, un travail fini n'est jamais remplacé par un geste qui ne demande aucune confirmation.
