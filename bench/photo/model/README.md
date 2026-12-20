# Prédiction du coût de compression DEFLATE

Le réseau de PixMinima 0.1.6 estime combien de bits coûterait une bande d’octets. Il aide à choisir des filtres PNG réversibles et à décider si un second compresseur mérite un essai. L’application calcule les scores localement en Rust avec les [poids embarqués](../../../crates/png-engine/models/cost.f32le). Le décodage des fichiers produits reste standard.

**Sur les 200 photos de test**, le réseau estime plus précisément le coût de Zenzop que miniz au niveau 6. Pour choisir un filtre unique par bande, miniz obtient toutefois deux bons choix de plus et économise 91 octets de plus. Ces deux mesures répondent à des questions différentes.

## Données et crédits

La collection [TF Flowers de TensorFlow](https://www.tensorflow.org/datasets/catalog/tf_flowers) rassemble 3 670 photos. Le fichier `flower_photos/LICENSE.txt` de [l’archive](https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz) attribue les images aux photographes de Flickr sous [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/). Le [manifeste](sources.csv) reprend pour chaque photo son lot, son chemin dans l’archive, le SHA-256 du JPEG, celui des octets RGB décodés et la ligne de crédit d’origine. Les photographies et les bandes restent hors du dépôt.

[bands.py](bands.py) trie les JPEG par SHA-256 décroissant, élimine les doublons binaires et ne garde qu’une photo par identifiant Flickr. Les 400 premières alimentent l’apprentissage et les 200 suivantes le test. Les 600 empreintes RGB sont également distinctes. Cette séparation concerne les photos. Un même auteur ou des sujets voisins peuvent figurer dans les deux lots.

Pour chaque photo, Pillow décode les pixels en RGB 8 bits aux dimensions natives. Le script extrait deux bandes de lignes entières, visant environ 8 et 16 Kio. Une ligne précédente sert de contexte. Chaque bande donne neuf séquences d’octets.

- Cinq séquences appliquent chacune un filtre PNG fixe à toutes les lignes, avec l’octet de filtre par ligne. Les filtres sont None, Sub, Up, Average et Paeth.
- Les quatre autres représentent les différences horizontales sans préfixe, le RGB brut entrelacé, les canaux séparés et la réorganisation pair/impair suivie du prédicteur différentiel de ZIP pour EXR.

On obtient 7 200 séquences d’apprentissage et 3 600 de test. Les neuf variantes d’une bande sont corrélées. Les quatre dernières simulent des entrées de compresseur et ne constituent pas une validation sur des TIFF, PSD ou EXR complets.

## Réseau et mesures de référence

[labels.rs](labels.rs) calcule les [18 caractéristiques](../../../crates/png-engine/src/photo_features.rs) d’une séquence, dont l’entropie des octets et des paires, la fréquence des petites valeurs signées et les répétitions à plusieurs distances. Il écrit ensuite quatre longueurs en octets, dans cet ordre.

| Variable | Mesure |
|---|---|
| `n` | Longueur avant compression |
| `extra` | Flux zlib LastPNG-DEFLATE scalaire, niveau Extra |
| `zen` | Zenzop en mode amélioré, 4 itérations, arrêt après 3 itérations sans amélioration, plus les 6 octets de l’enveloppe zlib |
| `quick` | Flux zlib miniz_oxide, niveau 6, utilisé comme témoin |

[train.py](train.py) entraîne un perceptron multicouche dense **18 → 32 → 16 → 2**, avec ReLU sur les deux couches cachées. Les entrées sont centrées et réduites sur le lot d’apprentissage puis bornées à ±5. Les deux sorties linéaires ont des cibles distinctes, en bits par octet.

1. **Coût de Zenzop.** La première sortie apprend la correction `8 × zen / n − H`, où `H` est l’entropie des octets. L’inférence ajoute `H` à la correction. Le réseau fournit un coût pour chaque séquence. Le filtre retenu dépend de la comparaison des coûts.
2. **Intérêt d’Extra.** La deuxième sortie estime `8 × (extra − zen) / n`. Un résultat négatif favorise Extra. Le seuil d’essai de `0,025` laisse une marge pour les prédictions proches de l’égalité.

L’entraînement utilise la graine `20261220`, 260 époques, des lots de 128 exemples et Adam avec décroissance du taux d’apprentissage. Les cibles sont divisées par 0,30 et 0,12, avec écrêtage de l’erreur à ±0,25 pour le gradient. L’export réintègre les échelles dans la dernière couche. Le fichier contient 1 206 nombres flottants 32 bits petit-boutistes, soit 4 824 octets. Les 18 moyennes et 18 écarts types précèdent les 1 170 poids et biais, matrice puis biais de chaque couche.

## Résultats sur le lot de test

L’erreur absolue moyenne de coût porte sur les **3 600 séquences**, toutes variantes confondues. Le choix du filtre porte sur **400 bandes** de pixels, chacune avec cinq candidats PNG. Pour chaque méthode, le banc choisit le filtre au coût estimé minimal puis comptabilise sa taille réelle avec Zenzop. Une égalité au minimum compte comme un bon choix. La référence exhaustive essaie les cinq filtres avec Zenzop.

| Méthode | Erreur moyenne en bits/octet | Meilleur filtre | Octets avec Zenzop | Excédent |
|---|---:|---:|---:|---:|
| Entropie des octets | 0,380683 | 276/400 | 2 903 533 | 13 226 |
| miniz niveau 6 | 0,145219 | 360/400 | 2 891 725 | 1 418 |
| Réseau, première sortie | 0,046636 | 358/400 | 2 891 816 | 1 509 |
| Référence exhaustive | 0 | 400/400 | 2 890 307 | 0 |

La seconde sortie déclenche **2 512 essais d’Extra sur 3 600**. En gardant le plus petit flux à chaque essai, elle retrouve 38 035 des 38 324 octets économisables par un essai systématique, soit 99,25 %. Ce calcul additionne les gains positifs `max(zen − extra, 0)` sur les neuf variantes. Il inclut donc plusieurs représentations des mêmes pixels. Les 1 088 essais évités ne mesurent pas directement le temps gagné.

| Variante hors PNG | Essais d’Extra sur 400 | Gains retenus / possibles en octets |
|---|---:|---:|
| Différences horizontales | 335 | 4 928 / 4 968 |
| RGB brut | 235 | 94 / 94 |
| Canaux séparés | 28 | 7 / 11 |
| Réorganisation et prédiction EXR | 325 | 274 / 277 |

### Portée des résultats

Dans [le moteur PNG](../../../crates/png-engine/src/photo.rs), Maximum combine le coût estimé de la première bande avec le coût de chaque ligne dans l’historique DEFLATE. Une fois cette bande traitée, la recherche utilise uniquement les répétitions observées et leur coût en bits. Elle peut mélanger les filtres à l’intérieur d’une bande. Ce chemin concerne certains grands PNG RGB ou RGBA 8 bits non entrelacés. [Le moteur compare les flux réels et vérifie leur reconstruction](../../../crates/png-engine/src/maximum.rs). Pour les autres [appels à la compression zlib](../../../crates/png-engine/src/lib.rs), l’estimation de l’écart repose sur une à trois fenêtres. Extra ne remplace le flux de référence que si le résultat est plus petit et se décompresse à l’identique.

Les bandes proviennent de JPEG de fleurs en RGB sans transparence. Les paramètres du compresseur et le contexte entre lignes des fichiers complets peuvent différer de ceux du banc. Pour évaluer la taille finale, le temps et la fidélité sur de grandes photos, utiliser le [corpus indépendant](../corpus/README.md).

## Reproduire les mesures

Exécuter depuis la racine du dépôt. La référence utilise macOS sur Apple Silicon, Rust 1.100.0, Python 3.15.2, NumPy 2.5.5 et Pillow 12.2.0 avec libjpeg-turbo 3.2.1. La génération complète des longueurs exige plusieurs milliers de compressions. Le répertoire temporaire contient tous les fichiers créés. Utiliser un répertoire neuf à chaque génération.

```sh
set -eu
d="$(mktemp -d)"
model=bench/photo/model
python3 -m venv "$d/venv"
py="$d/venv/bin/python"
"$py" -m pip install 'numpy==2.5.5' 'Pillow==12.2.0'
export OPENBLAS_NUM_THREADS=1 OMP_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1
curl -fL https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz -o "$d/flowers.tgz"
cargo build --release --locked -j1 --manifest-path "$model/Cargo.toml" --target-dir "$d/target"
for split in train test
do
  "$py" -B "$model/bands.py" "$d/flowers.tgz" "$d" "$split"
  "$d/target/release/labels" < "$d/$split.bin" > "$d/$split.txt"
done
{
  printf 'split,image,sha256,pixel_sha256,credit\n'
  sed '1d;s/^/train,/' "$d/train.csv"
  sed '1d;s/^/test,/' "$d/test.csv"
} | cmp - "$model/sources.csv"
"$py" -B "$model/train.py" "$d" "$d/cost.f32le"
cmp "$d/cost.f32le" crates/png-engine/models/cost.f32le
```

**Vérifier des données existantes.** Avec `train.txt` et `test.txt` déjà présents dans `$d` et les dépendances Python installées, la commande suivante suffit. Elle réentraîne le réseau sur `train.txt`, vérifie l’égalité exacte avec les poids embarqués, puis évalue `test.txt`. Elle ne modifie aucun fichier. Cette commande a reproduit les résultats ci-dessus avec les longueurs de référence.

```sh
python3 -B bench/photo/model/train.py "$d" crates/png-engine/models/cost.f32le --evaluate
```

Utiliser `"$py"` à la place de `python3` si les dépendances ont été installées dans l’environnement temporaire. Selon la bibliothèque JPEG, les pixels décodés peuvent varier. Les calculs flottants de NumPy et de BLAS peuvent aussi modifier les derniers bits des poids. En cas d’écart, contrôler les empreintes des étapes dans l’ordre.

| Fichier | SHA-256 |
|---|---|
| `flowers.tgz` | `4c54ace7911aaffe13a365c34f650e71dd5bf1be0a58b464e5a7183e3e595d9c` |
| `sources.csv` | `9ceb837dd4d9467c54d195d207642575e88e5a3d026e443d2801296a8cf13982` |
| `train.txt` | `f82b8de8a3a9b6072558bfa990808cf756e42452dc19ce4744963376cfa460e9` |
| `test.txt` | `5d0db7778c90923819df35bd486b57041523ee0b54ab98aaea334248eeb64ba0` |
| `cost.f32le` | `acec754569ce6cc548c5bdad673a83b3e3b8f3e012666672a8aa53b75f63d696` |

## Apport du réseau au choix ligne par ligne

Une expérience complémentaire reprend les 400 bandes de test. Chaque bande démarre avec un dictionnaire vide. Pour chaque ligne, le parseur incrémental de LastPNG compare cinq variantes, puis conserve dans son dictionnaire celle qu’il a choisie. Le [rejeu](rows.rs) applique la même règle avec trois sources de coût. Les deux dernières ajoutent au prix du parseur le coût estimé du filtre pour la bande entière, borné à 8 bits par octet, multiplié par la longueur de la ligne et pondéré par 0,6. Chaque bande résultante est compressée par Zenzop à quatre itérations et redécompressée pour vérification.

| Décision par ligne | Total des 400 flux, en octets |
|---|---:|
| Parseur seul | 2 887 038 |
| Parseur et estimation miniz niveau 6 | 2 886 066 |
| Parseur et estimation du réseau | 2 885 538 |

Sur ces [400 bandes isolées](rows.csv), le réseau gagne 1 500 octets sur le parseur seul. Il aide dans 127 cas, en pénalise 89 et donne la même taille dans les 184 autres. Ce gain de 0,052 % disparaît si on extrapole la méthode à toutes les bandes d’un grand PNG dans les [six essais de mise au point](../README.md). C’est la raison de son emploi au démarrage. Ces observations ont servi au réglage du moteur, elles ne constituent pas une estimation indépendante de son gain sur d’autres photos.

Les commandes ci-dessous réutilisent les fichiers du protocole précédent. [rows.py](rows.py) lit les paramètres embarqués et communique les coûts ainsi que les variantes réversibles au programme Rust.

```sh
"$py" -B "$model/rows.py" "$d" | "$d/target/release/rows" > "$d/rows.csv"
cmp "$d/rows.csv" "$model/rows.csv"
```
