# PixMinima 0.1.6 · Grandes photos en mode Maximum

[Notes de version](https://github.com/alejandrosml/PixMinima/blob/v0.1.6/docs/0.1.6.md) · [29 travaux examinés](research.fr.md) · [Entraînement et comparaison du modèle](model/) · [Compression JPEG](jpeg/) · [Protocole des photos](corpus/) · [Sept autres formats](formats/)

## Deux très grands JPEG

Chaque fichier est traité individuellement par le programme en ligne de commande. Les durées et temps CPU représentent la moyenne de deux passages par version dans l’ordre 0.1.5, 0.1.6, 0.1.6, 0.1.5. Les deux passages d’une même version ont produit les mêmes octets. [Huit mesures et empreintes](corpus/large-jpeg.csv)

| Lot | 0.1.5 (octets) | 0.1.6 (octets) | Gain | Durée (s) | Facteur | CPU (s) | Facteur |
|---|---:|---:|---:|---:|---:|---:|---:|
| Tour Eiffel, 15,56 Mpx | 4 858 093 | 4 857 314 | 779 | 33,75 → 16,05 | 2,10× | 11,10 → 5,33 | 2,08× |
| Alpes, 28,75 Mpx | 5 333 874 | 5 333 559 | 315 | 34,95 → 21,24 | 1,65× | 12,26 → 6,40 | 1,92× |

Le moteur JPEG réemploie le travail commun aux encodages progressifs, puis essaie une combinaison supplémentaire des bandes de fréquences. Sur ces fichiers, le bénéfice principal est le temps de calcul. Le [banc isolant le module JPEG](jpeg/) exclut les autres étapes de l’application et couvre aussi les géométries impaires, les niveaux de gris et les sous-échantillonnages.

## Onze photos de 1,17 à 9,01 Mpx

Sur les [onze entrées](corpus/sources.csv), 4 fichiers sont plus petits qu’en 0.1.5 et 7 ont la même empreinte. Les deux JPEG ci-dessus reprennent deux de ces scènes dans des dimensions différentes et ne sont pas inclus dans le total. Les trois PNG proviennent du décodage de photographies. La conservation des échantillons est contrôlée par rapport à chaque entrée donnée au logiciel.

| Lot | 0.1.5 (octets) | 0.1.6 (octets) | Gain | Durée (s) | Facteur | CPU (s) | Facteur |
|---|---:|---:|---:|---:|---:|---:|---:|
| Chat, PNG | 1 929 960 | 1 879 539 | 50 421 | 214,9 → 245,3 | 0,88× | 287,3 → 152,8 | 1,88× |
| Paris, PNG | 1 514 564 | 1 514 564 | 0 | 301,3 → 278,4 | 1,08× | 437,6 → 193,7 | 2,26× |
| Cascade, PNG | 8 857 467 | 8 845 725 | 11 742 | 426,3 → 184,1 | 2,32× | 280,1 → 123,6 | 2,27× |
| Huit JPEG | 16 193 986 | 16 193 469 | 517 | 33,9 → 16,0 | 2,12× | 18,4 → 13,9 | 1,32× |
| Ensemble | 28 495 977 | 28 433 297 | 62 680 | 976,4 → 723,8 | 1,35× | 1023,4 → 484,0 | 2,11× |

[Résultats détaillés](corpus/photos.csv) · [Sources, crédits et transformations](corpus/README.md)

Les entrées totalisent 30 012 598 octets. Les gains sont comptés par rapport à la sortie 0.1.5. Trois JPEG porteurs d’un segment APP13 complexe restent identiques à leur entrée. Le gain du PNG du chat pèse lourd dans le total. Ce corpus a servi à la mise au point de la recherche. Il ne permet pas de prédire une moyenne pour une photothèque.

## Ce qui change pour les PNG

- Le mode « Approfondie » fournit le premier résultat vérifié. Sur les PNG fixes RGB8 ou RGBA8 non entrelacés de 256 pixels ou plus sur chaque côté, le nouvel essai exige au moins 1 Mio de pixels, moins de 32 Kio de pixels par ligne et un flux compressé d’au moins un huitième du poids des pixels.
- Le réseau lit les cinq variantes de la première bande, d’environ 12 Kio ou une ligne si elle est plus large. Le parseur LastPNG mesure le coût de chaque ligne dans son contexte. Pour le départ, chaque choix inclut aussi le coût prédit de la bande, pondéré par 0,6. La suite repose sur les répétitions réellement observées.
- Jusqu’à 2 Mio filtrés, la recherche élargie reste en concurrence. Au-delà de 2 et jusqu’à 4 Mio, pour 4 096 lignes au plus, le moteur conserve aussi une recherche incrémentale de niveau 8 et Zopfli classique par blocs de 256 Kio. Sur Paris, elle compense une hausse de 3 043 octets observée lors d’un premier essai.
- Au-delà de 2 Mio, si une nouvelle disposition des filtres est disponible, un gain vérifié évite de relancer Zopfli sur la disposition initiale. Un échec déclenche une nouvelle compression de celle-ci. Chaque fichier conserve son meilleur résultat vérifié parmi les essais effectués et l’entrée. Les choix différents peuvent occasionner une hausse face à une version précédente sur d’autres fichiers.

[Pourquoi limiter le réseau au démarrage](ablation.md) · [Code de la recherche](../../crates/png-engine/src/maximum.rs) · [Deux sorties du réseau](model/)

## Contrôles complémentaires

- Sur le [corpus antérieur de 1 500 fichiers](../selection/CORPUS.md), le total passe de 13 533 662 à 13 533 637 octets. **Sept fichiers plus petits et 1 493 identiques octet pour octet.** Six JPEG économisent ensemble 21 octets et un TIFF en gagne quatre. Les trois PNG Kodak les plus grands sont aussi repris dans l’analyse des filtres. [Par groupe](regression/summary.csv) · [Par format](regression/formats.csv) · [Par fichier](regression/files.csv)
- Les [14 contrôles sur sept formats](formats/) ont donné les mêmes octets pour les deux versions. Dans une [exploration distincte](formats/EXPLORATION.md), un des 64 fichiers TIFF et PSD gagne 6 octets, les 63 autres sont identiques. Les 64 essais dérivent de 16 scènes. Le test KRA se limite au conteneur ZIP.
- Les tests JPEG contrôlent les coefficients canoniques avec jpegtran, les pixels décodés avec FFmpeg et les marqueurs. Pour les PNG, le banc vérifie les valeurs RGBA 16 bits et les métadonnées. Le protocole respecte les [conditions propres à chaque format](../README.md). Aucune entrée n’est traitée en mode avec perte.

### Durée et consommation de calcul

Sur les onze grandes photos, la durée cumulée baisse de 25,9 % et le temps CPU de 52,7 %. La photographie du chat a toutefois pris 30,4 secondes de plus sur le Mac, malgré une baisse de 134,5 secondes de calcul. Sur les 1 500 fichiers de référence, la durée cumulée passe de 721,8 à 661,3 secondes, mais la consommation CPU augmente de 1 485,4 à 1 927,6 secondes (+29,8 %). La référence et les nouveaux essais se sont déroulés sous des charges différentes. Ces deux campagnes ne suffisent pas à isoler la cause de ces écarts, ni à garantir un gain sur les petits fichiers.

## Lecture et reproduction

Mesures sur Mac Apple Silicon, en mode Maximum sur CPU. Les durées comprennent le démarrage du programme et les entrées-sorties. Le temps CPU cumule utilisateur et système, y compris les tâches parallèles. Un facteur supérieur à 1 correspond à une accélération. Le Mac était chargé et plusieurs travaux se chevauchaient. Le tableau des onze photos et celui des 1 500 fichiers reposent sur un seul passage par version. Les totaux additionnent les temps individuels. Ils ne mesurent ni un dépôt simultané dans la fenêtre ni une comparaison avec d’autres applications.

Les exécutables sont le programme signé de la 0.1.5 et la compilation de publication 0.1.6 avant signature Developer ID (`352959794d091055fa8d894d2262e66edcd614573a1c7e399d03efae8763969b`). La signature change l’empreinte du binaire. Les entrées et les résultats sont identifiés par SHA-256. Pour reproduire les 1 500 comparaisons, suivre la [préparation initiale](../selection/), conserver les mêmes huit groupes et passer les noms de séries `final015` et `final016` à [measure.py](../selection/measure.py). Comparer ensuite les répertoires des mesures.

```sh
python3 -B bench/selection/compare.py --baseline v015 "$runs015" "$runs016" "$new_results"
```
