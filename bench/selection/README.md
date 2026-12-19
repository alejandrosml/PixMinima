# PixMinima 0.1.5 · Maximum

[Changements du moteur](../../docs/0.1.5.md) · [Constitution du corpus](CORPUS.md) · [Contrôles par format](../README.md)

La comparaison porte sur la [0.1.4 locale](https://github.com/alejandrosml/PixMinima/commit/a399784171050e84b89792bc6ee1683cd8a602dc) et la 0.1.5, en mode Maximum sans perte sur CPU. Les 1 500 fichiers ont chacun une empreinte SHA-256 distincte. La 0.1.4 incorpore déjà les optimisations de la recherche JPEG et des profils ICC décrites dans les [notes de développement](../../docs/0.1.4.md). Cette référence permet d’isoler les changements intervenus ensuite. La version publique précédente était la 0.1.3.

## Ce que mesure le test

- Les 1 000 fichiers d’exploration et les 250 de validation représentent plusieurs formats et de nombreuses petites images. Le résultat de chaque fichier est identique octet par octet entre les deux moteurs lors de la première comparaison.
- Sur 187 icônes RGBA supplémentaires, 14 deviennent plus petites et 173 restent identiques. Le lot passe de 170 918 à 170 822 octets. Ces images ont été choisies spécialement pour tester le chemin de LastPNG avec des couleurs invisibles. Elles ne constituent pas une estimation du gain moyen sur une collection personnelle.
- Les 18 photos et les 45 cas historiques complètent la couverture avec des images de plus grandes dimensions, des animations, des fichiers multicouches, du bruit et des cas sensibles aux métadonnées.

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
```

Pour tester l’application distribuée, remplacer le second exécutable par le chemin de `PixMinima.app/Contents/Helpers/pixminima`. Les fichiers `summary.csv` et `files.csv` sont créés dans `$corpus/comparison`. Une version différente des bibliothèques d’image peut changer certaines entrées. Contrôler leurs empreintes avant de comparer deux campagnes.

## Vérifications complémentaires

```sh
"$python" -B bench/selection/deflate.py
./scripts/audit-codecs.py
cargo test --locked --manifest-path vendor/lastpng/Cargo.toml --release --workspace --all-features
```

[deflate.py](deflate.py) compile les versions précédente et actuelle du compresseur Zenzop dans le même exécutable temporaire. Sur 264 combinaisons de tailles, motifs et paramètres, les flux DEFLATE sont identiques octet par octet et se décodent tous vers la source. Ce contrôle ne couvre pas toutes les entrées possibles. L’audit interdit `unsafe` à la compilation sur les codecs actifs et leurs dépendances. Les [limites de cet audit](../../docs/safety.md) distinguent les codecs des autres composants de l’application.
