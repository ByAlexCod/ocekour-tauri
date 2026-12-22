# Guide de développement

Tout ce qu'il faut pour compiler, lancer, tester et modifier Ocekour. Les règles de
contribution (pull requests, commits) sont dans [CONTRIBUTING.md](../CONTRIBUTING.md), la
publication des versions dans [mainteneurs.md](mainteneurs.md).

## 1. Prérequis

| Outil | Version | Rôle |
| ----- | ------- | ---- |
| Rust | stable (`rustup`) | cœur, application, exe sans interface |
| Node.js | ≥ 22 (CI : 24) | interface (Vite, Svelte 5, vitest) |
| Java | ≥ 17 (CI : 21) | seulement pour les brokers Kafka de test |
| Python 3 + venv | — | seulement pour le S3 de test (moto) |

**Linux (Ubuntu 22.04+ / Debian 12+)** — la plateforme de la CI :

```bash
sudo apt-get install -y build-essential pkg-config file curl \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev
# Pour produire l'exe Windows et la sonde statique depuis Linux (section 4) :
sudo apt-get install -y clang lld llvm musl-tools zip
cargo install cargo-xwin --locked
rustup target add x86_64-pc-windows-msvc x86_64-unknown-linux-musl
```

**Windows** : *Visual Studio Build Tools* (charge de travail « Développement Desktop en C++ »),
Rust avec la chaîne `x86_64-pc-windows-msvc`, Node.js, et le runtime WebView2 (présent sur
Windows 11 ; sinon l'application s'affiche dans Edge, voir section 7).

Puis, une fois : `npm --prefix ui ci`.

## 2. Lancer en développement

Isolez vos essais de vos vraies données avec `--data-dir=<dossier>` (ou `OCEKOUR_DATA_DIR`) :
sans cela, Ocekour utilise `%APPDATA%\Ocekour` (`~/.config/Ocekour` sous Linux).

```bash
# Fenêtre + Vite (rechargement à chaud du front), depuis la racine du dépôt :
OCEKOUR_DATA_DIR=/tmp/ocekour-dev node ui/node_modules/@tauri-apps/cli/tauri.js dev

# Clé d'activation de développement (acceptée par les builds de dev, jamais par l'exe diffusé) :
cargo run -p ocekour-headless -- cle generer --kid dev --label Dev --mode none

# Faux Rancher HTTPS pour essayer l'interface sans cluster (URL et jeton affichés) :
cargo run -p ocekour-headless -- fake-rancher --port 8443
```

**Mode navigateur** (affichage par Edge/Chrome au lieu de WebView2, comme sur un Windows 10
sans WebView2) : utile pour piloter l'interface avec Playwright. Il sert l'interface intégrée à
l'exe, qu'il faut donc construire avant :

```bash
npm --prefix ui run build
cargo build -p ocekour --features custom-protocol
OCEKOUR_APP_BROWSER=/usr/bin/chromium target/debug/ocekour --navigateur --data-dir=/tmp/ocekour-dev
```

`OCEKOUR_APP_BROWSER` choisit le navigateur (par défaut Edge sous Windows) ; un script qui
note l'URL reçue en `--app=` permet de s'y connecter depuis Playwright.

**Sans interface** : `cargo run -p ocekour-headless -- --mcp` (MCP sur stdio),
`--mcp-http [--mcp-port=N]`, `--notify`, `sonde …` (voir `--help`).

## 3. Tests

```bash
cargo test --workspace                        # cœur, sans interface, application
npm --prefix ui test                          # interface (vitest)
npm --prefix ui run check                     # typage (svelte-check)
cargo test -p ocekour-core --features testing kafka   # un sous-ensemble, par nom
```

Les tests d'intégration utilisent de vrais serveurs, et sont **ignorés** (réussis sans rien
vérifier) quand leur variable n'est pas définie. Pour les lancer comme la CI :

```bash
W=/tmp/ocekour-ci
scripts/kafka-test-broker.sh   $W/kafka          # Kafka 4, SCRAM, localhost:19092
scripts/kafka-legacy-broker.sh $W/kafka-legacy   # Kafka 3.0, localhost:19192
scripts/s3-test-server.sh      $W/s3             # S3 simulé (moto), localhost:19000
docker run -d --rm --name ocekour-pg -e POSTGRES_PASSWORD=secret -p 15432:5432 postgres:16
PGPASSWORD=secret psql -h 127.0.0.1 -p 15432 -U postgres -f scripts/pg-test-fixture.sql

KAFKA_TEST_BROKER=localhost:19092 KAFKA_TEST_LEGACY_BROKER=localhost:19192 \
S3_TEST_URL=http://localhost:19000 BDD_TEST_PG=127.0.0.1:15432 \
OCEKOUR_BROWSER_PATH=$(command -v google-chrome || command -v chromium) \
cargo test --workspace
```

Les scripts téléchargent Kafka au premier lancement (`KAFKA_HOME` / `KAFKA_LEGACY_HOME` pour
réutiliser une distribution existante). Sous Ubuntu 24.04, le navigateur des tests `web_*`
peut exiger `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0` (bac à sable de
Chrome).

Où écrire un test :

- **cœur** : tests d'intégration dans `crates/core/src/tests/<domaine>.rs` (aides communes dans
  `support.rs` : application de test, appel d'un canal, d'un outil MCP) ; tests unitaires dans
  le module concerné (`#[cfg(test)] mod tests`). Faux serveurs réutilisables dans
  `crates/core/src/testing/` (feature `testing`).
- **interface** : `*.spec.ts` à côté du fichier testé (vitest + jsdom). La logique testable va
  dans des modules `.ts` purs (ex. `logs/log-filters.ts`, `logs/columns.ts`), le composant
  Svelte ne fait que l'afficher.

## 4. Construire les livrables

| Livrable | Commande |
| -------- | -------- |
| Exe + installateur NSIS, **sous Windows** | `node ui/node_modules/@tauri-apps/cli/tauri.js build` → `target/release/ocekour.exe`, `target/release/bundle/nsis/` |
| Exe Windows **depuis Linux** | `npm --prefix ui run build` puis `cargo xwin build --release --target x86_64-pc-windows-msvc -p ocekour -p ocekour-headless --features ocekour/custom-protocol` |
| Sonde Linux statique | `cargo build --release -p ocekour-headless --target x86_64-unknown-linux-musl` |
| Paquet `Ocekour-<version>.zip` | après les deux précédents : `scripts/paquet.sh <dossier>` |

Sous Linux, `tauri.js build` produit l'application Linux, pas l'exe Windows : utilisez
`cargo-xwin` (même résultat qu'une compilation sous Windows, chargeur WebView2 intégré).

**Clés de production** : un exe diffusé se compile avec `OCEKOUR_RELEASE=1` et le secret
`LICENCE_OBFUSCATION` (voir [cles-activation.md](cles-activation.md)) ; il n'accepte alors que
les clés de production. Sans ces variables, c'est un build de développement, et `paquet.sh`
nomme le zip `Ocekour-<version>-dev.zip`. La CI et le workflow `release` le font pour vous.

## 5. Carte du code

```
crates/core/src/          ocekour-core : toute la logique, sans interface
  api.rs                  canaux de l'interface : call(app, caller, "domaine:action", args)
  app.rs                  App : assemble les services (config, secrets, licence, flux…)
  config.rs, settings.rs  schéma de config.yaml (schema.rs, façon zod) et modifications
  yaml.rs                 édition de config.yaml sans perdre commentaires ni mise en forme
  connections.rs, sources.rs   connexions (Rancher, Kafka, S3, sonde) et arbre des sources
  streams/                flux de logs : manager, rancher, kafka, file (fichiers), lignes
  logs/                   analyse des lignes (heure, niveau, message), liens de partage
  rancher.rs, kafka/, s3/ clients natifs (API Rancher/K8s, protocole Kafka, S3 SigV4)
  sonde/                  sonde : serveur HTTPS, client côté poste, CLI, service
  mcp/                    serveur MCP (stdio, HTTP) et ses outils (tools.rs)
  services/, notifications/, contexte/, bdd/, web/   GitLab/Jira/Confluence/Rocket.Chat,
                          notifications, contexte IA, bases de données, navigateur piloté
  licence/, secrets.rs, analytics.rs, logging.rs     activation, coffre, statistiques, journal
  ui.rs                   trait Ui : ce que le cœur demande à l'interface (événements,
                          boîtes de dialogue, presse-papiers) ; NoUi sans interface
  testing/, tests/        faux serveurs ; tests d'intégration
crates/headless/          ocekour-headless : modes sans interface, clés, faux Rancher
src-tauri/src/            la fenêtre : lib.rs (démarrage, commande unique `call`),
                          ui.rs (Ui pour Tauri), webview2.rs, browser.rs (mode Edge)
ui/src/                   interface Svelte 5 : bridge.ts (window.ocekour), app/<domaine>/
ui/shared/                contrat typé interface ↔ cœur (api.ts) et schémas de config (config.ts)
vendor/oracle-rs/         pilote Oracle copié et corrigé (voir NOTICE)
```

**Un seul canal** relie l'interface au cœur : l'interface appelle
`window.ocekour.<domaine>.<action>(…)` (`ui/src/bridge.ts`), qui devient
`call("domaine:action", args)` ; le cœur répond, et pousse ses événements (`streams:event`,
`config:changed`…) par le trait `Ui`. Tout ce que fait l'interface est donc faisable sans elle :
une fonctionnalité utile aux agents a sa place dans le cœur, souvent avec un outil MCP.

## 6. Recettes

**Ajouter un canal (interface → cœur)**

1. `crates/core/src/api.rs` : une branche `"domaine:action" => …` dans `dispatch` ; les
   erreurs de source passent par `outcome(...)` (résultat `{ ok, value | error }`).
2. `ui/shared/api.ts` : la signature dans `OcekourApi` (et ses types).
3. `ui/src/bridge.ts` : `action: (…) => call('domaine:action', …)`.
4. `ui/src/app/app.spec.ts` : la même méthode dans la fausse API des tests.
5. Un test dans `crates/core/src/tests/` (et un `*.spec.ts` pour la logique d'interface).

**Ajouter un outil MCP** : déclaration et code dans `crates/core/src/mcp/tools.rs`
(`tool(nom, titre, description)`, schéma des arguments) ; le test
`tous_les_outils_sont_implementes` (`tests/mcp.rs`) compte les outils : mettez son total à
jour ; documentez l'outil dans `docs/guide/mcp.md`.

**Ajouter une clé à config.yaml** : schéma dans `crates/core/src/config.rs` (et le champ de la
structure), **même schéma** côté interface dans `ui/shared/config.ts` ; une modification
faite par l'interface passe par `settings.rs` (édition qui garde les commentaires du fichier) ;
documentez-la dans `docs/guide/configuration.md`. Les réglages d'affichage d'un workload vont
dans les **profils** (`profile_schema`, opérations de `edit_profile`).

**Ajouter un type de source** : connexion (`config.rs`, `connections.rs`), arbre
(`sources.rs`), flux (`streams/`, branche dans `streams/manager.rs`), puis l'interface
(`ui/src/app/connections`, `sources`, `logs/target.ts`).

## 7. Pièges connus

- **Pile du fil principal sous Windows (1 Mo)** : Tauri y construit et recopie les futurs des
  commandes. Gardez petit le futur de `api::call` (le répartiteur est mis sur le tas avec
  `Box::pin` ; le test `futur_de_call_compact` le vérifie). Les exe sont liés avec une pile de
  8 Mo (`build.rs`), mais ne comptez pas dessus. Pour reproduire sous Linux :
  `ulimit -s 1024` avant de lancer la version release.
- **Sans WebView2** (Windows 10 hors ligne), l'application sert son interface en local et
  l'affiche dans Edge en mode application (`src-tauri/src/browser.rs`) : tout ce qui passe par
  `window.ocekour` doit marcher dans les deux transports (`ui/src/bridge.ts`).
- **Une seule instance** en mode fenêtre : un second lancement passe la main au premier.
  Pour vos essais, `--data-dir` ne change pas cette règle ; fermez l'instance en cours.
- **Pilote Oracle** : `vendor/oracle-rs` remplace la version publiée (`[patch.crates-io]`) ;
  reportez-y toute mise à jour du pilote.
- **Statistiques** : c'est la clé d'activation qui les configure. Une clé de développement
  `--mode none` n'envoie rien ; une clé « suivi obligatoire » bloque l'application si le serveur
  de statistiques ne répond pas.

## 8. Style

- Messages, commentaires et documentation **en français** ; identifiants **en anglais**.
- Commentaires : le *pourquoi*, pas le *quoi*. Les erreurs montrées à l'utilisateur sont
  actionnables (ce qui se passe, quoi faire).
- Pas de formateur imposé en CI : suivez le style du fichier modifié.
- Documentation utilisateur : `docs/guide/` (et le CHANGELOG) à jour dans la même PR.
