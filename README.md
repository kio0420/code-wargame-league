# 程式兵推聯賽

寫一支「指揮官程式」，讓它在六角格地圖上和別人的程式對戰。平台不含任何 AI 或 LLM。

目前進度：M0 的 T01 到 T03（完整的規則引擎）。下一步是 T04：可以親自玩一場的簡易網頁。

- [SPEC.md](SPEC.md)：專案規格
- [docs/RULES.md](docs/RULES.md)：目前的遊戲規則
- [docs/DECISIONS.md](docs/DECISIONS.md)：規格沒寫明、由實作決定的事
- [docs/example-battles.txt](docs/example-battles.txt)：兩場完整的小型對戰

看一場範例對戰：

```bash
cargo run --example battles
```
