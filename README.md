# Ocekour

[![ci](https://github.com/ByAlexCod/ocekour-tauri/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/ByAlexCod/ocekour-tauri/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ByAlexCod/ocekour-tauri)](https://github.com/ByAlexCod/ocekour-tauri/releases/latest)
[![Licence : Apache 2.0](https://img.shields.io/badge/licence-Apache%202.0-blue)](LICENSE)

Visionneuse de logs locale pour Windows : logs Rancher, topics Kafka, explorateur S3, fichiers
locaux et sonde sur machine distante, serveur MCP pour les agents (GitLab, Jira, Confluence,
Rocket.Chat, web, bases de données en lecture seule), notifications et contexte IA.

*A local log viewer for Windows (Rancher/Kubernetes, Kafka, S3, local files, remote probe) with
an MCP server for AI agents. Built with Rust, Tauri 2 and Svelte 5. Documentation is in French;
issues and pull requests in English are welcome.*

Réécriture de la version Electron/Angular en **Rust + Tauri 2**, interface en **Svelte 5**.

- **Télécharger** : [dernière version](https://github.com/ByAlexCod/ocekour-tauri/releases/latest)
  (`Ocekour-<version>.zip` : dézipper et lancer `Ocekour.exe`, rien à installer)
- **Guide utilisateur** : [docs/guide/](docs/guide/README.md) (historique dans le [CHANGELOG](docs/guide/CHANGELOG.md))
- **Contribuer** : [CONTRIBUTING.md](CONTRIBUTING.md) · [Code de conduite](CODE_OF_CONDUCT.md) · [Sécurité](SECURITY.md) · [Mainteneurs](docs/mainteneurs.md)
- **Développer** : [guide de développement](docs/developpement.md) (prérequis, lancer, tester,
  construire, carte du code, recettes) · toute la doc : [docs/](docs/README.md)

## Architecture : un cœur, des surcouches

```
crates/core/      ocekour-core : TOUTE la logique, sans interface (bibliothèque)
                  config.yaml, secrets, licence, statistiques, Rancher/K8s, Kafka (protocole
                  natif + Avro), S3 (SigV4), flux de logs, MCP (stdio + HTTP) et ses outils,
                  services, navigateur (DevTools), bases de données, notifications, contexte IA,
                  api.rs : les canaux de l'interface (mêmes noms que la version Electron)
crates/headless/  ocekour-headless : exe sans interface (--mcp, --mcp-http, --notify, clés)
src-tauri/        ocekour : la fenêtre. Une seule commande, `call(canal, arguments)`, qui
                  délègue à ocekour_core::api ; le cœur pousse ses événements à la fenêtre
ui/               interface Svelte 5 + Tailwind 4 (Vite). `window.ocekour` = pont vers `call`
shared/ (ui/)     contrat typé interface ↔ cœur (api.ts) et schémas de config.yaml
```

L'interface n'est qu'une surcouche : tout ce qu'elle fait passe par `ocekour_core::api::call`,
que l'on peut appeler sans fenêtre. Le mode sans interface ne charge ni Tauri ni WebView2 :

| Commande                                      | Effet                                                     |
| --------------------------------------------- | --------------------------------------------------------- |
| `ocekour.exe` ou `ocekour-headless.exe --mcp` | serveur MCP sur stdio (lancé par le client)               |
| `… --mcp-http [--mcp-port=N]`                 | serveur MCP HTTP sur 127.0.0.1, avec jeton                |
| `… --notify`                                  | notifications GitLab / Jira / Confluence → Rocket.Chat    |
| `ocekour-headless cle init\|generer\|lire`    | clés d'activation (administration)                        |
| `ocekour-headless fake-rancher [--port N]`    | faux Rancher HTTPS pour essayer l'interface sans cluster  |

Option commune : `--data-dir=<dossier>` (sinon `OCEKOUR_DATA_DIR`, sinon `%APPDATA%\Ocekour`).
Les fichiers (`config.yaml`, `secrets.json`, `secret.key`, `actions.ndjson`, `contexte/`…) et
les clés d'activation sont ceux de la 1.x : la migration n'a rien à refaire.

## Gains par rapport à la version Electron

- Exe d'environ 30 Mo (contre ~330 Mo décompressés au premier lancement) ; démarrage
  immédiat, WebView2 du système.
- Bundle initial de l'interface ~210 Ko (CodeMirror, explorateur S3 et Paramètres chargés à la
  demande).
- Kafka, S3, Oracle, SQL Server, PostgreSQL, navigateur : clients natifs Rust, plus de
  `node_modules` embarqués (kafkajs, AWS SDK, Playwright, oracledb…).

## Commandes

Prérequis : Rust stable, Node ≥ 22. Sous Linux, WebKitGTK 4.1 (`libwebkit2gtk-4.1-dev`). Le
détail (prérequis par plateforme, mode navigateur, tests d'intégration, recettes) est dans le
[guide de développement](docs/developpement.md).

| Commande                                         | Effet                                                   |
| ------------------------------------------------ | ------------------------------------------------------- |
| `npm --prefix ui ci`                             | Dépendances de l'interface                              |
| `node ui/node_modules/@tauri-apps/cli/tauri.js dev` | Dev (depuis la racine) : Vite + fenêtre, rechargement du front |
| `node ui/node_modules/@tauri-apps/cli/tauri.js build` | Sous Windows : `target/release/ocekour.exe` + installateur NSIS |
| `cargo xwin build --release --target x86_64-pc-windows-msvc -p ocekour -p ocekour-headless --features ocekour/custom-protocol` | Exe Windows depuis Linux (interface construite avant : `npm --prefix ui run build`) |
| `cargo build --release -p ocekour-headless`      | Exe sans interface seul                                 |
| `cargo test --workspace`                         | Tests Rust (cœur, sans interface, IPC de la fenêtre)    |
| `npm --prefix ui test` / `npm --prefix ui run check` | Tests de l'interface (vitest) / svelte-check        |

Les tests utilisent de vrais serveurs quand ils sont présents (sinon ils sont ignorés) :

| Variable                   | Serveur                                                         |
| -------------------------- | --------------------------------------------------------------- |
| `KAFKA_TEST_BROKER`        | Kafka 4 (`scripts/kafka-test-broker.sh`, `localhost:19092`)      |
| `KAFKA_TEST_LEGACY_BROKER` | Kafka 3.0 (`scripts/kafka-legacy-broker.sh`, `localhost:19192`)  |
| `S3_TEST_URL`              | S3 simulé moto (`scripts/s3-test-server.sh`)                    |
| `BDD_TEST_PG`              | PostgreSQL (`scripts/pg-test-fixture.sql`)                      |
| `OCEKOUR_BROWSER_PATH`     | Chrome/Chromium/Edge pour les outils `web_*`                    |

La CI (`.github/workflows/ci.yml`) tourne sur les machines hébergées par GitHub, à chaque
pull request (forks compris) et à chaque push sur `main`. Elle lance tous les tests avec ces
serveurs (Kafka 4 et 3.0, S3 moto, PostgreSQL), puis construit sous Linux `Ocekour.exe` et
`ocekour-headless.exe` pour Windows (cible MSVC, `cargo-xwin`) et la sonde Linux statique
(musl), et publie `Ocekour-<version>.zip` en artefact du run. Sur `main`, le paquet utilise les
clés d'activation de production (secret `LICENCE_OBFUSCATION`) ; une PR de fork, qui n'a pas
accès aux secrets, produit un build de développement (`Ocekour-<version>-dev.zip`, à ne pas
diffuser). La vérification `description de la PR` impose les sections du
[modèle de PR](.github/pull_request_template.md).

**Release** (`.github/workflows/release.yml`) : pousser le tag `v<version>` (celle de
`Cargo.toml`), ou la lancer à la main depuis l'onglet Actions. Sur une machine hébergée par
GitHub, elle compile Windows et Linux avec les clés de production et
publie `Ocekour-<version>.zip` en asset d'une Release GitHub (hors quota d'artefacts), avec
la section de la version du CHANGELOG en notes. Le même paquet en local, une fois les binaires
compilés : `scripts/paquet.sh <dossier>`.

En développement, une clé : `cargo run -p ocekour-headless -- cle generer --kid dev --label Dev --mode none`.

## Contribuer

Les contributions sont les bienvenues : lisez [CONTRIBUTING.md](CONTRIBUTING.md). Chaque pull
request décrit la fonctionnalité, montre des captures d'écran et apporte des preuves de
non-régression ; la CI doit être verte.

## Licence

[Apache 2.0](LICENSE) — voir aussi [NOTICE](NOTICE).

