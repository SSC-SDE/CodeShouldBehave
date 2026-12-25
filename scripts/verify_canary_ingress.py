#!/usr/bin/env python3
"""Exercise the real loopback App+Apache boundary. Run inside enforced no-egress isolation."""
import argparse
import contextlib
from datetime import datetime, timezone
import errno
import hashlib
import hmac
import http.client
import json
import os
from pathlib import Path
import resource
import socket
import sqlite3
import ssl
import subprocess
import tempfile
import time
import uuid

TEMPLATES = Path(__file__).resolve().parents[1] / 'templates/github-app'
MODULES = ('mpm_event', 'unixd', 'authz_core', 'log_config', 'headers', 'proxy',
           'proxy_http', 'ssl', 'rewrite', 'reqtimeout', 'env')
HOST = 'csb-ingress.example.test'
WEBHOOK = '/v1/github-app/webhook'
SECRET = b'synthetic-app-webhook-fixture-credential'
MARKER = b'PRIVATE_METADATA_MUST_NOT_REACH_STORAGE'


def port():
    with socket.socket() as listener:
        listener.bind(('127.0.0.1', 0))
        return listener.getsockname()[1]


def verify_no_egress():
    with socket.socket() as probe:
        probe.settimeout(1)
        try:
            probe.connect(('192.0.2.1', 443))
        except OSError as error:
            if error.errno in (errno.EPERM, errno.EACCES):
                return
            raise RuntimeError('No enforced egress denial observed') from None
    raise RuntimeError('Egress was not denied')


def run(argv, env):
    result = subprocess.run(argv, env=env, capture_output=True, timeout=10)
    if result.returncode:
        detail = result.stderr.decode(errors='replace')[-1500:]
        raise RuntimeError(f'{Path(argv[0]).name} failed: {detail}')


@contextlib.contextmanager
def service(argv, env, directory, name, address):
    with (directory / (name + '.log')).open('w+b') as log:
        proc = subprocess.Popen(argv, env=env, stdout=log, stderr=log, start_new_session=True)
        try:
            for _ in range(80):
                if proc.poll() is not None:
                    log.seek(0)
                    raise RuntimeError(f'{name} startup failed: {log.read(4000).decode(errors="replace")}')
                try:
                    with socket.create_connection(('127.0.0.1', address), timeout=1):
                        break
                except ConnectionRefusedError:
                    time.sleep(.04)
            else:
                raise RuntimeError(f'{name} did not accept loopback connections')
            yield
        finally:
            if proc.poll() is None:
                proc.terminate()
                try:
                    proc.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    proc.wait(timeout=3)


def request(port_number, context, host, event, payload, path=WEBHOOK, method='POST',
            valid=True, secret=SECRET):
    signature = hmac.new(secret, payload if valid else b'different bytes', hashlib.sha256).hexdigest()
    headers = {'Host': host, 'Content-Type': 'application/json', 'X-GitHub-Delivery': str(uuid.uuid4()),
               'X-Hub-Signature-256': 'sha256=' + signature, 'X-GitHub-Event': event,
               'Baggage': MARKER.decode(), 'X-Request-ID': MARKER.decode()}
    conn = http.client.HTTPSConnection('127.0.0.1', port_number, context=context, timeout=5)
    try:
        conn.request(method, path, body=payload, headers=headers)
        response = conn.getresponse()
        assert MARKER not in response.read(64 * 1024)
        assert response.getheader('Set-Cookie') is None
        return response.status
    finally:
        conn.close()


def apache_config(root, frontend, modules, template):
    conf = root / 'httpd.conf'
    conf.write_text(f'ServerRoot "{root}"\nDefaultRuntimeDir "{root}"\nMutex file:{root} default\n'
                    f'ServerName localhost\nPidFile "{root}/httpd.pid"\nListen 127.0.0.1:{frontend}\nErrorLog /dev/null\n'
                    + ''.join(f'LoadModule {m}_module "{modules / ("mod_" + m + ".so")}"\n' for m in MODULES)
                    + f'Include "{TEMPLATES / template}"\n')
    return conf


def marketplace_check(a, root, key, cert, credential, tls, env):
    root.mkdir()
    pem, hook_secret, state = (root / x for x in ('fixture.pem', 'hook-secret', 'state'))
    run([a.openssl, 'genpkey', '-algorithm', 'RSA', '-pkeyopt', 'rsa_keygen_bits:2048', '-out', pem], env)
    hook_key = b'synthetic-marketplace-hook-fixture-credential'
    hook_secret.write_bytes(hook_key)
    upstream, frontend = port(), port()
    while frontend == upstream:
        frontend = port()
    env.update(CSB_MARKETPLACE_LISTEN=f'127.0.0.1:{frontend}', CSB_MARKETPLACE_HOST=HOST,
               CSB_MARKETPLACE_CERT=str(cert), CSB_MARKETPLACE_TLS_KEY=str(key),
               CSB_MARKETPLACE_BACKEND_PORT=str(upstream))
    conf = apache_config(root, frontend, a.modules, 'marketplace-apache.conf')
    run([a.httpd, '-t', '-f', conf], env)
    server = [a.marketplace_bin, '--listen', f'127.0.0.1:{upstream}', '--state', state,
              '--app-id', '10', '--client-id', 'synthetic', '--private-key-file', pem,
              '--client-secret-file', credential, '--webhook-secret-file', hook_secret,
              '--free-plan-ids', '7', '--onboard-origin', f'https://{HOST}',
              '--native-setup-origin', 'https://setup.example.test']
    path = '/v1/marketplace/webhook'
    cancelled = json.dumps({'action': 'cancelled', 'effective_date': datetime.now(timezone.utc).isoformat(),
        'marketplace_purchase': {'account': {'id': 12, 'type': 'Organization', 'login': MARKER.decode()},
                                 'plan': {'id': 7}, 'on_free_trial': False}}).encode()
    with service(server, env, root, 'marketplace', upstream), service([a.httpd, '-X', '-f', conf], env, root, 'proxy', frontend):
        assert request(frontend, tls, HOST, 'marketplace_purchase', cancelled,
                       path=path, secret=SECRET) == 401
        assert request(frontend, tls, HOST, 'marketplace_purchase', cancelled,
                       path=path, secret=hook_key) in (200, 202)
        assert request(frontend, tls, HOST, 'marketplace_purchase', cancelled, secret=hook_key) == 403
        assert request(frontend, tls, HOST, 'marketplace_purchase', cancelled,
                       path='/v1/marketplace/onboard', secret=hook_key) == 403
        assert request(frontend, tls, HOST, 'marketplace_purchase', b'',
                       path='/github-app/setup?installation_id=11', method='GET', secret=hook_key) == 200
        for p in (*root.glob('*.log'), *state.glob('marketplace.sqlite*')):
            assert MARKER not in p.read_bytes(), p.name
    return {'signed_synthetic_cancellation': True, 'cross_secret_denied': True,
            'wrong_routes_denied': True, 'onboard_page': 200, 'private_marker_in_logs_or_db': False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--host-bin', required=True, type=Path)
    parser.add_argument('--marketplace-bin', type=Path)
    parser.add_argument('--httpd', required=True, type=Path)
    parser.add_argument('--modules', required=True, type=Path)
    parser.add_argument('--openssl', required=True, type=Path)
    a = parser.parse_args()
    verify_no_egress()
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix='csb-canary-ingress-') as temporary:
        root = Path(temporary).resolve()
        state, key, cert, credential, webhook_secret = [root / x for x in
            ('app-state', 'tls.key', 'tls.crt', 'client-secret', 'webhook-secret')]
        credential.write_bytes(b'syntheticAppLoginCredential')
        webhook_secret.write_bytes(SECRET)
        env = {'PATH': os.defpath, 'HOME': str(root), 'TMPDIR': str(root)}
        run([a.openssl, 'req', '-new', '-x509', '-nodes', '-newkey', 'rsa:2048', '-sha256', '-days', '1',
             '-subj', '/CN=' + HOST, '-addext', 'subjectAltName=DNS:' + HOST + ',IP:127.0.0.1',
             '-keyout', key, '-out', cert], env)
        upstream, browser = port(), port()
        while browser == upstream:
            browser = port()
        env.update(CSB_WEBHOOK_LISTEN=f'127.0.0.1:{browser}', CSB_WEBHOOK_HOST=HOST,
                   CSB_WEBHOOK_CERT=str(cert), CSB_WEBHOOK_TLS_KEY=str(key),
                   CSB_WEBHOOK_BACKEND_PORT=str(upstream))
        conf = apache_config(root, browser, a.modules, 'isolated-webhook-apache.conf')
        run([a.httpd, '-t', '-f', conf], env)
        host = [a.host_bin, '--listen', f'127.0.0.1:{upstream}', '--state', state, '--app-id', '10',
                '--client-id', 'synthetic', '--origin', 'https://setup.example.test',
                '--client-secret-file', credential, '--webhook-secret-file', webhook_secret,
                '--webhook-installation-id', '20', '--webhook-repository-id', '30']
        tls = ssl.create_default_context(cafile=str(cert))
        tls.minimum_version = ssl.TLSVersion.TLSv1_2
        tls.maximum_version = ssl.TLSVersion.TLSv1_2
        ping = b'{"zen":"synthetic"}'
        private_repo = {'id': 30, 'private': True, 'full_name': MARKER.decode()}
        outside = json.dumps({'action': 'opened', 'installation': {'id': 21}, 'repository': private_repo,
                    'number': 1, 'pull_request': {'number': 1, 'head': {'repo': private_repo},
                    'base': {'repo': private_repo}, 'body': MARKER.decode()}}).encode()
        with service(host, env, root, 'app', upstream), service([a.httpd, '-X', '-f', conf], env, root, 'proxy', browser):
            assert request(browser, tls, HOST, 'ping', ping) == 202
            assert request(browser, tls, HOST, 'ping', ping, valid=False) == 403
            assert request(browser, tls, HOST, 'pull_request', outside) == 403
            in_scope = outside.replace(b'"id": 21', b'"id": 20')
            assert request(browser, tls, HOST, 'pull_request', in_scope) == 403
            assert request(browser, tls, 'wrong.example.test', 'ping', ping) in (403, 421)
            assert request(browser, tls, HOST, 'ping', ping, path=WEBHOOK + '?marker=' + MARKER.decode()) == 403
            assert request(browser, tls, HOST, 'ping', ping, path='/github-app/setup') == 403
            assert request(browser, tls, HOST, 'ping', ping, method='GET') == 403
            with contextlib.closing(sqlite3.connect((state / 'app.sqlite').as_uri() + '?mode=ro', uri=True)) as db:
                for table in ('app_webhook_inbox', 'app_installation_blocks', 'app_repository_blocks', 'app_analysis_jobs'):
                    assert db.execute('SELECT count(*) FROM ' + table).fetchone() == (0,)
            for path in (*root.glob('*.log'), *state.glob('app.sqlite*')):
                assert MARKER not in path.read_bytes(), path.name
        result = {'verified_https': True, 'signed_ping': 202, 'bad_signature': 403,
                  'foreign_installation': 403, 'private_repository': 403, 'wrong_host_denied': True,
                  'query_method_route_denied': True, 'persistent_rows': 0,
                  'marker_in_logs_or_database': False, 'production_qualified': False}
        if a.marketplace_bin:
            result['marketplace'] = marketplace_check(a, root / 'marketplace', key, cert, credential, tls, env)
        print(json.dumps(result, sort_keys=True))


if __name__ == '__main__':
    main()
