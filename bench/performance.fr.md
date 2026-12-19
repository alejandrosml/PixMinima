# PixMinima sur M1 Max · 19 décembre 2026

**Pour les essais quotidiens**, ouvre les réglages, choisis **Équilibrée** puis **Copies séparées** et laisse la compression avec perte désactivée. **Maximum** reste le réglage initial de l’application et le remplacement sans sauvegarde reste son mode d’écriture initial. Les préférences précédentes sont conservées. En ligne de commande le profil initial reste **Rapide**.

## Temps et taille sur 11 images

Les 8 PNG et 3 JPEG de [scikit-image 0.25.2](corpus.json) pèsent ensemble 2 170 323 octets. Les temps comprennent le démarrage de la commande, la lecture, les contrôles du moteur et l’écriture de copies. Chaque sortie a également été vérifiée hors chronomètre.

| Mode | Temps du lot | Répétitions | Total final | Réduction du poids initial |
| --- | ---: | ---: | ---: | ---: |
| Maximum de référence | 88,63 s | 1 | 1 693 165 octets | 22,0 % |
| Maximum livré | 59,69 s | 1 | 1 693 165 octets | 22,0 % |
| Équilibrée | **0,95 s** | 3, de 0,92 à 2,75 s | 1 750 647 octets | 19,3 % |
| Rapide | 0,14 s | 3, de 0,13 à 0,21 s | 1 809 018 octets | 16,6 % |

Les temps affichés sont les médianes quand il y a plusieurs répétitions. À réglage Maximum inchangé, le paquet local économise **28,94 s**, soit **32,7 %** sur ce passage. Une compilation de développement avait donné 58,63 s. Le passage de Maximum à Équilibrée sur la version livrée ajoute **57 482 octets**, soit **3,4 %**, pour un temps environ 63 fois plus court sur ce lot. Ce second gain suppose de changer de profil.

Le choix dépend du contenu. Sur ce lot, **54 005 des 58 371 octets** gagnés en passant de Rapide à Équilibrée viennent des trois JPEG. Pour un dossier de PNG déjà bien compressés, le gain de poids sera parfois minime. Sur `bw_text.png`, Rapide et Équilibrée conservent les 8 348 octets d’origine. Maximum descend à 6 879 octets.

## Vérifications et limites

- En **Maximum** et en **Rapide**, chacune des 11 sorties est identique octet par octet à celle de la référence du même mode. Sur `coins.png` seul, les trois répétitions de Maximum produisent toujours 72 854 octets. La médiane passe de 12,83 à 3,51 s, soit un temps réduit de 72,6 %.
- En **Équilibrée**, le [vérificateur indépendant](verify.py) valide 30 fichiers plus petits et 7 fichiers inchangés sur 37. Le lot complémentaire de 6 fichiers passe de 251 696 à 156 711 octets et les 20 cas de couverture de 35 000 à 12 518 octets. Selon le format, les contrôles portent sur les pixels, les couleurs sous transparence, les coefficients JPEG, les métadonnées, les animations ou l’identité complète du fichier.
- Le test 4K utilise [kde-5.18.0](metal/corpus.json) en RGBA8, 3 840 × 2 160. En Rapide, les commandes CPU et Metal du paquet donnent le même fichier de 11 543 372 octets, SHA-256 `2f0a5044f4cf06a7115f1ba2b607906545a98439a950a382b3cdca6715052721`. Le PNG d’entrée était délibérément non compressé.
- [Verus](../verification/README.md) a vérifié 11 obligations sans erreur sur le [Rust de production](../crates/compute/src/cpu/filter.rs). La preuve concerne le calcul des cinq scores, les bornes et le départage du premier minimum sur une ligne RGBA8. Les tests comparent séparément Metal au CPU. Ni le pilote, ni le shader, ni le codec complet n’entrent dans la preuve. Une faute de départage introduite dans une copie a bien fait échouer la preuve.
- Les essais portent sur un seul Mac et de petits lots publics. Les temps dépendent du contenu, de la mémoire, de la température et de la charge des autres applications. La mesure concerne le moteur partagé avec l’interface, hors affichage et manipulation du Finder.

## Ce qui a changé dans l’application

1. **Répartition du travail en Rust.** Les fichiers en attente sont prioritaires. En fin de lot, Approfondie et Maximum répartissent les essais DEFLATE indépendants d’un PNG sur les cœurs libres. Le plafond de huit tâches de calcul est partagé avec les traitements de fichiers. Le nombre d’essais simultanés décroît avec la taille de l’image et le budget de mémoire disponible. Une égalité de taille conserve l’ordre de préférence de la version séquentielle.
2. **Réutilisation des calculs.** Maximum récupère les classements de filtres déjà calculés pour une image fixe restée dans la même représentation. Une nouvelle palette ou une autre disposition invalide cette réutilisation. Les sondes de taille réinitialisent leur compresseur et s’arrêtent dès qu’elles ne peuvent plus améliorer le candidat courant.
3. **Profil Équilibrée.** Le moteur compare des filtres PNG supplémentaires sans les itérations Zopfli. Au-delà de 4 Mio de lignes filtrées, il limite les recherches supplémentaires à trois filtres fixes. Il essaie aussi le JPEG progressif sans modifier les coefficients. Les autres formats suivent Rapide. Ce choix réduit la recherche et conserve les contrôles sans perte.
4. **Calcul des filtres sur le CPU et sur Metal.** Le Rust calcule les écarts signés directement sur les octets. Metal regroupe généralement quatre résultats de ligne par mot de 32 bits. Pour les panoramas larges et courts, 256 threads traitent une seule ligne. Le mode Auto mesure le coût complet de la sélection, transferts compris. S’il constate une divergence avec le CPU, il désactive Metal pour cette catégorie d’images pendant la session.

### Sélection des filtres, mesurée séparément

| Processeur et taille RGBA8 synthétique | Avant | Après | Variation du temps |
| --- | ---: | ---: | ---: |
| CPU · 2 048 × 1 024 | 2,763 ms | 1,698 ms | −38,5 % |
| CPU · 92 × 22 795 | 3,034 ms | 1,938 ms | −36,1 % |
| Metal · 64 × 8 192 | 0,489 ms | 0,405 ms | −17,2 % |
| Metal · 8 192 × 64 | 0,410 ms | 0,344 ms | −16,1 % |
| Metal · 3 840 × 2 160 | 1,552 ms | 1,539 ms | −0,8 % |
| Metal · 3 072 × 2 048 | 1,267 ms | 1,276 ms | +0,7 % |

Les temps CPU sont les médianes de trois exécutions du [comparateur CPU](../verification/measure.rs) avec Rust 1.100.1, chacune de 15 séries alternées de cinq appels. Les [13 cas Metal](results/m1-max-verus-metal/metal.csv) utilisent quatre paires de chauffe et 40 paires alternées par taille. Chaque résultat est comparé au CPU de référence. Ces gains concernent une étape de quelques millisecondes. Aucun PNG du lot principal n’atteint le seuil de 2 Mio RGBA8 de l’activation automatique de Metal. Le gain du lot vient donc du travail côté CPU et du choix du profil.

## Pistes suivantes, par priorité

| Priorité | Expérience à mener | Critère de décision |
| --- | --- | --- |
| 1 | Mesurer séparément le temps de chaque passe Zopfli et les octets qu’elle économise, sur captures, illustrations et photos en 4K. Tester un budget de temps facultatif pour interrompre les passes peu rentables. | Comparer le temps médian, les 5 % de fichiers les plus lents et la taille finale. Conserver Maximum comme référence sans interruption. |
| 2 | Réutiliser les tableaux de recherche LZ77 et les tampons d’encodage entre essais sur un même cœur, avec une limite de mémoire et une remise à zéro testée. | Comparer les allocations, le pic mémoire et le débit à sorties strictement identiques. |
| 3 | Pour les dossiers de variantes et d’exports identiques, partager le calcul d’un doublon exact dans le lot en cours. Vérifier les octets après comparaison des empreintes et revalider chaque original au moment d’écrire. | Mesurer sur des lots avec et sans doublons. Ne conserver aucune image en cache sur disque. |
| 4 | Essayer la préparation groupée de plusieurs filtres sur Metal, puis compresser sur CPU pendant que le GPU prépare l’image suivante. | Mesurer le lot complet avec les transferts et le pic mémoire. Renoncer à cette piste si seule la durée du shader baisse. |

## Reproduire les mesures

Référence `b49a3110bf3450ce589c6af5a022edd38004f1eb`. Apple M1 Max, macOS 27.2.1, Rust 1.100.0 pour l’application, compilation release avec Metal, mode Auto et sans perte. Les [temps bruts](results/m1-max-verus-metal/runs.csv) et [empreintes par sortie](results/m1-max-verus-metal/files.csv) permettent de refaire les comparaisons. Les termes `old` et `packaged` identifient la référence et l’exécutable intégré à l’application locale. Leurs empreintes SHA-256 sont respectivement `ac4e4aec8c82a2102b8a01f3a616342604e0bb728a32d5a483e28ea355e4845a` et `39045cf395d6ee8a7c5e08556d37b300b23cec086e5aa8b65503b6f74f541244`. Les versions publiques antérieures du site et leurs classements historiques restent inchangés.

Le [protocole du banc](README.md) décrit les outils de décodage externes. Dans un dossier de travail neuf, les commandes suivantes testent les trois profils présentés sur le corpus principal. Pour isoler une seule image, remplace le chemin du dossier par celui de l’image. Pour la référence, utilise le binaire du commit indiqué et retire `pixminima-balanced`.

```sh
export MACOSX_DEPLOYMENT_TARGET=27.0
cargo build --locked --release -p pixminima -p pixminima-desktop --features pixminima/metal
d=$(mktemp -d)
python3 bench/run.py --corpus "$d/corpus" --out "$d/report" \
  --pixminima target/release/pixminima --suites primary --repeat 3 \
  --backends pixminima-default pixminima-balanced pixminima-maximum
target/release/pixminima --maximum --json --output-dir "$d/one" "$d/corpus/primary/coins.png"
cargo test --locked -p pixminima-compute --features metal --test metal -- --ignored
scripts/verify-verus.sh
```

Le [comparateur Metal](metal/paired.rs) s’exécute sur un Mac avec accès au GPU. Les commandes ci-dessous isolent les deux versions dans une copie temporaire du dépôt contenant les changements validés.

```sh
rev=b49a3110bf3450ce589c6af5a022edd38004f1eb
d=$(mktemp -d)
git archive HEAD | tar -x -C "$d"
ex="$d/crates/compute/examples"
mkdir -p "$ex/reference"
for f in cpu.rs metal.rs rows.wgsl; do
  git show "${rev}:crates/compute/src/$f" > "$ex/reference/$f"
done
cp bench/metal/paired.rs "$ex/paired.rs"
cargo run --manifest-path "$d/Cargo.toml" --locked --release -p pixminima-compute --features metal --example paired
```
