# Contribuer à Ocekour

Merci de votre intérêt ! Toute contribution passe par une **pull request** (PR) vers `main`.
*English speakers are welcome: issues and PRs can be written in English.*

## Avant de commencer

- **Bug** : ouvrez une [issue](../../issues/new/choose) avec les étapes pour le reproduire, la
  version d'Ocekour et la fin du journal (`%APPDATA%\Ocekour\logs\main.log`).
- **Nouvelle fonctionnalité** : ouvrez d'abord une issue pour en discuter, surtout si elle touche
  le cœur, le format de `config.yaml` ou les outils MCP.
- Les issues marquées **good first issue** sont un bon point d'entrée.

## Règles des pull requests

Chaque PR doit contenir, dans sa description (le modèle est prérempli) :

1. **Une description de la fonctionnalité** : le besoin, le comportement avant / après, les
   choix faits, et l'issue concernée (`Closes #123`).
2. **Des captures d'écran** (ou une vidéo / un GIF) de la fonctionnalité dans l'application.
   Pour un changement sans effet visible (CI, cœur sans interface, documentation), écrivez
   `Sans objet :` suivi de la raison.
3. **Des preuves de non-régression** : commandes lancées et résultats, tests ajoutés ou
   modifiés, scénarios vérifiés à la main (plateforme, sources concernées).

La vérification **« description de la PR »** bloque la PR tant qu'une de ces sections est vide,
et la **CI** (tests et paquet) doit être verte. Une PR doit être relue et approuvée par un
mainteneur avant d'être fusionnée.

Autres règles :

- Une PR = un sujet. Gardez-la petite et ciblée.
- Ajoutez ou adaptez les **tests** du comportement modifié.
- Mettez à jour le **guide utilisateur** (`docs/guide/`) et le **CHANGELOG**
  (`docs/guide/CHANGELOG.md`, section de la prochaine version) si le comportement change.
- Messages de commit au format [Conventional Commits](https://www.conventionalcommits.org/fr/)
  (`feat(kafka): …`, `fix(s3): …`, `docs: …`).
- Le code, les messages et la documentation suivent la langue du projet (français) ; les
  noms d'identifiants restent en anglais.

## Mettre en place l'environnement

Prérequis : Rust stable, Node ≥ 22, et sous Linux WebKitGTK 4.1 :

```bash
sudo apt-get install -y build-essential pkg-config libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev librsvg2-dev
npm --prefix ui ci
node ui/node_modules/@tauri-apps/cli/tauri.js dev   # application, rechargement du front
cargo run -p ocekour-headless -- cle generer --kid dev --label Dev --mode none   # clé de dev
```

## Lancer les tests

```bash
cargo test --workspace                       # cœur, mode sans interface, application
npm --prefix ui test && npm --prefix ui run check   # interface (vitest, svelte-check)
```

Les tests d'intégration utilisent de vrais serveurs s'ils sont lancés, sinon ils sont ignorés :

| Variable                   | Serveur                                                    |
| -------------------------- | ---------------------------------------------------------- |
| `KAFKA_TEST_BROKER`        | Kafka 4 (`scripts/kafka-test-broker.sh`, `localhost:19092`) |
| `KAFKA_TEST_LEGACY_BROKER` | Kafka 3.0 (`scripts/kafka-legacy-broker.sh`, `localhost:19192`) |
| `S3_TEST_URL`              | S3 simulé moto (`scripts/s3-test-server.sh`)               |
| `BDD_TEST_PG`              | PostgreSQL (`scripts/pg-test-fixture.sql`)                 |

La CI les lance tous à chaque PR.

## Architecture en bref

- `crates/core` : tout le métier (sources, flux, analyse, MCP, sonde…). Aucune dépendance à
  l'interface.
- `crates/headless` : exe sans interface (MCP, notifications, sonde).
- `src-tauri` : la fenêtre (Tauri) ou, sans WebView2, l'affichage par Edge.
- `ui` : l'interface Svelte 5, qui appelle le cœur par un canal unique.

Le cœur doit toujours fonctionner sans l'interface : une fonctionnalité utile aux agents a sa
place dans le cœur (et souvent un outil MCP), l'interface n'en est qu'une surcouche.

## Versions et releases

Les versions suivent [SemVer](https://semver.org/lang/fr/). Un mainteneur publie une version
en poussant le tag `v<version>` (celle de `Cargo.toml`) : le workflow `release` construit
`Ocekour-<version>.zip` et la Release GitHub.

## Licence

En contribuant, vous acceptez que votre contribution soit distribuée sous la licence
[Apache 2.0](LICENSE) du projet.
