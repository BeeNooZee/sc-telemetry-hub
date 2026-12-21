# SC Telemetry Hub

Application compagnon Star Citizen en Rust, basée sur l'API **Telemetry officielle** (Alpha 5.0) :
un serveur gRPC local exposé par le client du jeu sur `127.0.0.1:2942`.

Work in progress — voir les crates :

| Crate | Rôle |
|---|---|
| `crates/sc-proto` | Types générés depuis les `.proto` officiels (SDK 5.0) |
| `crates/sc-client` | Client gRPC : auth Bearer, reconnexion auto, actions |
| `crates/sc-core` | Agrégation d'état, statistiques de session, historique, config |
| `crates/sc-mock` | Faux serveur de télémétrie pour développer sans le jeu |
| `app` | Interface desktop (egui) |
