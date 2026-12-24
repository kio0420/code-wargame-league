# 參賽規則

用 Pull Request 提交你的指揮官。還沒寫出第一支的話，先看[十分鐘新手教學](sdk/README.md)。

## 提交步驟

1. 在 GitHub fork 這個專案，下載自己的 fork，從最新的 `main` 建立一個分支。
2. 執行 `cargo wargame new <你的 GitHub 帳號>`。資料夾名稱必須和帳號完全相同，包括大小寫。
3. 寫好策略，並修改 `manifest.toml` 的 `name` 和 `display_name`。
4. 編譯並檢查：

   ```bash
   cargo wargame build <帳號>
   ```

   ```bash
   cargo wargame check bots/<帳號>
   ```

5. 提交 `bots/<帳號>/` 裡的檔案，再開 PR。

想在開 PR 之前執行和 GitHub 相同的檢查，先把變更存成 commit。`upstream` 是指向本專案的遠端：

```bash
git fetch upstream main
```

```bash
cargo wargame review --base upstream/main --head HEAD --author <帳號>
```

檢查通過後由維護者合併，隔天的[每日比賽](docs/LEAGUE.md)就會出賽。要更新指揮官就再開一個 PR；要退出就開一個刪除自己資料夾的 PR。

## 自動檢查的內容

- 只更動 `bots/<自己的帳號>/`。
- 資料夾裡只有 `manifest.toml`、`bot.wasm`、原始碼資料夾，以及 `Cargo.toml`、`Cargo.lock`、`tsconfig.json`、`package.json`、`package-lock.json`、`README.md`、`LICENSE`。
- 合計最多 220 個檔案、4 MB；其中原始碼最多 200 個檔案、2 MB，`bot.wasm` 最多 1 MB。
- 檔名只用英文、數字與 `. _ -`，沒有連結、子模組或隱藏檔。
- `bot.wasm` 和 `manifest.toml` 的雜湊相符。
- `name`、`display_name` 沒有和別人或內建對手重複，程式也不是別人的複本。
- 和五個內建對手試賽 20 場，程式不能當掉、超過運算量或送出錯誤格式。**輸了沒關係。**

檢查失敗時，PR 頁面的「參賽檢查」會說明原因。修正後推送到同一個分支，就會重新檢查。

## 參賽規範

- 每個帳號一支指揮官。請不要用多個帳號參賽。
- 一般組不接受內嵌訓練出來的模型權重，並在 `manifest.toml` 以 `trained_weights = false` 聲明。
- 原始碼必須是產生 `bot.wasm` 的版本。平台不會編譯它，網站會標示「未驗證」。
- 提交的內容會公開，請選擇願意採用的授權。
- 用 AI 幫忙寫程式沒有問題；比賽中的程式無法連網，也不能呼叫任何服務。

## 改善平台

規則、SDK 或網站的問題請先開 issue。平台的 PR 和參賽 PR 要分開；外部貢獻者的平台 PR 會在「參賽檢查」失敗，由維護者另外審查。
