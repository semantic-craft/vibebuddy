'use strict';
const {test} = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const http = require('node:http');
const vm = require('node:vm');
const {spawnSync} = require('node:child_process');
const {deliver} = require('../plugins/cindy/node/delivery.cjs');
const fixture = require('../Tests/SonoriCoreTests/Fixtures/cindy/completions.json');
const source = fs.readFileSync(path.join(__dirname, '../plugins/cindy/main.js'), 'utf8');

test('Cindy bootstrap requiring the worker serves JSONL without reading a token for invalid input', () => {
  const input = {jsonrpc: '2.0', id: 1, method: 'sonori/report', params: {version: 2}};
  const result = spawnSync(process.execPath, ['-e', 'require(process.argv[1])',
    path.join(__dirname, '../plugins/cindy/node/worker.cjs')],
    {input: JSON.stringify(input) + '\n', encoding: 'utf8', timeout: 2000});
  assert.equal(result.status, 0);
  assert.equal(result.stderr, '');
  assert.equal(result.stdout.trim(), JSON.stringify({jsonrpc: '2.0', id: 1, result: {ok: false, code: 'invalid'}}));
});

async function receiver(t, handle) {
  const root = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'sonori-cindy-test-')));
  const tokenFile = path.join(root, 'token'); fs.writeFileSync(tokenFile, 'fixture-'.repeat(8), {mode: 0o600});
  const server = http.createServer(handle);
  await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
  t.after(async () => { server.closeAllConnections(); await new Promise(resolve => server.close(resolve)); fs.rmSync(root, {recursive: true}); });
  return {tokenFile, port: server.address().port, timeoutMs: 300};
}
function plugin(request, timers = {}) {
  let handler; const verdicts = []; const logs = [];
  vm.runInNewContext(source, {cindy: {onHostMessage: fn => { handler = fn; }, node: {request}, send: msg => { verdicts.push(msg); }},
    TextEncoder, console: {warn: code => logs.push(code)}, setTimeout, clearTimeout, ...timers});
  return {handler, verdicts, logs};
}

test('real plugin and worker send the shared fixture through HTTP and allow', async t => {
  const bodies = [];
  const config = await receiver(t, (req, res) => {
    assert.equal(req.url, '/hook?agent=cindy'); assert.equal(req.method, 'POST');
    assert.equal(req.headers.authorization, 'Bearer ' + 'fixture-'.repeat(8));
    assert.equal(req.headers['transfer-encoding'], undefined);
    let body = ''; req.on('data', chunk => { body += chunk; }); req.on('end', () => {
      assert.equal(+req.headers['content-length'], Buffer.byteLength(body));
      bodies.push(JSON.parse(body)); res.writeHead(201); res.end();
    });
  });
  const app = plugin(async req => ({ok: true, result: await deliver(req.params, config)}));
  await app.handler(fixture.event);
  assert.deepEqual(bodies, [fixture.payload]);
  assert.equal(app.verdicts[0].action, 'allow'); assert.equal(app.verdicts[0].hookId, fixture.event.hookId);
});

test('non-target and invalid events never send; target hooks still allow', async () => {
  let sends = 0; const app = plugin(() => { sends++; });
  await app.handler({...fixture.event, name: 'did-turn-end'});
  assert.equal(app.verdicts.length, 0);
  for (const event of [{...fixture.event, data: {...fixture.event.data, text: ''}},
    {...fixture.event, data: {...fixture.event.data, text: '\\'.repeat(150000)}},
    {...fixture.event, ts: 'bad'}]) await app.handler(event);
  assert.equal(sends, 0); assert.equal(app.verdicts.length, 3);
  assert.ok(app.verdicts.every(v => v.action === 'allow'));
});

test('bounded in-flight calls and a hung host return allow without leaking timers', async () => {
  let requests = 0;
  const app = plugin(() => { requests++; return new Promise(() => {}); },
    {setTimeout: (fn) => setTimeout(fn, 15)});
  await Promise.all(Array.from({length: 5}, () => app.handler(fixture.event)));
  assert.equal(requests, 4); assert.equal(app.verdicts.length, 5);
  assert.ok(app.verdicts.every(v => v.action === 'allow'));
});

test('refusal statuses and transport failures never change the host reply or expose secrets', async t => {
  let status = 401;
  const config = await receiver(t, (_req, res) => { res.writeHead(status, {Location: 'http://127.0.0.1:1/'}); res.end('secret body'); });
  for (status of [200, 201, 302, 401, 403, 413, 500]) {
    const result = await deliver(fixture.payload, config);
    assert.equal(result.status, status); assert.equal(result.ok, status === 200 || status === 201);
    assert.ok(!JSON.stringify(result).includes('secret'));
    const app = plugin(async () => ({ok: true, result})); await app.handler(fixture.event);
    assert.equal(app.verdicts[0].action, 'allow');
  }
  const app = plugin(async () => { throw new Error('private-error'); }); await app.handler(fixture.event);
  assert.equal(app.verdicts[0].action, 'allow'); assert.ok(!JSON.stringify(app.logs).includes('private-error'));
});

test('timeout closes socket; missing, symlink and oversized tokens do not send', async t => {
  let hits = 0;
  const config = await receiver(t, () => { hits++; });
  assert.equal((await deliver(fixture.payload, config)).code, 'timeout');
  const link = config.tokenFile + '-link'; fs.symlinkSync(config.tokenFile, link);
  for (const tokenFile of [link, config.tokenFile + '-missing']) {
    assert.equal((await deliver(fixture.payload, {...config, tokenFile})).code, 'token_unavailable');
  }
  fs.writeFileSync(config.tokenFile, 'x'.repeat(300));
  assert.equal((await deliver(fixture.payload, config)).code, 'token_unavailable');
  assert.equal(hits, 1);
});

test('worker rejects invalid envelopes before reading tokens or sending', async () => {
  for (const [key, value] of [['version', true], ['version', 2], ['session_id', ''], ['delivery_id', 1], ['text', ' '], ['timestamp', 'bad'], ['text', '\\'.repeat(150000)]]) {
    assert.equal((await deliver({...fixture.payload, [key]: value}, {tokenFile: '/missing-fixture'})).code, 'invalid');
  }
});
