# 程式兵推聯賽

寫一支「指揮官程式」，讓它在六角格地圖上和別人的程式對戰。平台不含任何 AI 或 LLM。

目前進度：M0 完成實作（T01 到 T04），等試玩確認好不好玩後再進 M1。

- [SPEC.md](SPEC.md)：專案規格
- [docs/RULES.md](docs/RULES.md)：目前的遊戲規則
- [docs/DECISIONS.md](docs/DECISIONS.md)：規格沒寫明、由實作決定的事
- [docs/example-battles.txt](docs/example-battles.txt)：兩場完整的小型對戰
- [apps/web](apps/web)：可以親自玩一場的網頁

在瀏覽器裡玩一場（需要 Rust 與 Node.js 22）：

```bash
cd apps/web && npm ci && npm run dev
```

看一場範例對戰：

```bash
cargo run --example battles
```
