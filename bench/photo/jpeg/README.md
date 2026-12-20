# Photos JPEG et mode Maximum de PixMinima 0.1.6

Ce banc isole le module JPEG utilisé par Maximum. Il compare le code de la 0.1.5 et celui de la 0.1.6 avec les mêmes photos et le même décodeur de vérification. Il exclut l’interface, la file de traitement et les autres formats. Les sept fichiers de mise au point correspondent à quatre scènes et trois variantes de test. Les [mesures de l’application](../corpus/README.md) utilisent un protocole distinct.

## Ce que la recherche réutilise

1. [Le moteur JPEG](../../../crates/formats/src/jpeg.rs) et [smallpeg](../../../crates/formats/vendor/smallpeg/src/optimize.rs) partageaient déjà les mêmes invariants de fidélité. Chaque recherche décodait la source à nouveau. Maximum construit désormais une seule grille de coefficients pour produire le séquentiel, deux variantes progressives ordinaires et les trois recherches par échantillonnage. Les plafonds de 1 024, 4 096 et 8 192 blocs restent inchangés.
2. [Le comptage des symboles](../../../crates/formats/vendor/smallpeg/src/symbols.rs) calcule simultanément trois masques de significativité sur chaque bloc 8×8. Les bandes AC utilisent les positions non nulles des coefficients triés. Les plans partagent leur analyse DC et leurs histogrammes AC exacts. [La recherche des tables](../../../crates/formats/vendor/smallpeg/src/progressive.rs) écarte une table déjà active seulement si elle manque de symboles ou si le coût minimal, avant échappement des octets FF, atteint déjà le coût du meilleur scan.
3. [Un cache propre à la photo](../../../crates/formats/vendor/smallpeg/src/packets.rs) retient les scans AC autonomes avec leur table et leur en-tête. Les paramètres de la bande, de la composante, du raffinement et du réglage Huffman conditionnent le réemploi. Le changement de sélecteur modifie simultanément la définition de table et l’en-tête du scan. Le plafond de stockage des octets AC vaut 16 Mio. Les deux scripts DC, courant et meilleur, sont limités à 4 Mio chacun. Ces plafonds excluent les structures auxiliaires, copies provisoires et tampons habituels du codec.
4. Un candidat supplémentaire combine le script DC complet et des intervalles AC obtenus par programmation dynamique. Une coupure est éligible si aucun premier scan ni aucun raffinement de ce plan ne la traverse. Les fréquences d’un intervalle conservent ainsi leur séquence complète de plans de bits. Le candidat doit tenir en 96 scans. Une absence dans le cache peut interdire une combinaison. Les plans antérieurs restent en compétition. Une prédiction apprise écartant des plans aurait compromis ce dernier point.
5. Le classement porte sur la taille du JPEG émis après regroupement des tables. Pour le fichier retenu, le moteur compare les marqueurs, la géométrie, les quantificateurs, les coefficients et les pixels décodés. Si un contrôle échoue, il rejoue les recherches indépendantes avec leurs propres vérifications. Aucune requantification, aucun téléchargement et aucun fil de calcul supplémentaire ne sont nécessaires.

## Mesures

Sur l’original de la tour Eiffel (15,56 Mpx), le temps CPU moyen descend de **8,306 à 3,450 secondes**, soit une accélération de **2,41×**. La sortie perd encore 779 octets par rapport à la 0.1.5. Le pic mémoire du processus descend de 366,5 à 303,7 Mio. La réduction de taille reste modeste face au temps gagné.

Le tableau donne les tailles de sortie en octets et les temps CPU en secondes pour les deux versions. Les [40 mesures brutes](results.csv) proviennent de deux passages par version sur dix fichiers, sans régression de taille ni échec de vérification. La colonne « Paires » compte les comparaisons par fichier.

| Photo | Mpx | 0.1.5 | 0.1.6 | Écart | CPU 0.1.5 | CPU 0.1.6 | Facteur | Pic RSS (Mio) | Paires |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Tour_Eiffel_Wikimedia_Commons.jpg | 15.56 | 4858093 | 4857314 | -779 | 8.306 | 3.450 | 2.41× | 366.5 → 303.7 | 2 |
| Eiffel-progressive-test.jpg | 15.56 | 4858093 | 4857314 | -779 | 9.236 | 3.795 | 2.43× | 371.4 → 304.3 | 2 |
| Hopetoun_falls.jpg | 6.29 | 2954043 | 2954043 | 0 | 0.009 | 0.005 | 1.62× | 10.5 → 7.7 | 2 |
| Hopetoun_falls-test.jpg | 6.29 | 2713105 | 2712485 | -620 | 5.343 | 2.779 | 1.92× | 197.2 → 161.9 | 2 |
| Cat03.jpg | 2.56 | 279603 | 279603 | 0 | 0.006 | 0.004 | 1.42× | 2.8 → 2.6 | 2 |
| Cat03-test.jpg | 2.56 | 247085 | 247085 | 0 | 0.781 | 0.536 | 1.46× | 67.5 → 65.2 | 2 |
| Golde33443.jpg | 0.77 | 178479 | 178479 | 0 | 0.981 | 0.823 | 1.19× | 27.2 → 19.9 | 2 |
| hubble_deep_field.jpg | 0.87 | 493856 | 493856 | 0 | 2.282 | 1.782 | 1.28× | 41.1 → 34.8 | 2 |
| retina.jpg | 1.99 | 252603 | 252603 | 0 | 0.955 | 0.747 | 1.28× | 41.6 → 38.7 | 2 |
| rocket.jpg | 0.27 | 107655 | 107655 | 0 | 0.996 | 0.882 | 1.13× | 16.6 → 11.5 | 2 |

La variante progressive d’Eiffel contient les mêmes coefficients que l’original. Les deux lignes ne constituent donc pas deux scènes indépendantes. Les originaux Hopetoun et Cat03 comportent un segment Photoshop APP13 et les deux versions les laissent strictement intacts. Pour tester la voie de compression sur les mêmes grandes images, [fixtures.py](fixtures.py) crée à part les deux copies désignées par `-test` sans ce segment. Ce traitement intervient uniquement dans la préparation du banc. Le gain publié se calcule entre les deux versions alimentées avec la même copie. Il n’inclut aucun octet retiré pendant la préparation.

Le temps CPU est la moyenne des durées utilisateur et système cumulées par processus, démarrage et entrées-sorties compris. L’accélération est le rapport des moyennes avant arrondi. Le pic RSS est le maximum observé par version, en Mio. La durée écoulée du seul appel à Maximum figure dans la colonne `module_s` des fichiers bruts. La machine exécutait aussi d’autres travaux. Les durées écoulées sont donc particulièrement variables. Ces mesures sur un petit nombre de photos ne préjugent pas du gain sur un autre Mac ou sur un lot arbitraire.

## Protocole et vérifications

Le 20 décembre 2026 UTC, macOS 27.2.1 arm64, rustc 1.100.0, libjpeg-turbo 3.2.1, FFmpeg 9.1. Un seul processus mesuré à la fois, dans l’ordre 0.1.5 puis candidat et dans l’ordre inverse au tour suivant. [Le constructeur](build.py) copie le vrai module, ses fonctions partagées et le fork smallpeg. Le profil release utilise ThinLTO et une seule unité de génération de code. Les fichiers JPEG de la référence locale `164d01f` ont été comparés octet par octet à ceux du tag `v0.1.5`.

Après chaque mesure, [le script](measure.py) calcule les empreintes des JPEG recodés par `jpegtran -copy none -progressive -optimize` puis des pixels RGBA 16 bits par canal issus de FFmpeg sans autorotation. La première comparaison externe complète le contrôle interne des coefficients. [Le vérificateur de marqueurs](../../verify.py) compare dans l’ordre les segments APP0 à APP15, les commentaires et les octets après EOI. Le script s’arrête si l’une de ces comparaisons échoue, si la source change, si le résultat d’une version change d’un tour à l’autre ou si la 0.1.6 grossit un fichier par rapport à la 0.1.5.

## Reproduire

Depuis la racine du dépôt avec Cargo, Git, Python 3.10+, jpegtran et FFmpeg dans le PATH. Les images ne sont pas redistribuées. Placer les quatre fichiers d’origine de Wikimedia Commons dans un répertoire `ORIGINAUX` en conservant exactement leurs noms. Les [empreintes du banc](inputs.sha256) sont vérifiées avant toute mesure.

- [Tour Eiffel, Benh LIEU SONG](https://commons.wikimedia.org/wiki/File:Tour_Eiffel_Wikimedia_Commons.jpg), [chutes de Hopetoun, DAVID ILIFF](https://commons.wikimedia.org/wiki/File:Hopetoun_falls.jpg) et [Cat03, Fir0002/Flagstaffotos](https://commons.wikimedia.org/wiki/File:Cat03.jpg) sont aussi référencés dans le [manifeste photo](../corpus/sources.csv).
- [Golde33443, Golden Trvs Gol twister](https://commons.wikimedia.org/wiki/File:Golde33443.jpg) complète le banc avec une petite photo de 800 × 965 pixels.
- Pour les trois contrôles complémentaires, télécharger les fichiers JPEG de la rubrique `files` du [manifeste scikit-image](../../corpus.json) dans un répertoire `SCIKIT`. Ce manifeste fournit l’URL de base et les empreintes.

```sh
lab=$(mktemp -d)
export CARGO_TARGET_DIR="$lab/target"
b=bench/photo/jpeg
cargo fetch --locked
python3 -B "$b/build.py" "$lab/base" --rev v0.1.5
python3 -B "$b/build.py" "$lab/new"
python3 -B "$b/fixtures.py" "$ORIGINAUX" "$lab/in"
python3 -B "$b/measure.py" "$lab/base/probe" "$lab/new/probe" "$lab/in" "$lab/out" > "$lab/photos.csv"
python3 -B "$b/measure.py" "$lab/base/probe" "$lab/new/probe" "$SCIKIT" "$lab/out-2" > "$lab/scikit.csv"
python3 -B "$b/summary.py" "$lab/photos.csv" "$lab/scikit.csv"
```

Tests de la version de travail et du fork autonome depuis la racine avec le même répertoire temporaire. La copie du fork permet à Cargo de créer un verrou de test sans écrire dans le répertoire du fournisseur.

```sh
cargo test --locked -j2 -p pixminima-formats --lib jpeg::tests -- --test-threads=1
cp -R crates/formats/vendor/smallpeg "$lab/vendor-tests"
cargo test --offline --manifest-path "$lab/vendor-tests/Cargo.toml" --lib -j2
cargo clippy --offline --manifest-path "$lab/vendor-tests/Cargo.toml" --all-targets -j2 -- -D warnings
```

Les tests couvrent notamment les sept candidats sur une image 127 × 95, la réutilisation d’une sortie progressive en entrée, le repli après altération volontaire d’un commentaire, les bandes avec raffinements croisés, les tables incomplètes et le passage de la limite de 32 767 fins de blocs consécutives.

Pour contrôler davantage de dispositions de blocs, [geometry.py](geometry.py) engendre avec `cjpeg` vingt fichiers déterministes, du 7 × 7 au 173 × 217. Le jeu couvre le gris, le 4:4:4, le 4:2:2 et le 4:2:0, les flux séquentiels et progressifs, avec et sans marqueurs de reprise. Les vingt comparaisons ont passé les mêmes contrôles de taille et de fidélité. Ces fichiers de synthèse sont exclus du tableau des performances.

```sh
python3 -B "$b/geometry.py" "$lab/geometry"
python3 -B "$b/measure.py" "$lab/base/probe" "$lab/new/probe" "$lab/geometry" "$lab/out-geo" --rounds 1 > "$lab/geometry.csv"
python3 -B "$b/summary.py" "$lab/geometry.csv"
```
