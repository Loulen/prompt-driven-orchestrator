# Un secret confié à un Run passe par un canal masqué et un fichier privé

> Statut : draft (grilling CORE-565). S'appuie sur ADR-0098 (aucune variable d'une session ne
> passe par une ligne de commande), ADR-0120 (variables d'environnement déclarées) et ADR-0143 (le
> Transcript gardé est masqué). Vocabulaire : CONTEXT.md, *Secret confié*, *Dossier privé du Run*.

Une variable déclarée secrète (ADR-0120) couvre le secret connu avant le lancement. Rien ne
couvrait celui qu'un node réclame en cours de route : la personne le collait dans le terminal, ou
l'agent l'écrivait dans un fichier lisible de tous. La rétro des Runs du 13/11 au 13/12 a relevé
22 secrets en clair dans des transcripts, dont un jeton resté dans un fichier de `/tmp` que
l'agent ne pouvait plus supprimer.

Nous décidons que :

1. **Un secret se confie à un Run par un canal qui ne l'affiche jamais.** Le node demande un
   secret nommé, et sa Conversation ouvre une carte à champ masqué, l'attente déclarée comme pour
   une question ; ou la personne le dépose elle-même en ligne de commande, saisi sans écho. Peut
   répondre quiconque peut répondre au node.
2. **Il est rangé dans le Dossier privé du Run**, un fichier lisible de son seul propriétaire, hors
   du worktree. L'agent s'en sert sans le lire : `pdo secret exec <nom> -- <commande>` le pose en
   variable d'environnement pour cette seule commande.
3. **Il vaut pour le Run** : tous ses nodes le voient, pas ses Runs enfants. Il est effacé quand
   le Run se termine ou est archivé. Un secret qui doit durer se déclare (ADR-0120).
4. **Sa valeur est masquée dans le Transcript gardé**, comme celle d'une variable déclarée
   secrète. Le journal d'événements n'en reçoit que le nom.
5. **Le Dossier privé du Run existe sur tout Runner**, embarqué ou fourni, et une extension peut
   le désigner dans l'environnement qu'elle ajoute à un node.

6. **Le daemon garde une copie jusqu'à la fin du Run**, dans le Dossier privé du Run sur sa propre
   machine, même quand le Run est sur un Runner fourni : une Reprise sur un autre Runner la reçoit
   avant sa première session. La copie s'efface avec le Run, comme l'original.
7. **Le masquage survit à l'effacement par une empreinte.** L'archivage masque des jours après la
   fin du Run, quand la valeur n'existe plus : le daemon garde, en `0600` dans le stockage durable
   du Run, de quoi la retrouver (longueur, hachage glissant, SHA-256 salé), jamais la valeur, et la
   supprime une fois le Transcript gardé écrit. Empreinte absente ou illisible : l'archivage est
   incomplet, aucun transcript non masqué n'est gardé. L'empreinte protège un jeton ; un mot de
   passe devinable peut être essayé contre elle par qui lit les fichiers du daemon.

## Options écartées

- **Garder la valeur jusqu'à l'archivage** pour masquer : elle resterait sur le disque des jours
  après la fin du Run.
- **Masquer dès la fin du Run** : un Run réouvert continue son transcript.

- **Une variable d'environnement de la session** : on n'en ajoute pas à une session déjà lancée ;
  il faudrait relancer le node.
- **Le fichier privé seul**, dont l'agent reçoit le chemin : rien ne le retient de l'afficher ;
  `exec` fait du geste sûr le geste le plus court. Le fichier reste là pour les outils qui lisent
  un secret depuis un fichier ou l'entrée standard.
- **Une commande qui imprime la valeur** : elle finit dans le transcript.
- **La portée du node seul** : un secret confié sert souvent à l'implémenteur puis au testeur.
- **Masquer le miroir vivant** : déjà écarté par ADR-0143, le relais compare des offsets.
