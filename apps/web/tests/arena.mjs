// 在真的瀏覽器裡用練兵場與教學：程式對戰要和 CLI 結果相同，壞掉的 bot.wasm 不會卡住網頁，課程過得了關。
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { chromium, devices } from 'playwright';

const page_url = new URL('../dist/standalone.html', import.meta.url).href;
const wasm = (name) => new URL(`../../../bots/_builtin/wasm/${name}.wasm`, import.meta.url);
const shots = process.env.SHOTS;
const browser = await chromium.launch({ channel: process.env.CHANNEL });

/** 手寫的指揮官：`init` 執行 `body`，`turn` 沒有輸出。 */
const bot = (body, imports = []) => {
  const text = (s) => [s.length, ...Buffer.from(s)];
  const section = (id, bytes) => [id, bytes.length, ...bytes];
  const code = (bytes) => [bytes.length + 2, 0, ...bytes, 0x0b];
  const first = imports.length ? 1 : 0;
  return Buffer.from([
    0, 0x61, 0x73, 0x6d, 1, 0, 0, 0,
    ...section(1, [2, 0x60, 1, 0x7f, 1, 0x7f, 0x60, 2, 0x7f, 0x7f, 1, 0x7e]),
    ...(first ? section(2, [1, ...text(imports[0]), ...text(imports[1]), 0, 0]) : []),
    ...section(3, [3, 0, 1, 1]),
    ...section(5, [1, 0, 1]),
    ...section(7, [4, ...text('memory'), 2, 0, ...text('alloc'), 0, first, ...text('init'), 0, first + 1, ...text('turn'), 0, first + 2]),
    ...section(10, [3, ...code([0x41, 0]), ...code(body), ...code([0x42, 0])]),
  ]);
};
const FOREVER = bot([0x03, 0x40, 0x0c, 0, 0x0b, 0x00]);
const CRASH = bot([0x00]);
const HUGE = bot([0x42, 0x7f]);
const IMPORTS = bot([0x42, 0], ['env', 'fetch']);

async function open(name, options) {
  const context = await browser.newContext({ ...options, reducedMotion: 'reduce' });
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && errors.push(m.text()));
  await page.goto(page_url);
  return {
    page,
    button: (label) => page.getByRole('button', { name: label, exact: true }),
    shot: (step) => shots && page.screenshot({ path: `${shots}/${name}-${step}.png` }),
    done: async () => {
      const overflow = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      assert(overflow <= 0, '不能左右捲動');
      assert.deepEqual(errors, []);
      await context.close();
      console.log(`${name} 通過`);
    },
  };
}

const red = (page) => page.getByRole('group', { name: '紅軍：誰來指揮' });
const blue = (page) => page.getByRole('group', { name: '藍軍：你的對手' });
const upload = (side, buffer) =>
  side.locator('input[type=file]').setInputFiles({ name: 'bot.wasm', mimeType: 'application/wasm', buffer });

async function duel(name, options) {
  const { page, button, shot, done } = await open(`${name}-arena`, options);
  // 本機檔案對內建對手：和 CLI 產生的示範重播是同一場。
  await button('交給程式').click();
  await upload(red(page), readFileSync(wasm('turtle')));
  await blue(page).getByRole('button', { name: /^斷糧/ }).click();
  await page.getByText('不會上傳').waitFor();
  await page.getByLabel('種子').scrollIntoViewIfNeeded();
  await shot('setup');
  await button('開始對戰').click();
  await page.getByLabel('回合', { exact: true }).waitFor();
  await shot('replay');
  const last = page.getByLabel('回合', { exact: true });
  await last.fill(await last.getAttribute('max'));
  const hash = await page.locator('.fine').textContent();
  await page.goto(`${page_url}#replay-ac142e9353c3eb3563f4ab11d9ac07f4`);
  await page.getByLabel('回合', { exact: true }).fill(await last.getAttribute('max'));
  assert.equal(await page.locator('.fine').textContent(), hash, '瀏覽器和 CLI 打出同一場');
  await done();
}

/** 壞掉的檔案只會得到說明；每一種都能接著再試。 */
async function broken() {
  const { page, button, done } = await open('broken', { viewport: { width: 1200, height: 800 } });
  await button('交給程式').click();
  const status = page.getByRole('status');
  await upload(red(page), Buffer.from('不是程式'));
  await status.getByText('這不是 WASM 檔案').waitFor();
  await upload(red(page), Buffer.alloc(1024 * 1024 + 1));
  await status.getByText('不能超過 1 MB').waitFor();
  for (const [buffer, expected] of [
    [IMPORTS, '不可匯入任何函式'],
    [CRASH, '紅軍的程式失敗'],
    [HUGE, '輸出超過 16 KB'],
    [FOREVER, '超過 5 秒沒有回應'],
  ]) {
    await upload(red(page), buffer);
    await button('開始對戰').click();
    await status.getByText(expected).waitFor();
    await button('開始對戰').waitFor();
  }
  // 打到一半可以取消。
  await upload(red(page), FOREVER);
  await button('開始對戰').click();
  await button('取消').click();
  await status.getByText('已取消').waitFor();
  // 真人也能和自己的程式對戰。
  await button('我自己下令').click();
  await upload(blue(page), readFileSync(wasm('charge')));
  await button('開始對戰').click();
  await button('結束回合').click();
  await page.getByText('第 2 / 120 回合').waitFor();
  await done();
}

async function lessons(name, options) {
  const { page, button, shot, done } = await open(`${name}-learn`, options);
  await button('教學').click();
  await page.getByRole('heading', { name: '寫成程式' }).waitFor();
  await shot('menu');
  await page.getByRole('button', { name: /移動與占城/ }).click();
  await button('結束回合').waitFor();
  await shot('one');

  /** 點教學地圖上的一格；一開始會顯示整張地圖。 */
  const click = async ([c, r], width, height) => {
    const box = await page.locator('canvas').boundingBox();
    const [w, h] = [Math.sqrt(3) * (width + 0.5), 1.5 * height + 0.5];
    const scale = Math.min(box.width / (w + 0.6), box.height / (h + 0.6));
    const x = (box.width - w * scale) / 2 + Math.sqrt(3) * (c + (r & 1) / 2 + 0.5) * scale;
    const y = (box.height - h * scale) / 2 + (1.5 * r + 1) * scale;
    await page.mouse.click(box.x + x, box.y + y);
  };
  const end = async (next) => {
    await button('結束回合').click();
    if (next) await page.getByText(`第 ${next} /`).waitFor();
  };
  const go = async (moves, next) => {
    for (const [from, to] of moves) {
      await click(from, 10, 6);
      await click(to, 10, 6);
    }
    await end(next);
  };
  await go([[[0, 1], [3, 1]], [[0, 3], [3, 4]]], 2);
  await go([[[3, 1], [6, 1]], [[3, 4], [7, 4]]]);
  await page.getByRole('heading', { name: '過關了' }).waitFor();
  await page.getByText('fn take_nearest_city').waitFor();
  await shot('passed');
  await button('下一課').click();
  await page.getByText('殲滅森林裡的藍軍步兵').waitFor();
  await shot('two');

  // 第 3 課：什麼都不做會失敗，再試一次時預先打砲兵會走到的格子。
  await button('所有課程').click();
  await page.getByRole('button', { name: /移動與占城 已過關/ }).waitFor();
  await page.getByRole('button', { name: /猜對手的下一步/ }).click();
  for (let turn = 1; turn <= 5; turn++) await end(turn < 5 && turn + 1);
  await page.getByRole('heading', { name: '差一點' }).waitFor();
  await button('再試一次').click();
  await end(2);
  await end(3);
  for (const from of [[4, 1], [4, 3]]) {
    await click(from, 12, 6);
    await button('攻擊格子').click();
    await click([4, 2], 12, 6);
  }
  await shot('three');
  await end();
  await page.getByRole('heading', { name: '過關了' }).waitFor();
  for (const n of [4, 5]) {
    await page.goto(`${page_url}#learn-${n}`);
    await page.getByRole('heading', { name: `第 ${n} 課` }).waitFor();
    await shot(`lesson${n}`);
  }
  await done();
}

try {
  const desktop = { viewport: { width: 1200, height: 800 } };
  const phone = devices['iPhone 13'];
  await Promise.all([
    duel('desktop', desktop),
    duel('phone', phone),
    broken(),
    lessons('desktop', desktop),
    lessons('phone', phone),
  ]);
} finally {
  await browser.close();
}
