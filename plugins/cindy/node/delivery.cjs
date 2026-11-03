'use strict';
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');

function validPayload(p) {
  const bounded = (s, max) => typeof s === 'string' && s.trim().length > 0 && Buffer.byteLength(s) <= max;
  return p && p.version === 1 && bounded(p.session_id, 512) && bounded(p.delivery_id, 1024) &&
    bounded(p.text, 256 * 1024) && typeof p.timestamp === 'string' &&
    /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{3})?Z$/.test(p.timestamp) &&
    Number.isFinite(Date.parse(p.timestamp)) && Buffer.byteLength(JSON.stringify(p)) <= 256 * 1024;
}

async function readToken(filename) {
  if (await fs.promises.realpath(filename) !== path.resolve(filename)) throw new Error('token');
  const file = await fs.promises.open(filename, fs.constants.O_RDONLY | fs.constants.O_NOFOLLOW | fs.constants.O_NONBLOCK);
  try {
    const info = await file.stat();
    if (!info.isFile() || info.size > 257) throw new Error('token');
    const bytes = Buffer.alloc(257);
    const {bytesRead} = await file.read(bytes, 0, bytes.length, 0);
    const token = bytes.subarray(0, bytesRead).toString('utf8').trim();
    if (!/^[\x21-\x7e]{32,256}$/.test(token)) throw new Error('token');
    return token;
  } finally { await file.close(); }
}

// Configuration is injected by local tests only; RPC callers cannot choose a target or file.
async function deliver(params, options = {}) {
  if (!validPayload(params)) return {ok: false, code: 'invalid'};
  const tokenFile = options.tokenFile ?? path.join(os.homedir(), 'Library/Application Support/Sonori/hook-token');
  const port = options.port ?? 9876;
  const deadline = options.timeoutMs ?? 2000;
  let request;
  let expired = false;
  let timer;
  const timedOut = new Promise(resolve => {
    timer = setTimeout(() => { expired = true; request?.destroy(); resolve({ok: false, code: 'timeout'}); }, deadline);
  });
  const work = (async () => {
    let token;
    try { token = await readToken(tokenFile); }
    catch { return {ok: false, code: 'token_unavailable'}; }
    if (expired) return {ok: false, code: 'timeout'};
    const body = JSON.stringify(params);
    return new Promise(resolve => {
      request = http.request({hostname: '127.0.0.1', port, path: '/hook?agent=cindy', method: 'POST',
        headers: {'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(body), Authorization: 'Bearer ' + token}}, response => {
        const status = response.statusCode;
        response.destroy();
        resolve({ok: status === 201 || status === 200, code: status === 201 ? 'received' : status === 200 ? 'duplicate' : 'refused', status});
      });
      request.on('error', () => resolve({ok: false, code: 'unreachable'}));
      request.end(body);
    });
  })();
  try { return await Promise.race([work, timedOut]); }
  finally { clearTimeout(timer); request?.destroy(); }
}

module.exports = {deliver};
