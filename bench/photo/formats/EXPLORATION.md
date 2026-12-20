# Exploration hors validation sur 16 photos en TIFF et PSD

**Un TIFF gagne 6 octets. Les 63 autres fichiers sont identiques bit à bit entre les deux versions.** Cette exploration visait à trouver un cas favorable au nouvel encodeur. Les 64 fichiers dérivent de 16 photos et les recadrages se chevauchent. Les résultats restent distincts des [14 contrôles de non-régression](README.md) et ne permettent pas d'estimer un gain habituel.

| Fichiers générés | Cas | Entrée (octets) | 0.1.5 (octets) | 0.1.6 (octets) | Gain (octets) |
|---|---:|---:|---:|---:|---:|
| TIFF 128 × 64 | 16 | 344 574 | 289 610 | 289 610 | 0 |
| PSD 128 × 64 | 16 | 342 956 | 327 763 | 327 763 | 0 |
| TIFF 128 × 21 | 16 | 116 420 | 98 990 | 98 990 | 0 |
| TIFF 128 × 42 | 16 | 228 044 | 192 858 | 192 852 | 6 |
| **Total** | **64** | **1 031 994** | **909 221** | **909 215** | **6** |

Le cas `08-42.tiff` provient du [pissenlit photographié par Wendy](exploration-v016.csv#L57), recadré à partir du pixel (186, 145). Il passe de 16 152 octets en entrée à 16 120 en 0.1.5 et à 16 114 en 0.1.6. Les deux sorties appliquent la même prédiction horizontale. Le flux zlib passe de 15 893 à 15 888 octets et l'alignement du répertoire TIFF économise un octet supplémentaire. Le [rejeu de LastPNG Extra](extra.rs) sur les 16 128 octets précédant DEFLATE reproduit exactement le nouveau flux. Ce contrôle identifie l'encodage obtenu. Le CLI ne journalise pas la décision du réseau.

## Sélection et contrôles

1. Trier les JPEG de [TF Flowers](https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz) par SHA-256 croissant. Exclure les 600 identifiants Flickr choisis par [le script du modèle](../model/bands.py), toutes leurs variantes et la tulipe du contrôle initial. Retenir les 16 premiers identifiants distincts restants. Les [résultats détaillés](exploration-v016.csv) donnent pour chaque photo ses empreintes, son crédit sous [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/), son lien Flickr et la transformation appliquée.
2. Recadrer au centre en RGB8 sans rééchantillonnage. Produire un TIFF à une bande et un PSD composite ZIP sans calque avec zlib au niveau 6. **Après les 32 premières égalités** en 128 × 64, deux hauteurs supplémentaires ont été choisies pour le TIFF, proches des bandes de 8 et 16 Kio d'entraînement. Les photos et la largeur restent fixes. Tous les cas figurent dans le tableau.
3. Exécuter les [deux binaires](exploration-tools.csv) successivement en `--maximum --compute cpu`. Vérifier les originaux, le rapport JSON, les métadonnées des gabarits et l'intégralité des échantillons par [décodage indépendant](check.py). Pour les TIFF, effectuer un second contrôle RGB avec Pillow. Le rejeu complet a donné les mêmes empreintes pour les 64 paires, sans erreur ni hausse de taille.

## Reproduction

Depuis la racine du dépôt, définir `CLI015` et `CLI016` avec les chemins des deux exécutables. La référence utilise CPython 3.15.2, Pillow 12.2.0, libjpeg-turbo 3.2.1, zlib 1.2.12 et rustc 1.100.0. Les images et fichiers intermédiaires sont générés hors du dépôt.

```sh
D="$(mktemp -d)"
curl -fL https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz \
  -o "$D/flowers.tgz"
rustc --edition 2024 --crate-name lastpng_deflate --crate-type rlib \
  vendor/lastpng/deflate/lib.rs -o "$D/liblastpng_deflate.rlib"
rustc --edition 2024 --extern lastpng_deflate="$D/liblastpng_deflate.rlib" \
  bench/photo/formats/extra.rs -o "$D/extra"
python3 -B bench/photo/formats/explore.py "$D/flowers.tgz" \
  "$CLI015" "$CLI016" "$D/run" --extra "$D/extra"
cmp "$D/run/results.csv" bench/photo/formats/exploration-v016.csv
```

Le [script](explore.py) contrôle l'empreinte de l'archive et écrit `tools.csv` et `results.csv` dans le répertoire neuf. Pour comparer seulement les binaires, omettre les deux commandes `rustc` et l'option `--extra`. En cas de différence de CSV, comparer d'abord les empreintes des JPEG décodés et des entrées sérialisées. Une bibliothèque différente peut changer ces octets.
