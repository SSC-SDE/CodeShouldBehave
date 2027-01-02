import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
import homepage as home


class HomepageTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.files = {'index.html': (home.ROOT / 'src/landing.html').read_bytes(),
                      'index.json': b'{}', 'workspace/index.html': b'workspace',
                      'reviews/1/manifest.json': b'original', 'expired/old.json': b'gone'}
        manifest = home.site.canonical({'schema_version': 'csb-public-site-v1',
            'observed_at': '2026-11-20T19:11:08Z',
            'files': [home.entry(p, self.files[p]) for p in sorted(self.files)]})
        self.files['site-manifest.json'] = manifest
        pinned = patch.object(home, 'BASE', home.site.digest(manifest))
        pinned.start()
        self.addCleanup(pinned.stop)

    def fetch(self, url, cap):
        return self.files[url.removeprefix(home.ORIGIN)]

    def test_redeploy_and_rollback_preserve_public_history(self):
        original = self.files.copy()
        for generation in ('deploy', 'refresh', 'rollback'):
            dest = self.root / generation
            home.assemble(dest, generation == 'rollback', self.fetch)
            self.files = {p.relative_to(dest).as_posix(): p.read_bytes()
                          for p in dest.rglob('*') if p.is_file()}
            for path in ('index.json', 'workspace/index.html', 'reviews/1/manifest.json', 'expired/old.json'):
                self.assertEqual(self.files[path], original[path])
            if generation != 'rollback':
                self.assertNotEqual(self.files['index.html'], original['index.html'])
                self.assertIn('home/sample.html', self.files)
        self.assertEqual(self.files, original)

    def test_modified_inventory_or_report_is_refused(self):
        manifest = json.loads(self.files['site-manifest.json'])
        manifest['files'].pop()
        with self.assertRaises(ValueError):
            home.baseline(home.site.canonical(manifest), self.files['index.html'])
        self.files['reviews/1/manifest.json'] = b'changed'
        with self.assertRaises(home.ci.Refusal):
            home.assemble(self.root / 'bad', get=self.fetch)
