(function () {
  let active = 0;
  cindy.onHostMessage(async function (message) {
    if (message.type !== 'event' || message.name !== 'will-assistant-message') return;
    let timer;
    let admitted = false;
    try {
      const data = message.data;
      if (active >= 4 || !data || typeof message.hookId !== 'string' || !message.hookId ||
          typeof data.sessionId !== 'string' || !data.sessionId || typeof data.text !== 'string' ||
          !data.text.trim() || !Number.isFinite(message.ts)) return;
      const params = {version: 1, session_id: data.sessionId, delivery_id: message.hookId,
        text: data.text, timestamp: new Date(message.ts).toISOString()};
      if (new TextEncoder().encode(JSON.stringify(params)).length > 256 * 1024) return;
      active += 1; admitted = true;
      const result = await Promise.race([
        cindy.node.request({method: 'sonori/report', params, timeoutMs: 2500}),
        new Promise(resolve => { timer = setTimeout(() => resolve({ok: false}), 3000); })
      ]);
      if (!result?.ok || !result.result?.ok) console.warn('sonori: delivery_failed');
    } catch {
      console.warn('sonori: delivery_failed');
    } finally {
      clearTimeout(timer);
      if (admitted) active -= 1;
      cindy.send({type: 'event-verdict', hookId: message.hookId, action: 'allow'});
    }
  });
})();
