// 把建置結果合併成一個 HTML（引擎與內建對手以 base64 內嵌），可以離線開啟或直接傳給朋友。
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';

const dist = new URL('../dist/', import.meta.url);
const assets = readdirSync(new URL('assets/', dist));
const read = (pattern) => {
  const name = assets.find((f) => pattern.test(f));
  if (!name) throw new Error(`dist/assets 找不到 ${pattern}`);
  return readFileSync(new URL(`assets/${name}`, dist));
};
// `</script` 會提早結束標籤；JavaScript 字串裡的 `<\/` 等於 `</`。
const js = read(/\.js$/).toString().replaceAll('</script', '<\\/script');
const base64 = (name) => read(new RegExp(`^${name}-.*\\.wasm$`)).toString('base64');
const bots = ['recruit', 'charge', 'raider', 'turtle', 'staff'].map((b) => [b, base64(b)]);
const wasm = `globalThis.__ENGINE__="${base64('game_wasm')}";globalThis.__BOTS__=${JSON.stringify(Object.fromEntries(bots))};`;
const html = readFileSync(new URL('index.html', dist), 'utf8')
  .replace(/<script type="module"[^>]*><\/script>/, '')
  .replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${read(/\.css$/)}</style>`)
  .replace('</body>', () => `<script>${wasm}</script><script type="module">${js}</script></body>`);
writeFileSync(new URL('standalone.html', dist), html);
console.log(`dist/standalone.html ${(html.length / 1024).toFixed(0)} KB`);
