// The bridge of WhatsApp, with a false WhatsApp behind it. It proves its key as the real bridge of Hermes does. All that
// the gateway asks goes to the server of the case, whose address is in the file `whatsapp`.
import { readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { bridgeAuthProof } from './bridge_auth.js';

const token = process.env.HERMES_WHATSAPP_BRIDGE_TOKEN;
const whatsapp = readFileSync(new URL('whatsapp', import.meta.url), 'utf8');
const words = process.argv.slice(2);
const word = name => words[words.indexOf(name) + 1];
const session = word('--session');

async function pass(method, path, body) {
  const answer = await fetch(whatsapp + path, { method, body, headers: { 'content-type': 'application/json' } });
  return [answer.status, await answer.text()];
}

async function answer(request) {
  if (request.url === '/auth-proof') {
    return [200, JSON.stringify({ authProof: bridgeAuthProof(token, request.headers['x-hermes-bridge-challenge']) })];
  }
  if (request.headers.authorization !== `Bearer ${token}`) {
    return [401, '{"error": "Unauthorized"}'];
  }
  if (request.url === '/health') {
    return [200, JSON.stringify({ status: 'connected', healthy: true, uptime: 1, scriptHash: '', sendReadReceipts: false, session })];
  }
  const body = await request.toArray();
  return pass(request.method, request.url, body.length ? Buffer.concat(body) : undefined);
}

const settings = Object.entries(process.env).filter(([name]) => /^WHATSAPP_|^HERMES_\w+_CACHE_DIR$/.test(name));
await pass('POST', '/started', JSON.stringify({ words, settings: Object.fromEntries(settings.sort()) }));
createServer(async (request, response) => {
  const [status, body] = await answer(request).catch(error => [500, JSON.stringify({ error: String(error) })]);
  response.writeHead(status, { 'content-type': 'application/json' }).end(body);
}).listen(Number(word('--port')), '127.0.0.1');
