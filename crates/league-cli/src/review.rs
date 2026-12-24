//! 檢查參賽的 Pull Request。所有內容直接從 git 物件讀取，不簽出 PR，
//! 所以裡面的連結、`.gitattributes` 與子模組都不會生效。
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use bot_host::clean;

use crate::{
    BUILTIN, diagnose, project,
    submission::{self, Manifest},
};

/// 一個參賽資料夾的上限，包含 WASM 與設定檔。
const MAX_FILES: usize = 220;
const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub struct Options<'a> {
    pub base: &'a str,
    pub head: &'a str,
    /// PR 作者的 GitHub 帳號。
    pub author: &'a str,
    /// 維護者可以送出不含參賽檔案的 PR。
    pub maintainer: bool,
}

/// `wargame review`
pub fn pull_request(options: &Options) -> Result<(), String> {
    let (base, head) = (commit(options.base)?, commit(options.head)?);
    let start = text(git(&["merge-base", &base, &head])?)?;
    let changed = git(&[
        "diff-tree",
        "-r",
        "-z",
        "--no-renames",
        "--name-only",
        start.trim(),
        &head,
    ])?;
    let changed: Vec<&[u8]> = split(&changed).collect();
    if options.maintainer && !changed.iter().any(|p| is_entry(p)) {
        println!("沒有參賽檔案，這是維護者的平台 PR，不需要檢查");
        return Ok(());
    }

    let author = options.author;
    submission::check_account(author)?;
    let own = format!("bots/{author}/");
    let outside: Vec<String> = changed
        .iter()
        .filter(|p| !p.starts_with(own.as_bytes()))
        .map(|p| clean(&String::from_utf8_lossy(p)))
        .collect();
    if !outside.is_empty() {
        let shown = outside.iter().take(5).cloned().collect::<Vec<_>>();
        return Err(format!(
            "參賽 PR 只能更動 {own}，但有 {} 個檔案在外面：{}",
            outside.len(),
            shown.join("、")
        ));
    }
    let names = folders(&head)?;
    if !names.iter().any(|n| n == author) {
        println!("{own} 已移除，這是退出聯賽的 PR，檢查通過");
        return Ok(());
    }
    let entry = Entry::checked(&head, &names, author, true)?;
    println!(
        "檔案檢查通過：{}（{} 位元組）\n",
        entry.manifest.display_name, entry.size
    );

    let wasm = entry.folder().join("bot.wasm");
    let wasm = wasm.to_str().ok_or("暫存資料夾的路徑不是 UTF-8 文字")?;
    let failures = diagnose::many(wasm, &format!("bots/{author}/bot.wasm"), 1)?;
    if failures > 0 {
        return Err(format!(
            "試賽時有 {failures} 場因為程式失敗而判負，請修正後再提交"
        ));
    }
    println!("\n檢查通過。試賽勝負不影響能否參賽");
    Ok(())
}

/// `wargame roster`：檢查某個版本裡的所有參賽者。合併之後再確認一次，
/// 因為 PR 可以修改檢查自己的流程檔。
pub fn roster(revision: &str) -> Result<(), String> {
    let head = commit(revision)?;
    let names = folders(&head)?;
    let mut bad = 0;
    for name in &names {
        match Entry::checked(&head, &names, name, true) {
            Ok(entry) => println!("{name}：{}，通過", entry.manifest.display_name),
            Err(why) => {
                bad += 1;
                println!("{}：{why}", clean(name));
            }
        }
    }
    println!("共 {} 位參賽者", names.len());
    match bad {
        0 => Ok(()),
        _ => Err(format!("{bad} 個參賽資料夾不合格")),
    }
}

/// `bots/<帳號>/` 裡的檔案。`bots/_builtin/` 屬於平台。
fn is_entry(path: &[u8]) -> bool {
    path.strip_prefix(b"bots/")
        .is_some_and(|p| !p.starts_with(b"_") && p.contains(&b'/'))
}

/// 取出到暫存資料夾、通過檔案檢查的參賽者。離開時刪除暫存檔。
pub struct Entry {
    root: Temporary,
    account: String,
    pub manifest: Manifest,
    size: usize,
}

impl Entry {
    /// 完整檢查一位參賽者，包含和 `names` 裡的其他人比對。`compile` 決定要不要試編譯 WASM。
    pub fn checked(
        commit: &str,
        names: &[String],
        account: &str,
        compile: bool,
    ) -> Result<Self, String> {
        let entry = Entry::open(commit, account, compile)?;
        check_unique(&entry, &others(commit, names, account)?)?;
        Ok(entry)
    }

    fn open(commit: &str, account: &str, compile: bool) -> Result<Self, String> {
        submission::check_account(account)?;
        let root = Temporary::new()?;
        let folder = root.0.join(account);
        extract(commit, account, &folder)?;
        // 錯誤訊息顯示 repo 裡的位置，而不是暫存資料夾。
        let check = if compile {
            submission::check
        } else {
            submission::check_files
        };
        let (size, manifest) =
            check(&folder).map_err(|e| e.replace(&root.0.display().to_string(), "bots"))?;
        Ok(Entry {
            root,
            account: account.into(),
            manifest,
            size,
        })
    }

    pub fn folder(&self) -> PathBuf {
        self.root.0.join(&self.account)
    }
}

struct Temporary(PathBuf);

impl Temporary {
    fn new() -> Result<Self, String> {
        // `create_dir` 遇到已經存在的路徑會失敗，不會沿用別人準備好的資料夾。
        for n in 0..1000 {
            let path = std::env::temp_dir().join(format!("wargame-{}-{n}", std::process::id()));
            if fs::create_dir(&path).is_ok() {
                return Ok(Temporary(path));
            }
        }
        Err("無法建立暫存資料夾".into())
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Blob {
    mode: String,
    id: String,
    size: u64,
    path: String,
}

fn extract(commit: &str, account: &str, folder: &Path) -> Result<(), String> {
    let prefix = format!("bots/{account}/");
    let listing = git(&["ls-tree", "-r", "-z", "-l", commit, "--", &prefix])?;
    let blobs = split(&listing).map(blob).collect::<Result<Vec<_>, _>>()?;
    let bytes: u64 = blobs.iter().map(|b| b.size).sum();
    if blobs.len() > MAX_FILES || bytes > MAX_BYTES {
        return Err(format!(
            "{prefix} 最多 {MAX_FILES} 個檔案，合計 {} MB",
            MAX_BYTES >> 20
        ));
    }
    // 先檢查全部的路徑再寫入。
    let mut seen = BTreeSet::new();
    for b in &blobs {
        let shown = clean(&b.path);
        if !["100644", "100755"].contains(&&*b.mode) {
            return Err(format!("{shown}：不可使用連結或子模組"));
        }
        let inside = b.path.strip_prefix(&prefix).ok_or("git 回傳了其他路徑")?;
        if !inside.split('/').all(submission::plain_name) {
            return Err(format!(
                "{shown}：檔名只能用英文、數字與 . _ -，不可用 . 開頭"
            ));
        }
        if project::GENERATED.iter().any(|g| inside.starts_with(g)) {
            return Err(format!("{shown}：不可提交編譯過程的檔案"));
        }
        // Windows 與 macOS 會把大小寫不同的檔名當成同一個檔案。
        if !seen.insert(inside.to_ascii_lowercase()) {
            return Err(format!("{shown}：有另一個只差大小寫的檔名"));
        }
    }
    for b in &blobs {
        let path = folder.join(&b.path[prefix.len()..]);
        let parent = path.parent().ok_or("檔案沒有上層資料夾")?;
        let failed = |e: std::io::Error| format!("無法寫入暫存檔：{e}");
        fs::create_dir_all(parent).map_err(failed)?;
        fs::write(&path, git(&["cat-file", "blob", &b.id])?).map_err(failed)?;
    }
    Ok(())
}

/// 解析 `ls-tree -l` 的一列：`<模式> <種類> <編號> <大小>\t<路徑>`。
fn blob(line: &[u8]) -> Result<Blob, String> {
    let line = std::str::from_utf8(line).map_err(|_| "檔名不是 UTF-8 文字")?;
    let (info, path) = line.split_once('\t').ok_or("看不懂 git 的輸出")?;
    let mut info = info.split_ascii_whitespace();
    let (Some(mode), Some(_), Some(id), Some(size)) =
        (info.next(), info.next(), info.next(), info.next())
    else {
        return Err("看不懂 git 的輸出".into());
    };
    Ok(Blob {
        mode: mode.into(),
        id: id.into(),
        // 子模組沒有大小，之後會依模式拒絕。
        size: size.parse().unwrap_or(0),
        path: path.into(),
    })
}

/// `bots/` 裡除了內建對手以外的所有名稱，依字典順序。
pub fn folders(commit: &str) -> Result<Vec<String>, String> {
    let listing = git(&["ls-tree", "-z", "--name-only", commit, "--", "bots/"])?;
    let names: Vec<String> = split(&listing)
        .map(|p| String::from_utf8_lossy(p).replacen("bots/", "", 1))
        .filter(|n| n != "_builtin")
        .collect();
    Ok(names)
}

struct Other {
    account: String,
    /// 內容壞掉的資料夾由 `roster` 回報，不影響其他人。
    manifest: Option<Manifest>,
}

fn others(commit: &str, names: &[String], me: &str) -> Result<Vec<Other>, String> {
    let mut all = vec![];
    for name in names.iter().filter(|n| *n != me) {
        let path = format!("bots/{name}/manifest.toml");
        let listing = git(&["ls-tree", "-z", "-l", commit, "--", &path])?;
        let found = split(&listing).next().and_then(|line| blob(line).ok());
        let manifest = match found {
            Some(b) if b.size <= submission::MAX_MANIFEST as u64 => {
                submission::parse(git(&["cat-file", "blob", &b.id])?).ok()
            }
            _ => None,
        };
        all.push(Other {
            account: name.clone(),
            manifest,
        });
    }
    Ok(all)
}

/// 名稱不可冒充別人，程式也不可直接複製。
fn check_unique(entry: &Entry, others: &[Other]) -> Result<(), String> {
    let me = &entry.manifest;
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let (name, shown, hash) = (&me.name, &me.display_name, &me.wasm_sha256);
    if same(name, project::DEFAULT_NAME) || same(shown, project::DEFAULT_DISPLAY_NAME) {
        return Err("manifest.toml：請把範本的 name 和 display_name 改成自己的".into());
    }
    for b in &BUILTIN {
        if same(name, b.name) || same(shown, b.name) || same(shown, b.title()) {
            return Err("manifest.toml：不可使用內建對手的名稱".into());
        }
        if same(hash, &submission::sha256(b.wasm)) {
            return Err("bot.wasm 和內建對手完全相同".into());
        }
    }
    for other in others {
        let account = clean(&other.account);
        if same(&entry.account, &other.account) {
            return Err(format!("已經有只差大小寫的資料夾 bots/{account}"));
        }
        let Some(m) = &other.manifest else { continue };
        if same(name, &m.name) || same(shown, &m.display_name) {
            return Err(format!(
                "manifest.toml：name 或 display_name 已經被 {account} 使用"
            ));
        }
        if same(hash, &m.wasm_sha256) {
            return Err(format!("bot.wasm 和 {account} 的完全相同"));
        }
    }
    Ok(())
}

pub fn commit(revision: &str) -> Result<String, String> {
    let wanted = format!("{revision}^{{commit}}");
    let id = git(&[
        "rev-parse",
        "--verify",
        "--quiet",
        "--end-of-options",
        &wanted,
    ])
    .map_err(|_| format!("找不到版本 {}", clean(revision)))?;
    Ok(text(id)?.trim().into())
}

fn git(args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        // 路徑一律從 repo 根目錄算起，而且不當成萬用字元。
        .args(["-C", &project::root()?.to_string_lossy()])
        .args(["--no-replace-objects", "--literal-pathspecs"])
        .args(args)
        .output()
        .map_err(|e| format!("無法執行 git：{e}"))?;
    if !output.status.success() {
        let why = clean(&String::from_utf8_lossy(&output.stderr));
        return Err(format!("git {} 失敗：{why}", args[0]));
    }
    Ok(output.stdout)
}

fn text(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| "git 的輸出不是 UTF-8 文字".into())
}

fn split(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split(|b| *b == 0).filter(|p| !p.is_empty())
}
