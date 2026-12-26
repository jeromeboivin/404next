# Test des steps sur la machine

Un robot fait le test : un fichier sur la carte qui appuie sur les boutons et tourne les CTRL à ta place, écoute ce que la
machine joue, et note tout. Un programme sur l'ordinateur lit ensuite le résultat. C'est le robot du
[test de la 3.10](hardware-test-3.10.md), avec un autre scénario.

**Résultat :** le 26 décembre 2026, sur la SP-404A en 3.10 : les 14 vérifications du robot sont bonnes. Partie 3, 6 coups
entendus au lieu de 8 dans l'émulateur : les appuis du robot avancent un peu moins vite sur la machine, et deux steps sont
allumés juste après leur tour. 0,5 s de retard dans l'émulateur donne les mêmes 6 coups. La partie 2 (à regarder) reste à faire.

La machine garde sa 3.10 : seul `STEPS.PLG` change, il n'y a pas de mise à jour à faire. Tout est dans
`out/steps-test/`, sur l'ordinateur seulement (fabriqué par `scripts/steps-test-kit.sh`). Une seule commande, carte dans
l'ordinateur. Elle voit où tu en es et dit quoi faire :

```bash
python3 carte.py
```

## 1. Le robot (environ 4 min, sans toi)

- [ ] Carte dans l'ordinateur : `python3 carte.py`. Il copie d'abord tes sons sur l'ordinateur et vérifie la copie, puis met la
  carte de test en place. Il ne touche pas à `LIBRARY`.
- [ ] Baisse le volume. Mets la carte dans la machine, sur son alimentation. Allume, attends quelques secondes.
- [ ] **SHIFT + SUB PAD**, puis n'y touche plus. Les boutons ne répondent plus, sauf CANCEL, qui arrête le robot.
- [ ] À la fin, l'afficheur montre `End`. `E` et un chiffre : des parties ont échoué, le programme dira lesquelles.
- [ ] Éteins. Carte dans l'ordinateur : `python3 carte.py`.

Si l'afficheur montre `bLc`, ou si rien ne bouge pendant deux minutes, éteins et relance `python3 carte.py`.

## 2. À regarder toi-même (5 min)

Le robot ne voit pas les pads, et n'essaie pas les vrais boutons. Après `python3 carte.py fin nouveau`, qui remet tes sons avec
le nouveau `STEPS.PLG` :

- [ ] SHIFT + SUB PAD, `StP`, REC, un pad vide. Les pads 9 à 12 restent éteints.
- [ ] Appuie sur START/END/LEVEL : le bouton s'allume, et chaque colonne montre son niveau. Les trois niveaux s'entendent bien.
- [ ] Tiens un step et tourne CTRL 2 : les ronds et les tirets se lisent bien.
- [ ] Tiens un step et baisse CTRL 1 : à l'arrêt, son pad clignote.
- [ ] REC, puis change des steps vite, à deux mains : rien ne se bloque.

## 3. Finir

```bash
python3 carte.py fin
```

remet la carte exactement comme avant. `fin nouveau` fait la même chose en gardant le nouveau `STEPS.PLG`. La copie de tes
sons reste dans `sauvegardes/`, ce que le robot a enregistré dans `resultats/`. Pour relancer le robot : `python3 carte.py encore`.

## Ce que fait le robot

Son scénario est dans `scripts/steps-test-robot.txt`. Il écoute ce que le processeur mélange, avant la puce des effets et les
sorties. Le programme compare avec le même robot joué dans l'émulateur.

| Partie | Ce qu'il fait | Ce que le programme vérifie |
|---|---|---|
| 1 | Des steps à 100, 66 et 33 %, un retiré | Les niveaux entendus, le motif enregistré |
| 2 | Les volumes changés pendant la lecture, le réglage fin | Le changement au tour suivant, sans redémarrage |
| 3 | Un motif plein, 24 steps changés en 5 secondes | Aucun temps décalé de plus de 6 ms |
| 4 | Les 22 ratchets, trois écoutés | Les dessins, le rythme, le motif enregistré |
| 5 | Huit steps à 50 %, dans l'éditeur et en mode pattern | Ni toujours, ni jamais, et la moitié en gros |
| 6 | Un ratchet et un step à 0 %, puis un enregistrement par-dessus | Le coup simple seul, les probabilités gardées |
| 7 | CTRL 1, SHIFT + CTRL 1, LENGTH, le pad 12 | La position affichée |

Pas testé : la synchro MIDI clock.
