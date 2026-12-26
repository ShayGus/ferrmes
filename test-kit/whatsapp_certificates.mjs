// Run only in a disposable copy of the pinned bridge. The single allowed
// endpoint rejects TLS before any pairing or media exchange can take place.
import { writeFileSync } from 'node:fs';
import net from 'node:net';
import { syncBuiltinESMExports } from 'node:module';
import { Boom } from '@hapi/boom';
import pino from 'pino';
import { createCloseBackoff, createVersionSelector, pairCloseFailure } from './bridge_helpers.js';

const port = Number(process.argv[2]);
const host = '127.0.0.1';
const address = host + ':' + port;
const connect = net.Socket.prototype.connect;
net.Socket.prototype.connect = function (...args) {
  const target = Array.isArray(args[0]) ? args[0][0] : args[0];
  if (target?.host !== host || Number(target?.port) !== port) {
    throw new Error('Unexpected connection during WhatsApp certificate recording');
  }
  return connect.apply(this, args);
};
syncBuiltinESMExports();
const send = globalThis.fetch;
globalThis.fetch = (_, options) => send('https://' + address, { ...options, redirect: 'error' });

const {
  DEFAULT_CONNECTION_CONFIG, fetchLatestBaileysVersion, fetchLatestWaWebVersion,
  getWAUploadToServer, makeWASocket,
} = await import('@whiskeysockets/baileys');
const logger = pino({ level: 'silent' });
const output = { log: [] };
const select = createVersionSelector({
  fetchers: [fetchLatestBaileysVersion, fetchLatestWaWebVersion],
  fallback: DEFAULT_CONNECTION_CONFIG.version,
  log: line => output.log.push(line),
});
await select();

const socket = makeWASocket({
  waWebSocketUrl: 'wss://' + address,
  auth: { creds: {}, keys: { async get() { return {}; }, async set() {} } },
  connectTimeoutMs: 5000,
  logger,
});
const failure = await new Promise((resolve, reject) => {
  socket.ev.on('connection.update', update => {
    if (update.connection === 'open') reject(new Error('unexpected successful connection'));
    if (update.connection === 'close') resolve(update.lastDisconnect.error);
  });
});
output.reason = new Boom(failure).output.statusCode;
output.pair = pairCloseFailure(output.reason, failure.message);
output.close = createCloseBackoff().onClose(output.reason);

const upload = getWAUploadToServer({ customUploadHosts: [], logger }, async () => ({
  auth: 'test-only', hosts: [{ hostname: address }],
}));
writeFileSync('attachment.txt', 'fixture');
try {
  await upload('attachment.txt', {
    mediaType: 'document', fileEncSha256B64: 'Zml4dHVyZQ==', timeoutMs: 5000,
  });
} catch (error) {
  output.upload = { status: error.output.statusCode, error: error.message };
}
console.log(JSON.stringify(output));
