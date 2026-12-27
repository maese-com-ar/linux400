"""Release coordinates shared by the tag gate, publisher and library."""
from dataclasses import dataclass
import re

REPO = "maese-com-ar/linux400"
REPO_ID = 1197487873
OWNER = "andrescastiglia"
OWNER_ID = 2077232
IMAGE = "acastiglia/linux400"
BRANCH = {"alfa": "develop", "beta": "testing", "ga": "main"}
ALIASES = {'alfa': ('alfa', 'preview'), 'beta': ('beta',), 'ga': ('latest',)}
CHANNEL = {v: k for k, v in BRANCH.items()}
NUMBER = r"(?:0|[1-9][0-9]{0,5})"
TAG = re.compile(rf"v({NUMBER})\.({NUMBER})\.({NUMBER})(?:(?:-(alfa|beta)\.([1-9][0-9]*))|-ga)?")


@dataclass(frozen=True)
class Release:
    tag: str
    version: str
    channel: str
    order: tuple[int, int, int, int]

    @property
    def canonical(self):
        return "v" + self.version + ("-ga" if self.channel == "ga" else "")

    @property
    def branch(self):
        return BRANCH[self.channel]


def parse_tag(tag):
    match = TAG.fullmatch(tag) if isinstance(tag, str) and len(tag) <= 64 else None
    if not match:
        raise ValueError("Expected vX.Y.Z-alfa.N, vX.Y.Z-beta.N, vX.Y.Z-ga or vX.Y.Z")
    major, minor, patch, channel, serial = match.groups()
    return Release(tag, tag[1:].removesuffix("-ga"), channel or "ga",
                   tuple(map(int, (major, minor, patch, serial or "0"))))


def retention(release, published):
    """Check all identities before handoff. Only superseded previews can retire."""
    stale = []
    for old in published:
        if old.canonical == release.canonical:
            raise ValueError("This version has already been published")
        if old.channel == release.channel and old.channel != "ga":
            if old.order > release.order:
                raise ValueError("Cannot replace a newer preview")
            stale.append(old)
    return stale
