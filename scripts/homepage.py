"""Build the public homepage offline. Never import historical reports from Pages."""
import argparse
from pathlib import Path

from public_site import read_file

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


def assemble(output):
    # A fresh destination prevents stale files from entering the Pages artifact.
    output.mkdir()
    for destination, source in FILES.items():
        target = output / destination
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(read_file(ROOT / source, 512 * 1024))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    assemble(parser.parse_args().output)
