# Vérifier les flux DEFLATE hors PNG

Ces tests de non-régression utilisent deux motifs de 128 × 64 pixels, chacun décliné en sept fichiers. Les entrées sont volontairement peu compressées pour détecter le cas où le CLI ignorerait un format. Les variantes partagent leurs pixels et les deux archives utilisent le même flux. Ces essais ne mesurent donc ni un gain moyen sur des photographies ni la fréquence de sélection du réseau.

Une [exploration hors validation sur 64 recadrages TIFF et PSD](EXPLORATION.md) recherche séparément un cas où l'encodeur supplémentaire réduit la taille finale.

## Rejouer depuis la racine du dépôt

Avec Python 3.10+ et le CLI déjà compilé, le premier essai fonctionne hors ligne avec la bibliothèque standard.

```sh
CLI=target/release/pixminima
D="$(mktemp -d)"
python3 -B bench/photo/formats/check.py "$CLI" "$D/synthetic" \
  --baseline bench/photo/formats/synthetic-v015.csv
```

Le second utilise Pillow et un extrait de la [tulipe de Samantha Forsberg](https://www.flickr.com/photos/74444001@N00/13176521023/) sous [CC BY 2.0](https://creativecommons.org/licenses/by/2.0/). Déjà utilisée pour l'exploration en 0.1.5, cette image est absente des partitions d'entraînement et de test TF Flowers du modèle photo. Le script contrôle les empreintes du JPEG et de son décodage RGB entier avant le recadrage en (15, 88). Les autres transformations dépendent du format.

```sh
curl -fL https://storage.googleapis.com/download.tensorflow.org/example_images/flower_photos.tgz \
  -o "$D/flowers.tgz"
tar -xOf "$D/flowers.tgz" flower_photos/tulips/13176521023_4d7cc74856_m.jpg > "$D/tulip.jpg"
python3 -B bench/photo/formats/check.py "$CLI" "$D/flower" \
  --photo "$D/tulip.jpg" --baseline bench/photo/formats/flower-v015.csv
```

Chaque exécution crée un répertoire neuf avec les entrées, les sorties et `results.csv`. Le script vérifie les originaux, le rapport JSON, la réduction effective et les données décodées. Avec `--baseline`, il exige des entrées identiques par SHA-256 et échoue si une sortie grossit. Dans ce dernier cas, le CSV reste disponible. Un `saved_vs_baseline` positif compte les octets supplémentaires économisés. Le temps `wall_s` inclut le lancement du processus et provient d'une seule exécution.

Les références [synthétique](synthetic-v015.csv) et [photo](flower-v015.csv) ont été produites en 0.1.5 avec CPython 3.15.2, zlib 1.2.12, Pillow 12.2.0 et libjpeg-turbo 3.2.1. Si la sérialisation des entrées varie selon l'environnement, lancer d'abord le CLI 0.1.5 sans `--baseline`, puis fournir son CSV au second binaire sur le même système.

## Contrat vérifié

| Cas | Octets avant DEFLATE | Contrôle indépendant du moteur Rust |
|---|---:|---|
| [TIFF](../../../crates/formats/src/tiff.rs) | 24 576 | Une bande RGB8. Annulation du prédicteur horizontal éventuel. Comparaison des pixels, du répertoire, du texte et des résolutions. |
| [PSD et PSB](../../../crates/extra-formats/src/psd.rs) | 24 576 et 49 152 | Composite RGB planaire ZIP méthode 2 en 8 et 16 bits. Préfixe et ressources `8BIM` identiques. Aucun calque ni masque. |
| [EXR](../../../crates/extra-formats/src/exr.rs) | 4 × 20 480 | ZIP par 16 lignes. Attributs, offsets, différences inversées et vérification bit à bit de BGR HALF et Z FLOAT, y compris les NaN et le zéro négatif. |
| [SVGZ](../../../crates/containers/src/lib.rs) | 14 887 | Mosaïque de rectangles. XML entier, en-tête gzip avec nom et commentaire, CRC et longueur. |
| [ORA et KRA](../../../crates/containers/src/lib.rs) | 24 708 chacun | Un seul membre DEFLATE par archive. Contrôle du contenu de chaque entrée, des en-têtes locaux, de l'ordre, des CRC et des commentaires. Les PNG internes restent identiques. |

L'ORA contient un calque. **Le cas KRA teste uniquement le conteneur ZIP**, avec un `maindoc.xml` minimal, un rendu et une prévisualisation. Il ne valide ni les calques natifs ni l'ouverture dans Krita.

En `--maximum --compute cpu`, ces dix blocs par motif empruntent les chemins de [compression approfondie](../../../crates/png-engine/src/lib.rs), via le [module zlib commun](../../../crates/extra-formats/src/zlib.rs) pour Photoshop et EXR. En 0.1.6, leur taille permet d'interroger la [seconde sortie du réseau](../../../crates/png-engine/src/photo.rs) après Zopfli. La ligne de commande ne rapporte ni les appels au modèle ni les essais de l'encodeur Extra. Des tailles égales restent un résultat valide.
