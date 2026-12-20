# Où utiliser le réseau pour le filtrage PNG

Cette expérience de mise au point compare trois règles sur les mêmes six rasters. On mesure seulement **le flux zlib d’un candidat**. Le résultat de Maximum peut être plus petit grâce aux autres essais. Le cas de Paris l’illustre.

- **Parseur seul**. À chaque ligne, le parseur incrémental LastPNG choisit le filtre dont il estime le coût le plus faible en tenant compte des octets déjà retenus.
- **Toutes les bandes**. Chaque prix est complété par le coût du filtre prédit pour la bande entière, multiplié par la longueur de la ligne et pondéré par 0,6.
- **Première bande**. Le réseau intervient tant que les premières lignes fournissent peu d’historique. Une fois la première bande traitée, le parseur utilise seul le dictionnaire constitué.

Dans les trois cas, le programme applique Zenzop amélioré, 14 itérations, arrêt après 10 sans amélioration, plafond de 40 découpages et blocs de 1 Mio. Il vérifie la décompression et les échantillons par rapport à chaque entrée. Pour isoler la sélection, ce budget est fixe, y compris sur les petits fichiers qui bénéficient normalement de davantage d’essais.

| Flux en octets | Parseur seul | Toutes les bandes | Première bande |
|---|---:|---:|---:|
| paris.png | 1 520 551 | 1 520 789 | 1 520 798 |
| chat.png | 1 879 407 | 1 880 254 | 1 879 482 |
| cascade.png | 8 845 668 | 8 856 755 | 8 845 668 |
| large-kodim01.png | 681 111 | 682 478 | 681 121 |
| large-kodim13.png | 787 757 | 787 956 | 787 654 |
| large-kodim24.png | 660 717 | 661 492 | 660 716 |
| Total | 14 375 211 | 14 389 724 | 14 375 439 |

Sur ces six PNG, la règle appliquée à toutes les bandes dépense 14 513 octets de plus que le parseur seul. L’application sur la première bande récupère 14 285 de ces octets. Le parseur seul conserve un avantage total de 228 octets sur ce lot. Sur les [400 bandes de test sans historique préalable](model/README.md#apport-du-réseau-au-choix-ligne-par-ligne), le réseau aide au contraire à économiser 1 500 octets. Le réglage de la 0.1.6 limite donc son influence à la situation la plus proche de l’apprentissage. Les gains constatés face à la 0.1.5 incluent la nouvelle recherche incrémentale, la répartition des essais et, sur JPEG, les changements propres à ce format.

## Reproduction

Utiliser la préparation des [trois grandes photos PNG](corpus/) et [des photos Kodak](../selection/CORPUS.md). Le programme crée une copie temporaire du module dans laquelle il expose les trois variantes au banc. Il laisse les sources du dépôt intactes. Les résultats peuvent varier si les pixels d’entrée ou la bibliothèque de décodage diffèrent. [Mesures de référence](model/ablation.csv)

```sh
python3 -B bench/photo/model/ablation.py \
  "$root/inputs/png-paris/paris.png" "$root/inputs/png-chat/chat.png" \
  "$root/inputs/png-cascade/cascade.png" "$corpus"/inputs/photos/large-kodim*.png \
  > "$root/ablation.csv"
cmp "$root/ablation.csv" bench/photo/model/ablation.csv
```
