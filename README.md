# 程式兵推聯賽

寫一支「指揮官程式」，讓它在六角格地圖上和別人的程式對戰。平台不含任何 AI 或 LLM。

目前進度：M0 通過試玩驗收。M1 完成 T05（指揮官介面與沙箱）、T06（五個內建對手）、T07（官方 SDK）與 T08（惡意指揮官測試）。M2 完成 T09（重播格式與播放器）、T10（戰報與診斷）與 T11（練兵場與教學）。M3 完成 T12（PR 檢查與提交規則）、T13（每日賽程、排名與發布）與 T14（安全審查），下一步是啟用每日比賽並連續執行 7 天。M4 完成 T16（平衡調整，規則版本 3），還剩 T15（朋友測試）與 T17（公開第一季）。

**想參賽？從 [十分鐘寫出第一支指揮官](sdk/README.md) 開始。**

- [sdk/README.md](sdk/README.md)：新手教學與 SDK 工具表
- [SPEC.md](SPEC.md)：專案規格
- [docs/RULES.md](docs/RULES.md)：目前的遊戲規則
- [docs/ABI.md](docs/ABI.md)：指揮官程式的介面
- [docs/REPLAY.md](docs/REPLAY.md)：重播格式與驗證方式
- [docs/REPORT.md](docs/REPORT.md)：戰報、關鍵時刻與診斷的計算方式
- [docs/SECURITY.md](docs/SECURITY.md)：沙箱與安全設計
- [CONTRIBUTING.md](CONTRIBUTING.md)：參賽規則與提交步驟
- [docs/LEAGUE.md](docs/LEAGUE.md)：每日賽程、排名與獎項的算法，以及第一次啟用的步驟
- [docs/DECISIONS.md](docs/DECISIONS.md)：規格沒寫明、由實作決定的事
- [docs/example-battles.txt](docs/example-battles.txt)：兩場完整的小型對戰
- [bots/_builtin](bots/_builtin)：五個內建對手的原始碼
- [apps/web](apps/web)：聯賽首頁、排行榜、練兵場、五堂互動教學與重播播放器

在瀏覽器裡上課、對戰或看重播（需要 Rust 與 Node.js 22）：

```bash
cd apps/web && npm ci && npm run dev
```

看一場範例對戰：

```bash
cargo run --example battles
```

讓兩個指揮官在本機對戰：

```bash
cargo wargame run 紅方.wasm 藍方.wasm --seed 1
```

加上 `--replay battle.cwr` 會存下重播，在網頁按「看重播」就能開啟。練兵場也能直接載入你的 `bot.wasm`，檔案不會上傳。

也可以直接和內建對手打，由弱到強是新兵、衝鋒、斷糧、烏龜、參謀：

```bash
cargo wargame run builtin:staff builtin:turtle
```
