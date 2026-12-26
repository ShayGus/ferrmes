// Preload into a disposable copy of Hermes v1.0.8's bridge. Its application,
// routing, policy and message conversion stay unchanged. Replace Baileys'
// network socket, record calls, and forbid outgoing connections in this process.
import { registerHooks, syncBuiltinESMExports } from 'node:module';
import { EventEmitter } from 'node:events';
import { appendFileSync } from 'node:fs';
import net from 'node:net';
import dns from 'node:dns';
import { createInterface } from 'node:readline';
import { pathToFileURL } from 'node:url';

const refuse = () => { throw new Error('outgoing connection during WhatsApp recording'); };
net.Socket.prototype.connect = globalThis.fetch = dns.promises.lookup = refuse;
const lookup = dns.lookup;
dns.lookup = (host, ...args) => host === '127.0.0.1' ? lookup(host, ...args) : refuse();
syncBuiltinESMExports();

const bridge = pathToFileURL(process.argv[1]).href;
const real = import.meta.resolve('@whiskeysockets/baileys');
registerHooks({
  resolve(specifier, context, next) {
    if (specifier === '@whiskeysockets/baileys' && context.parentURL === bridge) {
      return { url: 'data:text/javascript,' + encodeURIComponent(
        `export * from '${real}'; export { useMultiFileAuthState, makeWASocket, downloadMediaMessage } from '${import.meta.url}';`
      ), shortCircuit: true };
    }
    return next(specifier, context);
  },
});

const user = { id: '15550000001:3@s.whatsapp.net', lid: '90001:3@lid', name: 'Fixture' };
export async function useMultiFileAuthState() {
  return { state: { creds: { me: user } }, saveCreds() {} };
}

export async function downloadMediaMessage(msg) {
  if (!msg.fixtureBytes) throw new Error('synthetic file unavailable');
  return Buffer.from(msg.fixtureBytes, 'utf8');
}

function record(entry) {
  appendFileSync('operations.jsonl', JSON.stringify(entry) + '\n');
}

export function makeWASocket({ auth }) {
  const ev = new EventEmitter();
  let sequence = 0;
  setImmediate(() => {
    ev.emit('connection.update', { connection: 'open' });
    createInterface({ input: process.stdin }).on('line', async line => {
      const { event, payload } = JSON.parse(line);
      for (const handler of ev.listeners(event)) await handler(payload);
      process.stdout.write('RECORDED\n');
    });
    process.stdout.write('READY\n');
  });
  return {
    ev, ws: new EventEmitter(), authState: auth, user,
    async sendMessage(chat, payload, options) {
      const id = 'OUT' + (++sequence);
      const quoted = options?.quoted?.key?.id;
      if (payload.poll) {
        if (payload.poll.messageSecret.length !== 32) throw new Error('bad length');
        delete payload.poll.messageSecret;
      }
      record({ chat, payload, quoted });
      if (chat === 'refuse@g.us') throw new Error('synthetic refusal');
      return { key: { remoteJid: chat, fromMe: true, id }, message: { conversation: payload.text } };
    },
    async sendPresenceUpdate(action, chat) { record({ chat, action }); },
    async readMessages(keys) { record({ read: keys }); },
    async groupMetadata(chat) {
      if (chat === 'unknown@g.us') throw new Error('unknown');
      return { subject: 'Group', participants: [{ id: '15550000002@s.whatsapp.net' }] };
    },
  };
}

// Run the pinned health tracker directly. Its public clock hook makes the
// snapshots repeatable without changing the behavior of the bridge tests.
export async function health(steps) {
  const { createDecryptHealth } = await import('./session_health.js');
  const { proto } = await import('@whiskeysockets/baileys');
  let now = 1764700000000;
  const tracker = createDecryptHealth({ now: () => now });
  const socket = tracker.wrapRepository({ async decryptMessage() {} });
  const snapshots = [];
  for (const step of steps) {
    if (step === null) await socket.decryptMessage({});
    else {
      const [remoteJid, id, reason] = step;
      tracker.observe({
        key: { remoteJid, id }, messageStubType: proto.WebMessageInfo.StubType.CIPHERTEXT,
        messageStubParameters: [reason],
      });
    }
    snapshots.push(tracker.snapshot());
    ++now;
  }
  return snapshots;
}

// The only fetch implementation in this probe returns synthetic source text.
export async function versions(data) {
  const { createVersionSelector, createCloseBackoff } = await import('./bridge_helpers.js');
  const { DEFAULT_CONNECTION_CONFIG, fetchLatestBaileysVersion, fetchLatestWaWebVersion }
    = await import('@whiskeysockets/baileys');
  const result = { fallback: DEFAULT_CONNECTION_CONFIG.version, steps: [], sources: [], closes: [] };
  for (const test of data.sources) {
    globalThis.fetch = async () => new Response(test.text);
    const response = await (test.site === 'repo' ? fetchLatestBaileysVersion : fetchLatestWaWebVersion)();
    result.sources.push(response.isLatest ? response.version : null);
  }
  globalThis.fetch = refuse;
  for (const scenario of data.steps) {
    let current;
    const log = [];
    const versions = [];
    const select = createVersionSelector({
      override: scenario.pin,
      fallback: DEFAULT_CONNECTION_CONFIG.version,
      fetchers: [0,1].map(i => async () => current[i] ? {version: current[i]} : {isLatest: false}),
      log: entry => log.push(entry),
    });
    for (const answers of scenario.answers) {
      current = answers;
      versions.push(await select());
    }
    result.steps.push({ versions, log });
  }
  const policy = createCloseBackoff();
  for (const reason of data.closes) {
    if (reason === null) policy.onOpen();
    else result.closes.push(policy.onClose(reason));
  }
  return result;
}
