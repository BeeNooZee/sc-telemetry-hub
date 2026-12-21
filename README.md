# SC Telemetry Hub

Application compagnon **Star Citizen** écrite en Rust, basée sur l'**API Telemetry officielle** introduite avec l'Alpha 5.0
([annonce RSI](https://robertsspaceindustries.com/en/comm-link/transmission/21500-Introducing-Telemetry-StarDeck),
[doc développeur](https://developers.robertsspaceindustries.com/resources/)).

Le client du jeu expose un serveur **gRPC local** (`127.0.0.1:2942`, service `sc.game.telemetry.v1.GameTelemetryService`)
qui envoie l'état du jeu environ 20 fois par seconde. SC Telemetry Hub s'y connecte et affiche tout ce que l'API expose.

## Aperçu

| Tableau de bord | Vaisseau |
|---|---|
| ![Tableau de bord](docs/screenshots/01-dashboard.png) | ![Vaisseau](docs/screenshots/03-vehicle.png) |
| **Personnage** | **Journal** |
| ![Personnage](docs/screenshots/02-character.png) | ![Journal](docs/screenshots/06-journal.png) |

### Mode Corsair Xeneon Edge (2560×720 tactile)

![HUD Xeneon Edge](docs/screenshots/edge-hud.png)

Lance avec `--edge` (ou active « Mode écran Xeneon Edge » dans Paramètres), glisse la fenêtre sur l'écran puis **F11** / « Plein écran ».
Onglets tactiles en haut, page **HUD** qui tient sur un seul écran, **Deck** de grosses touches pour les actions du jeu.

## Fonctionnalités

| Page | Contenu |
|---|---|
| Tableau de bord | Vue d'ensemble : vitals, position, vaisseau, économie, contrat suivi |
| Personnage | Santé, oxygène, faim, soif, température, rythme cardiaque, gravité, pression, environnement, position complète, contrat |
| Vaisseau | Instruments de vol, compas, G-mètre, carburants H₂ et quantique, boost, annonciateurs, boucliers par face, coque, alimentation, IFCS, saut quantique (ETA, distance) |
| Armes | Preset, armes, contre-mesures, réglages, tourelle, retour de force |
| Session | aUEC gagnés et aUEC/h, morts, sauts quantiques, distance parcourue, temps à pied/en vol/en EVA, lieux visités, export JSON |
| Journal | Événements dérivés (arrivées, juridictions, zone d'armistice, QT, dégâts, gains, CrimeStat, alertes vitales…) avec filtres |
| Actions | Liste et déclenchement des actions autorisées par le jeu (train d'atterrissage, lumières, ping…) |
| Performances | FPS, temps de frame, VRAM, ping, perte de paquets, FPS serveur, shard |
| Paramètres | Endpoint, passphrase, toujours au premier plan, aide à l'activation |

## Activer la télémétrie dans le jeu

Options > **Comms, FOIP, VR & Head Tracking** :

- *Local Services Access* = **Local Only**
- *Game Telemetry* = **Oui**
- *Game Telemetry Debug Info* = **Oui** (pour la page Performances)
- *Game Telemetry Actions* = **Oui** (pour la page Actions)
- Copie la *Game Telemetry Passphrase* dans les Paramètres de l'app

Ou dans `StarCitizen\LIVE\user.cfg` :

```
server.game.telemetry.enabled = 1
server.game.telemetry.passphrase = ma-passphrase
server.game.telemetry.stream.interval.ms = 50
server.game.telemetry.debug.displayinfo = 1
server.game.telemetry.trigger.actions.enabled = 1
```

Il faut une version du jeu ≥ 5.0.205. Dans `Game.log`, cherche `Local services server is running on 127.0.0.1:2942`.

## Compiler et lancer

```sh
cargo run --release -p sc-telemetry-hub           # connexion au jeu
cargo run --release -p sc-telemetry-hub -- --demo # jeu simulé intégré (pas besoin de Star Citizen)
cargo run --release -p sc-telemetry-hub -- --edge # disposition Corsair Xeneon Edge (combinable avec --demo)
cargo run --release -p sc-mock                    # faux serveur seul sur 127.0.0.1:2942 (passphrase: dev-passphrase)
cargo test --workspace

# Captures de toutes les pages hors écran (simulateur, 175 s de session)
cargo run -p sc-telemetry-hub --example screenshot -- docs/screenshots 175
cargo run -p sc-telemetry-hub --example screenshot -- docs/screenshots 175 0 edge   # disposition Xeneon Edge
```

Aucune installation de `protoc` n'est nécessaire : les `.proto` sont compilés en Rust pur avec `protox`.

## Architecture

| Crate | Rôle |
|---|---|
| `crates/sc-proto` | Types générés depuis les `.proto` officiels du SDK 5.0 |
| `crates/sc-client` | Client gRPC : auth `Bearer`, reconnexion automatique avec backoff, watchdog, actions |
| `crates/sc-core` | Agrégation d'état, statistiques de session, historiques, journal, config, formatage FR |
| `crates/sc-mock` | Simulateur de session de jeu scénarisée (boucle de 5 min) + serveur gRPC fidèle (auth, rate limit) |
| `app` | Interface desktop egui 0.38, thème HUD (polices Orbitron / Rajdhani / Share Tech Mono, licence SIL OFL) |

## Limites

- L'API n'est pas rétrocompatible entre les patchs : si CIG change les `.proto`, il faudra les mettre à jour dans `crates/sc-proto/proto`.
- Certains noms d'actions du simulateur sont inventés. La page Actions affiche toujours la liste réelle renvoyée par le jeu.
- Projet communautaire non affilié à Cloud Imperium Games.
