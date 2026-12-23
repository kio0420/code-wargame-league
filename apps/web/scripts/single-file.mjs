// 把建置結果合併成一個 HTML（引擎以 base64 內嵌），可以離線開啟或直接傳給朋友。
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';

const dist = new URL('../dist/', import.meta.url);
const assets = readdirSync(new URL('assets/', dist));
const read = (ext) => {
  const name = assets.find((f) => f.endsWith(ext));
  if (!name) throw new Error(`dist/assets 找不到 ${ext}`);
  return readFileSync(new URL(`assets/${name}`, dist));
};
// `</script` 會提早結束標籤；JavaScript 字串裡的 `<\/` 等於 `</`。
const js = read('.js').toString().replaceAll('</script', '<\\/script');
const wasm = `globalThis.__ENGINE__="${read('.wasm').toString('base64')}";`;
const html = readFileSync(new URL('index.html', dist), 'utf8')
  .replace(/<script type="module"[^>]*><\/script>/, '')
  .replace(/<link rel="stylesheet"[^>]*>/, () => `<style>${read('.css')}</style>`)
  .replace('</body>', () => `<script>${wasm}</script><script type="module">${js}</script></body>`);
writeFileSync(new URL('standalone.html', dist), html);
console.log(`dist/standalone.html ${(html.length / 1024).toFixed(0)} KB`);
