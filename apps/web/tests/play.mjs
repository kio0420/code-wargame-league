// 在真的瀏覽器裡玩完一場：部署、用地圖下令、結束回合、看到結果、重新整理後接續。
import assert from 'node:assert/strict';
import { chromium, devices } from 'playwright';

const page_url = new URL('../dist/standalone.html', import.meta.url).href;
const shots = process.env.SHOTS;
// CI 用執行環境內建的 Chrome：CHANNEL=chrome
const browser = await chromium.launch({ channel: process.env.CHANNEL });

async function play(name, options) {
  const context = await browser.newContext({ ...options, reducedMotion: 'reduce' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  const shot = (step) => shots && page.screenshot({ path: `${shots}/${name}-${step}.png` });
  const button = (label) => page.getByRole('button', { name: label, exact: true });

  await page.goto(page_url);
  await button('開始對戰').waitFor();
  await shot('setup');
  await button('開始對戰').click();
  await button('結束回合').waitFor();

  // 選第二個單位，在棋子附近點到可以移動的格子為止。
  await page.locator('.roster button').nth(1).click();
  await shot('selected');
  const box = await page.locator('canvas').boundingBox();
  let moved = false;
  for (let i = 0; i < 80 && !moved; i++) {
    const [r, a] = [20 + i * 2.2, i * 2.4];
    const [x, y] = [box.width / 2 + Math.cos(a) * r, box.height / 2 + Math.sin(a) * r];
    if (x < 5 || y < 5 || x > box.width - 60 || y > box.height - 110) continue;
    await page.mouse.click(box.x + x, box.y + y);
    const selected = page.locator('.roster button').nth(1);
    if ((await selected.getAttribute('aria-pressed')) !== 'true') await selected.click();
    moved = (await page.locator('.order').textContent()).startsWith('移動到');
  }
  assert(moved, '點地圖可以下移動命令');
  await shot('ordered');

  for (let turn = 1; turn <= 12; turn++) await button('結束回合').click();
  await page.getByText('第 13 / 120 回合').waitFor();
  await shot('turn12');
  const score = await page.locator('.score').textContent();
  await page.reload();
  await page.getByText('第 13 / 120 回合').waitFor();
  assert.equal(await page.locator('.score').textContent(), score, '重新整理後接續同一場');

  await button('規則').click();
  await page.getByRole('heading', { name: '怎麼贏' }).waitFor();
  await shot('help');
  await button('關閉').click();

  // 對戰隨時可能結束，所以在頁面裡判斷按鈕還在才按。
  await page.waitForFunction(() => {
    const find = (label) => [...document.querySelectorAll('footer button')].find((b) => b.textContent === label);
    find('結束回合')?.click();
    return Boolean(find('再玩一場'));
  });
  await button('再玩一場').waitFor();
  await shot('result');
  await button('再玩一場').click();
  await button('開始對戰').waitFor();

  const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  assert(overflow <= 0, '不能左右捲動');
  assert.deepEqual(errors, []);
  await context.close();
  console.log(`${name} 通過`);
}

try {
  await Promise.all([
    play('desktop', { viewport: { width: 1200, height: 800 } }),
    play('phone', devices['iPhone 13']),
  ]);
} finally {
  await browser.close();
}
