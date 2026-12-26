"""Stage disposable cross-UID executables without changing source permissions."""
from pathlib import Path
import shutil
import tempfile


def stage_executables(paths):
    """Return a temporary directory owner and read/execute-only binary copies.

    Docker peers use different kernel UIDs. The build output may legitimately
    be private under umask 077, so expose only disposable fixture copies inside
    the container rather than chmod the originals or relax private data roots.
    The caller must keep the owner alive through container removal and clean up.
    """
    owner = tempfile.TemporaryDirectory(prefix="l400-peer-binaries-")
    staged = {}
    try:
        for source in paths:
            source = Path(source).resolve(strict=True)
            target = Path(owner.name) / source.name
            if target.exists():
                raise ValueError(f"Duplicate fixture binary name: {source.name}")
            shutil.copyfile(source, target)
            target.chmod(0o555)
            staged[source.name] = target
        return owner, staged
    except BaseException:
        owner.cleanup()
        raise
