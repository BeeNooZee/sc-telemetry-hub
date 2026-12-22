Tableau de bord compagnon **non officiel** pour Star Citizen (API Telemetry 5.0).

## Nouveautés de la 0.2.0

- **Mon hub** : tes propres pages, avec informations, touches d'action et checklists côte à côte.
- **Checklists** : modèles liés au jeu ou listes à toi, avec des étapes cochées par la télémétrie.
- **Gains** : objectif aUEC avec temps restant estimé, gain par contrat.
- **Hangar** : une fiche par vaisseau. **Carnet de vol** : la chronologie de chaque session, depuis l'Historique.
- **Alertes programmables**, **thèmes de couleurs**, **interface en anglais** (Paramètres).
- Passage entre écran PC et Xeneon Edge avec F9 ou un bouton.
- Avis de nouvelle version : l'app demande à GitHub le numéro de la dernière version au démarrage (désactivable dans Paramètres).

Depuis la 0.1.0 : remplacer l'ancien dossier par le nouveau ; les réglages et l'historique sont conservés.

*English: custom hub pages, checklists, earnings goal, ship sheets, flight log, programmable alerts, themes and an English interface
(Paramètres > Apparence > English).*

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
