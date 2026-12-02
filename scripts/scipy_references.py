"""Use abbreviated journal names in the frozen SciPy help text."""
import re


REFERENCES = {
    "scipy.optimize._basinhopping": (
        r"(of Biological Macromolecules, )[^,\n]+(?=,\n\s*Volume 2012 \(2012\), Article ID 674832)",
        r"\g<1>Adv. Artif. Intell.",
    ),
    "scipy.linalg._matfuncs_inv_ssq": (
        r'("Reasoning about the elementary functions of complex analysis"\n[ \t]+)[^,\n]+(?=,\n\s*36: 303-318, 2002)',
        r"\g<1>Ann. Math. Artif. Intell.",
    ),
}


def format_references(module_name: str, source: str) -> str:
    if module_name in REFERENCES:
        pattern, replacement = REFERENCES[module_name]
        return re.sub(pattern, replacement, source)
    return source
