// 在真的瀏覽器裡看重播：開啟示範戰役、播放、倒帶、切換視角、固定網址、開啟檔案與拒絕被更動的檔案。
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { chromium, devices } from 'playwright';

const page_url = new URL('../dist/standalone.html', import.meta.url).href;
const samples = new URL('../samples/', import.meta.url);
const shots = process.env.SHOTS;
const browser = await chromium.launch({ channel: process.env.CHANNEL });

async function watch(name, options) {
  const context = await browser.newContext({ ...options, reducedMotion: 'reduce' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  const shot = (step) => shots && page.screenshot({ path: `${shots}/${name}-replay-${step}.png` });
  const button = (label) => page.getByRole('button', { name: label, exact: true });
  const turn = (n) => page.locator('.score').getByText(`第 ${n} /`).waitFor();

  await page.goto(page_url);
  await button('看重播').click();
  await page.getByRole('heading', { name: '示範戰役' }).waitFor();
  await shot('menu');
  await page.getByRole('button', { name: /斷糧對參謀/ }).click();
  await turn(0);
  await shot('start');

  // 播放幾回合再暫停。
  await button('播放').click();
  await turn(3);
  await button('暫停').click();
  // 倒帶與快轉都要回到完全相同的局面。
  await page.getByLabel('回合', { exact: true }).fill('12');
  await turn(12);
  const hash = () => page.locator('.fine').textContent();
  const twelve = await hash();
  await button('下一回合').click();
  await turn(13);
  assert.notEqual(await hash(), twelve);
  await button('上一回合').click();
  await turn(12);
  assert.equal(await hash(), twelve);
  assert.match(page.url(), /#replay-[0-9a-f]{32}-12$/);
  for (const overlay of ['補給', '視野', '威脅', '控制區']) {
    await button(overlay).click();
    await shot(overlay);
  }
  await button('紅軍').click();
  await shot('red');
  await button('藍軍').click();
  assert.equal(await hash(), twelve, '切換視角不影響局面');
  
  // 戰報在看完之前收起來；跳到關鍵時刻會停在開始之前，下一回合就顯示說明。
  assert.equal(await page.getByRole('list', { name: '關鍵時刻' }).isVisible(), false);
  await page.getByLabel('回合', { exact: true }).fill('0');
  await button('後一時刻').click();
  await turn(1);
  await button('下一回合').click();
  await page.getByRole('heading', { name: '關鍵時刻' }).waitFor();
  await shot('moment');
  await page.getByLabel('回合', { exact: true }).fill('12');
  await turn(12);

  // 固定網址直接打開同一回合。
  const other = await context.newPage();
  await other.goto(page.url().replace(/-\d+$/, '-12'));
  await other.locator('.score').getByText('第 12 /').waitFor();
  assert.equal(await other.locator('.fine').textContent(), twelve);
  await other.close();

  // 播到最後會自動停止，並顯示結果。
  await page.getByLabel('回合', { exact: true }).fill('15');
  await button('播放').click();
  await page.getByRole('heading', { name: '藍軍獲勝' }).waitFor();
  await button('播放').waitFor();
  await page.getByText('提前獲勝').waitFor();
  await shot('end');
  await page.getByText('給作者的診斷').click();
  await page.getByText('敗給：').first().waitFor();
  await page.getByRole('list', { name: '關鍵時刻' }).getByRole('button').last().click();
  await turn(15);
  await shot('report');

  // 從電腦開啟檔案；內容被更動時要拒絕。
  await button('其他重播').click();
  const [file] = readdirSync(samples);
  const good = readFileSync(new URL(file, samples));
  const choose = (buffer) =>
    page.getByLabel('選擇重播檔').setInputFiles({ name: 'x.cwr', mimeType: 'application/octet-stream', buffer });
  await choose(Buffer.from('<script>alert(1)</script>'));
  await page.getByText('這不是重播檔。').waitFor();
  const changed = Buffer.from(good);
  changed[changed.length - 1] ^= 1;
  await choose(changed);
  await page.getByText('雜湊不符').waitFor();
  await choose(good);
  await turn(0);

  await page.goto(`${page_url}#replay-${'0'.repeat(32)}`);
  await page.getByText('找不到這場重播').waitFor();

  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  assert(overflow <= 0, '不能左右捲動');
  // 最後一步故意開啟不存在的重播，瀏覽器會記錄下載失敗。
  assert.deepEqual(errors.filter((e) => !/Failed to load|Fetch API|fetch/i.test(e)), []);
  await context.close();
  console.log(`${name} 重播通過`);
}

try {
  await Promise.all([
    watch('desktop', { viewport: { width: 1200, height: 800 } }),
    watch('phone', devices['iPhone 13']),
  ]);
} finally {
  await browser.close();
}
