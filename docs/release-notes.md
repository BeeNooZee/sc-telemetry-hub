Tableau de bord compagnon **non officiel** pour Star Citizen (API Telemetry 5.0).

## Nouveautés de la 0.4.0

- **Comparateur de contrats** (Gains > Comparateur) : gain par heure, gain moyen et durée de chaque contrat ou donneur, jusqu'à trois côte à côte.
  Le gain est la hausse du solde juste après la fin du contrat ; la durée, le temps pendant lequel il était suivi dans le mobiGlas.
- **Une page par écran** : chaque tablette, téléphone ou PC du réseau local peut garder sa propre page de « Mon hub ».
  Bouton « Page libre » / « Page fixe » sur l'écran, ou liste dans Paramètres > Écrans.
- Correction : un contrat refait dans la même session n'était compté qu'une fois.
- Correction : le temps passé sur un contrat était perdu quand on en suivait un autre entre-temps.

Depuis la 0.3.1 : assistant de connexion et rapport de problème à relire avant de le transmettre soi-même.

Mise à jour : remplacer l'ancien dossier par le nouveau ; les réglages et l'historique sont conservés.

*English: a contract comparison (Gains > Comparateur) and one page per local network screen. Contracts done several times in a session are now all counted.
English interface: Paramètres > Apparence > English, or the button at the top of the assistant.*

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
