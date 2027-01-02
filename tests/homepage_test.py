from html.parser import HTMLParser
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
from urllib.parse import urljoin, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'scripts'))
import homepage


class Links(HTMLParser):
    def __init__(self):
        super().__init__()
        self.urls = []

    def handle_starttag(self, tag, attrs):
        self.urls.extend(value for key, value in attrs if key in ('href', 'src'))


class HomepageTests(unittest.TestCase):
    def test_demo_assets_and_retirement_links_resolve_without_archive(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / 'CodeShouldBehave'
            homepage.assemble(root)
            for removed in ('workspace', 'reviews', 'expired', 'index.json', 'site-manifest.json', 'assets/workspace.js'):
                self.assertFalse((root / removed).exists(), removed)
            for path in ('index.html', 'home/sample.html', '404.html'):
                links = Links()
                links.feed((root / path).read_text())
                for href in links.urls:
                    url = urlsplit(urljoin('https://ssc-sde.github.io/CodeShouldBehave/' + path, href))
                    if url.hostname == 'ssc-sde.github.io':
                        target = Path(tmp) / url.path.lstrip('/')
                        if url.path.endswith('/'):
                            target /= 'index.html'
                        self.assertTrue(target.is_file(), href)

    def test_rejects_linked_and_oversized_inputs(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp).resolve()
            assets = root / 'website'
            assets.mkdir()
            source = assets / 'index.html'
            source.write_bytes(b'private')
            (assets / '404.html').symlink_to(source)
            (root / 'alias').symlink_to(assets, target_is_directory=True)
            with patch.object(homepage, 'ROOT', root):
                for path in ('website/404.html', 'alias/index.html'):
                    with self.subTest(path=path), self.assertRaises(ValueError):
                        homepage.read_asset(path)
                with source.open('wb') as stream:
                    stream.truncate(512 * 1024 + 1)
                with self.assertRaises(ValueError):
                    homepage.read_asset('website/index.html')

    def test_old_output_cannot_be_reused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / 'reviews').mkdir()
            with self.assertRaises(FileExistsError):
                homepage.assemble(root)
