Tableau de bord compagnon **non officiel** pour Star Citizen (API Telemetry 5.0).

## Installer

- **Windows** : télécharger `sc-telemetry-hub-windows-x64.zip`, l'extraire, lancer `sc-telemetry-hub.exe`.
  L'exécutable n'est pas signé : si SmartScreen s'affiche, « Informations complémentaires » puis « Exécuter quand même ».
- **macOS (Apple Silicon)** : `sc-telemetry-hub-macos-arm64.zip`, surtout utile pour la démo. L'app n'est pas notariée :
  au premier lancement, l'autoriser dans Réglages Système > Confidentialité et sécurité.

Ensuite, activer la télémétrie dans le jeu et copier la passphrase dans Paramètres : voir le [README](https://github.com/BeeNooZee/sc-telemetry-hub#activer-la-télémétrie-dans-le-jeu).

Pour essayer sans le jeu, depuis un terminal : `sc-telemetry-hub.exe --demo` (ajouter `--edge` pour l'écran Xeneon Edge).

## Limites

Première version, testée avec un simulateur mais pas encore avec le vrai jeu. Retours bienvenus dans les Issues.

Projet indépendant, ni approuvé ni pris en charge par RSI ou Cloud Imperium Games.
