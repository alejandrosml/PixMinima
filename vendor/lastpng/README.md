# LastPNG 0.6.0 en Rust scalaire

Cette adaptation indépendante encode un **raster PNG statique** avec les six niveaux de LastPNG. La bibliothèque et son compresseur DEFLATE se trouvent dans ce dossier. Le modèle de choix des filtres est intégré à la compilation. L’encodage fonctionne hors ligne avec la bibliothèque standard de Rust.

**Pour conserver les couleurs sous l’alpha zéro, utiliser `EncoderOptions::exact(level)`.** Le raccourci amont qui accepte directement un `Level` garde `exact = false` pour compatibilité. Des couleurs invisibles peuvent alors être modifiées. L’option exacte préserve les échantillons de couleur, y compris transparents. La représentation PNG, la palette et la profondeur peuvent changer.

## Compiler et tester

Rust stable avec édition 2024. Contrôle effectué avec Rust 1.100.0 sur macOS Apple Silicon. Depuis ce dossier, utiliser ces commandes sous macOS ou Linux. Les cibles sont écrites dans un répertoire temporaire.

```sh
export CARGO_TARGET_DIR="$(mktemp -d)"
cargo fetch --locked
cargo build --release --locked --offline --workspace -j1
cargo tree --locked --offline -p lastpng-scalar -e normal
cargo test --locked --offline --workspace --release --all-features -j1 -- --test-threads=1
```

La première préparation de Cargo demande une connexion si le cache est vide. Cargo doit résoudre les dépendances des tests même pour une commande de construction dans cet espace de travail. Seuls les tests utilisent `miniz_oxide 0.9.1` et `adler2 2.0.1`. Les dépendances normales se limitent au sous-dossier `deflate/`.

## L’utiliser en bibliothèque

Exemple de dépendance à adapter à l’emplacement local dans le `Cargo.toml` de l’application consommatrice.

```toml
[dependencies]
lastpng = { package = "lastpng-scalar", path = "../LastPNG-Rust-sur-0.6.0" }
```

Exemple minimal pour deux pixels RGBA, dont le premier est invisible.

```rust
use lastpng::{BitDepth, ColorType, Encoder, EncoderOptions, Level, PixelFormat, PixelLayout};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = [39, 234, 18, 0, 117, 162, 34, 255];
    let format = PixelFormat::new(ColorType::Rgba, BitDepth::Eight, PixelLayout::Packed);
    let options = EncoderOptions::exact(Level::MaxEffort);
    let mut png = Vec::new();
    Encoder::from_buffer(2, 1, format, &source, options)?.write_png(&mut png)?;
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    Ok(())
}
```

Les lignes sont désentrelacées, de haut en bas, sans octet de filtre. Les échantillons sur 16 bits sont en ordre grand-boutiste. Pour les images indexées, fournir les tables de palette et de transparence utiles dans `PixelFormat`. Le niveau 5, `Extra`, permet de comparer avec le niveau 6, `MaxEffort`, qui peut exploiter le modèle de choix de filtre.

Le programme `examples/lastsafe.rs` reçoit un format binaire de test borné, décrit dans son générateur de cas du laboratoire. Il ne faut pas lui passer un fichier PNG. Le décodeur de `src/test_png.rs` sert uniquement aux tests sur des données de confiance et reste hors des bibliothèques de production.

## Ce qui change

- Les chemins portables remplacent les points d’entrée SIMD spécialisés, les accès non vérifiés et les appels C. Le compilateur peut toujours vectoriser le code Rust. L’interface C, le greffon Pillow, le programme de ligne de commande et les scripts de construction sont absents.
- Les deux bibliothèques et l’exemple interdisent `unsafe_code`. La somme CRC-32 des blocs PNG est calculée localement. Le flux DEFLATE rapide écrit dans un tampon initialisé, contrôle la longueur puis le tronque.
- Les 10 348 octets de `models/rows.f32le` sont ceux du paquet publié. La variable `LASTPNG_MAX_EFFORT_MODEL` n’a aucun effet. SHA-256 du modèle `4c776db0a9378b26fdc9f17b7da0efdd92bacc4da219409881ec449699d5126d`.
- `EncoderOptions::exact` est une commodité ajoutée ici. Les types des bibliothèques s’importent sous les noms `lastpng` et `lastpng_deflate`. Les paquets locaux ont le suffixe `-scalar` et leur publication Cargo est désactivée.
- Les tests du traitement des pixels emploient un lecteur de test minimal pour garder la vérification stricte du graphe Rust. Le lecteur ne prend en charge que les fichiers statiques produits dans ces tests. Il vérifie les blocs, décompresse le flux zlib, inverse les filtres et développe si nécessaire les palettes et la transparence.

## Limites d’une intégration

Un encodeur de pixels ignore les métadonnées du fichier d’origine. Conserver séparément les profils colorimétriques et les blocs utiles, valider leur compatibilité avec la nouvelle représentation puis relire l’image produite. Activer aussi `preserve_color_space` pour conserver la famille colorimétrique lors d’une réinsertion ICC. Écarter les APNG. Imposer des limites de taille, de mémoire et de durée au niveau de l’application. Garder l’original si les vérifications échouent ou si le fichier complet grossit.

L’interdiction du Rust non sûr concerne le code compilé des paquets qui ont été contrôlés. Elle n’exclut ni les erreurs logiques, ni les paniques, ni un épuisement des ressources. Les performances SIMD publiées par l’auteur s’appliquent à l’original. Cette variante n’est pas évaluée sur toutes les architectures.

## Provenance et licences

Adaptation locale du 19 décembre 2026 à partir des archives Cargo [lastpng 0.6.0](https://crates.io/crates/lastpng/0.6.0) et [lastpng-deflate 0.6.0](https://crates.io/crates/lastpng-deflate/0.6.0), qui déclarent toutes deux le [commit source 5f738d1](https://github.com/homm/lastpng/tree/5f738d1b47c6f4ccdaae825ef8dc2d28153adf99). [Annonce de la version](https://github.com/homm/lastpng/releases/tag/v0.6.0) et [documentation originale](README-amont.md). Les interfaces et mesures du document d’origine concernent sa propre distribution.

LastPNG et LastPNG-DEFLATE © 2026 Aleksandr Karpinskii. Les adaptations locales sont sous licence MIT comme les paquets d’origine. Conserver les trois notices [LICENSE](LICENSE), [deflate/LICENSE](deflate/LICENSE) et [fdeflate MIT](deflate/licenses/fdeflate-LICENSE-MIT) lors d’une redistribution.
