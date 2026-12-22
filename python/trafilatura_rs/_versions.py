import functools
import os
from importlib.metadata import PackageNotFoundError, version

# The (trafilatura, lxml) pairs whose output trafilatura_rs reproduces; Python trafilatura's output depends on both.
# Every lxml 6.0/6.1/6.2 release gives trafilatura output identical to 6.1.3's (bundled libxml2 2.14.4-2.14.6), checked
# on the full corpus (see CONTRIBUTING.md, Parity).
_LXML = ("6.0.0", "6.0.1", "6.0.2", "6.0.3", "6.0.4", "6.1.0", "6.1.1", "6.1.2", "6.1.3", "6.2.0", "6.2.1")
# trafilatura 2.4.0 itself requires lxml>=6.1.3.
_LXML_2_4 = ("6.1.3", "6.2.0", "6.2.1")
REPRODUCES = frozenset([("1.11.0", lxml) for lxml in _LXML] + [("2.4.0", lxml) for lxml in _LXML_2_4])
# The ported jusText, which trafilatura 1.11.0 calls (2.4.0 has its own classifier); later releases changed stoplists
# and whitespace handling.
REPRODUCES_JUSTEXT = {"1.11.0": "3.0.2"}
# The trafilatura version reproduced when trafilatura isn't installed.
DEFAULT_TRAFILATURA = "2.4.0"
# With metadata, also the ported htmldate, the version both trafilatura 1.11.0 and 2.4.0 resolve (dateparser and
# python-dateutil are called, not ported).
REPRODUCES_METADATA = {"htmldate": "1.11.0"}
# The native date shortcuts (see docs/metadata-formats-scope.md) answer for these versions only; at any other, the
# dateparser and python-dateutil calls all run in Python, so output still follows the installed packages.
REPRODUCES_DATES = {"dateparser": "1.5.1", "python-dateutil": "4.0.0"}
# With target_language, the native py3langid classify (trafilatura_rs/_langid.py) answers for this version only.
REPRODUCES_LANGID = "0.4.0"


@functools.cache  # metadata lookups cost more than a whole Rust extraction; packages don't change mid-process
def _installed_version(package):
    try:
        return version(package)
    except PackageNotFoundError:
        return None


def engine():
    """The trafilatura version trafilatura_rs reproduces here: the installed one when supported, else the default."""
    installed = _installed_version("trafilatura")
    return installed if installed in {t for t, _ in REPRODUCES} else DEFAULT_TRAFILATURA


def _pair_mismatch():
    traf, lxml = _installed_version("trafilatura"), _installed_version("lxml")
    if traf is None:
        return {}
    supported = {x for t, x in REPRODUCES if t == traf}
    mismatch = {} if supported else {"trafilatura": traf}
    if lxml not in (supported or {x for _, x in REPRODUCES}):
        mismatch["lxml"] = lxml
    justext = _installed_version("justext")
    if not mismatch and traf in REPRODUCES_JUSTEXT and justext != REPRODUCES_JUSTEXT[traf]:
        mismatch["justext"] = justext
    return mismatch


def mismatched_versions(with_metadata=False):
    """{package: installed version} for each package keeping the installed (trafilatura, lxml) pair out of REPRODUCES
    (and, with metadata, each REPRODUCES_METADATA package installed at another version). When non-empty,
    trafilatura_rs output would differ from what the installed Python trafilatura returns."""
    mismatch = _pair_mismatch()
    if with_metadata:
        installed = {pkg: _installed_version(pkg) for pkg in REPRODUCES_METADATA}
        mismatch |= {pkg: v for pkg, v in installed.items() if v is not None and v != REPRODUCES_METADATA[pkg]}
    return mismatch


def htmldate_mismatch():
    """{package: installed version} keeping htmldate's own `find_date` on Python: lxml outside REPRODUCES, htmldate
    not REPRODUCES_METADATA's (or not installed). trafilatura's version doesn't matter there."""
    lxml, htmldate = _installed_version("lxml"), _installed_version("htmldate")
    mismatch = {} if lxml in {x for _, x in REPRODUCES} else {"lxml": lxml}
    if htmldate != REPRODUCES_METADATA["htmldate"]:
        mismatch["htmldate"] = htmldate
    return mismatch


def native_dates():
    """Whether the native date shortcuts may stand in for dateparser and python-dateutil (read once per process);
    TRAFILATURA_RS_NATIVE_DATES=0 turns them off."""
    if os.environ.get("TRAFILATURA_RS_NATIVE_DATES", "1") == "0":
        return False
    return all(_installed_version(pkg) == v for pkg, v in REPRODUCES_DATES.items())
