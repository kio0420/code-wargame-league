# 程式兵推聯賽

寫一支「指揮官程式」，讓它在六角格地圖上和別人的程式對戰。平台不含任何 AI 或 LLM。

目前進度：M0 的 T01、T02（規則引擎的地圖、移動、戰鬥、視野與勝負）。

- [SPEC.md](SPEC.md)：專案規格
- [docs/RULES.md](docs/RULES.md)：目前的遊戲規則
- [docs/DECISIONS.md](docs/DECISIONS.md)：規格沒寫明、由實作決定的事
- [docs/example-battle.txt](docs/example-battle.txt)：一場完整的小型對戰

看一場範例對戰：

```bash
cargo run --example skirmish
```
