"""Assemble Pages from the attested public report snapshot and independent site files."""
import argparse
import http.client
import json
from pathlib import Path
import threading
import urllib.error

import public_ci as ci
import public_site as site

ROOT = Path(__file__).resolve().parents[1]
HOST = 'ssc-sde.github.io'
ORIGIN = f'https://{HOST}/CodeShouldBehave/'
# Verified csb-public-state receipt 173, promotion_intent (the live snapshot).
BASE = '42ed8f27ed83fae86e76f6d983e06dca44eb7df786dc9739275f26d5227b7650'
HOME = ('index.html', 'site.css', 'site.js', 'sample.html', 'sample.css',
        'sample.js', 'review-carousel.js', 'review-sequence.js')
CONNECTIONS = threading.local()


def fetch(url, limit):
    if not url.startswith(ORIGIN):
        raise ValueError('Unexpected Pages origin')
    connection = getattr(CONNECTIONS, 'client', None)
    if connection is None:
        connection = CONNECTIONS.client = http.client.HTTPSConnection(HOST, timeout=10)
    connection.request('GET', url.removeprefix(f'https://{HOST}'))
    response = connection.getresponse()
    if response.status != 200:
        connection.close()
        raise urllib.error.HTTPError(url, response.status, 'Snapshot unavailable', response.headers, None)
    data = response.read(limit + 1)
    if len(data) > limit:
        raise ValueError('Snapshot exceeds size limit')
    return data


def entry(path, data):
    return {'path': path, 'bytes': len(data), 'sha256': site.digest(data)}


def baseline(manifest, original):
    # Only the homepage and its own namespace can differ across deployments.
    ci.site_manifest_inventory(manifest)
    value = json.loads(manifest)
    value['files'] = [entry('index.html', original) if row['path'] == 'index.html' else row
                      for row in value['files'] if not row['path'].startswith('home/')]
    data = site.canonical(value)
    if site.digest(data) != BASE:
        raise ValueError('Published report inventory changed; verify a new signed snapshot first')
    return data


def assemble(output, rollback=False, get=fetch):
    original = site.read_file(ROOT / 'src/landing.html', 512 * 1024)
    current = get(ORIGIN + 'site-manifest.json', 4 * ci.MIB)
    verified = baseline(current, original)

    def retained(url, cap):
        if url == ORIGIN + 'site-manifest.json':
            return verified
        if url == ORIGIN + 'index.html':
            return original
        return get(url, cap)

    ci.restore_public_site({'site': {'origin': ORIGIN, 'base_path': ''}},
                           {'site_generation': 1, 'site_manifest_sha256': BASE}, output, get=retained)
    if not rollback:
        manifest = json.loads(verified)
        files = {item['path']: item for item in manifest['files']}
        (output / 'home').mkdir()
        for name in HOME:
            dest = name if name == 'index.html' else 'home/' + name
            data = site.read_file(ROOT / 'website' / name, 512 * 1024)
            (output / dest).write_bytes(data)
            files[dest] = entry(dest, data)
        manifest['files'] = [files[path] for path in sorted(files)]
        updated = site.canonical(manifest)
        baseline(updated, original)
        (output / 'site-manifest.json').write_bytes(updated)
    result = site.verify_site(output)
    if current != get(ORIGIN + 'site-manifest.json', 4 * ci.MIB):
        raise ValueError('Live site changed during assembly')
    return result


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    parser.add_argument('--rollback', action='store_true')
    args = parser.parse_args()
    print(json.dumps(assemble(args.output, args.rollback)))
