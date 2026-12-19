# Corpus de sélection de PixMinima 0.1.5

Le corpus principal contient **1 250 fichiers provenant de 1 250 images sources distinctes** selon leurs SHA-256. Les 650 originaux publics (52 %) gardent leurs octets. Les 600 variantes (48 %) utilisent chacune une autre image source. Deux compléments de 18 photographies et de 187 PNG RGBA portent le total à **1 455 fichiers**. Avec les 45 cas historiques (11 `primary`, 6 `extended`, 8 `synth` et 20 `coverage`), la campagne compte **1 500 fichiers distincts**, soit 15 298 326 octets. Les scripts ci-dessous génèrent les 1 455 nouveaux cas. Les scripts préparent les données localement et ne publient aucune image.

## Reproduire les entrées

Depuis la racine du dépôt, utiliser Python 3.11 ou plus récent, avec `ffmpeg` et `jpegtran` dans le `PATH`. Cette commande crée un répertoire temporaire hors du dépôt. Le premier téléchargement du corpus principal représente environ 227,45 Mio.

```sh
corpus="$(mktemp -d)"
python3 -m venv "$corpus/venv"
python="$corpus/venv/bin/python"
"$python" -m pip install 'Pillow==12.2.0'
"$python" -B bench/selection/build.py "$corpus"
"$python" -B bench/selection/photos.py "$corpus"
"$python" -B bench/selection/rgba.py "$corpus"
printf '%s\n' "$corpus"
```

[build.py](build.py) écrit les lots `inputs/exploration` et `inputs/validation`, ainsi que `selection.csv`. [photos.py](photos.py) écrit `inputs/photos` et `photos.csv`. [rgba.py](rgba.py) vérifie que `selection.csv` désigne les sources de référence, puis écrit `inputs/rgba` et `rgba.csv`. Les scripts vérifient les SHA-256 des téléchargements avant lecture. Ils refusent de remplacer un lot existant. Ajouter `--cache "$corpus/source"` pour réutiliser les téléchargements dans un nouveau répertoire de sortie.

La référence a été produite avec Python 3.15.2, Pillow 12.2.0 compilé avec libjpeg-turbo 3.2.1, libwebp 1.6.0, libtiff 4.7.2 et zlib 1.2.12. La vérification a utilisé FFmpeg 9.1 et jpegtran de libjpeg-turbo 3.2.1. Une autre compilation de Pillow peut changer l'encodage. Chaque script le signale et accepte `--strict` pour faire échouer une génération qui diffère de la référence. Pour contrôler à nouveau les deux lots principaux hors ligne, utiliser la commande suivante.

```sh
"$python" -B bench/selection/build.py "$corpus" --verify-only --strict
```

## Répartition et séparation

Le script déduplique chaque collection par SHA-256, trie les empreintes par ordre croissant et consomme chaque source une seule fois. Il retient les JPEG dont le grand côté ne dépasse pas 240 pixels. Quatre blocs de 250 fichiers alimentent l'exploration. Le cinquième, de composition identique, sert à la validation. Réserver ce dernier au contrôle des réglages retenus. Les noms et les empreintes des fichiers sources et générés figurent dans `selection.csv`, avec le membre de l'archive et le champ `original` (1 pour une copie).

| Famille | Exploration | Validation | Composition totale |
|---|---:|---:|---|
| PNG et APNG | 420 | 105 | 375 indexés, 50 RGBA, 50 RGB, 25 gris 8 bits et 25 gris 16 bits |
| JPEG | 180 | 45 | 150 originaux, 40 variantes séquentielles et 35 progressives |
| SVG | 120 | 30 | 150 originaux Lucide |
| WebP | 80 | 20 | 80 encodages sans perte et 20 avec perte |
| GIF | 60 | 15 | 75 images fixes |
| TIFF | 40 | 10 | 50 RGB sans compression initiale |
| BMP, TGA, PPM, ICO, CUR | 100 | 25 | 25 de chaque format, dont des icônes et curseurs à ressource PNG |
| **Total** | **1 000** | **250** | **1 250** |

Les variantes passent par une réduction Lanczos qui tient dans 77 × 83 pixels, puis par l'encodeur indiqué dans le script. Les gris 16 bits combinent la luminance en octet fort avec la position modulo 256 en octet faible. Ces valeurs de test ne proviennent pas d'un capteur 16 bits. Les 50 RGB incluent 25 profils ICC et 25 paires de métadonnées zTXt et iTXt. Sur les 25 demandes d'animation par réflexion horizontale, 24 donnent deux images. Pillow fusionne les deux vues identiques du drapeau symétrique `apng-0713.png`, qui reste statique.

## Sources et crédits

- Les [graphismes Twemoji 14.0.2](https://github.com/twitter/twemoji/tree/v14.0.2) de Twitter et des contributeurs sont sous [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Le corpus principal prend 350 PNG 72 × 72 tels quels et transforme 260 autres pictogrammes. Le complément RGBA transforme 187 pictogrammes supplémentaires sous la même licence.
- Les 150 SVG viennent de [lucide-static 0.468.0](https://www.npmjs.com/package/lucide-static/v/0.468.0). La [licence Lucide](https://lucide.dev/license) couvre les contributions sous ISC et les éléments Feather de Cole Bemis sous MIT. La notice de cette version figure dans `package/LICENSE` de `lucide.tgz`.
- Les [photographies de fleurs rassemblées par TensorFlow](https://www.tensorflow.org/datasets/catalog/tf_flowers) fournissent 150 JPEG originaux et 340 autres photographies transformées. Les auteurs et leurs liens Flickr figurent, image par image, dans `flower_photos/LICENSE.txt` de l'[archive](https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz), sous [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/).
- Le profil sRGB v4 vient de [Compact ICC Profiles](https://github.com/saucecontrol/Compact-ICC-Profiles/tree/bdd84663061bc4ae95ca70decff54f581e27f702) de saucecontrol, sous CC0 1.0.

## Complément photographique RGB 8 bits

Les **18 photos** ont chacune une empreinte source différente des 1 250 premières et des 17 autres. Le script compare le PNG produit aux pixels attendus avec Pillow et contrôle sa signature via [verify.py](../verify.py). Le seuil de 1 Mio porte sur les octets du raster RGB, soit largeur × hauteur × 3.

| Préfixe | Nombre | Traitement |
|---|---:|---|
| `reduced` | 12 | Photos Kodak réduites par Lanczos à un grand côté de 256 à 384 pixels, puis enregistrées en PNG au niveau 6 |
| `native` | 3 | JPEG OpenCV `baboon`, `fruits` et `home` convertis en PNG au niveau 6, à leurs dimensions natives de 512 × 512, 512 × 480 et 512 × 384 |
| `large` | 3 | PNG Kodak 01, 13 et 24 conservés à l'identique, 768 × 512, soit 1 179 648 octets décodés chacun, au-delà du seuil de LastPNG |

Les [images Kodak diffusées par Rich Franzen](https://r0k.us/graphics/kodak/) disposent de [crédits par photographie](https://r0k.us/graphics/kodak/PhotoCD_credits.txt). Les trois JPEG proviennent des [exemples OpenCV 4.11.0](https://github.com/opencv/opencv/tree/4.11.0/samples/data). La [licence Apache 2.0 de la bibliothèque OpenCV](https://opencv.org/license/) ne suffit pas à établir les droits de chaque photographie. Aucune licence individuelle de redistribution n'a été vérifiée pour ces 18 images. Le dépôt fournit les recettes et les empreintes pour des essais locaux. Chaque URL, taille et empreinte source est reprise dans `photos.csv`.

## Extension ciblée RGBA 8 bits

Les 350 originaux Twemoji du corpus principal sont indexés. Beaucoup de variantes ont moins de 4 096 pixels. Les PNG de type 6 qui permettent à [LastPNG](../../crates/png-engine/src/lastpng.rs) de tenter une palette de 256 couleurs ou moins étaient donc sous-représentés. **Ce complément a été choisi après examen de la couverture pour tester cette branche. Il ne constitue pas un lot de validation indépendant.** Présenter son résultat séparément.

[rgba.py](rgba.py) parcourt les sources Twemoji dans le même ordre de SHA-256 que le script principal. Il écarte les sources déjà employées et les images dont les pixels RGBA sont identiques à un pictogramme précédent. Il retient les 187 premiers PNG indexés 72 × 72 contenant de 2 à 256 quadruplets distincts et au moins un pixel invisible dont le RGB est non nul. Il développe la palette et la transparence en quatre composantes de 8 bits sans redimensionnement, puis encode le PNG sans entrelacement au niveau 6.

Le script vérifie les quatre composantes octet par octet avec Pillow. Il compare également les signatures décodées par [verify.py](../verify.py) avant et après conversion. Les 187 images retenues contiennent de 6 à 64 quadruplets distincts chacune et cumulent 378 638 pixels entièrement transparents avec du RGB non nul. Le manifeste conserve les empreintes des sources, des pixels RGBA dépliés et des fichiers générés.

## Contrôles et limites

Chaque empreinte de lot est le SHA-256 des lignes ASCII `nom espace sha256 LF`, triées par nom de fichier, sans chemin. La constante `SOURCE_FINGERPRINT` de [build.py](build.py) contrôle séparément le choix des 1 250 sources. Les manifestes détaillés restent à côté des entrées.

| Lot | Octets | SHA-256 du lot |
|---|---:|---|
| exploration | 5 761 498 | `e7ead251c8ff75b190cb612763c788d3a2dd7e71052d25307c8475d98d93f74e` |
| validation | 1 451 021 | `603e1123ddd384bbcd4807de92c8fe559fe5ce23c9182980697ebe48e7c0be3c` |
| rgba | 402 115 | `2659f2c9081bdbeaf40aa25fd86e3ab599b5bb31299da7c2c87a52e47c46b4a9` |
| photos | 5 005 970 | `4abb23580564620a02c9e631f75b8f00e4e36c559732fb2eb60333aa0f9bf780` |

Les appels à `signature` et `require_identity` de [verify.py](../verify.py) confirment que les entrées sont contrôlables. Pour mesurer la fidélité des sorties, comparer chaque résultat à sa propre entrée avec [measure.py](measure.py), qui reprend les règles de [run.py](../run.py), y compris pour les JPEG et WebP déjà encodés avec perte. Le contrôle SVG compare l'arbre XML.

Les petites icônes dominent en nombre et les 150 JPEG d'origine représentent 55,6 % des octets du corpus principal. Les collections et les recettes sont communes aux deux lots. La séparation par empreinte exclut les doublons binaires, mais des sujets voisins restent possibles. Publier séparément les résultats par format, les temps et les octets gagnés. Ce test ne permet pas de prédire les performances sur de grands fichiers, des photographies brutes ou un ensemble d'images personnelles.
