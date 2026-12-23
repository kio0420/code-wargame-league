// 用 WASM 引擎重跑 crates/game-wasm/tests/autoplay.json 的對戰，
// 每回合的狀態雜湊都必須和原生版相同。
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const root = new URL('../../../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root));

test('WASM 與原生引擎的每回合雜湊相同', async () => {
  const bytes = read('target/wasm32-unknown-unknown/release/game_wasm.wasm');
  const { instance, module } = await WebAssembly.instantiate(bytes);
  assert.deepEqual(WebAssembly.Module.imports(module), [], '引擎不該需要任何主機函式');
  const { memory, alloc, dealloc, call } = instance.exports;
  const ask = (request) => {
    const input = new TextEncoder().encode(JSON.stringify(request));
    const ptr = alloc(input.length);
    new Uint8Array(memory.buffer, ptr, input.length).set(input);
    const packed = BigInt.asUintN(64, call(ptr, input.length));
    const [at, length] = [Number(packed >> 32n), Number(packed & 0xffffffffn)];
    const reply = JSON.parse(new TextDecoder().decode(new Uint8Array(memory.buffer, at, length)));
    dealloc(at, length);
    return reply.ok;
  };
  for (const run of JSON.parse(read('crates/game-wasm/tests/autoplay.json'))) {
    const map = read(`maps/${run.map}.txt`).toString();
    const { hashes, outcome } = ask({ op: 'autoplay', map, seed: run.seed });
    assert.deepEqual({ hashes, outcome }, { hashes: run.hashes, outcome: run.outcome }, `${run.map} ${run.seed}`);
  }
});
