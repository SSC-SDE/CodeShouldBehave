"""Build the public homepage offline. Never import historical reports from Pages."""
import argparse
import os
from pathlib import Path
import stat

ROOT = Path(__file__).resolve().parents[1]
FILES = {
    'index.html': 'website/index.html',
    '404.html': 'website/404.html',
    'assets/landing/favicon.png': 'src/landing/favicon.png',
    'LICENSE': 'LICENSE',
    'THIRD_PARTY_NOTICES.md': 'THIRD_PARTY_NOTICES.md',
    **{f'home/{name}': f'website/{name}' for name in (
        'site.css', 'site.js', 'sample.html', 'sample.css', 'sample.js',
        'review-carousel.js', 'review-sequence.js',
    )},
}


def read_asset(source):
    # Reject links in the entire allowlisted path, including parent directories.
    path = ROOT / source
    if path.resolve(strict=True) != path:
        raise ValueError(f'Linked homepage asset: {source}')
    limit = 512 * 1024
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
            raise ValueError(f'Invalid homepage asset: {source}')
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError(f'Homepage asset exceeds size limit: {source}')
    return data


def assemble(output):
    # A fresh destination prevents stale files from entering the Pages artifact.
    output.mkdir()
    for destination, source in FILES.items():
        target = output / destination
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(read_asset(source))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    assemble(parser.parse_args().output)
