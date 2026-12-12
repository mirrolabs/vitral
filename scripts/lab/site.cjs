// SPDX-License-Identifier: AGPL-3.0-only
//
// The website, for browser tests: the pages built by scripts/build-pages.sh
// served over HTTPS from another origin than the sender's, as the website
// serves them, with a certificate made for the test (needs openssl).

const fs = require('fs');
const https = require('https');
const path = require('path');
const { execFileSync } = require('child_process');

const TYPES = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm',
  '.svg': 'image/svg+xml', '.png': 'image/png', '.css': 'text/css', '.xml': 'text/xml',
  '.txt': 'text/plain', '.sha256': 'text/plain', '.json': 'application/json' };

// Serves `root` on https://localhost:`port`, its certificate kept in `dir`.
function servePages(root, dir, port) {
  const key = path.join(dir, 'site-key.pem');
  const cert = path.join(dir, 'site-cert.pem');
  execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:P-256',
    '-nodes', '-keyout', key, '-out', cert, '-days', '1', '-subj', '/CN=localhost'], { stdio: 'ignore' });
  const tls = { key: fs.readFileSync(key), cert: fs.readFileSync(cert) };
  const server = https.createServer(tls, (req, res) => {
    let file = path.join(root, decodeURIComponent(req.url.split(/[?#]/)[0]));
    if (!file.startsWith(path.resolve(root))) { res.writeHead(403); res.end(); return; }
    if (fs.existsSync(file) && fs.statSync(file).isDirectory()) file = path.join(file, 'index.html');
    if (!fs.existsSync(file)) { res.writeHead(404); res.end(); return; }
    res.writeHead(200, { 'Content-Type': TYPES[path.extname(file)] || 'application/octet-stream' });
    res.end(fs.readFileSync(file));
  });
  server.listen(Number(port), 'localhost');
  return server;
}

module.exports = { servePages };
