# SC Telemetry Hub

Application compagnon **Star Citizen** écrite en Rust, basée sur l'**API Telemetry officielle** introduite avec l'Alpha 5.0
([annonce RSI](https://robertsspaceindustries.com/en/comm-link/transmission/21500-Introducing-Telemetry-StarDeck),
[doc développeur](https://developers.robertsspaceindustries.com/resources/)).

Le client du jeu expose un serveur **gRPC local** (`127.0.0.1:2942`, service `sc.game.telemetry.v1.GameTelemetryService`)
qui envoie l'état du jeu environ 20 fois par seconde. SC Telemetry Hub s'y connecte et affiche tout ce que l'API expose.

> Projet communautaire **non officiel** et gratuit, ni approuvé ni pris en charge par RSI ou Cloud Imperium Games.

## Télécharger

Dernière version pour Windows et macOS : [page Releases](https://github.com/BeeNooZee/sc-telemetry-hub/releases/latest).

## Aperçu

| Tableau de bord | Vaisseau |
|---|---|
| ![Tableau de bord](docs/screenshots/01-dashboard.png) | ![Vaisseau](docs/screenshots/04-vehicle.png) |
| **Personnage** | **Journal** |
| ![Personnage](docs/screenshots/03-character.png) | ![Journal](docs/screenshots/11-journal.png) |
| **Mon hub** | **Checklists** |
| ![Mon hub](docs/screenshots/02-hub.png) | ![Checklists](docs/screenshots/06-checklists.png) |
| **Gains** | **Hangar** |
| ![Gains](docs/screenshots/08-earnings.png) | ![Hangar](docs/screenshots/10-hangar.png) |

### Mode Corsair Xeneon Edge (2560×720 tactile)

![HUD Xeneon Edge](docs/screenshots/edge-hud.png)
![Mon hub Xeneon Edge](docs/screenshots/edge-hub.png)
![Deck Xeneon Edge](docs/screenshots/edge-deck.png)

Change de mode à tout moment avec **F9** ou le bouton « Mode Xeneon Edge » / « Mode PC ». Le choix est conservé au lancement suivant.
La première fois, glisse la fenêtre sur le Xeneon puis **F11** / « Plein écran » : tant que l'app reste ouverte, chaque mode retrouve ensuite
son écran, sa taille et son plein écran. `--edge` force ce mode au lancement.
Onglets tactiles en haut, page **HUD** qui tient sur un seul écran, **Deck** de grosses touches pour les actions du jeu.

## Fonctionnalités

| Page | Contenu |
|---|---|
| Tableau de bord | Vue d'ensemble : vitals, position, vaisseau, économie, contrat suivi |
| **Mon hub** | Tes propres pages : modules d'information, touches d'action et checklists côte à côte, à déplacer et redimensionner |
| Personnage | Santé, oxygène, faim, soif, température, rythme cardiaque, gravité, pression, environnement, position complète, contrat |
| Vaisseau | Instruments de vol, compas, G-mètre, carburants H₂ et quantique, boost, annonciateurs, boucliers par face, coque, alimentation, IFCS, saut quantique (ETA, distance) |
| Armes | Preset, armes, contre-mesures, réglages, tourelle, retour de force |
| **Checklists** | Modèles liés au jeu ou listes écrites à la main ; les étapes AUTO se cochent grâce à la télémétrie |
| Session | aUEC gagnés et aUEC/h, morts, sauts quantiques, distance parcourue, temps à pied/en vol/en EVA, lieux visités, export JSON |
| **Gains** | Objectif aUEC avec temps restant estimé, solde dans le temps, gain par contrat, contrats les plus rentables. **Comparateur** : gain par heure, gain moyen et durée de chaque contrat ou donneur, jusqu'à trois côte à côte |
| Historique | Sessions passées conservées d'un lancement à l'autre : totaux, records, détail, et **carnet de vol** (chronologie) de chaque session. **Statistiques** : douze dernières semaines (gain, temps de jeu, contrats, morts) et vaisseaux comparés |
| **Hangar** | Une fiche par vaisseau : temps aux commandes, distance, vitesse et G max, sauts, atterrissages, morts |
| Journal | Événements dérivés (arrivées, juridictions, zone d'armistice, QT, dégâts, gains, CrimeStat, alertes vitales…) avec filtres |
| Actions | Liste et déclenchement des actions autorisées par le jeu (train d'atterrissage, lumières, ping…), favoris épinglés en tête |
| Performances | FPS, temps de frame, VRAM, ping, perte de paquets, FPS serveur, shard |
| Paramètres | Liaison, préférences, thèmes, langue (français / anglais), alertes programmables, mises à jour, aide à l'activation |

### Mon hub

Bouton **Modifier** : toucher un module pour le régler (largeur, hauteur, ordre), le glisser pour le déplacer, en ajouter depuis la liste
« Informations / Checklists / Actions ». Jusqu'à 8 pages. Rien n'est envoyé au jeu pendant la modification ; ensuite, un appui = une action.

- **Page automatique** : le bouton « Auto » du mode Modifier associe une page à une situation (à pied, EVA, posé, en vol, saut quantique).
  Le hub l'ouvre quand la situation change. Seul l'affichage change, aucune action n'est envoyée.
- **Actions dangereuses** (autodestruction, éjection, sortie d'urgence, largage du cargo) : il faut maintenir la touche une seconde.

### Écrans du réseau local

Paramètres > **Écrans** partage « Mon hub » avec tout appareil du même réseau qui a un navigateur : téléphone, tablette, autre PC. Rien à installer,
il suffit de scanner le QR code (ou d'ouvrir l'adresse et d'entrer le code).

- Désactivé au départ. Les actions depuis ces écrans demandent un second interrupteur et se limitent aux touches placées sur le hub.
- **Une page par écran** : le bouton « Page libre » / « Page fixe » de l'écran, ou la liste dans Paramètres > Écrans, garde une page sur cet écran
  (la tablette sur le vaisseau, le téléphone sur la checklist). Un écran libre suit les pages automatiques.
- Seules les adresses d'un réseau privé sont acceptées, et chaque écran doit connaître le code. « Changer le code » déconnecte tout le monde.
- La liaison n'est **pas chiffrée** : à utiliser chez soi, pas sur un Wi-Fi public. Sous Windows, autoriser l'app sur les réseaux privés seulement.
- Port 2950 (`remote_port` dans la configuration).

### Checklists

- Huit modèles liés au jeu (départ, saut quantique, atterrissage, combat, EVA, livraison, minage, forme du pilote), tous modifiables.
- Ou une liste à toi, avec des étapes à cocher à la main et des étapes AUTO choisies parmi 36 états du jeu (moteurs allumés, train rentré…).
- Une checklist ne fait que se cocher : elle n'envoie jamais rien au jeu.

### Alertes en jeu

Affichées par-dessus toutes les pages, avec un son généré (désactivable). Chaque alerte s'active et son seuil se règle dans
Paramètres > Alertes. Réglages d'origine :

- **critiques** : missile en approche, coque < 25 %, oxygène < 25 %, santé < 30 % ; elles restent jusqu'au retour à la normale ;
- **attention** : boucliers < 25 %, hydrogène ou carburant quantique < 15 %, température corporelle, radiations, hausse du CrimeStat ; elles se masquent après 8 s ;
- **désactivées au départ** : altitude basse train rentré, accélération forte, faim, soif, contrat bientôt expiré.

Toucher une alerte la masque jusqu'à la prochaine fois. **Alertes vocales** (désactivées au départ) : une voix de l'ordinateur dit le nom de l'alerte,
sous Windows et macOS.

### Historique et favoris

- Une session d'au moins une minute est ajoutée à `history.jsonl` (dossier de données de l'app) à la fermeture, à la réinitialisation, ou quand
  la télémétrie revient après plus de 30 min. Elle est aussi sauvegardée chaque minute, et récupérée au lancement suivant après un plantage.
- Deck : bouton **Favoris**, puis toucher les actions à épingler (rien n'est envoyé au jeu), puis **Terminer**. Page Actions : cliquer sur l'étoile.

### Assistant de connexion et rapport de problème

- Au premier lancement, un **assistant** vérifie que le jeu est lancé, que sa télémétrie répond, que la phrase secrète est acceptée et que les
  données arrivent, puis dit quoi faire. Il se rouvre en cliquant sur l'état de la liaison (en haut) ou depuis Paramètres > Aide.
  Il ne modifie aucun fichier du jeu. La détection du jeu lancé n'existe que sous Windows.
- Paramètres > **Signaler** prépare un fichier texte dans le dossier Téléchargements : version, système, état de la liaison, journal technique et
  dernière erreur interne. Il s'affiche en entier avant d'être transmis, et l'app n'envoie rien. La phrase secrète, le code des écrans, le nom du
  joueur, le nom d'utilisateur de l'ordinateur et les adresses réseau en sont retirés.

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

## Données et confidentialité

- L'app lit uniquement la télémétrie que le jeu expose sur ta machine. Aucune donnée de jeu ou personnelle n'est envoyée sur Internet.
- Seul accès à Internet : au démarrage, l'app demande à GitHub le numéro de la dernière version (GitHub voit donc ton adresse IP, comme pour
  toute visite). Désactivable dans Paramètres > Général. Rien n'est téléchargé ni installé automatiquement.
- Si « Écrans du réseau local » est activé, le contenu de Mon hub est envoyé aux appareils associés de ton réseau privé, et nulle part ailleurs.
- Elle stocke en local, sans chiffrement : la configuration (dont la passphrase, le code des écrans, leur nom et leur page), le journal, l'historique des sessions, les checklists
  et un journal technique (1 Mo au plus, les deux derniers lancements).
  Le journal se désactive dans Paramètres ; pour tout effacer, supprime le dossier `sc-telemetry-hub` des données d'application.
- Une action n'est envoyée au jeu que lorsque tu appuies dessus. Aucune automatisation.
- Question ou problème : [Issues](https://github.com/BeeNooZee/sc-telemetry-hub/issues).

## Compiler et lancer

```sh
cargo run --release -p sc-telemetry-hub           # connexion au jeu
cargo run --release -p sc-telemetry-hub -- --demo # jeu simulé intégré (pas besoin de Star Citizen)
cargo run --release -p sc-telemetry-hub -- --edge # disposition Corsair Xeneon Edge (combinable avec --demo)
cargo run --release -p sc-mock                    # faux serveur seul sur 127.0.0.1:2942 (passphrase: dev-passphrase)
cargo run -p sc-telemetry-hub --example screens       # démo sans fenêtre, partagée sur le réseau local (port 2950)
cargo test --workspace

# Captures de toutes les pages hors écran (simulateur, 175 s de session)
cargo run -p sc-telemetry-hub --example screenshot -- docs/screenshots 175
cargo run -p sc-telemetry-hub --example screenshot -- docs/screenshots 175 0 edge   # disposition Xeneon Edge
```

Sous Linux, le son demande les en-têtes ALSA (`libasound2-dev`).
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
- Le jeu n'annonce pas le paiement des contrats : le gain retenu est la hausse du solde juste après la fin du contrat suivi.
  Sa durée est le temps pendant lequel il était suivi dans le mobiGlas.
- Testée avec un simulateur, pas encore avec le vrai jeu.
- Projet communautaire non affilié à Cloud Imperium Games.

## Licences

Les fichiers `.proto` de `crates/sc-proto/proto` viennent, sans modification, de [cig-oss/sc-stardeck-plugin](https://github.com/cig-oss/sc-stardeck-plugin)
et restent sous la [licence développeur Star Citizen de RSI](crates/sc-proto/LICENSE-RSI.txt), qui impose un usage gratuit et non commercial.
Les polices sont sous licence SIL OFL (`app/assets/fonts`).
