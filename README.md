# Deezer Discord RPC en Rust · 0.2.0

L’application ouvre le lecteur web officiel de Deezer dans WebView2 sous Windows x64. Elle peut afficher le morceau en cours dans Discord, avec sa pochette et sa progression. Le partage est désactivé par défaut.

Depuis les sources, [compilez l’application avec Cargo](#compilation). Si vous avez déjà l’archive Windows, suivez les étapes ci-dessous.

## Premier lancement sous Windows

1. Placez l’exécutable dans un dossier durable avant d’activer le lancement automatique. Si une version antérieure est ouverte, choisissez **Quitter** dans le menu de notification avant de la remplacer.
2. Lancez `deezer-discord-rpc.exe` et connectez-vous sur la page Deezer avec votre adresse e-mail. Les fenêtres de connexion externes sont bloquées.
3. Faites un clic droit sur l’icône Deezer près de l’horloge, puis ouvrez **Réglages et aperçu Discord**. Les modifications demandent un clic sur **Enregistrer**, sauf le démarrage Windows et les commandes immédiates comme la suspension et l’effacement du journal.
4. Si vous voulez publier vos écoutes, ouvrez Discord sur le bureau, activez **Partager mon écoute** et lancez un morceau. Vérifiez aussi l’autorisation d’afficher votre activité dans Discord.

Sur un profil neuf, le partage, la restauration, le démarrage automatique et la recherche de paroles en ligne sont désactivés. Les réglages de la version Rust précédente restent utilisables. Fermer la fenêtre principale laisse par défaut le lecteur en arrière-plan. Un clic gauche sur l’icône la réaffiche. Choisissez **Quitter** pour arrêter l’application. En cas d’échec du chargement, utilisez **Navigation → Recharger Deezer**.

## Présence Discord

- L’aperçu utilise le formatage de l’activité Discord. Sans morceau disponible ou si le partage est désactivé ou suspendu, il montre le morceau fictif *Nuit claire* de Lou Rivage. Il ne publie jamais cet exemple. Le client Discord peut afficher le nom, les liens ou les boutons différemment.
- Choisissez le nom de l’activité ou sélectionnez **Personnalisé**. Utilisez `{titre}`, `{artiste}` et `{album}` dans les textes. Les deux lignes et le texte de la pochette sont facultatifs. Rust limite chaque texte rendu à 128 octets UTF-8.
- Vous pouvez masquer la pochette, la progression et les liens sur les textes. Les deux boutons sont indépendants. Choisissez une destination Deezer et un libellé de 32 caractères maximum. Les liens indisponibles pour un morceau sont omis.
- Les filtres permettent d’exclure des podcasts, radios, fichiers importés ou mots présents dans le titre, le nom de l’artiste ou l’album. Saisissez une expression par ligne. Le délai de 0 à 60 secondes commence lorsque l’application détecte la lecture. Une pause ou un changement de morceau le réinitialise.
- **Suspendre le partage** demande le retrait immédiat de l’activité jusqu’à la reprise ou au redémarrage. Désactivez **Partager mon écoute** et enregistrez pour un arrêt persistant. Les fenêtres flottantes et la restauration peuvent continuer à lire les métadonnées localement.

## Confidentialité

Le **Centre de confidentialité** présente les blocages de ressources observés par le filtre du lecteur Windows. Il indique l’heure locale, le domaine ou une adresse masquée et le motif. Le total compte les blocages depuis le lancement ou le dernier effacement. Seules les 100 entrées les plus récentes restent en mémoire. Le journal ne stocke ni chemins ni paramètres de requête. Il ne constitue pas un relevé de tout le trafic de la machine.

Le blocage des traceurs connus est actif par défaut. Le désactiver ne supprime pas les restrictions de sécurité. Le journal n’affiche pas les commandes Discord, les pochettes des fenêtres locales ou les recherches de paroles autorisées.

## Windows, mini-lecteur et paroles

- Sous **Application**, **Lancer avec Windows** inscrit le chemin entre guillemets de l’exécutable courant dans la clé `Run` de l’utilisateur. Le réglage est immédiat. Désactivez-le avant de déplacer le fichier, puis réactivez-le à son nouvel emplacement.
- Survolez l’icône de la fenêtre principale dans la barre des tâches pour accéder à **Précédent**, **Lecture / Pause** et **Suivant**. Le menu de notification propose les mêmes commandes. Quand la lecture de métadonnées est désactivée, le bouton central conserve son rôle de bascule.
- Ouvrez **Mini-lecteur** ou **Paroles synchronisées** depuis l’icône de notification ou l’onglet **Application**. Ces fenêtres restent au premier plan et sont libérées à leur fermeture. Les pochettes disponibles sont chargées depuis `e-cdns-images.dzcdn.net`.
- Lancez un morceau, puis choisissez **Ouvrir un LRC** pour charger des paroles horodatées en UTF-8, jusqu’à 256 Kio. Les marqueurs du type `[01:23.45]`, les horodatages multiples et le décalage LRC sont pris en charge. Corrigez la synchronisation par pas de 0,5 s. Le fichier reste local et doit être choisi à nouveau après un changement de morceau.
- La recherche sur [LRCLIB](https://lrclib.net/docs) est facultative et limitée à la fenêtre ouverte. L’activer envoie le titre, l’artiste, l’album et la durée des morceaux publics identifiables à ce service. Les exclusions Discord concernent uniquement Discord. Les paroles synchronisées ne sont pas disponibles pour tous les morceaux. La fermeture de la fenêtre désactive la recherche.

## Restauration et performances

**Application → Restaurer la dernière session** conserve la dernière page Deezer compatible, l’identifiant du dernier morceau public et sa position en secondes dans les préférences locales. L’enregistrement intervient lors de la sauvegarde et à la fermeture normale de l’application. Les pages de connexion, les recherches et les paramètres d’URL sont exclus. Désactiver cette option et enregistrer efface le marque-page.

Au lancement, l’application rouvre la page compatible ou, à défaut, le morceau. **Ouvrir le dernier morceau** donne aussi accès à sa page depuis les réglages. La lecture reste manuelle. Si le même morceau démarre au début, l’application tente de retrouver la position mémorisée à partir de cinq secondes, selon les fonctions du lecteur Deezer. La file d’attente complète n’est pas reproduite.

Le lecteur n’est interrogé que sur la page de lecture lorsque le partage, la restauration ou une fenêtre flottante en a besoin. L’intervalle est de 2 s en lecture et 3 s au repos, ou 1,2 s avec une fenêtre flottante. Les paroles suivent l’horloge locale entre deux relevés. Quand la fenêtre principale est réduite ou masquée, l’application demande à WebView2 de réduire son usage mémoire. La consommation réelle dépend de la page, du moteur et des fenêtres ouvertes.

## Données et limites

- Aucune vérification de version, aucun téléchargement de binaire et aucun mécanisme d’installation automatique. Pour changer de version, quittez le programme puis remplacez l’exécutable à partir d’une compilation de confiance.
- L’application autorise la navigation principale en HTTPS sur `deezer.com`, `www.deezer.com`, `account.deezer.com` et `connect.deezer.com`. Le site charge ses propres ressources distantes. Sous Windows, le filtre WebView2 refuse les requêtes interceptées vers les domaines GitHub listés dans `rust/policy.rs`, même si le filtrage des traceurs est désactivé. La liste de traceurs est limitée.
- Aucun gestionnaire de commandes natives n’est exposé à la page Deezer. Les fenêtres de réglages et de lecture utilisent leurs propres documents intégrés avec des commandes limitées et un profil séparé. Les permissions demandées, nouvelles fenêtres et téléchargements sont refusés. Les restrictions propres à Windows sont installées avant la première navigation, conformément aux [recommandations de Microsoft pour WebView2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/security).
- Sous Windows, les préférences résident dans `%LOCALAPPDATA%\DeezerDiscordRPC-Rust\data\settings.json`. Le profil `webview` voisin peut conserver les cookies de session de Deezer. Si le fichier de préférences est illisible, l’application le sauvegarde sous un autre nom et rétablit les réglages par défaut.
- Un script intégré lit les données de `dzPlayer` sur `www.deezer.com` à la demande. Les informations disponibles incluent titre, artistes, album, pochette, durée et liens. Les écoutes incluent potentiellement des fichiers personnels, des radios et des podcasts. L’interface interne de Deezer peut changer.
- Rust vérifie les valeurs puis construit les liens à partir d’identifiants. Il communique avec le client Discord via le [protocole RPC local](https://docs.discord.com/developers/topics/rpc). Discord peut rendre cette activité visible à d’autres personnes. L’application demande son retrait lorsque la lecture s’arrête ou que les données expirent. Si Discord est indisponible, le retrait immédiat ne peut pas être garanti.
- Depuis la version 0.1.1, le retrait de l’activité est prioritaire même si la publication précédente attend encore une réponse. L’application écarte les métadonnées si le lecteur met quatre secondes ou plus à répondre.
- Sous Windows, le processus qui reçoit les écoutes doit appartenir à la même session de connexion et porter un nom reconnu (`Discord.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`, `DiscordDevelopment.exe` ou `Vesktop.exe`). Les clients renommés ou exécutés dans une autre session peuvent rester déconnectés. Cette vérification ne certifie pas la signature de l’éditeur.
- Le filtrage des ressources Windows bloque aussi les adresses IP littérales, les noms sans point et les suffixes locaux listés dans `rust/policy.rs`. Il ne contrôle pas les adresses obtenues après résolution DNS.
- La cible vérifiée est Windows x64. Le code comporte des chemins Linux et macOS non validés. Le filtrage des sous-ressources de WebView2 est spécifique à Windows. Les raccourcis de lecture sont dans le menu de notification.

## Compilation

Utilisez Rust stable avec Cargo. Sur Windows, la compilation a été vérifiée avec Rust 1.100.1, la cible MSVC x64, les outils de compilation Visual C++, le SDK Windows et un moteur WebView2 récent.

```powershell
cargo build --release --locked
.\target\release\deezer-discord-rpc.exe
```

Lancez ces commandes à la racine du dépôt. Cargo télécharge les dépendances lors de la première compilation. Une fois le cache rempli, ajoutez `--offline` pour compiler hors ligne.

Le binaire embarque les icônes de `rust/assets/`, les fenêtres de `rust/ui/` et le script `rust/player.js` qui lit les métadonnées Deezer. Vous pouvez déplacer l’exécutable seul.

## Vérification

```powershell
cargo fmt --all -- --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked
```

Le test `local_panels` vérifie les trois fenêtres WebView2 sur des données fictives, dont un fichier LRC en mémoire et une réponse LRCLIB simulée. Le test `deezer_login_page` ouvre une fenêtre masquée, initialise l’icône, vérifie les restrictions du moteur et charge le formulaire public de Deezer dans un profil temporaire. Il utilise un morceau fictif et ne se connecte à aucun compte.

```powershell
cargo test --release --locked panels::tests::local_panels -- --ignored
cargo test --release --locked app::tests::deezer_login_page -- --ignored
```

Pour une vérification de bout en bout avec des comptes réels, contrôlez le titre, la pochette et le temps restant, puis testez la pause, la reprise, le changement de piste, la suspension du partage et un redémarrage de Discord.

## Licence

Licence MIT, voir [LICENSE](LICENSE). Les icônes et l’identifiant public de l’application Discord proviennent du [projet d’origine de CuteTenshii et de ses contributeurs](https://github.com/CuteTenshii/deezer-discord-rpc).
