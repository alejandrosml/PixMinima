# Photographies de grande taille

Ces onze photos publiques complètent le [corpus de sélection](../../selection/CORPUS.md). Elles proviennent de onze fichiers distincts de Wikimedia Commons. Leurs empreintes sources diffèrent de celles des 1 455 images de la sélection 0.1.5. Le [manifeste](sources.csv) fixe l’URL relative à `https://upload.wikimedia.org/wikipedia/commons/`, les crédits, la licence retenue, les transformations, les dimensions et les SHA-256 des fichiers sources et des entrées.

**Trois PNG RGB 8 bits** (13 446 080 octets) sont issus du décodage de JPEG photographiques. Le format intermédiaire est enregistré au niveau 6 avec Pillow, sans métadonnées ni entrelacement. **Huit JPEG** (16 566 518 octets) comprennent six fichiers intacts et deux encodages de test. Chaque groupe contient un seul fichier, pour que le temps du groupe corresponde au traitement d’une photo. Les images et les sorties restent hors du dépôt.

## Reproduction

Utiliser Python 3.11 ou ultérieur, FFmpeg et jpegtran de libjpeg-turbo. La référence a employé Python 3.15.2, Pillow 12.2.0, libjpeg-turbo 3.2.1, zlib 1.2.12 et FFmpeg 9.1. Depuis la racine du dépôt, préparer un répertoire extérieur et renseigner les chemins vers les deux exécutables de PixMinima.

```sh
root="$(mktemp -d)"
python3 -m venv "$root/venv"
python="$root/venv/bin/python"
"$python" -m pip install 'Pillow==12.2.0'
"$python" -B bench/photo/corpus/build.py "$root"
"$python" -B bench/photo/corpus/build.py "$root" --check
printf '%s\n' "$root"
```

[build.py](build.py) vérifie les empreintes des téléchargements avant d’ouvrir les images. Pour réutiliser les fichiers sources, ajouter `--cache /chemin/vers/source` à la génération. Une autre compilation de Pillow ou des bibliothèques d’encodage peut produire des octets différents sur les cinq fichiers transformés. Ajouter `--strict` pour refuser cette divergence. Exécuter impérativement les deux versions sur la **même arborescence d’entrées**.

```sh
: "${PIX015:?Chemin vers le binaire 0.1.5}"
: "${PIX016:?Chemin vers le binaire 0.1.6}"
"$python" -Bu bench/selection/measure.py "$PIX015" "$root/ref" ref015 "$root"/inputs/*
"$python" -Bu bench/selection/measure.py "$PIX016" "$root/current" final016 "$root"/inputs/*
"$python" -B bench/photo/corpus/compare.py "$root/ref" "$root/current" "$root/photos.csv"
```

Pour vérifier rapidement le banc, remplacer le dernier argument des deux commandes de mesure par `"$root/inputs/jpeg-lion" "$root/inputs/jpeg-goeland"` et ajouter `--groups jpeg-lion jpeg-goeland` au comparateur. Les grands PNG peuvent occuper plusieurs minutes chacun. [measure.py](../../selection/measure.py) mesure le processus en mode Maximum sur CPU, démarrage et entrées-sorties compris. Il exclut du chronométrage les contrôles de [verify.py](../../verify.py). Le délai maximal intégré est d’une heure par groupe.

Le contrôle compare les PNG au niveau des échantillons RGBA 16 bits et des métadonnées. Pour les JPEG, il vérifie les coefficients quantifiés sous une représentation canonique produite par jpegtran, les pixels décodés par FFmpeg et les marqueurs de métadonnées. La référence de fidélité est le fichier donné à PixMinima après préparation. Le banc n’évalue pas la fidélité des conversions effectuées pour construire le corpus.

[compare.py](compare.py) exige des entrées identiques, une seule mesure par groupe et par série, un même exécutable au sein de chaque série et des sorties validées. Il refuse les groupes manquants et signale toute hausse de taille après écriture du CSV. Une valeur positive dans `saved` correspond aux octets gagnés par rapport à la 0.1.5. Les colonnes `wall_speedup` et `cpu_speedup` divisent respectivement la durée écoulée et le temps CPU de la référence par ceux de la nouvelle version. Une valeur supérieure à 1 indique une accélération. Le nombre de threads internes dépend du moteur et de la taille des données.

## Sources et traitements

| Groupe | Photo et crédit | Licence | Préparation |
|---|---|---|---|
| png-chat | [Chat](https://commons.wikimedia.org/wiki/File:Cat03.jpg) · **Fir0002/Flagstaffotos** | [GFDL 1.2 uniquement](https://www.gnu.org/licenses/old-licenses/fdl-1.2.html) | PNG, dimensions d’origine |
| png-paris | [Tour Eiffel](https://commons.wikimedia.org/wiki/File:Tour_Eiffel_Wikimedia_Commons.jpg) · Benh LIEU SONG | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) | Réduction Lanczos à 795 × 1 472 puis PNG |
| png-cascade | [Chutes de Hopetoun](https://commons.wikimedia.org/wiki/File:Hopetoun_falls.jpg) · **DAVID ILIFF** | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) | PNG, dimensions d’origine |
| jpeg-alpes | [Fronalpstock](https://commons.wikimedia.org/wiki/File:Fronalpstock_big.jpg) · Hannes Röst | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) | Réduction Lanczos à 1 760 × 791, JPEG qualité 91, 4:4:4 |
| jpeg-lion | [Lion en Namibie](https://commons.wikimedia.org/wiki/File:Lion_waiting_in_Namibia.jpg) · Kevin Pluck | [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/) | Original |
| jpeg-goeland | [Goéland](https://commons.wikimedia.org/wiki/File:Gull_portrait_ca_usa.jpg) · Dschwen | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) | Original |
| jpeg-tournesol | [Tournesol](https://commons.wikimedia.org/wiki/File:Sunflower_from_Silesia2.jpg) · Pudelek, retouche Yzmo | [CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/) | Original |
| jpeg-tigre | [Tigresse](https://commons.wikimedia.org/wiki/File:Walking_tiger_female.jpg) · Charles J. Sharp | [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) | JPEG progressif qualité 89, 4:2:0, dimensions d’origine |
| jpeg-renard | [Renard dans la neige](https://commons.wikimedia.org/wiki/File:Vulpes_vulpes_laying_in_snow.jpg) · Shiretoko-Shari Tourist Association | [Attribution](https://commons.wikimedia.org/wiki/File:Vulpes_vulpes_laying_in_snow.jpg#Licensing) | Original avec APP13 |
| jpeg-pont | [Golden Gate Bridge](https://commons.wikimedia.org/wiki/File:GoldenGateBridge-001.jpg) · Rich Niewiroski Jr. | [CC BY 2.5](https://creativecommons.org/licenses/by/2.5/) | Original avec APP13 |
| jpeg-terre | [Terre photographiée depuis Apollo 17](https://commons.wikimedia.org/wiki/File:The_Earth_seen_from_Apollo_17.jpg) · NASA | [Domaine public aux États-Unis](https://commons.wikimedia.org/wiki/File:The_Earth_seen_from_Apollo_17.jpg#Licensing) | Original avec APP13 |

Les adaptations locales gardent les licences correspondantes. Les trois JPEG contenant un bloc Photoshop APP13 sont des témoins de conservation intégrale. La 0.1.5 les rend à l’identique en évitant la recherche coûteuse. Analyser leur durée séparément des encodages. Les variantes PNG ne représentent ni des fichiers RAW ni des captures 16 bits. Une seule passe par fichier renseigne surtout sur la taille et la fidélité. Pour conclure sur la vitesse, répéter les mesures sur une machine au repos, en alternant l’ordre des versions.

La référence locale 0.1.5 a traité jusqu’à deux fichiers en parallèle pendant d’autres calculs sur le Mac. Les intervalles se chevauchent. Additionner les durées des processus ne donne donc pas la durée réelle du lot. Les commandes ci-dessus privilégient une exécution séquentielle pour de nouvelles comparaisons.

## Deux JPEG de 15,56 et 28,75 mégapixels

Ce test supplémentaire reprend deux sources du manifeste. L’original de la tour Eiffel mesure 2 900 × 5 367 pixels. La vue des Alpes est réduite à 8 000 × 3 594 par Lanczos, puis encodée en JPEG 4:2:0 à qualité 91, sans optimisation des tables. Le contrôle sans perte prend ce JPEG de test pour référence. Les droits et crédits des groupes PNG Paris et JPEG Alpes s’appliquent aux deux sources. Ces variantes ne constituent pas deux scènes inédites.

[large_jpeg.py](large_jpeg.py) appelle le même banc sur chaque fichier séparément, dans l’ordre des versions 0.1.5, 0.1.6, 0.1.6, 0.1.5. Le script contrôle les empreintes des fichiers, la reproductibilité et les paramètres avant de produire `large-jpeg.csv`. Les moyennes portent sur deux passages par version. La charge du Mac varie durant la mesure.

```sh
"$python" -B bench/photo/corpus/large_jpeg.py "$root/large" --cache "$root/source" --binaries "$PIX015" "$PIX016"
```
