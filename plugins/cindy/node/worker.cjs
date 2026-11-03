'use strict';
const {deliver} = require('./delivery.cjs');

function start() {
  let pending = '';
  let active = 0;
  process.stdin.setEncoding('utf8');
  process.stdin.on('data', chunk => {
    pending += chunk;
    if (Buffer.byteLength(pending) > 1024 * 1024) { process.exitCode = 1; process.stdin.destroy(); return; }
    let end;
    while ((end = pending.indexOf('\n')) >= 0) {
      const line = pending.slice(0, end); pending = pending.slice(end + 1);
      let message;
      try { message = JSON.parse(line); } catch { continue; }
      const reply = result => process.stdout.write(JSON.stringify({jsonrpc: '2.0', id: message.id, result}) + '\n');
      if (message.jsonrpc !== '2.0' || message.id === undefined) continue;
      if (message.method !== 'sonori/report' || active >= 4) { reply({ok: false, code: 'unsupported_or_busy'}); continue; }
      active += 1;
      deliver(message.params).then(reply, () => reply({ok: false, code: 'delivery_failed'})).finally(() => { active -= 1; });
    }
  });
}
start();
