# Les profils agentiques restent des références vivantes jusqu'au spawn

> Amendée par ADR draft-le-defaut-d-un-acteur : la chaîne gagne le tier Acteur, entre le Projet et la Configuration d'instance.

**Un référent ne copie jamais les valeurs d'un profil : il en stocke l'identifiant et affiche la combinaison vivante, jusqu'au gel au spawn.** Copier réduirait le profil à un raccourci de saisie et interdirait toute modification centralisée ; une édition de profil ne salit donc aucun pipeline référent. Le profil associe un harnais obligatoire à un modèle et un effort facultatifs, et le premier tier explicite de la chaîne `Node → Run → Projet → Acteur → Configuration d'instance → Default` fournit les trois **atomiquement** — un tier ne complète pas le tier suivant. Chaque tier choisit Inherit, un profil nommé, ou Custom, ce dernier portant une combinaison inline complète plutôt que de réactiver l'ancien résolveur.

**Identité.** Un profil porte un identifiant stable distinct de son nom, donc le renommage préserve ses référents. Le pipeline distingue visuellement les nodes en Custom de ceux qui suivent un profil, sans quoi une évolution du profil semblerait ignorée. Les noms sont uniques sans distinction de casse.

**Le profil d'identité réservée** (initialement nommé `Default`, valant `claude` sans modèle ni effort) est modifiable et renommable, mais **jamais supprimable**.

**Disparitions et gel.** Une référence absente ou supprimée ne bascule pas en silence : elle apparaît dans l'avertissement du pipeline et de son picker, puis la résolution reprend au tier suivant. Une suppression est confirmée après affichage des pipelines, nodes, Runs non démarrés, Projets et réglages concernés, et **ne touche jamais un NodeRun déjà démarré**. Au spawn, PDO lit et gèle **une seule révision complète** du profil, pour qu'une écriture concurrente ne puisse jamais mélanger deux combinaisons. Quand un Run choisit une combinaison, ses **sessions d'infrastructure** reçoivent aussi son modèle et son effort — sinon le profil ne décrirait pas réellement toutes les sessions du Run.
