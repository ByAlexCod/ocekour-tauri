# Performances : mesures et principes

Ocekour tourne sur des postes parfois lents. Cette page décrit comment le mesurer et les
règles à garder pour qu'il reste fluide.

## Banc de mesure

1. Une source chargée : un fichier local volumineux (ex. 100 000 lignes générées), un topic du
   broker Kafka de test (`scripts/kafka-test-broker.sh`), ou le faux Rancher
   (`cargo run -p ocekour-headless -- fake-rancher`).
2. Lancer l'application en **mode navigateur** (voir [developpement.md](developpement.md),
   section 2) et la piloter avec Playwright : ouvrir la source, passer « Lignes » au maximum,
   puis mesurer :
   - images/s et tâches longues (`PerformanceObserver('longtask')`) pendant le direct ;
   - images/s pendant un défilement continu ;
   - délai d'une recherche et d'un changement de filtre.
3. CPU bridé ×4 (`Emulation.setCPUThrottlingRate` via CDP) pour simuler un poste lent.

Mesures de référence de la 1.x (Electron/Angular, CPU ×4, 0.2.0 → 0.3.0), conservées pour
comparaison ; les principes ci-dessous ont été repris dans la 2.x :

| Mesure                                     | 0.2.0   | 0.3.0                          |
| ------------------------------------------ | ------- | ------------------------------ |
| Direct ~1 000 lignes/s : images/s          | 7       | ~50                            |
| Direct : temps bloqué sur 8 s              | 7,7 s   | ~0,4 s                         |
| Défilement pendant le direct : images/s    | 5       | ~27 (rendu logiciel sous xvfb) |
| Chargement de 100 000 lignes               | 6,0 s   | 3,7 s                          |
| Recherche (100 000 lignes)                 | 0,95 s  | 0,4 s                          |
| Code de l'interface chargé au démarrage    | 1,35 Mo | 0,48 Mo                        |
| Chargement du processus principal (CPU ×1) | ~500 ms | ~275 ms                        |

## Principes

- **Rien en O(taille du tampon) par lot reçu.** `LogBuffer` retire en tête en O(1) et tient
  les comptes par niveau à jour. `LogRows` filtre seulement le lot reçu. Un filtrage complet
  n'a lieu qu'au changement de filtre, de champs clés ou à la reprise après une pause.
- **Une mise à jour d'affichage par image au plus** (`LogSession.invalidate`,
  `requestAnimationFrame`), quel que soit le débit du flux.
- **Rendu des lignes mis en cache** : chaque ligne est un fragment HTML échappé, calculé
  une fois (`LogView.svelte`, `row()`), au lieu de nombreux petits composants. Le texte est
  borné à 400 caractères (`MAX_ROW_TEXT`) ; la liste est virtualisée.
- **Chargement à la demande** : Paramètres, explorateur S3, actions de l'agent et CodeMirror
  sont importés dynamiquement (`import()`), hors du bundle initial.
- **Travail lourd dans le cœur Rust** : lecture et décodage des sources (Kafka, S3, fichiers,
  Rancher) et fusion des assemblages se font hors de l'interface ; l'interface ne reçoit que
  des lots de lignes.
- **Démarrage** : un exe natif d'environ 30 Mo qui n'extrait rien ; l'interface est intégrée à
  l'exe. Le futur de chaque appel de l'interface reste petit (pile du fil principal limitée
  sous Windows, voir [developpement.md](developpement.md), section 7).
