"""Where the published screenshot corpora live — the one true path.

The corpora are **local evidence**, not product sources: no product code reads
a published pixel, every recapture rewrites most of them, and the whole set was
about 60 MB of PNG that the repository carried forever. They now live under
`.evidence/corpora/<product-line>/<surface>/`, beside the index that names them:

* `*.png` — the pixels. Local acceptance evidence, git-ignored.
* `manifest.tsv` — the index (scenario, skin, viewport, bytes, SHA-256). Small,
  tracked, and the only part CI can judge: it holds a surface to its canonical
  matrix without shipping the pixels.

The old unversioned indexes remain available for the frozen corpus audit.
No active resolver can turn those archived pixels into a new attestation.
"""
from __future__ import annotations

import pathlib

from surface_catalogue import PRODUCT_LINE, SURFACES

CORPUS_ROOT = pathlib.Path(".evidence/corpora")

# New attestations never read the unversioned 0.71 archive, including
# Slint's old captures. Separate native paths make cross-use impossible.
CURRENT_CORPORA = {name: CORPUS_ROOT / PRODUCT_LINE / name for name in SURFACES}

# Historical corpus-integrity audits only; no live parity entry point uses
# these directories to promote rows to ready.
SLINT_CORPUS = CORPUS_ROOT / "slint"
ICED_CORPUS = CORPUS_ROOT / "iced"
BEVY_CORPUS = CORPUS_ROOT / "bevy"

SURFACE_CORPORA = {
    "slint": SLINT_CORPUS,
    "iced": ICED_CORPUS,
    "bevy": BEVY_CORPUS,
}

# The manifest is the corpus's index; every corpus directory carries exactly
# one, and it is the tracked half of the corpus.
INDEX_NAME = "manifest.tsv"
