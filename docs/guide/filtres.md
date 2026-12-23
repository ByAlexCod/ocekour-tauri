# Filtres de logs

[← Sommaire](README.md)

Chaque onglet de logs a un panneau **Filtres**, à droite des lignes. Un filtre est un jeu de
**règles** qui **masquent** (ou gardent seules) des lignes selon la valeur d'un **champ**. Utile,
par exemple, pour cacher tous les logs d'un certain `path`.

## Ouvrir et replier le panneau

- **Replié**, c'est une fine bande à droite : le nombre et le nom des filtres actifs. Cliquer la
  bande ouvre le panneau.
- **Ouvert**, il liste les filtres. **Replier »** le referme ; les filtres cochés restent appliqués.
- **Largeur** : glisser le bord gauche du panneau ; double-clic pour revenir à la largeur par défaut.
- Ouvert ou replié, et largeur : mémorisé pour les autres onglets et le lancement suivant.

## Activer des filtres

| Élément | Rôle |
| ------- | ---- |
| Case d'un filtre | Active / désactive ce filtre dans l'onglet |
| **Seul** | Active ce filtre et désactive les autres |
| **Modifier** | Ouvre le filtre pour changer son nom et ses règles, ou le supprimer |
| **Tout décocher** | Désactive tous les filtres |
| **+ Nouveau filtre** | Crée un filtre |

- **Plusieurs filtres cochés** : une ligne doit passer **chacun** d'eux. Les règles d'un filtre ne se
  mélangent pas à celles d'un autre. Ex. « API paiement » + « Erreurs » → seulement les erreurs de
  l'API paiement.
- **Aucun filtre coché** : toutes les lignes s'affichent.
- **Tout est masqué** : la liste l'indique et propose de décocher les filtres, d'effacer la recherche
  ou de réafficher les niveaux.

## Créer et modifier un filtre

- **Avec un nom**, le filtre est enregistré dans **`config.yaml`** (clé `filterPresets`, éditable à la
  main) et proposé dans **tous les onglets**. Le modifier, le renommer ou le supprimer vaut pour tous
  les onglets où il est coché.
- **Sans nom**, il reste dans cet onglet (« Sans nom »). **Modifier** permet de lui donner un nom plus
  tard. Un onglet a au plus un filtre sans nom.

- **Aperçu en direct** : pendant la saisie, les lignes de l'onglet suivent le filtre modifié, même s'il
  n'est pas coché. **Annuler** revient à l'état précédent ; **Enregistrer** le coche dans cet onglet.
- La saisie est gardée si vous changez d'onglet ou repliez le panneau (« Modification en cours »),
  pas à la fermeture d'Ocekour.

## Partir d'un log

Dans le [détail d'une ligne](lecture-des-logs.md), survolez un champ : **Masquer** cache les lignes qui
ont cette valeur, **Garder** n'affiche qu'elles. La règle s'ajoute au filtre ouvert dans l'éditeur, sinon
au filtre sans nom de l'onglet ; le résultat est visible aussitôt, il reste à **Appliquer** ou à donner
un nom pour l'enregistrer. Garder deux champs différents (niveau, puis chemin) exige les deux valeurs.

## Une règle

| Élément           | Rôle                                                                                   |
| ----------------- | -------------------------------------------------------------------------------------- |
| Masquer / Garder seulement | **Masquer** = on cache les correspondances · **Garder seulement** = on ne garde qu'elles |
| Champ             | `path`, `http.path`, `logger`… (chemin de champ JSON, point = profondeur), ou `@message` (le message analysé), ou `@line` (la ligne brute entière) |
| contient / exact / regex | Comment comparer la valeur du champ                                             |
| Valeur            | Texte ou expression régulière (une regex invalide est signalée en rouge)               |
| Aa                | Respecter la casse                                                                     |
| ✕                 | Supprimer la règle                                                                     |

## Comment les règles d'un filtre se combinent (OU / ET)

Dès deux règles, **OU | ET** choisit comment les règles d'une même action se combinent, **dans ce
filtre** :

| | **OU** (par défaut) | **ET** |
| --- | --- | --- |
| Garder seulement | la ligne est gardée si elle correspond à **l'une** des règles | gardée seulement si elle correspond à **toutes** |
| Masquer | la ligne est masquée dès qu'**une** règle correspond | masquée seulement si **toutes** correspondent |

Dans un filtre, une ligne doit passer les règles **Garder seulement** (s'il y en a), puis ne pas être
masquée par les règles **Masquer**, qui l'emportent. Un champ **absent** d'une ligne ne correspond pas
(une règle *Masquer* ne la cache donc pas).

Exemples :

- *Garder seulement* `level` = `error` **ET** *Garder seulement* `path` contient `/api` → seulement les
  erreurs des appels `/api` (en OU : toutes les erreurs, plus tous les appels `/api`).
- *Masquer* `path` = `/health` **ET** *Masquer* `level` = `info` → cache les sondes de santé
  réussies, mais garde une erreur sur `/health`.

## Bon à savoir

- Les filtres cochés sont **mémorisés par onglet** et rouverts au démarrage, comme la recherche et les
  niveaux. Ils s'appliquent aussi aux **assemblages**.
- Ils agissent **à l'affichage** : les lignes masquées restent en mémoire (décocher le filtre les
  réaffiche aussitôt) et ne sont pas incluses dans **Exporter…**. **Télécharger… → Historique
  filtré** les applique à l'historique complet.
- Les événements d'Ocekour (« Conteneur redémarré ») ne sont jamais masqués.
- Les règles posées dans un onglet avant la 2.6.0 y sont gardées, comme filtre « Sans nom ».
