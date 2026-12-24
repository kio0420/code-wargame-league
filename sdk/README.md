# 十分鐘寫出第一支指揮官

官方支援 Rust 與 AssemblyScript（語法和 TypeScript 幾乎一樣）。兩種 SDK 的工具完全相同，選你熟悉的就好。其他語言只要符合 [ABI](../docs/ABI.md) 也能參賽。

## 1. 準備

兩種語言都要先安裝 [Rust](https://rustup.rs/)，因為對戰工具是用 Rust 寫的。使用 AssemblyScript 時再加上 [Node.js 22](https://nodejs.org/)。

下載這個專案後，在專案資料夾執行下面其中一組。`my-name` 換成你的 GitHub 帳號。第一次會編譯對戰工具，需要幾分鐘，之後就很快。

Rust：

```bash
cargo wargame new my-name
```

AssemblyScript：

```bash
cargo wargame new my-name --lang ts
```

```bash
npm ci --prefix sdk/assemblyscript
```

## 2. 編譯，打第一場

```bash
cargo wargame build my-name
```

```bash
cargo wargame run bots/my-name/bot.wasm builtin:recruit
```

範本會贏過「新兵」。

## 3. 改成你的打法

策略在 `bots/my-name/src/` 裡。範本在河谷會輸給「衝鋒」，試著贏過它：

```bash
cargo wargame run bots/my-name/bot.wasm builtin:charge
```

可以從這些地方改起：

- **換編組**：修改兵種清單。各兵種的數值見 [規則](../docs/RULES.md)。
- **守住總部**：總部被占領就輸了，現在只有一個單位留守。
- **不要走進敵軍射程**：移動前先看看敵方影響力。

每次改完都要重新 `build`。內建對手由弱到強是 `recruit`、`charge`、`raider`、`turtle`、`staff`。

其他選項：

- `--map maps/crossing.txt` 換地圖
- `--seed 2` 換亂數；相同種子的結果永遠相同
- `--report` 印出戰報、不合法命令、損失原因與運算量
- `--replay battle.cwr` 存下重播，在網頁上觀看
- 也可以在網頁的練兵場載入 `bot.wasm`，打完直接看重播，或親自和它對戰。瀏覽器只限制時間，正式結果以 `cargo wargame run` 為準
- 還不熟規則的話，先上網頁的五堂課；每堂的程式寫法在 [lessons.rs](rust/examples/lessons.rs)
- `--json` 輸出每回合的完整紀錄

想知道整體強弱，就和所有內建對手打一輪。它會列出對進攻型與防守型對手的勝率、最常敗給誰，以及可以重看的敗場：

```bash
cargo wargame diagnose bots/my-name/bot.wasm
```

## 工具

每回合有一個 `Field`，提供下面的工具。每個單位先 `begin`，再下一個命令；先下令的單位要停在哪裡，後面的單位會自動避開。

| 用途 | Rust | AssemblyScript |
|---|---|---|
| 到全圖各處的路 | `paths(unit)` | `paths(unit)` |
| 這回合走得到的格子 | `reach(unit)` | `reach(unit)` |
| 兩格的距離 | `a.distance(b)` | `map.distance(a, b)` |
| 目前看得到的格子 | `visible()` | `visible()` |
| 己方補給範圍 | `own_supply()` | `ownSupply()` |
| 敵方補給範圍 | `enemy_supply(blockers)` | `enemySupply(blockers)` |
| 己方影響力 | `own_influence()` | `ownInfluence()` |
| 敵方影響力 | `enemy_influence()` | `enemyInfluence()` |
| 估計傷害 | `hit(unit, enemy)` | `hit(unit, enemy)` |
| 攻擊射程內最值得打的敵軍 | `attack(unit)` | `attack(unit)` |
| 往目標前進 | `advance(unit, &paths, goal)` | `advance(unit, paths, goal)` |
| 築工事 | `dig_in(unit)` | `digIn(unit)` |
| 自己指定命令 | `give(unit, command)` | `move`、`attackCell`、`fortify`、`buildBridge`、`hold` |

- **影響力**是附近單位戰力的總和，越近越強，6 格外歸零。己方減敵方大於 0 的地方通常比較安全。
- **補給與影響力都只根據你看得到的敵軍**，迷霧裡可能還有別人。
- 格子的表示方式不同：Rust 用 `Hex` 座標；AssemblyScript 用編號（由左到右、由上到下，從 0 開始），`map.cell(col, row)` 可以換算。
- 在對稱地圖上，SDK 會把藍方轉成紅方的視角，所以你的程式永遠像是從同一邊出發。除錯時請注意座標可能是轉過的。

需要更多範例時，看五個 [內建對手](../bots/_builtin/src/strategies) 的原始碼，它們用的就是這份 Rust SDK。

## 參賽前檢查

```bash
cargo wargame check bots/my-name
```

它會檢查 `manifest.toml`、原始碼資料夾與 WASM。參賽前記得把 `name` 和 `display_name` 改成自己的名稱。

準備好就照[參賽規則](../CONTRIBUTING.md)開 PR。

## 限制

每回合 2,000 萬單位運算量（fuel）、記憶體 32 MB、檔案 1 MB。`run` 會印出你用了多少，超過就判負。全圖尋路最耗運算量，AssemblyScript 大約是 Rust 的兩倍；接近上限時改用 `reach`。

程式不能連網、讀檔或取得時間。需要亂數時用 `seed`。
