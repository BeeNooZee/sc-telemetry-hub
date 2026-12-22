Tableau de bord compagnon **non officiel** pour Star Citizen (API Telemetry 5.0).

## Nouveautés de la 0.3.0

- **Écrans du réseau local** : « Mon hub » s'ouvre dans le navigateur d'un téléphone, d'une tablette ou d'un autre PC du même Wi-Fi, en scannant
  un QR code (Paramètres > Écrans). Désactivé au départ. Les actions depuis ces écrans demandent un second interrupteur.
  La liaison n'est pas chiffrée : à utiliser chez soi, pas sur un Wi-Fi public.
- **Page automatique** : une page du hub peut s'ouvrir toute seule selon la situation (à pied, EVA, posé, en vol, saut quantique).
- **Alertes vocales** : une voix de l'ordinateur dit le nom de l'alerte (Paramètres > Alertes).
- **Touches dangereuses** : autodestruction, éjection, sortie d'urgence et largage du cargo demandent un appui d'une seconde.
- **Statistiques** dans l'Historique : douze dernières semaines et vaisseaux comparés.

Mise à jour : remplacer l'ancien dossier par le nouveau ; les réglages et l'historique sont conservés.

Au premier partage, Windows demande une autorisation réseau : choisir « Réseaux privés » seulement.

*English: share your hub with any browser on your Wi-Fi (off by default, not encrypted, home networks only), hub pages that follow the situation,
spoken alerts, one-second press for dangerous actions, weekly statistics. English interface: Paramètres > Apparence > English.*

## Installer

- **Windows** : télécharger `sc-telemetry-hub-windows-x64.zip`, l'extraire, lancer `sc-telemetry-hub.exe`.
  L'exécutable n'est pas signé : si SmartScreen s'affiche, « Informations complémentaires » puis « Exécuter quand même ».
- **macOS (Apple Silicon)** : `sc-telemetry-hub-macos-arm64.zip`, surtout utile pour la démo. L'app n'est pas notariée :
  au premier lancement, l'autoriser dans Réglages Système > Confidentialité et sécurité.

Ensuite, activer la télémétrie dans le jeu et copier la passphrase dans Paramètres : voir le [README](https://github.com/BeeNooZee/sc-telemetry-hub#activer-la-télémétrie-dans-le-jeu).

Pour essayer sans le jeu, depuis un terminal : `sc-telemetry-hub.exe --demo` (ajouter `--edge` pour l'écran Xeneon Edge).

## Limites

Testée avec un simulateur, pas encore avec le vrai jeu ni sur un vrai Xeneon Edge. Retours bienvenus dans les Issues.

Projet indépendant, ni approuvé ni pris en charge par RSI ou Cloud Imperium Games.
