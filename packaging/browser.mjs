// Takes pictures of HTML with the Edge or Chrome that is installed, unseen.
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

/** Calls `use` with a function that turns (html, width, height) into a PNG. */
export async function withBrowser(use) {
  const path = [
    process.env.BROWSER,
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
  ].find(path => path && existsSync(path));
  if (!path) throw new Error('Set BROWSER to the path of Edge or Chrome');
  const profile = mkdtempSync(join(tmpdir(), 'bangla-pictures-'));
  const browser = spawn(path, [
    // A picture takes a second instead of 30 ms with the GPU of a remote desktop.
    '--headless=new', '--disable-gpu', '--no-first-run', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank',
  ], { stdio: 'ignore' });
  let socket;
  try {
    const port = await until(() => readFileSync(join(profile, 'DevToolsActivePort'), 'utf8').split('\n')[0]);
    const pages = await until(async () => (await (await fetch(`http://127.0.0.1:${port}/json`)).json()).filter(p => p.type === 'page'));
    socket = new WebSocket(pages[0].webSocketDebuggerUrl);
    await new Promise((done, failed) => Object.assign(socket, { onopen: done, onerror: failed }));
    const waiting = new Map();
    socket.onmessage = ({ data }) => {
      const { id, result, error } = JSON.parse(data);
      const [done, failed] = waiting.get(id) ?? [];
      if (error) failed?.(new Error(error.message)); else done?.(result);
    };
    let last = 0;
    const send = (method, params = {}) => new Promise((done, failed) => {
      waiting.set(++last, [done, failed]);
      socket.send(JSON.stringify({ id: last, method, params }));
    });
    await send('Emulation.setDefaultBackgroundColorOverride', { color: { r: 0, g: 0, b: 0, a: 0 } });
    const { frameTree } = await send('Page.getFrameTree');
    await use(async (html, width, height) => {
      await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
      await send('Page.setDocumentContent', { frameId: frameTree.frame.id, html });
      await send('Runtime.evaluate', {
        awaitPromise: true,
        expression: 'Promise.all([document.fonts.ready, ...[...document.images].map(i => i.decode())]).then(() => 0)',
      });
      const { data } = await send('Page.captureScreenshot', { format: 'png' });
      const png = Buffer.from(data, 'base64');
      if (png.readUInt32BE(16) !== width || png.readUInt32BE(20) !== height) throw new Error('The picture has the wrong size');
      return png;
    });
    await Promise.race([send('Browser.close').catch(() => {}), new Promise(done => setTimeout(done, 1000))]);
  } finally {
    socket?.close();
    browser.kill();
    rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
  }
}

async function until(get) {
  for (let left = 100; ; left--) {
    try {
      const got = await get();
      if (got?.length) return got;
    } catch (error) {
      if (!left) throw error;
    }
    if (!left) throw new Error('The browser did not start');
    await new Promise(done => setTimeout(done, 100));
  }
}
