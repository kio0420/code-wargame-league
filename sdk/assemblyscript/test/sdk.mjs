// 兩種語言的 SDK 必須算出完全相同的結果，範本也必須照文件做就能用。
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, before, test } from "node:test";

const root = resolve(import.meta.dirname, "../../..");
const temp = mkdtempSync(join(tmpdir(), "wargame-sdk-"));
const run = (file, args) =>
  execFileSync(file, args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28 });
const wargame = (...args) =>
  run(join(root, "target/debug", process.platform === "win32" ? "wargame.exe" : "wargame"), args);

before(() => {
  run("cargo", ["build", "-q", "--locked", "-p", "league-cli"]);
});
after(() => rmSync(temp, { recursive: true, force: true }));

test("兩種 SDK 的每個工具結果相同", () => {
  const as = join(temp, "as.wasm");
  const asc = join(root, "sdk/assemblyscript/node_modules/assemblyscript/bin/asc.js");
  run(process.execPath, [
    asc, "sdk/assemblyscript/test/conformance.ts", "-o", as,
    "-O3", "--use", "abort=", "--maximumMemory", "512",
  ]);
  run("cargo", [
    "build", "-q", "--locked", "--profile", "web", "-p", "wargame-sdk",
    "--example", "conformance", "--target", "wasm32-unknown-unknown",
  ]);
  const rust = join(root, "target/wasm32-unknown-unknown/web/examples/conformance.wasm");
  let bridges = 0;
  let turns = 0;
  for (const map of ["valley", "crossing"]) {
    for (const seed of ["1", "2"]) {
      const options = ["--map", `maps/${map}.txt`, "--seed", seed, "--json"];
      const [a, r] = [as, rust].map((bot) =>
        JSON.parse(wargame("run", bot, "builtin:turtle", ...options)));
      const [b, s] = [as, rust].map((bot) =>
        JSON.parse(wargame("run", "builtin:raider", bot, ...options)));
      for (const [x, y] of [[a, r], [b, s]]) {
        assert.deepEqual(x.forfeits, [null, null]);
        assert.deepEqual(x.forces, y.forces);
        
        x.turns.forEach((turn, i) => {
          assert.deepEqual(turn.orders, y.turns[i].orders, `${map} 第 ${i + 1} 回合`);
        });
        assert.equal(x.turns.length, y.turns.length);
        turns += x.turns.length;
        if (JSON.stringify(x.turns).includes('"bridge"')) bridges++;
      }
    }
  }
  assert.ok(turns > 400 && bridges > 0, "對戰要夠長，而且真的有架橋");
});

// 範本依賴它在 bots/ 裡的位置，所以在那裡建立測試用的資料夾，結束後刪除。
const NAMES = { rust: "sdk-test-rust", ts: "sdk-test-ts" };
const clean = () => {
  for (const name of Object.values(NAMES)) {
    rmSync(join(root, "bots", name), { recursive: true, force: true });
  }
};

test("兩種範本都能編譯，而且打法相同", (t) => {
  clean();
  t.after(clean);
  for (const [language, name] of Object.entries(NAMES)) {
    wargame("new", name, "--lang", language);
    assert.throws(() => wargame("new", name), "不可覆蓋已經存在的資料夾");
    wargame("build", name);
    const manifest = readFileSync(join(root, "bots", name, "manifest.toml"), "utf8");
    const wasm = readFileSync(join(root, "bots", name, "bot.wasm"));
    const hash = createHash("sha256").update(wasm).digest("hex");
    assert.ok(manifest.includes(`wasm_sha256 = "${hash}"`));
  }
  const [rust, ts] = Object.values(NAMES).map((name) =>
    JSON.parse(wargame("run", `bots/${name}/bot.wasm`, "builtin:turtle", "--json")));
  assert.deepEqual(rust.forfeits, [null, null]);
  assert.deepEqual(rust.turns.map((t) => t.state_hash), ts.turns.map((t) => t.state_hash));
  for (const name of Object.values(NAMES)) {
    const easy = JSON.parse(wargame("run", `bots/${name}/bot.wasm`, "builtin:recruit", "--json"));
    assert.equal(easy.winner, "red", "範本至少要贏過新兵");
  }
});
