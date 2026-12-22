Tableau de bord compagnon **non officiel** pour Star Citizen (API Telemetry 5.0).

## Nouveautés de la 0.3.1

- **Assistant de connexion** : au premier lancement, il vérifie le jeu, sa télémétrie et la phrase secrète, puis dit quoi corriger.
  Il se rouvre depuis Paramètres > Aide, ou en cliquant sur l'état de la liaison quand elle ne marche pas.
- **Signaler un problème** (Paramètres > Signaler) : prépare un fichier texte à relire, puis à transmettre soi-même. L'app n'envoie rien.
  La phrase secrète, les codes, les noms et les adresses réseau en sont retirés.
- L'app garde un petit journal technique sur l'ordinateur (1 Mo au plus, les deux derniers lancements).
- Correction : un fichier de réglages abîmé n'est plus recopié dans les messages techniques.

Depuis la 0.3.0 : partage de « Mon hub » avec les appareils du même Wi-Fi (désactivé au départ, non chiffré, à utiliser chez soi), pages
automatiques, alertes vocales, appui d'une seconde sur les touches dangereuses, statistiques.

Mise à jour : remplacer l'ancien dossier par le nouveau ; les réglages et l'historique sont conservés.

*English: a connection assistant that says what to fix, and a problem report you read before sending it yourself.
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
