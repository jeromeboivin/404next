#!/usr/bin/env python3
"""La carte du test de la 3.10 sur la machine (docs/plans/hardware-test-3.10.md). En français : c'est pour qui fait le test.

  python3 carte.py             prépare la carte, puis, relancé après le robot, lit les résultats
  python3 carte.py encore      remet la carte de test comme au départ, pour relancer le robot
  python3 carte.py fin         remet les sons d'avant, en gardant la 3.10
  python3 carte.py fin 3.00    remet les sons d'avant et la 3.00
  --carte DOSSIER              la carte, si elle n'est pas trouvée toute seule

Le dossier du script contient 3.10/, 3.00/, robot/ (ce qui appuie sur les boutons : un BROWSER.BIN de test et son scénario),
test/ (le contenu de la carte de test) et attendu/ (ce que donne le même robot dans l'émulateur) ; il y écrit sauvegardes/ et resultats/. Il ne touche ni /LIBRARY ni rien d'autre sur la carte que ROLAND, 404NEXT, BKUP et
le fichier de mise à jour, et n'efface rien dont il n'a pas d'abord vérifié la copie.
"""
import argparse
import filecmp
import json
import os
import secrets
import shutil
import struct
import subprocess
import sys
from pathlib import Path

ICI = Path(__file__).resolve().parent
UPDATE = "sp404sx_up.bin"
MARQUE = "404NEXT/TEST310.TXT"
DOSSIERS = ["ROLAND", "404NEXT", "BKUP"]
SMPL = "ROLAND/SP-404SX/SMPL"
PTN = "ROLAND/SP-404SX/PTN"
MS = 44.1


class Arret(Exception):
    pass


# --- fichiers ---------------------------------------------------------------------------------------------------------

def fichiers(d):
    return sorted(p.relative_to(d) for p in d.rglob("*") if p.is_file()) if d.exists() else []


def pareil(a, b):
    return fichiers(a) == fichiers(b) and all(filecmp.cmp(a / f, b / f, shallow=False) for f in fichiers(a))


def copie(a, b):
    """Le contenu du dossier a dans b, vérifié."""
    b.mkdir(parents=True, exist_ok=True)
    for d in sorted(p for p in a.rglob("*") if p.is_dir()):
        (b / d.relative_to(a)).mkdir(parents=True, exist_ok=True)
    for f in fichiers(a):
        shutil.copyfile(a / f, b / f)


def remplace(source, carte, garde=()):
    """Les trois dossiers de la carte deviennent ceux de source."""
    for d in DOSSIERS:
        (carte / d).mkdir(exist_ok=True)
        for f in fichiers(carte / d):
            if f"{d}/{f}" not in garde:
                (carte / d / f).unlink()
        # Un dossier vide de trop, dans /BKUP, serait une sauvegarde de trop.
        for v in sorted((p for p in (carte / d).rglob("*") if p.is_dir()), reverse=True):
            if not any(v.iterdir()) and not (source / d / v.relative_to(carte / d)).is_dir():
                v.rmdir()
        copie(source / d, carte / d)
    os.sync()
    for d in DOSSIERS:
        for f in fichiers(source / d):
            if not filecmp.cmp(source / d / f, carte / d / f, shallow=False):
                raise Arret(f"{d}/{f} est mal écrit sur la carte. Relance la même commande.")


def pose(a, b):
    shutil.copyfile(a, b)
    os.sync()
    if not filecmp.cmp(a, b, shallow=False):
        raise Arret(f"{b.name} est mal écrit sur la carte. Relance la même commande.")


def trouve(dossier):
    if dossier:
        cartes = [Path(dossier)]
    else:
        racines = [Path("/run/media") / os.environ.get("USER", "-"), Path("/media") / os.environ.get("USER", "-"), Path("/Volumes")]
        cartes = [c for r in racines if r.is_dir() for c in sorted(r.iterdir())]
    cartes = [c for c in cartes if (c / SMPL / "PAD_INFO.BIN").is_file()]
    if not cartes:
        raise Arret("pas de carte formatée par la SP-404. Mets-la dans l'ordinateur, ouvre-la une fois, puis relance.")
    if len(cartes) > 1:
        raise Arret("plusieurs cartes : " + ", ".join(map(str, cartes)) + ". Ajoute --carte DOSSIER.")
    return cartes[0]


def ejecte(carte, dossier_donne):
    os.sync()
    if not dossier_donne:
        dev = subprocess.run(["findmnt", "-n", "-o", "SOURCE", "--mountpoint", str(carte)], capture_output=True, text=True)
        if dev.returncode == 0:
            r = subprocess.run(["udisksctl", "unmount", "-b", dev.stdout.strip()], capture_output=True)
            if r.returncode == 0:
                print("La carte est éjectée : tu peux la retirer.")
                return
    print("Éjecte la carte avant de la retirer.")


# --- les sons ---------------------------------------------------------------------------------------------------------

def fiche(info, pad):
    return info[pad * 32:pad * 32 + 32]


def son(chemin):
    """Les trames d'un pad (deux colonnes, même en mono)."""
    octets = chemin.read_bytes()
    canaux = struct.unpack("<H", octets[22:24])[0]
    v = np.frombuffer(octets[512:512 + (len(octets) - 512) // 2 * 2], "<i2").astype(float)
    v = v[:len(v) // canaux * canaux].reshape(-1, canaux)
    return np.repeat(v, 2, axis=1) if canaux == 1 else v


def prise(chemin):
    """Ce que le robot a enregistré : un WAV stéréo ordinaire."""
    return np.frombuffer(chemin.read_bytes()[44:], "<i2").astype(float).reshape(-1, 2)


def cretes(s, n=2205):
    """Le maximum de chaque tranche de 50 ms."""
    return np.abs(s).max(axis=1)[:len(s) // n * n].reshape(-1, n).max(axis=1)


def saut(s):
    """Le plus grand écart d'une trame à la suivante : ce que fait un clic."""
    return np.abs(np.diff(s, axis=0)).max()


def debut(s):
    """La première trame du premier son : au-dessus de 2 % du maximum."""
    m = np.abs(s).max(axis=1)
    return int(np.argmax(m > m.max() * 0.02)) if m.max() > 0 else None


def ecarts(s, r):
    """s comparé à r, tranche de 100 ms par tranche : le décalage de chacune (en trames) et la différence de niveau (dB)."""
    n, marge = 4410, 1323
    lags, niveaux, fond = [], [], np.abs(r).max() * 0.01
    s, r = s.sum(axis=1), r.sum(axis=1)
    for i in range(0, min(len(s), len(r)) - n + 1, n):
        a = r[i:i + n]
        g, d = max(0, i - marge), min(len(s), i + n + marge)
        b = s[g:d]
        ra, rb = np.sqrt((a ** 2).mean()), np.sqrt((s[i:i + n] ** 2).mean())
        if ra < fond and rb < fond:
            continue
        niveaux.append(20 * np.log10(max(rb, 1) / max(ra, 1)))
        if ra >= fond:
            taille = 1 << int(np.ceil(np.log2(len(b) + n)))
            c = np.fft.irfft(np.fft.rfft(b, taille) * np.conj(np.fft.rfft(a, taille)), taille)[:len(b) - n + 1]
            somme = np.concatenate([[0], np.cumsum(b ** 2)])
            c = c / np.sqrt(np.maximum(somme[n:] - somme[:-n], 1) * (a ** 2).sum())
            k = int(np.argmax(c))
            lags.append((g + k - i, c[k]))
    return np.array(lags).reshape(-1, 2), np.array(niveaux)


def compare(s, r, ms=4.0):
    """Ce qui distingue s de l'attendu r, déjà mis au même départ. Vide si rien ne s'entendrait."""
    lags, niveaux = ecarts(s, r)
    dit = []
    if not len(lags):
        return ["muet"]
    sur = lags[lags[:, 1] > 0.6]
    tard = np.abs(sur[:, 0]) > ms * MS
    if len(sur) < 0.9 * len(lags):
        dit.append(f"{len(lags) - len(sur)} dixièmes de seconde sur {len(lags)} ne ressemblent pas à l'attendu")
    if tard.sum() > 0.03 * max(len(sur), 1):
        dit.append(f"{tard.sum()} dixièmes de seconde décalés, jusqu'à {np.abs(sur[:, 0]).max() / MS:.0f} ms")
    median = float(np.median(niveaux))
    if abs(median) > 1.5:
        dit.append(f"niveau {median:+.1f} dB")
    loin = np.abs(niveaux - median) > 3
    if loin.sum() > 0.05 * len(niveaux):
        dit.append(f"{loin.sum()} dixièmes de seconde sur {len(niveaux)} trop forts ou trop faibles")
    return dit


def trous(s):
    """Les silences de plus de 1,5 ms au milieu d'un son qui ne s'arrête pas."""
    n = 64
    m = np.abs(s).max(axis=1)[:len(s) // n * n].reshape(-1, n).max(axis=1)
    seuil, bas = m.max() * 0.05, max(m.max() * 0.0005, 2)
    vides = [i for i in range(8, len(m) - 8) if m[i] <= bas and m[i - 8:i].max() > seuil and m[i + 1:i + 9].max() > seuil]
    return [i * n / 44100 for i in vides]


def coupures(s):
    """Les silences complets de plus de 1,5 ms qui coupent net un son : un son qui s'éteint seul baisse d'abord."""
    m = np.abs(s).max(axis=1)
    bords = np.flatnonzero(np.diff(np.concatenate([[1], m > 0, [1]]).astype(int)))
    return [a / 44100 for a, b in zip(bords[::2], bords[1::2]) if b - a > 66 and a > 16 and m[a - 16:a].max() > m.max() * 0.02]


# --- les tests --------------------------------------------------------------------------------------------------------

OK, FAUX, RIEN, CONNU = "OK", "DIFFÉRENT", "pas fait", "CONNU"

# Ce que montre l'afficheur, dans le journal du robot (les segments : scripts/robot-script.py).
SEGMENTS = {0: " ", 0x3F: "0", 0x06: "1", 0x5B: "2", 0x4F: "3", 0x66: "4", 0x6D: "5", 0x7D: "6", 0x07: "7", 0x7F: "8", 0x6F: "9",
            0x77: "A", 0x7C: "b", 0x39: "C", 0x58: "c", 0x5E: "d", 0x79: "E", 0x71: "F", 0x04: "i", 0x38: "L", 0x54: "n",
            0x5C: "o", 0x73: "P", 0x50: "r", 0x78: "t", 0x3E: "U", 0x40: "-"}


class Journal:
    """ROBOT.OUT : les parties commencées, les échecs, les niveaux mesurés, et si le robot est allé au bout."""

    def __init__(self, chemin):
        octets = chemin.read_bytes() if chemin.is_file() else b""
        self.la = octets[:4] == b"RBO1" and len(octets) > 8
        self.parties, self.echecs, self.niveaux, self.fini, self.arrete = [], {}, {}, False, False
        for i in range(8, len(octets) - 7, 8):
            op, a, n, v = struct.unpack(">BBHI", octets[i:i + 8])
            if op == 10:
                self.parties.append(a)
            elif op == 7:
                self.niveaux.setdefault(a, []).append(v)
            elif op == 13 and a:
                self.arrete = True
            elif op == 13:
                self.fini = True
            elif self.parties:
                vu = "".join(SEGMENTS.get(v >> k & 0x7F, "?") for k in (16, 8, 0))
                quoi = {4: f"l'afficheur montrait « {vu} »", 6: "pas de mémoire" if v == 1 else "carte mal écrite",
                        8: f"impossible de sortir du menu (« {vu} »)"}.get(op, f"code {op}")
                self.echecs[self.parties[-1]] = f"le robot s'est arrêté à l'étape {n} : {quoi}"


class Lecture:
    def __init__(self, carte):
        self.carte, self.attendu = carte, ICI / "attendu"
        self.info = (carte / SMPL / "PAD_INFO.BIN").read_bytes()
        self.info0 = (self.attendu / SMPL / "PAD_INFO.BIN").read_bytes()
        self.journal = Journal(carte / "404NEXT" / "ROBOT.OUT")

    def prise(self, n):
        """Ce que le robot a enregistré, et ce qui était attendu."""
        f = self.carte / "404NEXT" / f"ROBOT{n}.WAV"
        return (prise(f), prise(self.attendu / "404NEXT" / f"ROBOT{n}.WAV")) if f.is_file() else None

    def pad(self, n):
        """Le pad de E, ou de J si la touche de banque a été appuyée une fois de trop."""
        for lettre, premier in (("E", 48), ("J", 108)):
            f = self.carte / SMPL / f"{lettre}{n:07d}.WAV"
            if f.is_file():
                return f, fiche(self.info, premier + n - 1), f"{lettre}{n}"
        return None

    def ref(self, n):
        return son(self.attendu / "pads" / f"E{n}.WAV"), (self.attendu / "pads" / f"E{n}.TXT").read_text()


def t_load(l):
    """Tout ce que contient la sauvegarde 1 est revenu : les sons, les motifs, les réglages."""
    avant = ICI / "test"
    noms = [f"{SMPL}/{f}" for f in fichiers(l.attendu / SMPL) if f.suffix == ".WAV"]
    noms += [f"{PTN}/PTN0000{n}.BIN" for n in (1, 2, 3)] + [f"{SMPL}/SIDECHN.BIN", f"{SMPL}/CHROMA.BIN", f"{SMPL}/CHOP.BIN"]
    faux = [n for n in noms if not (l.carte / n).is_file() or not filecmp.cmp(l.carte / n, l.attendu / n, shallow=False)]
    # Les fichiers de tous les pads : seulement les banques A à D, les autres servent ensuite. Pas les
    # réglages de la batterie, que le robot change plus tard : son motif revenu, c'est ce que joue E11.
    for nom, a, b in ((f"{SMPL}/PAD_INFO.BIN", 0, 48 * 32), (f"{SMPL}/VARISPD.BIN", 4, 4 + 96), (f"{SMPL}/PAN.BIN", 4, 4 + 96),
                      (f"{SMPL}/MUTEGRP.BIN", 4, 4 + 96)):
        lu = (l.carte / nom).read_bytes()[a:b] if (l.carte / nom).is_file() else b""
        if lu != (l.attendu / nom).read_bytes()[a:b]:
            faux.append(nom)
    if not faux:
        return OK, "sons, motifs, sidechain et vitesses sont revenus"
    if filecmp.cmp(l.carte / SMPL / "A0000001.WAV", avant / SMPL / "A0000001.WAV", shallow=False):
        return RIEN, ""
    return FAUX, ", ".join(n.split("/")[-1] for n in faux)


def t_save(l):
    """La sauvegarde 2 contient ce que la carte avait à ce moment-là."""
    f = [p for p in (l.carte / "BKUP" / "BKUP2").glob("*") if p.is_file()] if (l.carte / "BKUP" / "BKUP2").is_dir() else []
    if not f:
        return RIEN, ""
    echange = bytes(((x & 0x55) << 1) | ((x & 0xAA) >> 1) for x in range(256))
    lu = b"".join(p.read_bytes() for p in sorted(f)).translate(echange)
    avant = ICI / "test"
    noms = [f"{SMPL}/{n}" for n in fichiers(avant / SMPL) if str(n) != "STPINFO.BIN"]
    noms += [f"{PTN}/{n}" for n in fichiers(avant / PTN)] + ["404NEXT/DRUMS.BIN"]
    faux = [n for n in noms if (avant / n).read_bytes() not in lu]
    return (FAUX, "absents : " + ", ".join(n.split("/")[-1] for n in faux)) if faux else (OK, f"{len(noms)} fichiers dedans")


def rendu(n):
    def t(l):
        p = l.pad(n)
        if not p:
            return RIEN, ""
        f, fi, nom = p
        s, (r, reglages) = son(f), l.ref(n)
        dit = []
        bpm = struct.unpack(">I", fi[28:32])[0] / 10
        if fi[8:].hex() != reglages[16:].strip() or fi[:8].hex() != reglages[:16]:
            dit.append(f"réglages ou longueur du pad différents ({bpm:.0f} BPM)")
        if len(s) != len(r):
            return FAUX, "; ".join(dit + [f"longueur {len(s)} trames au lieu de {len(r)}"])
        d = debut(s)
        if d is None:
            return FAUX, "muet"
        if abs(d - debut(r)) > 2 * MS:
            dit.append(f"le premier son arrive à {d / MS:.1f} ms au lieu de {debut(r) / MS:.1f}")
        # Le raccord de la boucle : le saut de la dernière trame à la première.
        fin_, fin0 = np.abs(s[0] - s[-1]).max(), np.abs(r[0] - r[-1]).max()
        if fin_ > fin0 + 0.05 * np.abs(r).max():
            dit.append(f"un clic au raccord de la boucle ({fin_:.0f})")
        dit += compare(s, r)
        return (FAUX, "; ".join(dit)) if dit else (OK, f"{nom}, {len(s) / 44100:.2f} s, premier son à {d / MS:.1f} ms")
    return t


def t_cancel(l):
    if l.pad(5) or (l.carte / SMPL / "RENDER.TMP").exists():
        return FAUX, "le rendu annulé a laissé quelque chose"
    return (OK, "E5 est resté vide") if l.pad(1) else (RIEN, "")


def enregistre(n, effet=False):
    def t(l):
        p = l.pad(n)
        if not p:
            return RIEN, ""
        s, r = son(p[0]), l.ref(n)[0]
        d, d0 = debut(s), debut(r)
        if d is None:
            return FAUX, "muet"
        dit = []
        if d > 12 * MS or d < 1:
            dit.append(f"le premier son arrive à {d / MS:.1f} ms (attendu : {d0 / MS:.1f})")
        s, r = s[d:], r[d0:]
        if len(s) < 3 * 44100:
            dit.append(f"trop court ({len(s) / 44100:.1f} s)")
        m = min(len(s), len(r)) - 4410
        if effet:
            sec = l.ref(6)[0]
            sec = sec[debut(sec):]
            m = min(m, len(sec))
            _, niveaux = ecarts(s[:m], sec[:m])
            if len(niveaux) and np.median(np.abs(niveaux)) < 0.5:
                dit.append("l'effet ne s'entend pas dans le pad")
        else:
            dit += compare(s[:m], r[:m], 6.0)
        return (FAUX, "; ".join(dit)) if dit else (OK, f"{p[2]}, {len(s) / 44100:.1f} s, premier son à {d / MS:.1f} ms")
    return t


def t_lourd(l):
    p = l.pad(8)
    if not p:
        return RIEN, ""
    s = son(p[0])
    if debut(s) is None:
        return FAUX, "muet"
    t = trous(s)
    if len(s) < 5 * 44100:
        return FAUX, f"trop court ({len(s) / 44100:.1f} s)"
    if t:
        return FAUX, f"{len(t)} trous dans le son, le premier à {t[0]:.2f} s"
    return OK, f"{p[2]}, {len(s) / 44100:.1f} s, aucun trou"


def t_pas(l):
    f = l.carte / PTN / "PTN00004.BIN"
    if not f.is_file():
        return RIEN, ""
    return (OK, "le motif A4 est celui attendu") if f.read_bytes() == (l.attendu / PTN / "PTN00004.BIN").read_bytes() else (
        FAUX, "le motif A4 n'est pas celui attendu : refais-le une fois avant de conclure")


def t_batterie(l):
    p = l.pad(11)
    if not p:
        return RIEN, ""
    s, r = son(p[0]), l.ref(11)[0]
    if len(s) != len(r):
        return FAUX, f"longueur {len(s)} trames au lieu de {len(r)}"
    dit = compare(s, r)
    return (FAUX, "; ".join(dit)) if dit else (OK, f"{p[2]}, {len(s) / 44100:.2f} s")


def t_sidechain(n):
    def t(l):
        p = l.prise(n)
        if not p:
            return RIEN, ""
        dit = []
        c, c0 = cretes(p[0]), cretes(p[1])
        def mesure(c):
            avant, coup = float(np.median(c[:7])), int(np.argmax(c))
            return avant, c[coup:coup + 20].min() / max(avant, 1), float(np.median(c[-10:])) / max(avant, 1), coup
        (avant, bas, fin, coup), (avant0, bas0, _, _) = mesure(c), mesure(c0)
        if avant < avant0 / 2:
            return FAUX, "le son tenu ne s'entend pas"
        if not bas0 / 2 < bas < bas0 * 2:
            dit.append(f"le son tenu descend à {bas:.0%} de son niveau au lieu de {bas0:.0%}")
        if fin < 0.8:
            dit.append(f"il ne remonte qu'à {fin:.0%}")
        apres = p[0][(coup + 7) * 2205:]
        if len(apres) > 4410 and saut(apres) > 1.5 * saut(p[0][:7 * 2205]):
            dit.append("un clic pendant qu'il remonte")
        return (FAUX, "; ".join(dit)) if dit else (OK, f"descend à {bas:.0%}, remonte à {fin:.0%}, sans clic")
    return t


def t_tourne(n):
    def t(l):
        p = l.prise(n)
        if not p:
            return RIEN, ""
        s, r = p
        c, dit = cretes(s, 8820), []
        if c.min() < 0.1 * cretes(r, 8820).min():
            return FAUX, "la batterie s'arrête"
        ecart = 10 * np.log10((s ** 2).mean() / (r ** 2).mean())
        if abs(ecart) > 3:
            dit.append(f"niveau {ecart:+.1f} dB")
        if saut(s) > 1.5 * saut(r):
            dit.append("un clic")
        if len(coupures(s)) > len(coupures(r)):
            dit.append(f"le son est coupé à {coupures(s)[0]:.2f} s")
        return (FAUX, "; ".join(dit)) if dit else (OK, "elle joue tout du long, sans clic")
    return t


def t_notes(noms, tenue=None):
    """Plus rien ne doit sonner aux moments nommés ; quelque chose doit sonner pendant `tenue`."""
    def t(l):
        vus = [v for n in noms for v in l.journal.niveaux.get(n, [])]
        if not vus:
            return RIEN, ""
        if tenue and not max(l.journal.niveaux.get(tenue, [0])) > 50:
            return FAUX, "la touche tenue ne s'entend pas : rien n'est prouvé"
        reste = [v for v in vus if v > 4]
        return (FAUX, f"du son reste {len(reste)} fois sur {len(vus)} (niveau {max(reste)})") if reste else (
            OK, f"silence {len(vus)} fois sur {len(vus)}")
    return t


def t_ecoute(l):
    p = l.prise(5)
    if not p:
        return RIEN, ""
    s, r = p
    if debut(s) is None:
        return FAUX, "muet"
    s, r = s[debut(s):], r[debut(r):]
    m = min(len(s), len(r)) - 4410
    dit = compare(s[:m], r[:m], 6.0)
    return (FAUX, "; ".join(dit)) if dit else (OK, "le fichier s'entend en entier")


def t_charge(l):
    p = l.pad(12)
    if not p:
        return RIEN, ""
    s, r = son(p[0]), l.ref(12)[0]
    return (OK, f"{p[2]}, identique au fichier") if s.shape == r.shape and (s == r).all() else (FAUX, "le pad n'a pas le son du fichier")


def t_jeu(l):
    """Le jeu rapide mais humain ; s'il laisse des notes sur une carte que la partie 11 surcharge, c'est le même défaut."""
    r, detail = t_notes([5], 2)(l)
    return (CONNU, detail + ", comme en partie 11 : la carte est lente") if r == FAUX and t_surcharge(l)[0] == CONNU else (r, detail)


def t_surcharge(l):
    j = l.journal
    if 11 not in j.parties:
        return RIEN, ""
    if j.arrete:
        return RIEN, "le robot a été arrêté par CANCEL"
    if not j.fini:
        return CONNU, "la machine n'a plus répondu : c'est le défaut connu, avec cette carte"
    if max(j.niveaux.get(9, [0])) > 4:
        return CONNU, "des notes sonnaient encore 13 secondes après : c'est le défaut connu, avec cette carte"
    if max(j.niveaux.get(7, [0]) + j.niveaux.get(8, [0])) > 4:
        return CONNU, "des notes ont traîné quelques secondes, puis le silence : c'est le défaut connu, avec cette carte"
    return OK, "pas de blocage, puis silence"


# La partie du robot, le nom, la vérification.
TESTS = [
    (1, "Sauvegarde (Save)", t_save),
    (1, "Chargement (Load)", t_load),
    (2, "Rendu E1", rendu(1)),
    (2, "Rendu E2, le même", rendu(2)),
    (2, "Rendu E3, longs stéréo à 200 BPM", rendu(3)),
    (2, "Rendu E4, accords et tranches", rendu(4)),
    (2, "Rendu annulé (E5)", t_cancel),
    (3, "Resample E6, avec le motif", enregistre(6)),
    (3, "Resample E7, par-dessus un motif", enregistre(7)),
    (4, "Resample E8, tout à la fois", t_lourd),
    (5, "Resample E9, avec un effet", enregistre(9, True)),
    (6, "Motif A4, pas à pas", t_pas),
    (6, "Batterie sur E11", t_batterie),
    (7, "Sidechain", t_sidechain(1)),
    (7, "Sidechain, DELAY allumé", t_sidechain(2)),
    (7, "Sidechain éteint, A3 lâché", t_notes([1])),
    (8, "Clavier : changer de page, MARK", t_notes([3, 4], 2)),
    (8, "Clavier : jeu rapide", t_jeu),
    (9, "Batterie, en tournant les CTRL", t_tourne(3)),
    (9, "Batterie, hors de sa page", t_tourne(4)),
    (9, "Batterie arrêtée", t_notes([6])),
    (10, "Bibliothèque : écoute", t_ecoute),
    (10, "Bibliothèque : chargement sur E12", t_charge),
    (11, "Surcharge, jeu très rapide", t_surcharge),
]


# --- les étapes -------------------------------------------------------------------------------------------------------

def etat(save, **change):
    f = save / "etat.json"
    e = json.loads(f.read_text()) if f.is_file() else {}
    if change:
        e.update(change)
        f.write_text(json.dumps(e, ensure_ascii=False, indent=1))
    return e


def fin_vu():
    if input("La machine a-t-elle bien montré Fin ? [o/n] ").strip().lower()[:1] != "o":
        raise Arret("alors remets la carte dans la machine et allume-la : UPd, puis Fin. Rien n'est changé.")


LANCE = ("Sur la machine, avec son alimentation secteur :\n"
         "  1. Baisse le volume, mets la carte, allume. Attends quelques secondes.\n"
         "  2. SHIFT + SUB PAD, et n'y touche plus : le robot joue tout seul, 6 à 10 minutes.\n"
         "     CANCEL l'arrête.\n"
         "  3. À la fin, l'afficheur montre End (ou E et un chiffre), ou bLc si la machine s'est bloquée. Éteins,\n"
         "     remets la carte dans l'ordinateur et relance : python3 carte.py")


def carte_robot(carte):
    """La carte de test, la 3.10, et le robot à la place du BROWSER.BIN de la 3.10 (il le contient)."""
    remplace(ICI / "test", carte, garde={MARQUE})
    for d in ("3.10", "robot"):
        for f in fichiers(ICI / d / "404NEXT"):
            pose(ICI / d / "404NEXT" / f, carte / "404NEXT" / f)


def installe(carte, save):
    carte_robot(carte)
    pose(ICI / "3.10" / UPDATE, carte / UPDATE)
    etat(save, etape="installation")
    print("\nPRÊT. Sur la machine, avec son alimentation secteur :\n"
          "  1. Mets la carte, allume. L'afficheur montre UPd, puis Fin. N'éteins jamais pendant UPd.\n"
          "  2. Éteins, remets la carte dans l'ordinateur et relance : python3 carte.py")


def prepare(carte):
    if not (carte / "404NEXT").is_dir():
        print("(404Next n'est pas encore sur cette carte.)")
    if (carte / UPDATE).exists():
        raise Arret(f"il y a déjà un {UPDATE} sur la carte. Retire-le d'abord ; rien n'est changé.")
    taille = sum((carte / d / f).stat().st_size for d in DOSSIERS for f in fichiers(carte / d))
    besoin = sum(f.stat().st_size for f in (ICI / "test").rglob("*") if f.is_file()) * 3
    if shutil.disk_usage(ICI).free < taille + 500_000_000:
        raise Arret(f"pas assez de place sur l'ordinateur pour copier la carte ({taille >> 20} Mo). Rien n'est changé.")
    if shutil.disk_usage(carte).free + taille < besoin:
        raise Arret(f"il faut {besoin >> 20} Mo libres sur la carte. Rien n'est changé.")
    nom = secrets.token_hex(4)
    save = ICI / "sauvegardes" / nom
    tmp = save.with_suffix(".incomplet")
    print(f"Copie de tes sons sur l'ordinateur ({taille >> 20} Mo)...")
    for d in DOSSIERS:
        (carte / d).mkdir(exist_ok=True)
        copie(carte / d, tmp / d)
        if not pareil(carte / d, tmp / d):
            raise Arret(f"la copie de {d} diffère de la carte. La carte n'est pas changée.")
    os.sync()
    tmp.rename(save)
    etat(save, etape="copie", tests={})
    (carte / MARQUE).write_text(nom + "\n")
    os.sync()
    print("Copie vérifiée. Mise en place de la carte de test...")
    installe(carte, save)


def lis(carte, save):
    res = ICI / "resultats" / save.name
    res.mkdir(parents=True, exist_ok=True)
    l = Lecture(carte)
    j = l.journal
    if not j.la:
        print("\nLe robot n'a pas encore joué.\n" + LANCE)
        return
    faits, partie = {}, None
    print()
    for p, nom, test in TESTS:
        if p != partie:
            print(f"Partie {p}" + (f" : {j.echecs[p]}" if p in j.echecs else ""))
            partie = p
        try:
            r, detail = test(l)
        except (OSError, ValueError, IndexError, struct.error) as x:
            r, detail = FAUX, f"illisible : {x}"
        if r == RIEN and p in j.parties and not j.arrete:       # commencée, et rien au bout
            r = FAUX
            detail = detail or "rien n'a été enregistré"
        faits[nom] = [r, detail]
        print(f"  {r:<10} {nom}{' : ' + detail if detail else ''}")
    etat(save, tests=faits)
    for d in (SMPL, PTN):
        copie(carte / d, res / d)
    for f in fichiers(carte / "404NEXT"):
        if f.name == "DRUMS.BIN" or f.name.startswith("ROBOT") and f.suffix in (".OUT", ".WAV"):
            shutil.copyfile(carte / "404NEXT" / f, res / f.name)
    # Le robot a fini : le vrai BROWSER.BIN prend sa place, pour l'écoute.
    pose(ICI / "3.10/404NEXT/BROWSER.BIN", carte / "404NEXT/BROWSER.BIN")
    (carte / "404NEXT/ROBOT.IN").unlink(missing_ok=True)
    manque = [n for n, v in faits.items() if v[0] == RIEN]
    faux = [n for n, v in faits.items() if v[0] in (FAUX, CONNU)]
    print()
    if j.arrete:
        print("Le robot a été arrêté par CANCEL.")
    elif not j.fini:
        print(f"Le robot n'est pas allé au bout : la machine s'est bloquée, ou a été éteinte, pendant la partie {j.parties[-1]}.")
    if faux:
        print(f"{len(faux)} à regarder. Tout est gardé dans {res} : dis-le à Claude avant de conclure.")
    if manque:
        print(f"Pas fait : {', '.join(manque)}.")
    if faux or manque:
        print("Pour relancer le robot : python3 carte.py encore")
    else:
        print("Tout ce que le robot vérifie est bon. Il te reste la courte écoute de CHECKLIST.md, puis : python3 carte.py fin")


def encore(carte, save):
    if etat(save).get("etape") != "tests":
        raise Arret("l'installation n'est pas finie : lance d'abord python3 carte.py. Rien n'est changé.")
    print("Remise en place de la carte de test...")
    carte_robot(carte)
    print("PRÊT. " + LANCE)


def continue_(carte, save):
    e = etat(save).get("etape")
    if e == "copie":
        print("La mise en place avait été interrompue : je la reprends.")
        installe(carte, save)
    elif e == "installation":
        fin_vu()
        if (carte / UPDATE).exists():
            (carte / UPDATE).unlink()
        etat(save, etape="tests")
        print("Le fichier de mise à jour est retiré, la carte est prête.\n" + LANCE)
    elif e == "tests":
        lis(carte, save)
    elif e == "retour":
        fin_vu()
        if (carte / UPDATE).exists():
            (carte / UPDATE).unlink()
        (carte / MARQUE).unlink()
        etat(save, etape="fini")
        print("C'est fini : la machine est en 3.00 et la carte a tes sons.")
    else:
        fin(carte, save, etat(save)["version"])


def fin(carte, save, version):
    e = etat(save)
    if e.get("etape") == "tests":
        lis(carte, save)
    etat(save, etape="fin", version=version)
    print("Remise de tes sons...")
    remplace(save, carte, garde={MARQUE})
    for f in fichiers(carte / "404NEXT"):
        if f.suffix == ".PLG":
            (carte / "404NEXT" / f).unlink()
    for f in fichiers(ICI / version / "404NEXT"):
        pose(ICI / version / "404NEXT" / f, carte / "404NEXT" / f)
    if version == "3.00":
        pose(ICI / "3.00" / UPDATE, carte / UPDATE)
        etat(save, etape="retour")
        print("Tes sons sont remis. Allume la machine avec la carte : UPd, puis Fin. Éteins, puis relance une dernière fois :\n"
              "  python3 carte.py")
    else:
        if (carte / UPDATE).exists():
            (carte / UPDATE).unlink()
        (carte / MARQUE).unlink()
        etat(save, etape="fini")
        print("C'est fini : la carte a tes sons, et la 3.10 reste installée.")
    print(f"La copie de tes sons reste dans {save}.")


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("quoi", nargs="?", choices=["fin", "encore"])
    a.add_argument("version", nargs="?", choices=["3.10", "3.00"], default="3.10")
    a.add_argument("--carte")
    o = a.parse_args()
    carte = trouve(o.carte)
    print(f"Carte : {carte}")
    marque = carte / MARQUE
    if not marque.is_file():
        if o.quoi:
            raise Arret("ce n'est pas la carte de test : rien à remettre, rien n'est changé.")
        prepare(carte)
    else:
        save = ICI / "sauvegardes" / marque.read_text().strip()
        if not (save / "etat.json").is_file():
            raise Arret(f"la copie de cette carte n'est pas dans {save}. Rien n'est changé.")
        if o.quoi == "encore":
            encore(carte, save)
        elif o.quoi:
            fin(carte, save, o.version)
        else:
            continue_(carte, save)
    ejecte(carte, o.carte)


if __name__ == "__main__":
    try:
        import numpy as np
    except ImportError:
        sys.exit("ARRÊT : il manque numpy (sudo apt install python3-numpy).")
    try:
        main()
    except (Arret, OSError) as x:
        sys.exit(f"ARRÊT : {x}")
