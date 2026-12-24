// 用真的每日流程產生一天的結果，再從網站檢查首頁、排行榜、指揮官頁與重播。
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium, devices } from 'playwright';

const shots = process.env.SHOTS;
const root = fileURLToPath(new URL('../../../', import.meta.url));
const work = mkdtempSync(join(tmpdir(), 'league-'));
const site = join(work, 'site');
const DATE = '2027-01-31';
const EVIL = '<img src=x onerror=alert(1)>';

const wargame = (...args) =>
  execFileSync('cargo', ['run', '-q', '--release', '--locked', '-p', 'league-cli', '--', ...args], { cwd: root, stdio: ['ignore', 'pipe', 'inherit'] });
cpSync(new URL('../dist/', import.meta.url), site, { recursive: true });
wargame('league', 'play', '--date', DATE, '--out', join(work, 'raw'));
wargame('league', 'verify', '--date', DATE, '--input', join(work, 'raw'), '--site', site);
// 就算名稱檢查失效，網站也不可以把名稱當成 HTML。
const file = join(site, `league/${DATE}.json`);
const day = JSON.parse(readFileSync(file, 'utf8'));
Object.assign(day.players[0], { id: 'some-player', name: EVIL, builtin: false });
writeFileSync(file, JSON.stringify(day));

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm' };
const server = createServer((request, reply) => {
  const path = normalize(new URL(request.url, 'http://x').pathname);
  // 和 GitHub Pages 一樣放在子路徑。
  const name = path.replace(/^[/\\]league[/\\]/, '') || 'index.html';
  try {
    const body = readFileSync(join(site, name));
    reply.writeHead(200, { 'content-type': types[extname(name)] ?? 'application/octet-stream' }).end(body);
  } catch {
    reply.writeHead(404).end();
  }
});
await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
const url = `http://127.0.0.1:${server.address().port}/league/`;
const browser = await chromium.launch({ channel: process.env.CHANNEL });

async function visit(name, options) {
  const context = await browser.newContext(options);
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  page.on('response', (r) => r.ok() || errors.push(`${r.status()} ${r.url()}`));
  page.on('dialog', () => errors.push('玩家的名稱被當成程式執行'));
  const shot = (step) => shots && page.screenshot({ path: `${shots}/${name}-league-${step}.png` });
  const button = (label) => page.getByRole('button', { name: label, exact: true });
  const narrow = async () => {
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    assert(overflow <= 0, '不能左右捲動');
  };

  await page.goto(url);
  await page.getByRole('heading', { name: '今日最佳戰役' }).waitFor();
  // 最佳戰役會自動播放。
  await page.locator('.showcase').getByText('第 2 回合').waitFor();
  assert.equal(await page.locator('.ranking tbody tr').count(), 5);
  assert.equal(await page.locator('.ranking tbody tr').first().locator('td').nth(1).textContent(), '參謀（內建）');
  await shot('home');
  await narrow();

  await button('完整排行榜').click();
  await page.getByRole('heading', { name: '對戰矩陣' }).waitFor();
  const all = await page.locator('.ranking').textContent();
  await button('渡口').click();
  assert.notEqual(await page.locator('.ranking').textContent(), all, '地圖篩選會改變成績');
  await shot('rank');
  await narrow();

  await page.locator('.ranking').getByRole('button', { name: EVIL }).click();
  await page.getByRole('heading', { name: EVIL }).waitFor();
  assert.equal(new URL(page.url()).hash, '#bot-some-player');
  assert.equal(await page.locator('img').count(), 0);
  await page.getByText('原始碼未驗證').waitFor();
  await shot('bot');
  await narrow();
  await page.getByText('對參謀').click();
  await page.getByRole('button', { name: /^落敗/ }).first().click();
  await page.getByRole('heading', { name: / 對 / }).waitFor();
  await page.getByText('瀏覽器已經用同一套規則重算整場').waitFor();
  await narrow();

  await page.goto(`${url}#arena`);
  await button('聯賽').click();
  await page.getByRole('heading', { name: '排名前五' }).waitFor();
  assert.deepEqual(errors, []);
  await context.close();
  console.log(`${name} 聯賽通過`);
}

try {
  await Promise.all([visit('desktop', { viewport: { width: 1200, height: 800 } }), visit('phone', devices['iPhone 13'])]);
} finally {
  await browser.close();
  server.close();
  rmSync(work, { recursive: true, force: true });
}
