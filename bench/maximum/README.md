# PixMinima 0.1.7 · Maximum

[Français](#résultats) · [English](#english) · [Protocol and reproduction](PROTOCOL.md) · [macOS checks](../../docs/verification.md)

## Résultats

**Sur 16 grands PNG traités un par un, la durée cumulée passe de 45 min 43 s à 11 min 39 s**, soit une accélération de **3,93×**. Les 16 fichiers de sortie sont identiques à l’octet près à ceux de la 0.1.6. Le deuxième passage inverse l’ordre des deux versions pour chaque image. Il donne **3,66×**. Le site utilise le premier passage.

L’essai porte sur les exécutables signés, en ligne de commande, avec calcul sur le processeur et compression sans perte. Le Mac de test est un M1 Max à 10 cœurs avec 64 Gio de mémoire sous macOS 27.2.1. Les fichiers proviennent de la [collection Imazen-26](https://github.com/imazen/imazen-26/tree/1c889975105aed174fb3427da042accd11fb5fef). Le [protocole](PROTOCOL.md) donne la méthode de sélection et les limites de chaque mesure.

| Images traitées séparément | 0.1.6 | 0.1.7 | Rapport des durées cumulées | Rapport médian par image | Plus rapides |
| --- | ---: | ---: | ---: | ---: | ---: |
| Photos de 12 Mpx | 22 min 50 s | 05 min 49 s | 3,92× | 3,92× | 8/8 |
| Reproductions de musées | 22 min 53 s | 05 min 49 s | 3,93× | 3,81× | 8/8 |
| Deux autres grands PNG | 1 h 07 min 57 s | 19 min 29 s | 3,49× | 3,69× | 2/2 |
| Validation, 16 fichiers | 45 min 43 s | 11 min 39 s | 3,93× | 3,86× | 16/16 |
| Ensemble comparable, 18 fichiers | 1 h 53 min 40 s | 31 min 08 s | 3,65× | 3,86× | 18/18 |
| Validation, ordre inversé | 49 min 48 s | 13 min 37 s | 3,66× | 3,64× | 16/16 |

Le groupe de validation réunit les 8 photos de 12 Mpx et les 8 reproductions. L’accélération varie de 3,37× à 4,52× selon l’image au premier passage. Les deux autres fichiers acceptés par les deux versions sont les images 1519 et 1547. Ils sont comptés uniquement dans la comparaison élargie. Les deux images de 49,9 Mpx n’entrent dans aucun rapport de vitesse.

### Mémoire, temps CPU et énergie

Chaque cellule donne les mesures de 0.1.6 puis de 0.1.7. Les durées CPU et l’énergie estimée sont cumulées par groupe. Le pic mémoire est le maximum observé pour un seul processus.

| Groupe | Temps CPU (s) | Pic mémoire (Mio) | Énergie du processus estimée (J) |
| --- | ---: | ---: | ---: |
| Photos de 12 Mpx | 1 358,8 → 1 598,1 | 566,0 → 1 013,0 | 4 515,0 → 4 677,1 |
| Reproductions de musées | 1 351,6 → 1 616,1 | 740,2 → 1 376,2 | 4 518,0 → 4 621,2 |
| Deux autres grands PNG | 3 978,6 → 4 616,8 | 706,3 → 1 130,2 | 13 738,5 → 13 211,4 |
| Validation, 16 fichiers | 2 710,4 → 3 214,2 | 740,2 → 1 376,2 | 9 033,0 → 9 298,3 |
| Ensemble comparable, 18 fichiers | 6 689,0 → 7 831,1 | 740,2 → 1 376,2 | 22 771,5 → 22 509,7 |
| Validation, ordre inversé | 2 852,2 → 3 264,4 | 727,7 → 1 428,1 | 9 040,2 → 9 145,9 |

Au premier passage sur les 16 images, le temps CPU augmente de 18,6 % et l’énergie estimée de 2,9 %. Plusieurs cœurs travaillent à la fois. La mémoire de pointe passe de 740 à 1 376 Mio. Le compteur d’énergie de macOS porte sur le processus. Il ne mesure ni la consommation totale du Mac ni l’autonomie.

La charge moyenne du système sur une minute au démarrage des mesures individuelles va de 3,0 à 111,2 au premier passage et de 5,8 à 109,9 au second. Le Mac est partagé. Les écarts de charge, les choix du planificateur et la mémoire disponible peuvent modifier les résultats. Ces essais ne mesurent ni l’interface graphique ni l’accélération Metal.

### Traitement par dossier

Les deux versions traitent le même lot en une commande. Les durées sont des moyennes sur deux passages, en inversant l’ordre des versions. La colonne du premier résultat mesure le délai avant le premier fichier visible, contrôlé toutes les 50 ms. Il peut s’agir d’images différentes d’un passage à l’autre.

| Lot | Premier résultat (s) | Fin du lot (s) | Rapport des durées | Pic mémoire (Mio) |
| --- | ---: | ---: | ---: | ---: |
| Photos × 8 | 154,7 → 152,5 | 271,4 → 252,2 | 1,08× | 2 709,0 → 2 378,0 |
| Musées × 8 | 124,4 → 133,7 | 334,7 → 244,2 | 1,37× | 2 758,4 → 2 521,7 |
| Lot mixte × 4 | 125,9 → 75,7 | 3 213,7 → 765,9 | 4,20× | 1 638,3 → 1 799,7 |

En moyenne, la durée totale baisse de 7 % pour les huit photos et de 27 % pour les huit reproductions de musée. Le premier résultat du lot musée arrive toutefois environ 9 secondes plus tard. Le lot mixte réunit les fichiers 1043, 3005, 1519 et 1547. Les deux versions peuvent déjà traiter plusieurs fichiers simultanément. Le gain mesuré sur une seule image ne s’applique donc pas directement à un dossier. Les 80 sorties des 12 traitements par lot ont chacune retrouvé l’empreinte obtenue séparément.

### Détail du premier passage

La réduction de taille se rapporte à l’entrée originale. Pour les 18 images acceptées par les deux versions, les sorties ont exactement les mêmes octets. L’amélioration porte sur le temps de calcul. La durée est en secondes.

| ID | Mpx | Entrée (octets) | Sortie (octets) | Réduction | 0.1.6 | 0.1.7 | Rapport |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1043 | 12,00 | 19 800 824 | 16 034 477 | 19,0 % | 107,5 | 31,9 | 3,37× |
| 1025 | 12,00 | 15 601 977 | 12 942 139 | 17,0 % | 194,4 | 45,4 | 4,28× |
| 1245 | 12,00 | 14 359 701 | 11 454 463 | 20,2 % | 219,6 | 60,8 | 3,61× |
| 1233 | 12,00 | 16 021 085 | 13 056 998 | 18,5 % | 184,4 | 46,2 | 4,00× |
| 1465 | 12,00 | 19 935 283 | 17 866 569 | 10,4 % | 116,6 | 29,3 | 3,98× |
| 1401 | 12,00 | 16 636 851 | 14 124 938 | 15,1 % | 174,8 | 45,3 | 3,86× |
| 1635 | 12,00 | 14 597 195 | 11 592 478 | 20,6 % | 199,0 | 44,8 | 4,44× |
| 1613 | 12,00 | 14 987 055 | 12 317 931 | 17,8 % | 173,8 | 45,6 | 3,81× |
| 3003 | 11,33 | 14 476 954 | 11 397 348 | 21,3 % | 171,9 | 48,8 | 3,52× |
| 3001 | 20,90 | 27 865 529 | 21 995 245 | 21,1 % | 288,8 | 70,7 | 4,08× |
| 3013 | 12,40 | 18 879 622 | 16 819 350 | 10,9 % | 143,2 | 39,4 | 3,63× |
| 3005 | 6,72 | 9 128 504 | 7 425 021 | 18,7 % | 129,7 | 30,1 | 4,30× |
| 3315 | 9,79 | 10 644 683 | 8 214 850 | 22,8 % | 204,0 | 45,1 | 4,52× |
| 3321 | 9,49 | 16 043 508 | 12 562 578 | 21,7 % | 101,8 | 27,2 | 3,74× |
| 3323 | 14,97 | 24 584 453 | 21 885 731 | 11,0 % | 117,5 | 32,2 | 3,64× |
| 3303 | 11,62 | 13 252 387 | 11 406 358 | 13,9 % | 215,7 | 55,7 | 3,87× |
| 1519 | 19,11 | 10 227 732 | 6 401 501 | 37,4 % | 3 191,2 | 948,0 | 3,37× |
| 1547 | 24,47 | 19 554 954 | 13 534 691 | 30,8 % | 886,1 | 221,2 | 4,01× |
| 1407 | 49,94 | 60 572 168 | 52 800 203 | 12,8 % | limite | 108,2 | — |
| 1454 | 49,94 | 24 639 328 | 17 876 373 | 27,4 % | limite | 142,0 | — |

Les images 1407 et 1454 mesurent 8 160 × 6 120 pixels. L’ancienne limite de 128 Mio de lignes décompressées empêchait leur traitement. Le nouveau plafond de 192 Mio concerne uniquement les PNG fixes RVB et RVBA 8 bits non entrelacés en mode Maximum. Les lignes décompressées et les données hors IDAT sont conservées à l’identique. La photo 1454 avait déjà servi au développement.

### Fidélité des fichiers

En plus des 20 images chronométrées, les deux programmes ont traité **1 571 autres fichiers distincts** répartis en 20 groupes. Ils ont reproduit 549 263 567 octets à partir de 627 193 821 octets d’entrée. L’empreinte SHA-256 de chaque fichier complet correspond à la référence. Les contrôles indépendants diffèrent selon les formats et sont détaillés dans le [protocole](PROTOCOL.md#regression-corpus).

Sur **1 591 entrées distinctes**, la 0.1.7 allège 1 341 fichiers et conserve 250 originaux. Pour les 1 589 entrées communes, toutes les sorties correspondent à celles de la version précédente. Les deux fichiers supplémentaires sont les images de 49,9 Mpx. Les répétitions, les lots et les [contrôles aux limites](limits.py) ne sont pas comptés une deuxième fois.

Les 1 571 cas de régression couvrent 18 formats (BMP, CUR, EXR, GIF, ICO, JPEG, KRA, ORA, PNG, PPM, PSB, PSD, QOI, SVG, SVGZ, TGA, TIFF, WebP).

## English

The signed 0.1.7 helper processed 16 large PNGs individually in **11 min 39 s**, compared with **45 min 43 s** for 0.1.6 on an M1 Max. That is **3.93×** on the first pass and **3.66×** when the order was reversed. All 16 files finished sooner in both runs. Peak resident memory rose from 740 to 1,376 MiB. Both runs used Maximum on the CPU with lossy optimization off. The machine was shared and load varied.

Over two rounds the eight camera images finished 7% sooner and the eight museum images finished 27% sooner. The first museum image took about 9 seconds longer to appear. The mixed group of four files took 12 min 46 s instead of 53 min 34 s, a 4.20× speedup. The [batch table](#traitement-par-dossier) shows the first visible file, total elapsed time and peak resident memory.

Across all 1,589 inputs accepted by both releases, every output matched byte for byte. Two more 49.9 MP images exceeded the previous scanline limit. They are excluded from speed ratios. The new path preserves filtered scanlines and all non-IDAT data. It is limited to still, noninterlaced 8-bit RGB and RGBA PNGs with up to 192 MiB of decompressed scanlines.

## Données et commandes / Data and commands

[Selection](inputs.csv) · [First pass](results.csv) · [Reverse order](repeat.csv) · [Batches](batches.csv) · [Regression manifest](regression.csv) · [Previous release](reference.csv) · [Current release](replay.csv)

From the repository root, recompute the reported totals with Python’s standard library.

```sh
cd bench/maximum
python3 summary.py --repeat repeat.csv --batches batches.csv --reference reference.csv --regression replay.csv
python3 test_summary.py
```
