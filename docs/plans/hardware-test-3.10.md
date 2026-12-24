# Test de la 3.10 sur la machine

Environ **une heure et quart** en tout, en plusieurs fois si tu veux : chaque partie se fait à part. Tu n'as rien à mesurer
et rien à préparer : la carte arrive avec ses sons, ses motifs et ses réglages, et un programme vérifie ensuite ce qui a été
enregistré. Il ne te reste à l'oreille que la partie 5.

**Résultat :** pas encore fait.

Tout est dans `out/hardware-test-3.10/`, sur l'ordinateur seulement (fabriqué par `scripts/hardware-test-3.10-kit.sh`).
Une seule commande sert à tout, carte dans l'ordinateur. Elle voit où tu en es :

```bash
python3 carte.py
```

**Si quelque chose cloche :** note l'étape, ce que montre l'afficheur, et continue avec l'étape suivante. Si plus rien ne
répond pendant 20 secondes, éteins, rallume et note-le.

Les noms : **SHIFT + SUB PAD** ouvre le menu, **CTRL 1** y choisit, **REC** entre. **Sors** veut dire : CANCEL,
autant de fois qu'il faut pour quitter le menu. **Banque E** : la touche
E/J, voyant fixe (s'il clignote, c'est J : appuie encore une fois). Les motifs 1 à 3 sont ceux de la banque A.

## 0. Installer (10 min)

- [ ] Carte dans l'ordinateur : `python3 carte.py`. Il copie d'abord tes sons sur l'ordinateur et vérifie la copie, puis met la
  carte de test en place. Il ne touche pas à `LIBRARY`.
- [ ] Machine sur son alimentation. Mets la carte, allume : `UPd`, puis `Fin`. **N'éteins jamais pendant `UPd`.** Éteins.
- [ ] Carte dans l'ordinateur : `python3 carte.py` (il demande si `Fin` est apparu, et retire la mise à jour). Remets-la dans la machine, allume.
- [ ] SHIFT + SUB PAD, tourne CTRL 1 : `Lib`, `StP`, `SdC`, `drU`, `rnd`. S'il en manque un, arrête-toi là et dis-le.
  Sors.

## 1. La sauvegarde (10 min)

Volontairement, la carte arrive avec des réglages faux et le pad A1 muet. La sauvegarde 1 contient les bons.

- [ ] **SHIFT + pad 6** (Save), **pad 2**, **REC**. Attends la fin (moins d'une minute). CANCEL.
- [ ] **SHIFT + pad 5** (Load), **pad 1**, **REC**. Attends la fin. CANCEL.
- [ ] Le pad A1 s'entend maintenant : un coup court et grave.
- [ ] Carte dans l'ordinateur, `python3 carte.py` : les deux lignes de la partie 1 doivent dire `OK`. **Sinon, ne va pas plus
  loin**, le reste se sert de ces sons.

## 2. Mettre un motif sur un pad (10 min)

Pour chaque ligne : SHIFT + SUB PAD, `rnd`, REC, le pad du motif, règle, **REC**, banque E, le pad, **REC**. Attends `don`, puis
sors.

| | Motif | CTRL 1 | CTRL 2 | Sur le pad |
|---|---|---|---|---|
| [ ] | 1 | à fond à gauche (`P 1`) | à fond à gauche (`40`) | E1 |
| [ ] | 1 | pareil | pareil | E2 |
| [ ] | 2 | `P 2` | à fond à droite (`200`) | E3 |
| [ ] | 3 | `P 1` | n'y touche pas | E4 |
| [ ] | 2 | `P 8` | n'y touche pas | E5, et **CANCEL** dès que ça compte |

- [ ] Rien ne s'entend pendant le calcul.
- [ ] Tiens E1 une trentaine de secondes : la boucle n'a ni clic ni trou. Pareil avec E3.

## 3. Resampler (15 min)

**E6, le motif et l'enregistrement ensemble**

- [ ] Rien ne joue. RESAMPLE, banque E, REC, pad 6. **SELECT**, pad 1 : le motif et l'enregistrement partent ensemble.
- [ ] Attends 5 secondes. SELECT, puis REC pour arrêter. Le motif continue.

**E7, pareil par-dessus un autre motif**

- [ ] SELECT, pad 1 (il s'arrête), pad 2 (il part), SELECT.
- [ ] RESAMPLE, banque E, REC, pad 7. SELECT, pad 1. Attends 5 secondes. SELECT, REC.
- [ ] SELECT, pad 1 pour arrêter, SELECT.

**E8, tout à la fois**

- [ ] SELECT, pad 2, SELECT. SHIFT + SUB PAD, `drU`, REC, SUB PAD : la batterie joue. Sors.
- [ ] RESAMPLE, banque E, REC, pad 8, REC. Banque C : joue des accords de trois pads pendant 10 secondes. REC.
- [ ] Ni trou ni craquement pendant ce temps, et les touches répondent.
- [ ] SHIFT + SUB PAD, REC, SUB PAD : la batterie s'arrête. Sors. SELECT, pad 2 pour arrêter, SELECT.

**E9, avec un effet**

- [ ] Rien ne joue. RESAMPLE, banque E, REC, pad 9. **Allume DELAY.** SELECT, pad 1.
- [ ] Attends 5 secondes. SELECT, REC. Éteins DELAY. SELECT, pad 1 pour arrêter, SELECT.

## 4. Pas à pas, et la batterie sur un pad (10 min)

- [ ] Banque A. SHIFT + SUB PAD, `StP`, REC, pad 4 (il clignote : vide).
- [ ] Pads 1, 3, 5, 7. Puis **tiens SUB PAD**, banque D, pad 2, lâche. Pads 4 et 8.
- [ ] Sors. SELECT, pad 4 : le motif joue. Pad 4 pour arrêter, SELECT.
- [ ] SHIFT + SUB PAD, `drU`, REC. **RESAMPLE**, banque E, pad 11, REC. Attends que l'afficheur revienne à `P 3`. Sors.
- [ ] Carte dans l'ordinateur, `python3 carte.py` : il lit tout ce qui précède.

## 5. À l'oreille (20 min)

**Le sidechain**

- [ ] Tiens A3 (un son continu). SHIFT + SUB PAD, `SdC`, REC, puis REC : `S.on`. Sors.
- [ ] Tiens A3 et frappe A1 : A3 baisse et revient, sans clic.
- [ ] DELAY allumé, pareil. Éteins-le. Retourne sur `SdC`, REC, REC : `S.oF`. Sors.

**Le clavier : aucune note ne doit rester**

- [ ] Banque C. Tiens le pad 5, appuie sur SELECT, lâche le pad 5 : le son s'arrête. SELECT.
- [ ] Tiens le pad 5, appuie sur MARK, lâche les deux : le son s'arrête. Dix fois.
- [ ] En dernier : joue vite, n'importe comment, avec tous les doigts, une minute. Lâche tout : silence en une seconde.
  Si ça continue ou si rien ne répond, note-le et éteins : c'est un défaut déjà vu dans l'émulateur avec une carte lente.

**La batterie**

- [ ] `drU`, REC, SUB PAD : elle joue. Tourne les trois CTRL : rien ne saute. Sors, joue des pads : elle continue.

**Ce qui marchait doit marcher**

- [ ] `Lib` : écoute un fichier de ta bibliothèque, puis charge-le sur un pad vide de la banque E.
- [ ] Éteins, rallume : ce pad et les pads E1 à E11 jouent encore.

## 6. Si tu as le temps (chacun 5 min)

- [ ] Un rendu avec un clavier ou une horloge MIDI branchés : il va au bout, et le MIDI marche ensuite.
- [ ] EXT SOURCE allumé pendant un resample, avec quelque chose dans l'entrée : on l'entend, et il est sur le pad.
- [ ] Une vieille carte lente : la partie 0, puis E3 et E8. (Chaque carte a sa propre copie : `carte.py` s'y retrouve.)

## 7. Finir (5 min)

Remettre tes sons et garder la 3.10 :

```bash
python3 carte.py fin
```

Ou remettre tes sons **et** la 3.00 (allume ensuite la machine, `Fin`, et relance `python3 carte.py` une dernière fois) :

```bash
python3 carte.py fin 3.00
```

La copie de tes sons reste dans `sauvegardes/`, ce qui a été enregistré dans `resultats/`.

## Ce que le programme vérifie, et ce qu'il ne peut pas

| Vérifié par le programme | À toi seulement |
|---|---|
| Sauvegarde et chargement : chaque son, motif et réglage | Clics et craquements entendus en direct |
| Rendus : longueur exacte, réglages, premier son à 2 ms près, niveau, raccord, chaque dixième de seconde | Les touches qui répondent ou non |
| Resamples : premier son, contenu, trous, présence de l'effet | Le sidechain et la batterie à l'oreille |
| Motif entré pas à pas, batterie sur un pad | Une note qui reste |

Laissés de côté, parce que l'émulateur les prouve déjà : carte pleine (`FUL`), sauvegardes de la 1.07 et de la 3.00, réglages de
chaque page. Cette liste remplace celles de `hardware-test-step-entry-and-sidechain.md`, du resample en direct et des
[notes de développement](../../firmware/docs/DEV_NOTES.md).
