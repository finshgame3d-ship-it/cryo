# Cryo

[English](README.md) · **Français**

Logiciel libre pour l'écran LCD des watercoolings AIO, écrit en Rust pour consommer un
minimum de ressources. Remplace TRCC. Interface en français ou en anglais.

<p align="center">
  <img src="assets/captures/accueil-fr.png" width="49%" alt="Accueil : aperçu en direct de l'écran de l'AIO et capteurs">
  <img src="assets/captures/rgb-fr.png" width="49%" alt="Page RGB : la toile avec tous les appareils et leurs LED">
  <img src="assets/captures/ventilateurs-fr.png" width="49%" alt="Page Ventilateurs : éditeur de courbe">
</p>
<p align="center">
  <img src="assets/captures/bibliotheque-fr.png" width="32%" alt="Bibliothèque de thèmes">
  <img src="assets/captures/editeur-fr.png" width="32%" alt="Éditeur de thèmes">
  <img src="assets/captures/themes-rgb-fr.png" width="32%" alt="Thèmes d'écran qui suivent l'éclairage du PC">
</p>

## Écrans pris en charge

| Famille | Modèles | Protocole repris de |
|---|---|---|
| **AIO** | Thermalright (toutes les familles LCD : HID, HID « type 3 », USB bulk, SCSI), Lian Li HydroShift LCD, Galahad II LCD / Vision, HydroShift II LCD Circle / Square / OLED Curve, capuchon Corsair iCUE Elite LCD, XC7 Elite LCD, Nautilus LCD | thermalright-trcc-linux, lian-li-linux, OpenLinkHub |
| **Ventilateurs à écran** | Lian Li UNI FAN TL LCD, SL V3 LCD, TL V2 LCD, TL Flex LCD, SL Infinity Flex LCD | lian-li-linux |
| **Écrans de boîtier et USB** | Thermalright Trofeo Vision 9.16 (LY), Lian Li Universal Screen 8.8", Vision 9.2", Lancool 207 Digital, Turing Smart Screen 3,5" / UsbMonitor 3,5" 5" 7", XuanFang 3,5" | lian-li-linux, turing-smart-screen-python |

Seul le Thermalright Frozen Warframe (0416:5302) est testé sur du vrai matériel ; les autres
sont « À l'essai » jusqu'à ce que quelqu'un les confirme (ouvre une issue !). Les NZXT Kraken
sont listés mais pas encore gérés : les projets libres savent seulement écrire dans leur
mémoire flash, qui s'userait avec des images en direct. Liste complète : **Paramètres ›
Écrans compatibles**.

## Installer

Télécharge `Cryo-<version>-installation.exe` dans les
[Releases](https://github.com/finshgame3d-ship-it/cryo/releases) et lance-le : installation
pour toi seul (sans droits administrateur) ou pour tout le PC, raccourci dans le menu
Démarrer, désinstallation dans « Applications installées ». Tes thèmes et réglages
(`%APPDATA%\Cryo`) sont gardés à la désinstallation.

### Construire l'installateur

```
powershell -ExecutionPolicy Bypass -File installateur\construire.ps1
```

Le script ferme Cryo, compile `cryo.exe`, construit l'auxiliaire des capteurs s'il manque,
installe Inno Setup avec winget s'il manque, puis crée
`installateur\sortie\Cryo-<version>-installation.exe`.

Le logo (`assets/cryo.ico`) est intégré à `cryo.exe` à la compilation (il faut le SDK
Windows, installé avec les Visual Studio Build Tools ; sans lui, Cryo se compile quand même,
sans logo).

## État : étape 5 / 8 — l'interface

- `crates/cryo-core` : protocole de l'écran HID 0416:5302 (Frozen Warframe, PM=51),
  encodage RGB565 tourné, trames, poignée de main, détection des programmes en conflit,
  registre des écrans Thermalright connus, faux écran pour les tests.
- `crates/cryo-rendu` : moteur de rendu — thèmes JSON (fond + calques), panneaux arrondis,
  anneaux et barres de capteurs avec seuils de couleur, texte, heure et date en français,
  superpositions PNG, fonds image / GIF / vidéo pré-calculés (`.cryoanim`, lus depuis le
  disque : la RAM ne dépend pas de la durée de la vidéo).
- `crates/cryo` : **cryo.exe** — le service (affiche le thème en continu, lit les capteurs,
  se reconnecte seul, attend si TRCC est ouvert) **et l'interface** (Slint) : accueil avec
  aperçu en direct, éditeur de thèmes glisser-déposer, bibliothèque, recherche de GIF (KLIPY),
  paramètres. Fenêtre fermée = Cryo reste près de l'horloge et la mémoire de la fenêtre est
  rendue.
- `crates/cryo-test` : outil de test matériel (mires, thèmes, conversion de vidéos).
- `outils/capteurs` : auxiliaire `cryo-capteurs.exe` (C#, LibreHardwareMonitor) qui lit
  températures, charges, fréquences, ventilateurs et pompe.
- `assets/themes/givre` : thème exemple.

Les trames sont identiques, octet pour octet, à celles du prototype Python *Vitrail*
validé sur le vrai écran (test `trames_identiques_au_prototype_valide_sur_materiel`).

## Compiler (Windows)

1. Installer Rust : https://rustup.rs
2. Dans ce dossier :
   ```
   cargo build --release
   target\release\cryo-test.exe --mire grille
   ```

## Lancer Cryo

```
cargo build --release
target\release\cryo.exe
```

La fenêtre s'ouvre, et une icône apparaît près de l'horloge (clic : rouvrir la fenêtre,
clic droit : menu). Fermer la fenêtre ne quitte pas Cryo (menu de l'icône › Quitter). Relancer
`cryo.exe` alors qu'il tourne déjà rouvre simplement sa fenêtre. Réglages, journal et thèmes :
`%APPDATA%\Cryo` (`config.json`, `cryo.log`, `themes\`). Pour ajouter un thème, copie son
dossier dans `themes\` : il apparaît dans le menu en quelques secondes.

**Démarrer avec Windows** (menu de l'icône) crée une tâche planifiée « autorisations
maximales » : Cryo démarre à l'ouverture de session **en administrateur, sans fenêtre
d'autorisation** (une seule confirmation, au moment de cocher l'option). Les températures CPU
et les ventilateurs demandent ces droits.

## Interface

- **Accueil** : aperçu en direct de l'écran, état, capteurs, luminosité, orientation, pause.
- **Éditeur** : bouton **Ajouter un élément** (galerie expliquée : heure, date, horloge pixel,
  texte, texte terminal, jauge ronde / en barre / verticale, valeur seule, cœurs du CPU, cadre,
  image). **Sélection multiple** (Ctrl+clic dans la liste ou sur l'aperçu), **groupes**
  (Ctrl+G / Ctrl+Maj+G : un clic sur un membre prend tout le groupe), Suppr ou Retour arrière
  partout dans l'éditeur (sauf en écrivant dans un champ), Ctrl+D pour dupliquer. Glisser sur le canevas avec **aimant** (centre et bords de l'écran, bords et
  centres des autres calques, repères roses), **poignées aux coins** pour changer la taille
  (Maj = garder les proportions), boutons d'alignement (gauche, centre, droite, haut, milieu,
  bas, centré), flèches (Maj = ×10), Suppr, Ctrl+Z / Ctrl+Y / Ctrl+S, propriétés du calque ou
  du fond, sélecteur de couleur avec pipette. Aperçu dessiné en 3× : net même agrandi.
  Polices : Normale, Grasse, **Mono** (terminal, dessins ASCII) et **Pixel** (grosses cases).
  Textes sur plusieurs lignes avec variables : `{cpu.temperature}`, `{cpu.charge:1}`,
  `{heure:HH:mm}`. Widgets « Plus… » : colonne verticale, cœurs du processeur façon spectre,
  horloge pixel, texte terminal. Panneaux avec contour fin.
  « Afficher sur l'écran » enregistre et envoie le thème à l'écran.
- **Barre latérale** : bouton « « » à côté du logo pour ne garder que les icônes ;
  Paramètres en bas.
- **Bibliothèque** : 11 thèmes fournis (Givre, Néon, Minimal, Tableau de bord, Aurore, Braise,
  Colonne en portrait, et dans le style « terminal » : Pixel, Terminal, Spectre, Fenêtres), afficher, modifier, dupliquer, supprimer, import d'une vidéo, d'un GIF
  ou d'une image (un thème est créé : le média devient un **calque redimensionnable** —
  poignées aux coins dans l'éditeur, déjà sélectionné à l'ouverture — avec la **mise en page** choisie : GIF seul,
  Horloge, Températures, Terminal), recherche de GIF KLIPY avec aperçu animé au survol. **Partage** : bouton sur chaque thème
  ou « Partager tout » → fichier `.cryo` (archive zip avec images et animations), à
  rouvrir avec « Importer ».
- **Paramètres** : apparence (Acrylique = fenêtre translucide qui laisse voir les fenêtres
  derrière, opacité réglable, flou Aucun / Léger / Moyen / Fort des **fenêtres derrière**
  ou du **fond d'écran**, Cryo restant visible dans les enregistrements et partages d'écran :
  Loupe de Windows (flou réglable) ; sinon Acrylique de Windows 11 (force fixe) ; sous
  Windows 10, capture classique qui passe au fond d'écran quand OBS, Streamlabs… tournent ; Mica ; Sombre ; Noir ; Clair), couleur d'accent
  (couleur de Windows ou personnalisée : préréglages, code #rrggbb, sélecteur, pipette à
  l'écran), **CSS personnalisé** (`%APPDATA%\Cryo\interface.css`, voir plus bas), démarrage
  avec Windows, liste des **écrans compatibles**, **toujours ouvrir en administrateur** (tâche planifiée « Cryo (administrateur) »
  lancée sans fenêtre UAC), images par seconde, capteurs.

### Palettes de couleurs

Dans l'éditeur (calque « Fond ») : « Palette de couleurs » recolore tout le thème (bleu,
vert, orange… ou ta couleur avec la pipette / un code). Dans la bibliothèque, le bouton
palette d'un thème en crée une copie dans la couleur choisie. Les gris et les couleurs
d'alerte ne changent pas.

### Musique en cours

Cryo lit la musique qui joue (Spotify, Deezer, Apple Music, navigateurs, VLC…) dans les
contrôles média de Windows, sans compte ni clé. Dans l'éditeur : « Ajouter un élément ›
Musique en cours », ou dans n'importe quel texte : `{musique.titre}`, `{musique.artiste}`,
`{musique.album}`, `{musique.appli}`, `{musique.etat}`, `{musique.temps}`, `{musique.duree}` ;
capteur `musique.progression` (0-100) pour une barre ou un anneau. `{musique.titre:22}` coupe
le texte à 22 caractères. La **vidéo** est séparée : `{video.titre}`, `{video.chaine}`,
`{video.appli}`, `{video.temps}`, `{video.duree}`, capteur `video.progression`.
Thèmes fournis : Musique · Spotify, Deezer, YouTube Music, Statut Discord, Terminal ;
Vidéo · Cinéma, YouTube. La **pochette** de l'album (ou la miniature de la vidéo) est un
calque « Image en direct » (`musique.pochette`, `video.pochette`). Les navigateurs annoncent
toutes leurs vidéos comme de la musique : Cryo les range en vidéo, sauf les pages qui donnent
un album (YouTube Music, Deezer web…).

### Vocal Discord

Paramètres › Connexions › **Vocal Discord**. Cryo parle au Discord ouvert sur le PC comme
l'overlay officiel **StreamKit** : la première fois, Discord demande d'autoriser « StreamKit »
(accepte). Le jeton est gardé dans `%APPDATA%\Cryo\discord.json` (rien n'est envoyé ailleurs
que chez Discord) ; « Oublier l'autorisation » le supprime. Calque « Ajouter un élément ›
Vocal Discord » : avatars du salon, **anneau vert** autour de qui parle, point rouge si muet.
Disposition en grille ou en liste. Variables : `{discord.salon}`, `{discord.nombre}`.
Thèmes fournis : Discord · Vocal, Liste, Terminal, Néon, Vocal et musique.

### Fond aux couleurs de la pochette

Éditeur › Fond › Type « Couleurs de la pochette » : le fond prend la couleur dominante de la
pochette en cours (dégradé, façon Spotify) ou la pochette elle-même, floutée. Thèmes fournis :
Musique · Spotify, Musique · Pochette floue.

### Bibliothèque

Filtres : Tous, Capteurs, Musique, Vidéo, Discord, Terminal, Mes thèmes (devinés d'après ce
que le thème affiche).

### Recherche de GIF (KLIPY)

Tenor a fermé son API aux applications le 30 juin 2026 : Cryo utilise KLIPY, avec **une seule
clé pour tous les utilisateurs**, intégrée au moment de la compilation. Elle n'est jamais dans
le dépôt git :

1. crée une clé gratuite sur <https://partner.klipy.com> ;
2. colle-la seule dans un fichier `cle-klipy.txt` à la racine du projet (ignoré par git),
   ou dans la variable d'environnement `CRYO_CLE_KLIPY` ;
3. `cargo build --release`.

Sans clé, l'onglet GIF explique comment l'ajouter ; l'import d'un GIF local marche toujours.
Note : une clé intégrée à un programme peut en être extraite ; si la version publique est
beaucoup utilisée, il faudra un petit serveur relais.

### CSS personnalisé

Comme userChrome.css dans Zen. Un sous-ensemble de CSS, appliqué en direct (aussi quand le
fichier est modifié dans un autre éditeur) :

```css
:root {
  --accent: #ff4fd8;            /* --accent-texte, --texte, --texte-secondaire */
  --fond: rgba(10, 12, 18, .5); /* couleur ou linear-gradient(angle, c1, c2) */
  --carte: rgba(255, 255, 255, .06);  /* --bordure, --champ */
  --rayon: 18px;                /* --rayon-petit */
  --police: "Segoe UI Variable Display";
}
.barre-laterale { background: linear-gradient(180deg, #ff4fd830, transparent); }
```

Sélecteurs reconnus : `:root` (variables), `body`, `.barre-laterale`, `.carte`,
`.bouton-principal`, `.bouton`, `.champ`. Les lignes non comprises sont signalées avec leur
numéro.

## RGB

Cryo pilote le RGB de tout le PC (carte mère, RAM, carte graphique, ventilateurs, clavier, souris…) via [OpenRGB](https://openrgb.org).

1. Rien à installer : l'installateur de Cryo embarque le moteur RGB (OpenRGB, GPL-2, sans modification) et Cryo le lance en arrière-plan, sans fenêtre. Il propose aussi le pilote PawnIO, nécessaire pour la RAM et certaines cartes mères.
2. Page **RGB** → active l'interrupteur.
3. Glisse tes appareils sur la toile comme ils sont dans ton boîtier, puis choisis un effet : unie, respiration, cycle ou vague arc-en-ciel, dégradé, spirale, étoiles, feu, ondulation, balayage, aurore boréale, plasma, pluie, néon, température CPU, écran ambiant (façon Ambilight) ou couleur de la pochette.

Comme dans SignalRGB, l'effet remplit toute la toile et chaque appareil y est dessiné
(ventilateur, pompe d'AIO, barrette de RAM, carte graphique, clavier, souris…) avec ses LED
allumées en direct. Chaque connecteur ARGB de la carte mère est un élément à part : choisis
sa forme, le nombre de ventilateurs chaînés et son nombre de LED (c'est ainsi qu'apparaissent
l'AIO et les ventilateurs du boîtier branchés sur la carte mère). Une souris vue deux fois
(filaire + dongle sans fil) ne compte qu'une fois. Chaque appareil peut être éteint, ou rester
seul allumé avec **Seul**. Les thèmes d'écran **RGB** reprennent l'effet en direct sur l'écran
de l'AIO.

Quelques appareils que le moteur RGB ne connaît pas sont pilotés par Cryo lui-même : le clavier Corsair K65 RGB MINI (toutes révisions, dont 1B1C:1BBD ; protocole repris d'OpenLinkHub, GPL-3 ; « À l'essai ») et les claviers QMK / VIA branchés en câble, comme le Royal Kludge R75 (une couleur pour tout le clavier ; « À l'essai »).

**Couleur au démarrage.** Dans le panneau des couleurs, l'onglet **Démarrage** choisit la couleur que gardent les appareils quand Cryo ne tourne pas. **Enregistrer dans les appareils** l'écrit dans ceux qui ont une mémoire (carte mère et ses connecteurs ARGB quand c'est possible, claviers VIA…) : le PC s'allume de cette couleur dès la mise sous tension. Avec **Automatique**, Cryo l'enregistre à chaque changement et remet tous les appareils dessus quand il se ferme. Cryo indique quels appareils l'ont gardée et lesquels ne peuvent pas.

## Ventilateurs

La page **Ventilateurs** marche comme Fan Control : des **courbes** (graphique à points, linéaire, fixe, mélange de plusieurs courbes en max / min / moyenne / somme, synchro sur un autre ventilateur) donnent une vitesse selon une température, avec hystérésis et temps de réponse ; chaque **contrôle** (un ventilateur que LibreHardwareMonitor sait régler : connecteurs de la carte mère, ventilateur du GPU…) suit une courbe avec sa propre montée / descente progressive, sa vitesse minimale (ou l'arrêt), sa vitesse de démarrage et son décalage. Cryo vérifie que le matériel applique vraiment la vitesse et prévient sinon (mode du connecteur dans le BIOS, ventilateur des cartes AMD). Sécurité : au-delà de 90 °C (processeur ou GPU), tout ce que Cryo pilote passe à 100 %, une pompe ne descend jamais sous 60 %, et quand Cryo se ferme ou ne répond plus pendant 30 s, la carte mère reprend la main. Il faut lancer Cryo en administrateur avec le pilote PawnIO. Fan Control n'est pas open source : rien n'en est repris.

## Clavier (QMK / VIA)

La page **Clavier** remappe les touches d'un clavier QMK / VIA branché en câble (Royal Kludge R75…), sur chaque couche. Les dispositions du Royal Kludge R75 (ISO 342D:E483, ANSI 342D:E484, Pro 342D:E485) sont fournies avec Cryo : ça marche tout de suite. Pour un autre clavier, charge une fois son fichier VIA (.json, sur le site du fabricant). Les changements sont écrits directement dans le clavier et marchent sur n'importe quel PC. « À l'essai ».

Avec le firmware communautaire « VIA + SignalRGB/OpenRGB » du R75, Cryo règle la couleur de chaque touche séparément au lieu d'une seule couleur pour tout le clavier ; il le détecte tout seul. Dispositions et table des LED du R75 : [snakkarike/Royal-Kludge-R75](https://github.com/snakkarike/Royal-Kludge-R75) (GPL-3).

Cryo parle à OpenRGB seulement par son protocole réseau documenté, sans reprendre son code. OpenRGB garde sa licence GPL-2 et le lien vers son code source dans le dossier `openrgb`.

## Capteurs (températures, ventilateurs)

Une seule fois, dans PowerShell **administrateur** :

1. Installer le pilote **PawnIO** : https://pawnio.eu (nécessaire pour le CPU et les ventilateurs).
2. Construire l'auxiliaire (télécharge LibreHardwareMonitor et compile avec le C# de Windows) :
   ```
   powershell -ExecutionPolicy Bypass -File outils\capteurs\construire.ps1
   ```
3. Vérifier :
   ```
   target\release\cryo-test.exe --capteurs
   ```

Identifiants utilisables dans les thèmes : `cpu.temperature`, `cpu.charge`, `cpu.frequence`,
`cpu.puissance`, `gpu.temperature`, `gpu.point_chaud`, `gpu.charge`, `gpu.frequence`,
`gpu.ventilateur`, `ram.pourcentage`, `pompe`, `ventilateur.1`…, `ventilateur.cpu_fan`…,
`carte_mere.temperature`, `carte_mere.vrm`, et n'importe quel capteur brut via `lhm:<id>`.

## Afficher un thème

```
target\release\cryo-test.exe --theme assets\themes\givre\theme.json --demo-capteurs --duree 60
```

Sans `--demo-capteurs`, ce sont les vrais capteurs (PowerShell administrateur pour le CPU).
`--demo-capteurs` remplace les températures par des valeurs qui bougent, pour tester un thème.

## Fond vidéo ou GIF

Les vidéos demandent ffmpeg (`winget install Gyan.FFmpeg`, ou `ffmpeg.exe` à côté de Cryo) ;
les GIF n'en ont pas besoin.

```
target\release\cryo-test.exe --convertir ma_video.mp4 assets\themes\givre\fond.cryoanim
```

Puis dans `theme.json` : `"fond": { "type": "animation", "fichier": "fond.cryoanim" }`.

## Tester sans matériel

```
cargo test --release                                       # 42 tests sous Windows
cargo run --release -p cryo-test -- --simulation --mire grille         # écrit cryo-test-apercu.bmp
cargo run --release -p cryo-test -- --theme assets/themes/givre/theme.json --apercu apercu.bmp
```

## Soutenir Cryo (dons)

Les liens sont dans `crates/cryo/src/dons.rs` (Ko-fi, GitHub Sponsors, PayPal, Litecoin) : un
lien vide n'est pas affiché, et sans aucun lien la carte « Soutenir Cryo » n'apparaît pas.
Les noms remerciés dans « À propos » sont dans `assets/donateurs.txt` (un par ligne, avec
l'accord de la personne). Un rappel discret s'affiche **une seule fois**, après 7 jours
d'utilisation. Le bouton « Sponsor » de la page GitHub se règle dans `.github/FUNDING.yml`.

## Traduction

Les textes sont écrits en français dans le code ; la traduction anglaise est dans
`crates/cryo/translations/en/LC_MESSAGES/cryo.po` (un `msgid` français, un `msgstr` anglais ;
`{}` = valeur insérée). Ce fichier sert à l'interface Slint et aux textes du code Rust.
Langue par défaut : celle de Windows ; à changer dans Paramètres › Langue, sans redémarrer.

## Licence

GPL-3.0-or-later (les identifiants et protocoles des écrans viennent du projet
thermalright-trcc-linux, sous GPL-3).

## Feuille de route

1. ✅ Cœur : protocole de l'écran 0416:5302, validé sur le Frozen Warframe
2. ✅ Moteur de rendu : thèmes, calques, widgets, fonds image / GIF / vidéo
3. ✅ Capteurs : températures, ventilateurs, pompe (LibreHardwareMonitor + PawnIO)
4. ✅ Service + icône de la zone de notification + démarrage admin sans UAC
5. ✅ Interface (Slint) : accueil, éditeur glisser-déposer, bibliothèque, GIF KLIPY,
   paramètres, apparence Acrylique/Mica/Sombre/Noir/Clair, accent Windows ou personnalisé
6. Widgets prédéfinis supplémentaires (styles d'anneaux, mini-graphiques…)
7. ✅ Logo, installateur simple, interface en anglais
8. Installateur complet :
   - **tous les outils inclus** : cryo-capteurs.exe déjà compilé + LibreHardwareMonitor,
     pilote PawnIO, ffmpeg (aucun téléchargement ni compilation chez l'utilisateur)
   - **choix de la langue** pendant l'installation (et traduction anglaise de l'interface)
   - **mise à jour automatique** (option)
   - **réparer** l'installation (réinstalle les fichiers sans toucher aux thèmes ni réglages)
   - démarrage avec Windows, désinstallation propre
