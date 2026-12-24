// 在獨立的 Worker 裡執行一支指揮官。它不能匯入任何函式，所以碰不到網頁、網路與檔案。
// 介面見 docs/ABI.md。超過時間由外面直接終止整個 Worker。
const MAX_OUTPUT = 16 * 1024;
const MAX_MEMORY = 32 * 1024 * 1024;
let bot;

async function load(wasm) {
  const module = await WebAssembly.compile(wasm);
  if (WebAssembly.Module.imports(module).length) throw new Error('不可匯入任何函式');
  const { exports } = await WebAssembly.instantiate(module);
  for (const name of ['alloc', 'init', 'turn']) {
    if (typeof exports[name] !== 'function') throw new Error(`缺少匯出 ${name}`);
  }
  if (!(exports.memory instanceof WebAssembly.Memory)) throw new Error('缺少匯出 memory');
  bot = exports;
}

function run(name, input) {
  const at = bot.alloc(input.length) >>> 0;
  if (at + input.length > bot.memory.buffer.byteLength) throw new Error('alloc 回傳的位址超出記憶體');
  new Uint8Array(bot.memory.buffer).set(input, at);
  const packed = BigInt.asUintN(64, bot[name](at, input.length));
  const [start, length] = [Number(packed >> 32n), Number(packed & 0xffffffffn)];
  if (length > MAX_OUTPUT) throw new Error('輸出超過 16 KB');
  if (start + length > bot.memory.buffer.byteLength) throw new Error('輸出超出記憶體');
  if (bot.memory.buffer.byteLength > MAX_MEMORY) throw new Error('使用超過 32 MB 記憶體');
  return new Uint8Array(bot.memory.buffer).slice(start, start + length);
}

onmessage = async ({ data }) => {
  try {
    postMessage({ output: data.wasm ? await load(data.wasm) : run(data.name, data.input) });
  } catch (e) {
    postMessage({ error: String((e && e.message) || e) });
  }
};
