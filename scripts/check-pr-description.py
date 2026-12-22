#!/usr/bin/env python3
"""Vérifie la description d'une pull request (règle de CONTRIBUTING.md).

Sections obligatoires, non vides une fois les commentaires HTML retirés :
- « Description de la fonctionnalité » : au moins 30 caractères ;
- « Captures d'écran » : une image ou une vidéo, ou « Sans objet : <raison> » ;
- « Preuves de non-régression » : au moins 30 caractères.

Usage : check-pr-description.py <fichier d'événement GitHub | fichier Markdown>
"""
import json
import re
import sys

SECTIONS = {
    "description": r"description de la fonctionnalit[ée]",
    "captures": r"captures? d['’]écran",
    "regression": r"preuves? de non[- ]r[ée]gression",
}
MEDIA = re.compile(
    r"!\[[^\]]*\]\([^)]+\)|<img\s|<video\s|https://github\.com/user-attachments/\S+"
    r"|https://\S+\.(png|jpe?g|gif|webp|mp4|webm)\b",
    re.IGNORECASE,
)
EXEMPT = re.compile(r"sans objet\s*:\s*\S.{9,}", re.IGNORECASE)


def sections(body: str) -> dict:
    body = re.sub(r"<!--.*?-->", "", body, flags=re.DOTALL)
    found, current = {}, None
    for line in body.splitlines():
        title = re.match(r"^#{1,6}\s+(.*)$", line)
        if title:
            current = next((k for k, p in SECTIONS.items() if re.search(p, title.group(1), re.IGNORECASE)), None)
            if current:
                found[current] = ""
            continue
        if current:
            found[current] += line + "\n"
    return {k: v.strip() for k, v in found.items()}


def errors(body: str) -> list:
    s = sections(body or "")
    out = []
    if len(s.get("description", "")) < 30:
        out.append("« Description de la fonctionnalité » : décrivez le besoin et le comportement (30 caractères au moins).")
    captures = s.get("captures", "")
    if not MEDIA.search(captures) and not EXEMPT.search(captures):
        out.append("« Captures d'écran » : ajoutez au moins une capture ou une vidéo, ou « Sans objet : <raison> » pour un changement sans effet visible.")
    if len(s.get("regression", "")) < 30:
        out.append("« Preuves de non-régression » : indiquez les tests lancés et leurs résultats, les scénarios vérifiés (30 caractères au moins).")
    return out


def main() -> int:
    text = open(sys.argv[1], encoding="utf-8").read()
    try:
        body = json.loads(text)["pull_request"]["body"] or ""
    except (ValueError, KeyError, TypeError):
        body = text
    problems = errors(body)
    for p in problems:
        print(f"::error title=Description de la PR::{p}")
    if problems:
        print("\nComplétez la description de la PR (modèle : .github/pull_request_template.md) ; la vérification se relance à chaque modification.")
        return 1
    print("Description de la PR complète : fonctionnalité, captures d'écran, preuves de non-régression.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
