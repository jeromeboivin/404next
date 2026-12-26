#!/usr/bin/env python3
"""La carte du test des steps sur la machine (docs/plans/hardware-test-steps.md). En français : c'est pour qui fait le test.

  python3 carte.py               prépare la carte, puis, relancé après le robot, lit les résultats
  python3 carte.py encore        remet la carte de test comme au départ, pour relancer le robot
  python3 carte.py fin           remet la carte comme avant le test
  python3 carte.py fin nouveau   la même chose, avec le nouveau STEPS.PLG
  --carte DOSSIER                la carte, si elle n'est pas trouvée toute seule

Le dossier du script contient test/ (le contenu de la carte de test, robot compris), attendu/ (ce que donne le même robot dans
l'émulateur), STEPS.PLG et commun.py (scripts/hardware-test-3.10.py) ; il y écrit sauvegardes/ et resultats/. Il ne touche ni
/LIBRARY ni rien d'autre sur la carte que ROLAND, 404NEXT et BKUP, et n'efface rien dont il n'a pas d'abord vérifié la copie.
"""
import argparse
import hashlib
import json
import os
import secrets
import shutil
import sys
from collections import Counter
from pathlib import Path

try:
    import numpy as np
except ImportError:
    sys.exit("ARRÊT : il manque numpy (sudo apt install python3-numpy).")

import commun
from commun import DOSSIERS, FAUX, OK, PTN, RIEN, SMPL, Arret, Journal, copie, ejecte, etat, fichiers, pareil, pose, remplace, trouve

commun.np = np
ICI = Path(__file__).resolve().parent
MARQUE = "404NEXT/TESTSTEP.TXT"
UPDATE = "sp404sx_up.bin"
commun.SEGMENTS.update({0x63: "°", 0x6B: "ō", 0x48: "=", 0x08: "_"})
LANCE = ("Sur la machine : baisse le volume, mets la carte, allume, attends quelques secondes, puis SHIFT + SUB PAD.\n"
         "N'y touche plus pendant environ 4 minutes, jusqu'à End (ou E et un chiffre). Éteins, remets la carte et relance :\n"
         "  python3 carte.py")
A1, A2 = 47, 48                 # leurs notes dans un motif


# --- ce que le robot a entendu ----------------------------------------------------------------------------------------

def clics(s, hz, seuil=0.15):
    """Les clics de cette hauteur : leur départ (en ms) et leur niveau. Le seuil est une part du plus fort."""
    n = 44
    v = s[:len(s) // n * n, 0].reshape(-1, n)
    t = np.arange(n) * 2 * np.pi * hz / 44100
    force = np.hypot(v @ np.cos(t), v @ np.sin(t)) * 2 / n
    if force.max() < 50:
        return np.array([]), np.array([])
    fort = force > force.max() * seuil
    debuts = [i for i in np.flatnonzero(fort) if not fort[max(0, i - 4):i].any()]
    return np.array(debuts, float), np.array([force[i:i + 9].max() for i in debuts])


class Lecture:
    def __init__(self, carte):
        self.carte, self.attendu = carte, ICI / "attendu"
        self.journal = Journal(carte / "404NEXT/ROBOT.OUT")

    def prise(self, n, hz=1500, seuil=0.15):
        f = f"404NEXT/ROBOT{n}.WAV"
        if not (self.carte / f).is_file():
            return None
        return tuple(clics(commun.prise(d / f), hz, seuil) for d in (self.carte, self.attendu))

    def motif(self, n):
        """Les notes d'un motif : le moment, puis les octets de l'enregistrement sans l'écart. Et ce qui était attendu."""
        lus = []
        for d in (self.carte, self.attendu):
            f = d / PTN / f"PTN{n:05d}.BIN"
            if not f.is_file():
                return None
            octets, t, notes = f.read_bytes(), 0, []
            for i in range(0, len(octets) - 7, 8):
                r = octets[i:i + 8]
                if r[1] == 0x8C:
                    break
                if r[1] < 0x80:
                    # Le bit 6 du canal dit seulement que la 1.07 a enregistré la note.
                    notes.append((t, r[1], r[2] & 0x3F, r[3], r[4], r[5], r[6] << 8 | r[7]))
                t += r[0]
            lus.append(notes)
        return lus


def ecart(t, t0):
    """Le plus grand écart (ms) entre deux suites de clics, mises au même départ."""
    return float(np.abs((t - t[0]) - (t0 - t0[0])).max())


def meme_rythme(p, tolerance=6):
    """Vide si les clics tombent au même moment que dans l'émulateur."""
    (t, _), (t0, _) = p
    if not len(t):
        return "muet"
    if len(t) != len(t0):
        return f"{len(t)} coups au lieu de {len(t0)}"
    e = ecart(t, t0)
    return f"un coup décalé de {e:.0f} ms" if e > tolerance else ""


def ecrit(n, quoi):
    def t(l):
        m = l.motif(n)
        if not m:
            return RIEN, ""
        return (OK, quoi) if m[0] == m[1] else (FAUX, f"le motif A{n} enregistré diffère : {sorted(set(m[0]) ^ set(m[1]))[:4]}")
    return t


def t_niveaux(l):
    p = l.prise(1)
    if not p:
        return RIEN, ""
    dit = meme_rythme(p)
    if dit:
        return FAUX, dit
    v = p[0][1]
    pc = [100 * v[i] / v[0] for i in range(3)]
    lu = " / ".join(f"{x:.0f}" for x in pc) + " %"
    return (OK, lu) if abs(pc[1] - 66) < 4 and abs(pc[2] - 33) < 4 else (FAUX, f"{lu} au lieu de 100 / 66 / 33")


def t_direct(l):
    """Trois tours : quatre coups à 100 %, quatre à 33 %, trois à 66 %."""
    p = l.prise(2)
    if not p:
        return RIEN, ""
    dit = meme_rythme(p)
    if dit:
        return FAUX, dit
    v = p[0][1]
    tours = [v[:4], v[4:8], v[8:11]]
    pc = [100 * float(np.median(x)) / float(np.median(tours[0])) for x in tours]
    lu = ", puis ".join(f"{x:.0f} %" for x in pc)
    bon = abs(pc[1] - 33) < 4 and abs(pc[2] - 66) < 4 and all(np.ptp(x) < 0.08 * v[0] for x in tours)
    return (OK, f"{lu}, sans redémarrer") if bon else (FAUX, f"{lu} au lieu de 100, 33 et 66 %")


def t_temps(l):
    """Un clic à chaque temps, dans un motif plein que le robot change sans arrêt."""
    p = l.prise(3, seuil=0.4)        # les six autres sons, repris sans cesse, font aussi des bruits
    if not p:
        return RIEN, ""
    t, t0 = p[0][0], p[1][0]
    if len(t) < 4:
        return FAUX, f"{len(t)} temps entendus au lieu de {len(t0)}"
    pas = np.diff(t)
    attendu = float(np.median(np.diff(t0)))
    pire = float(np.abs(pas - attendu).max())
    if len(t) < len(t0) - 1 or pire > 6:
        return FAUX, f"{len(t)} temps sur {len(t0)}, le plus décalé de {pire:.0f} ms"
    return OK, f"{len(t)} temps réguliers, à {pire:.0f} ms près"


def t_joues(l):
    """Les coups des étapes changées en jouant s'entendent aussi."""
    p = l.prise(3, 5000, 0.4)
    if not p:
        return RIEN, ""
    n, n0 = len(p[0][0]), len(p[1][0])
    return (OK, f"{n} coups entendus") if n0 * 0.5 <= n <= n0 * 1.5 else (FAUX, f"{n} coups entendus, {n0} dans l'émulateur")


def t_ratchets(l):
    p = l.prise(4)
    if not p:
        return RIEN, ""
    dit = meme_rythme(p)
    return (FAUX, dit) if dit else (OK, f"{len(p[0][0])} coups, à {ecart(p[0][0], p[1][0]):.0f} ms près")


def t_dessins(l):
    if 4 not in l.journal.parties:
        return RIEN, ""
    return (FAUX, "") if 4 in l.journal.echecs else (OK, "les 22 dessins sont ceux attendus")


def t_moitie(l):
    """Huit étapes à 50 %, dans l'éditeur puis en mode pattern : ni toujours, ni jamais, et la moitié en gros."""
    a, b = l.prise(5), l.prise(6)
    if not a or not b:
        return RIEN, ""
    joues, places = [len(x[0][0]) for x in (a, b)], 24        # huit étapes, trois tours en six secondes
    lu = f"{joues[0]} coups sur {places} dans l'éditeur, {joues[1]} en mode pattern"
    bon = all(0 < j < places for j in joues) and 0.22 < sum(joues) / (2 * places) < 0.78
    return (OK, lu) if bon else (FAUX, lu)


def t_jamais(l):
    """r 0 : le coup simple, jamais le ratchet. P 0 : jamais. Restent deux coups par tour."""
    p = l.prise(7)
    if not p:
        return RIEN, ""
    dit = meme_rythme(p)
    return (FAUX, dit) if dit else (OK, f"{len(p[0][0])} coups, ni le ratchet ni l'étape à 0 %")


def t_par_dessus(l):
    m = l.motif(6)
    if not m:
        return RIEN, ""
    lu, voulu = ([n for n in x if n[1] == A1] for x in m)
    ajoutees = [n for n in m[0] if n[1] == A2]
    perdues = Counter((n[0], n[3]) for n in voulu) - Counter((n[0], n[3]) for n in lu)
    if perdues:
        return FAUX, f"des notes ou leurs probabilités sont perdues (tick, octet) : {sorted(perdues)[:4]}"
    return (OK, "les probabilités sont gardées") if ajoutees else (FAUX, "la note jouée par-dessus n'est pas enregistrée")


def t_pages(l):
    if 7 not in l.journal.parties:
        return RIEN, ""
    return (FAUX, "") if 7 in l.journal.echecs else (OK, "CTRL 1, SHIFT + CTRL 1 et la longueur")


# La partie du robot, le nom, la vérification.
TESTS = [
    (1, "Volumes 100 / 66 / 33 %", t_niveaux),
    (1, "Motif enregistré, volumes", ecrit(2, "les volumes sont dans le fichier")),
    (2, "Volume changé en jouant", t_direct),
    (2, "Réglage fin", ecrit(3, "100 sur l'étape 1, le reste comme choisi")),
    (3, "Tempo d'un motif plein, modifié vite", t_temps),
    (3, "Étapes changées en jouant", t_joues),
    (4, "Les dessins des ratchets", t_dessins),
    (4, "Le son des ratchets", t_ratchets),
    (4, "Motif enregistré, ratchets", ecrit(4, "les ratchets sont dans le fichier")),
    (5, "Probabilité 50 %", t_moitie),
    (5, "Motif enregistré, probabilités", ecrit(5, "les probabilités sont dans le fichier")),
    (6, "Probabilité 0 %", t_jamais),
    (6, "Enregistré par-dessus", t_par_dessus),
    (7, "Pages et pads 9 à 12", t_pages),
]


# --- les étapes -------------------------------------------------------------------------------------------------------

def installe(carte, save):
    remplace(ICI / "test", carte, garde={MARQUE})
    etat(save, etape="tests")
    print("\nPRÊT. " + LANCE)


def prepare(carte):
    steps = carte / "404NEXT/BROWSER.BIN"
    if not steps.is_file() or hashlib.sha256(steps.read_bytes()).hexdigest() != (ICI / "BROWSER.SHA256").read_text().strip():
        raise Arret("cette carte n'a pas la 3.10 de 404Next : le test demande la 3.10 sur la machine. Rien n'est changé.")
    if (carte / UPDATE).exists():
        raise Arret(f"il y a un {UPDATE} sur la carte. Retire-le d'abord ; rien n'est changé.")
    if (carte / commun.MARQUE).exists():
        raise Arret("c'est la carte du test de la 3.10. Finis-le d'abord ; rien n'est changé.")
    taille = sum((carte / d / f).stat().st_size for d in DOSSIERS for f in fichiers(carte / d))
    if shutil.disk_usage(ICI).free < taille + 200_000_000:
        raise Arret(f"pas assez de place sur l'ordinateur pour copier la carte ({taille >> 20} Mo). Rien n'est changé.")
    if shutil.disk_usage(carte).free < 50_000_000:
        raise Arret("il faut 50 Mo libres sur la carte. Rien n'est changé.")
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
    print(f"Copie vérifiée, dans {save}. Mise en place de la carte de test...")
    installe(carte, save)


def garde_resultats(carte, save):
    """Ce que le robot a laissé, copié sous un nouveau numéro s'il est nouveau."""
    n = 1
    while (ICI / "resultats" / f"{save.name}-essai-{n}").exists():
        n += 1
    vieux = ICI / "resultats" / f"{save.name}-essai-{n - 1}"
    if n > 1 and (vieux / "404NEXT/ROBOT.OUT").read_bytes() == (carte / "404NEXT/ROBOT.OUT").read_bytes() and \
            pareil(carte / PTN, vieux / PTN):
        return vieux
    res = ICI / "resultats" / f"{save.name}-essai-{n}"
    copie(carte / PTN, res / PTN)
    (res / "404NEXT").mkdir(parents=True, exist_ok=True)
    for f in (carte / "404NEXT").glob("ROBOT*"):
        if f.suffix in (".OUT", ".WAV"):
            shutil.copyfile(f, res / "404NEXT" / f.name)
    return res


def verifie(carte):
    """Les vérifications, montrées. Le détail de chacune."""
    l = Lecture(carte)
    j, faits, partie = l.journal, {}, None
    for p, nom, test in TESTS:
        if p != partie:
            print(f"Partie {p}" + (f" : {j.echecs[p]}" if p in j.echecs else ""))
            partie = p
        try:
            r, detail = test(l)
        except (OSError, ValueError, IndexError) as x:
            r, detail = FAUX, f"illisible : {x}"
        if r == RIEN and p in j.parties and not j.arrete:       # commencée, et rien au bout
            r, detail = FAUX, detail or "rien n'a été enregistré"
        faits[nom] = [r, detail]
        print(f"  {r:<10} {nom}{' : ' + detail if detail else ''}")
    return j, faits


def lis(carte, save):
    if not Journal(carte / "404NEXT/ROBOT.OUT").la:
        print("\nLe robot n'a pas encore joué.\n" + LANCE)
        return
    res = garde_resultats(carte, save)
    print()
    j, faits = verifie(carte)
    etat(save, tests=faits)
    (res / "verifications.json").write_text(json.dumps(faits, ensure_ascii=False, indent=1))
    print()
    if j.arrete:
        print("Le robot a été arrêté par CANCEL.")
    elif not j.fini:
        print(f"Le robot n'est pas allé au bout : la machine s'est bloquée, ou a été éteinte, pendant la partie {j.parties[-1]}.")
    faux = [n for n, v in faits.items() if v[0] == FAUX]
    manque = [n for n, v in faits.items() if v[0] == RIEN]
    if faux:
        print(f"{len(faux)} à regarder. Tout est gardé dans {res} : dis-le à Claude avant de conclure.")
    if manque:
        print(f"Pas fait : {', '.join(manque)}.")
    if faux or manque or not j.fini:
        print("Pour relancer le robot : python3 carte.py encore")
    else:
        print(f"Les {len(TESTS)} vérifications sont bonnes.")
    print("Pour remettre ta carte : python3 carte.py fin, ou fin nouveau pour garder le nouveau STEPS.PLG.")


def fin(carte, save, nouveau):
    if etat(save).get("etape") == "tests" and Journal(carte / "404NEXT/ROBOT.OUT").la:
        lis(carte, save)
    etat(save, etape="fin", nouveau=nouveau)
    print("\nRemise de tes sons...")
    remplace(save, carte, garde={MARQUE})
    if nouveau:
        pose(ICI / "STEPS.PLG", carte / "404NEXT/STEPS.PLG")
    (carte / MARQUE).unlink()
    os.sync()
    for d in DOSSIERS:
        trop = [f for f in fichiers(carte / d) if f not in fichiers(save / d)]
        if trop:
            raise Arret(f"il reste sur la carte : {', '.join(map(str, trop))}")
    etat(save, etape="fini")
    print("C'est fini : la carte est comme avant" + (", avec le nouveau STEPS.PLG." if nouveau else "."))


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("quoi", nargs="?", choices=["encore", "fin", "verifie"])
    a.add_argument("version", nargs="?", choices=["nouveau"])
    a.add_argument("--carte")
    o = a.parse_args()
    if o.quoi == "verifie":                     # un dossier de résultats, sans carte : le contrôle du kit
        _, faits = verifie(Path(o.carte))
        sys.exit(any(v[0] != OK for v in faits.values()))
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
        e = etat(save)
        if e.get("etape") == "fin":
            print("La remise de tes sons avait été interrompue : je la reprends.")
            fin(carte, save, e.get("nouveau", False))
        elif o.quoi == "fin":
            fin(carte, save, o.version == "nouveau")
        elif o.quoi == "encore" or e.get("etape") == "copie":
            print("Mise en place de la carte de test...")
            installe(carte, save)
        else:
            lis(carte, save)
    ejecte(carte, o.carte)


if __name__ == "__main__":
    try:
        main()
    except (Arret, OSError) as x:
        sys.exit(f"ARRÊT : {x}")
