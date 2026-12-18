# La base du démon est en WAL, synchronous NORMAL

> Statut : proposed. Concerne la base du démon, `pdo.db`. Les bases des Extensions gardent leur
> propre réglage.

## Contexte

Le démon ouvrait `pdo.db` avec les réglages par défaut de SQLite : `journal_mode=DELETE` et
`synchronous=FULL`. Dans ce mode, chaque commit passe par un verrou EXCLUSIVE qui bloque toutes les
lectures, et coûte environ quatre fsync. Sur un disque lent (volume réseau ou cloud), un Run qui
écrit ses événements fait attendre les pages et l'API plusieurs secondes, jusqu'à
`database is locked` après le `busy_timeout` de 5 s (issue GitHub 1097, reproduite : une lecture
bloquée 1,9 s puis en erreur, contre 3 ms en WAL).

## Décisions

1. **`pdo.db` est en WAL.** Toute connexion du démon (le pool et la connexion du seed des skills)
   s'ouvre avec `journal_mode=WAL`. Une lecture lit le dernier état commité sans attendre une
   écriture en cours. Le mode est persistant : une base existante est convertie à la première
   ouverture, sans geste de la personne.
2. **`synchronous=NORMAL`.** C'est le réglage que SQLite documente pour le WAL : pas de fsync par
   commit, seulement aux checkpoints. La base ne peut pas être corrompue. Un arrêt du processus ne
   perd rien ; une coupure de courant ou un crash de l'OS peut perdre les transactions commitées
   depuis le dernier checkpoint, une perte qui n'a pas de borne de durée.
3. **`busy_timeout` reste à 5 s.** Les écrivains restent sérialisés entre eux ; cette décision ne
   lève que la contention lecture/écriture et le coût des fsync.
4. **Une copie de la base passe par SQLite** (`.backup`, `VACUUM INTO`), ou par les trois fichiers
   `pdo.db`, `pdo.db-wal`, `pdo.db-shm` démon arrêté. Le snapshot de la Mise à jour (`VACUUM INTO`)
   et le Retour automatique (restaure la copie, supprime `-wal` et `-shm`) le font déjà.

## Options écartées

- **WAL avec `synchronous=FULL`** : un fsync par commit, aucune perte possible après une coupure de
  courant, et ne bloque toujours aucune lecture. C'est le repli si la perte des dernières
  transactions devient inacceptable : seul le réglage `synchronous` change.
- **Rester en DELETE et allonger `busy_timeout`** : les lectures attendraient plus longtemps au
  lieu d'échouer ; ne règle pas l'attente.

## Conséquences

- `pdo.db-wal` et `pdo.db-shm` apparaissent à côté de `pdo.db`. Le WAL est checkpointé
  automatiquement (1000 pages) et à la fermeture de la dernière connexion.
- Le WAL demande de la mémoire partagée : un `pdo.db` sur un système de fichiers réseau (NFS, SMB)
  n'est pas pris en charge.
- Le binaire précédent, qui ouvre la base sans nommer de mode, la garde en WAL et la lit : le
  Retour automatique et un retour de version manuel fonctionnent.
