# PixMinima 0.1.5 · Maximum

[Changements du moteur](../../docs/0.1.5.md) · [Constitution du corpus](CORPUS.md) · [Contrôles par format](../README.md)

La comparaison porte sur la [0.1.4 locale](https://github.com/alejandrosml/PixMinima/commit/a399784171050e84b89792bc6ee1683cd8a602dc) et la 0.1.5, en mode Maximum sans perte sur CPU. Les 1 500 fichiers ont chacun une empreinte SHA-256 distincte. La 0.1.4 incorpore déjà les optimisations de la recherche JPEG et des profils ICC décrites dans les [notes de développement](../../docs/0.1.4.md). Cette référence permet d’isoler les changements intervenus ensuite. La version publique précédente était la 0.1.3.

## Résultats face à la 0.1.4

**17 PNG sont plus petits, 1 483 fichiers sont identiques octet par octet et aucun fichier n’est plus lourd.** Les 1 500 entrées passent de 15 298 326 à 13 533 662 octets, soit 11,54 % d’économie sur les originaux. La 0.1.4 obtenait déjà 13 534 606 octets. L’apport supplémentaire est de **944 octets, soit 0,007 %** de la taille obtenue en 0.1.4. Sur les 1 500 originaux, 1 253 ont été réduits et 247 sont restés intacts.

| Lot | Fichiers | 0.1.4 en octets | 0.1.5 en octets | Fichiers améliorés |
| --- | ---: | ---: | ---: | ---: |
| Exploration | 1 000 | 5 331 327 | 5 331 327 | 0 |
| Validation | 250 | 1 345 612 | 1 345 612 | 0 |
| Extension ciblée RGBA | 187 | 170 918 | 170 822 | 14 |
| Photos | 18 | 4 750 693 | 4 750 693 | 0 |
| Référence historique | 11 | 1 687 775 | 1 686 927 | 3 |
| Complément historique | 6 | 146 143 | 146 143 | 0 |
| Synthèse | 8 | 90 445 | 90 445 | 0 |
| Couverture des formats | 20 | 11 693 | 11 693 | 0 |

[Résultats et temps par lot](results/v014/summary.csv) · [Formats](results/v014/formats.csv) · [Tailles et empreintes des 1 500 fichiers](results/v014/files.csv)

Les 187 icônes de l’extension RGBA ont été choisies pour tester les couleurs invisibles. Leurs 96 octets gagnés ne représentent pas une estimation du gain moyen sur une collection personnelle. Les 848 autres octets proviennent de trois images historiques, `astronaut.png` (642), `horse.png` (125) et `bw_text.png` (81).

### Contribution de LastPNG

[replay.py](replay.py) utilise une copie temporaire du moteur Rust pour relever le niveau choisi, puis applique la nouvelle étape de compression aux originaux avec les résultats de la 0.1.4 comme seuil. Les 755 résultats PNG et APNG ainsi obtenus correspondent aux fichiers de la 0.1.5 au dernier octet. Ce contrôle isole l’effet de cette étape sur ce corpus. [Données du rejeu](results/v014/replay.csv)

| Choix de la stratégie | Fichiers | Résultats plus petits | Octets gagnés |
| --- | ---: | ---: | ---: |
| Recherche existante seule | 540 | 0 | 0 |
| LastPNG niveau 5 | 24 | 1 | 642 |
| LastPNG niveau 6 | 191 | 16 | 302 |

Les temps cumulés de la première campagne sont de 1 482,8 s de CPU en 0.1.4 et 1 486,4 s en 0.1.5 (+0,24 %). Les temps écoulés atteignent respectivement 819,4 s et 869,8 s. La charge du Mac variait entre les passages. Ces mesures n’établissent aucune accélération générale par rapport à la 0.1.4.

Les mesures ci-dessus portent sur le moteur de compression définitif avant une correction du calcul de mémoire pour le traitement en lot. Cette correction concerne les PNG dont le raster tient dans 1 Mio mais dépasse ce seuil si l’on compte un octet de filtre par ligne. Aucune des 1 500 entrées ne se situe dans cet intervalle. Trois tests complémentaires sur le binaire signé ont validé des PNG RGBA8 de 511, 512 et 513 pixels de large et 512 de haut, avec préservation des couleurs sous transparence.

## Ce que mesure le test

[measure.py](measure.py) invoque une fois la CLI par lot, avec un dossier de sortie neuf. Le temps écoulé inclut le démarrage, la compression, les vérifications internes et les écritures. Le temps CPU cumule les temps utilisateur et système du processus. Les contrôles externes sont effectués hors chronométrage. La machine exécutait aussi des compilations et d’autres tests. Les durées de lots séparés ne permettent pas d’attribuer un changement de vitesse à une version.

[compare.py](compare.py) rapproche les entrées par lot, nom et empreinte, rejette les doublons et contrôle les totaux d’octets. Une sortie doit être identique à l’entrée ou strictement plus petite et validée par [verify.py](../verify.py). Pour les PNG, les contrôles comprennent les échantillons de chaque canal, y compris les couleurs des pixels invisibles, et les métadonnées prises en charge. La comparaison échoue aussi si la 0.1.5 produit un fichier plus lourd que la 0.1.4.

## Reproduire les mesures

Préparer les 1 455 nouvelles entrées selon [CORPUS.md](CORPUS.md). Garder les variables `corpus` et `python` du guide dans le même terminal. Les 45 autres cas utilisent les [jeux historiques](../README.md) et huit PNG de synthèse. Leurs outils comprennent aussi `cwebp`.

```sh
"$python" -B bench/run.py --prepare-only --corpus "$corpus/history" --suites primary extended coverage
"$python" -B bench/selection/synthetic.py "$corpus/history/synth"
```

Dans un clone Git avec l’historique, compiler les deux exécutables avec la même chaîne Rust. Les mesures de référence viennent d’un Mac Apple Silicon. La fonctionnalité Metal est incluse dans l’application, le paramètre `--compute cpu` fixe le moteur de ce test.

```sh
git worktree add --detach "$corpus/base" a399784171050e84b89792bc6ee1683cd8a602dc
cargo build --locked --release -p pixminima --features pixminima/metal \
  --manifest-path "$corpus/base/Cargo.toml" --target-dir "$corpus/base-target"
cargo build --locked --release -p pixminima --features pixminima/metal \
  --target-dir "$corpus/new-target"
set -- "$corpus/inputs/validation" "$corpus/history/primary" "$corpus/history/extended" \
  "$corpus/history/synth" "$corpus/history/coverage" "$corpus/inputs/rgba" \
  "$corpus/inputs/photos" "$corpus/inputs/exploration"
"$python" -B bench/selection/measure.py "$corpus/base-target/release/pixminima" \
  "$corpus/before" ref014 "$@"
"$python" -B bench/selection/measure.py "$corpus/new-target/release/pixminima" \
  "$corpus/after" final015 "$@"
"$python" -B bench/selection/compare.py "$corpus/before" "$corpus/after" "$corpus/comparison"
"$python" -B bench/selection/replay.py "$corpus/before/ref014" "$corpus/after/final015" "$@"
```

Pour tester l’application distribuée, remplacer le second exécutable par le chemin de `PixMinima.app/Contents/Helpers/pixminima`. Les fichiers `summary.csv`, `formats.csv` et `files.csv` sont créés dans `$corpus/comparison`. Une version différente des bibliothèques d’image peut changer certaines entrées. Contrôler leurs empreintes avant de comparer deux campagnes.

## Vérifications complémentaires

```sh
"$python" -B bench/selection/deflate.py
./scripts/audit-codecs.py
cargo test --locked --manifest-path vendor/lastpng/Cargo.toml --release --workspace --all-features
```

[deflate.py](deflate.py) compile les versions précédente et actuelle du compresseur Zenzop dans le même exécutable temporaire. Sur 264 combinaisons de tailles, motifs et paramètres, les flux DEFLATE sont identiques octet par octet et se décodent tous vers la source. Ce contrôle ne couvre pas toutes les entrées possibles. L’audit interdit `unsafe` à la compilation sur les codecs actifs et leurs dépendances. Les [limites de cet audit](../../docs/safety.md) distinguent les codecs des autres composants de l’application.
