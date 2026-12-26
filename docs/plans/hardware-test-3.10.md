# Test de la 3.10 sur la machine

Un robot fait le test : un fichier sur la carte qui appuie sur les boutons et tourne les CTRL à ta place, écoute ce que la
machine joue, et note tout. Un programme sur l'ordinateur lit ensuite le résultat. À toi : installer, le lancer, une courte
écoute, et remettre tes sons.

**Résultat (2026-12-26, SP-404A, mise à jour `0d782a37…`) :** le robot est allé jusqu'à `End`, et ses 24 vérifications sont bonnes. La
courte écoute (partie 3), faite ensuite avec les sons d'origine, est bonne aussi. Un point reste ouvert : au premier essai, avec une version d'avant, un rendu sur 20 (tous
essais confondus) est parti 14,5 ms trop tard. Il n'a pas été revu, et sa cause n'est pas connue.

Tout est dans `out/hardware-test-3.10/`, sur l'ordinateur seulement (fabriqué par `scripts/hardware-test-3.10-kit.sh`).
Une seule commande, carte dans l'ordinateur. Elle voit où tu en es et dit quoi faire :

```bash
python3 carte.py
```

## 1. Installer (10 min)

- [ ] Carte dans l'ordinateur : `python3 carte.py`. Il copie d'abord tes sons sur l'ordinateur et vérifie la copie, puis met la
  carte de test en place. Il ne touche pas à `LIBRARY`.
- [ ] Machine sur son alimentation. Mets la carte, allume : `UPd`, puis `Fin`. **N'éteins jamais pendant `UPd`.** Éteins.
- [ ] Carte dans l'ordinateur : `python3 carte.py` (il demande si `Fin` est apparu, et retire la mise à jour).

## 2. Le robot (6 à 10 min, sans toi)

- [ ] Baisse le volume. Mets la carte, allume, attends quelques secondes.
- [ ] **SHIFT + SUB PAD**, puis n'y touche plus. Les boutons ne répondent plus, sauf CANCEL, qui arrête le robot.
- [ ] À la fin, l'afficheur montre `End`. `E` et un chiffre : des parties ont échoué, le programme dira lesquelles.
- [ ] Éteins. Carte dans l'ordinateur : `python3 carte.py`.

Vers la fin, il joue le plus vite possible, exprès. Si la machine se bloque, l'afficheur montre `bLc` au bout de 20
secondes : éteins, c'est le défaut déjà connu avec une carte lente. Tout le reste est déjà enregistré. Si rien ne bouge
pendant cinq minutes à un autre moment, éteins aussi, et relance `python3 carte.py`.

## 3. Une courte écoute (5 min)

Le robot n'entend pas la sortie casque, et n'essaie pas les vrais boutons. Le programme l'a retiré de la carte et y a mis le
vrai `BROWSER.BIN`. Carte dans la machine, allume :

- [ ] Banque E (la touche E/J, voyant fixe). Tiens E1 une trentaine de secondes : ni clic ni trou. Pareil avec E3.
- [ ] SHIFT + SUB PAD, tourne CTRL 1 : `Lib`, `StP`, `SdC`, `drU`, `rnd`. Dans `Lib`, écoute un de tes fichiers. CANCEL
  pour sortir, autant de fois qu'il faut.
- [ ] MARK, SELECT, les banques, les trois CTRL, un effet : tout répond.

## 4. Finir (5 min)

Remettre tes sons et garder la 3.10 :

```bash
python3 carte.py fin
```

Ou remettre tes sons **et** la 3.00 (allume ensuite la machine, `Fin`, et relance `python3 carte.py` une dernière fois) :

```bash
python3 carte.py fin 3.00
```

La copie de tes sons reste dans `sauvegardes/`, ce qui a été enregistré dans `resultats/`. Pour relancer le robot depuis le
début : `python3 carte.py encore`.

## Ce que fait le robot

Le firmware testé est celui à publier, à l'octet près : la mise à jour et les quatre plugins. Seul `BROWSER.BIN` est remplacé
sur la carte de test, par une version qui contient le même navigateur, plus le robot
(`firmware/src/firmware/robot/robot.c`). Son scénario est dans `scripts/hardware-test-3.10-robot.txt`.

| Partie | Ce qu'il fait | Ce que le programme vérifie |
|---|---|---|
| 1 | Sauvegarde sur 2, chargement de 1 | Chaque son, motif et réglage |
| 2 | Quatre motifs mis sur des pads, un rendu annulé | Longueur exacte, réglages, premier son à 2 ms près, niveau, raccord, contenu |
| 3 à 5 | Resamples : avec le motif, par-dessus un autre, tout à la fois, avec DELAY | Premier son, contenu, trous, présence de l'effet |
| 6 | Un motif pas à pas, la batterie sur un pad | Le motif, le son |
| 7 | Sidechain, sans et avec DELAY | Le son tenu descend, remonte, sans clic |
| 8 | Touches lâchées après un changement de page, dix MARK sur une touche tenue, jeu rapide | Silence ensuite |
| 9 | La batterie, en tournant les CTRL, puis hors de sa page | Ni arrêt, ni clic, ni trou |
| 10 | La bibliothèque : écouter un fichier, le charger | Le son entendu, le pad identique au fichier |
| 11 | Un jeu très rapide | La machine répond encore, et se tait |

Les parties 7 à 10 sont écoutées dans ce que le processeur de la machine mélange, avant la puce des effets et les sorties : un
défaut après elles ne serait pas vu, d'où l'écoute.

## Si tu as le temps (chacun 5 min, à la main)

- [ ] Un rendu avec un clavier ou une horloge MIDI branchés : il va au bout, et le MIDI marche ensuite.
- [ ] EXT SOURCE allumé pendant un resample, avec quelque chose dans l'entrée : on l'entend, et il est sur le pad.

Laissés de côté, parce que l'émulateur les prouve déjà : carte pleine (`FUL`), sauvegardes de la 1.07 et de la 3.00, réglages de
chaque page. Cette liste remplace celles de `hardware-test-step-entry-and-sidechain.md`, du resample en direct et des
[notes de développement](../../firmware/docs/DEV_NOTES.md).
