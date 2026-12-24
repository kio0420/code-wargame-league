//! 用真的 git repo 檢查參賽 PR。連結與子模組直接寫進 git 物件，所以在 Windows 也能測。
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use sha2::Digest;

const RECRUIT: &[u8] = include_bytes!("../../../bots/_builtin/wasm/recruit.wasm");

struct Repo(PathBuf);

impl Repo {
    /// 只有平台檔案的 repo，`main` 分支指向它。
    fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("review")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let repo = Repo(dir);
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        // Windows 版的 git 預設不讓我們準備惡意檔名，但別人可以在其他系統產生。
        repo.git(&["config", "core.protectNTFS", "false"]);
        repo.write("sdk/rust/Cargo.toml", b"");
        repo.write("bots/_builtin/a.txt", b"a");
        repo.commit();
        repo
    }

    fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(&self.0)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().into()
    }

    fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "x"]);
    }

    /// 從 `main` 開始一個新的 PR。
    fn branch(&self) {
        self.git(&["checkout", "-q", "-f", "-B", "pr", "main"]);
    }

    /// 把目前的 PR 合併進 `main`。
    fn merge(&self) {
        self.git(&["branch", "-f", "main", "pr"]);
    }

    fn wargame(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_wargame"));
        command.current_dir(&self.0).args(args).output().unwrap()
    }

    fn review(&self, author: &str, extra: &[&str]) -> Result<String, String> {
        let args = [
            "review", "--base", "main", "--head", "pr", "--author", author,
        ];
        result(self.wargame(&[&args, extra].concat()))
    }

    fn refused(&self, author: &str, expected: &str) {
        self.commit();
        let why = self.review(author, &[]).unwrap_err();
        assert!(why.contains(expected), "{expected}：{why}");
        assert!(
            !why.contains("panicked") && !why.contains('\u{1b}'),
            "{why:?}"
        );
    }

    /// 寫入合格的參賽資料夾。`name` 不同，程式的雜湊也不同。
    fn enter(&self, account: &str, name: &str, shown: &str) {
        self.enter_with(account, name, shown, &custom(RECRUIT, name));
    }

    fn enter_with(&self, account: &str, name: &str, shown: &str, wasm: &[u8]) {
        let hash = sha2::Sha256::digest(wasm);
        let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        let manifest = format!(
            "format = 1\nname = \"{name}\"\ndisplay_name = \"{shown}\"\nauthor = \"{account}\"\n\
             language = \"rust\"\nsource = \"src/\"\nwasm_sha256 = \"{hash}\"\nlicense = \"MIT\"\n\
             trained_weights = false\n"
        );
        self.write(
            &format!("bots/{account}/manifest.toml"),
            manifest.as_bytes(),
        );
        self.write(&format!("bots/{account}/bot.wasm"), wasm);
        self.write(&format!("bots/{account}/src/lib.rs"), b"// x");
    }

    /// 直接在 git 裡加入一個項目，不經過檔案系統。
    fn stage(&self, mode: &str, path: &str) {
        self.git(&["add", "-A"]);
        let id = match mode {
            "160000" => self.git(&["rev-parse", "HEAD"]),
            _ => self.git(&["hash-object", "-w", "sdk/rust/Cargo.toml"]),
        };
        let info = format!("{mode},{id},{path}");
        self.git(&["update-index", "--add", "--cacheinfo", &info]);
        self.git(&["commit", "-q", "-m", "x"]);
    }
}

fn result(out: Output) -> Result<String, String> {
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
    match out.status.success() {
        true => Ok(text(&out.stdout)),
        false => Err(text(&out.stdout) + &text(&out.stderr)),
    }
}

/// 加上一段不影響行為的自訂區段。
fn custom(wasm: &[u8], name: &str) -> Vec<u8> {
    let size = [0, name.len() as u8 + 1, name.len() as u8];
    [wasm, &size, name.as_bytes()].concat()
}

#[test]
fn a_player_can_enter_update_and_withdraw() {
    let repo = Repo::new("good");
    repo.branch();
    repo.enter("Alice-1", "north", "北風");
    repo.commit();
    let out = repo.review("Alice-1", &[]).unwrap();
    assert!(
        out.contains("檔案檢查通過") && out.contains("共 20 場"),
        "{out}"
    );
    repo.merge();
    assert!(
        result(repo.wargame(&["roster"]))
            .unwrap()
            .contains("北風，通過")
    );

    // 主分支在 PR 開出之後前進，不算是 PR 更動的檔案。
    repo.branch();
    repo.enter("Alice-1", "north-2", "北風二");
    repo.commit();
    repo.git(&["checkout", "-q", "main"]);
    repo.write("README.md", b"new");
    repo.commit();
    repo.review("Alice-1", &[]).unwrap();

    repo.branch();
    fs::remove_dir_all(repo.0.join("bots/Alice-1")).unwrap();
    repo.commit();
    assert!(repo.review("Alice-1", &[]).unwrap().contains("退出"));
    assert!(repo.review("Bob", &[]).unwrap_err().contains("只能更動"));
}

#[test]
fn only_the_authors_own_folder_may_change() {
    let repo = Repo::new("paths");
    for path in [
        "README.md",
        ".github/workflows/x.yml",
        "bots/_builtin/a.txt",
        "bots/bob/manifest.toml",
        "bots/alice2/x",
        "bots/alice",
        "seasons/1.json",
    ] {
        repo.branch();
        if path != "bots/alice" {
            repo.enter("alice", "north", "北風");
        }
        repo.write(path, b"changed");
        repo.refused("alice", "只能更動 bots/alice/");
        repo.git(&["checkout", "-q", "main"]);
    }
    // 把檔案搬走也算更動原本的位置。
    repo.branch();
    repo.enter("alice", "north", "北風");
    repo.git(&["mv", "bots/_builtin/a.txt", "bots/alice/src/a.txt"]);
    repo.refused("alice", "bots/_builtin/a.txt");

    // 維護者可以改平台，但參賽資料夾仍然適用相同規則。
    repo.branch();
    repo.write("README.md", b"changed");
    repo.refused("alice", "只能更動");
    assert!(
        repo.review("alice", &["--maintainer"])
            .unwrap()
            .contains("平台 PR")
    );
    repo.write("bots/bob/x", b"");
    repo.commit();
    assert!(repo.review("alice", &["--maintainer"]).is_err());

    for author in [
        "",
        "..",
        "_builtin",
        "a/b",
        "dependabot[bot]",
        "--maintainer",
    ] {
        assert!(repo.review(author, &[]).unwrap_err().contains("帳號"));
    }
    let bad = [
        "review", "--base", "--all", "--head", "pr", "--author", "alice",
    ];
    assert!(
        result(repo.wargame(&bad))
            .unwrap_err()
            .contains("找不到版本")
    );
}

#[test]
fn hostile_files_never_leave_git() {
    let repo = Repo::new("hostile");
    for (mode, path, expected) in [
        ("120000", "src/link", "連結或子模組"),
        ("160000", "src/module", "連結或子模組"),
        ("100644", "src/a\u{1b}[2Jb", "檔名只能"),
        ("100644", "src/a b;id", "檔名只能"),
        ("100644", "src/aux.rs", "檔名只能"),
        ("100644", "src/LIB.rs", "只差大小寫"),
        ("100644", ".gitattributes", "檔名只能"),
        ("100644", "src/.cargo/config.toml", "檔名只能"),
        ("100644", "src/AGENTS.md", "檔名只能"),
        ("100644", "target/x", "編譯過程"),
        ("100644", "build.rs", "不需要"),
    ] {
        repo.branch();
        repo.enter("alice", "north", "北風");
        repo.stage(mode, &format!("bots/alice/{path}"));
        let why = repo.review("alice", &[]).unwrap_err();
        assert!(why.contains(expected), "{path}：{why}");
        assert!(!why.contains('\u{1b}'), "{why:?}");
        // 合併後的檢查也會發現。
        let why = result(repo.wargame(&["roster", "pr"])).unwrap_err();
        assert!(why.contains(expected), "{path}：{why}");
    }
    repo.branch();
    repo.enter("alice", "north", "北風");
    repo.write("bots/alice/src/big", &vec![0; 5 << 20]);
    repo.refused("alice", "合計 4 MB");
}

#[test]
fn names_and_programs_must_be_original() {
    let repo = Repo::new("unique");
    repo.branch();
    repo.enter("bob", "south", "南風 A");
    repo.commit();
    repo.merge();
    let wasm = |n: &str| custom(RECRUIT, n);
    for (account, name, shown, bytes, expected) in [
        ("alice", "south", "北風", wasm("x"), "已經被 bob 使用"),
        ("alice", "north", "南風 a", wasm("x"), "已經被 bob 使用"),
        ("alice", "north", "北風", wasm("south"), "和 bob 的完全相同"),
        ("alice", "north", "參謀", wasm("x"), "內建對手的名稱"),
        (
            "alice",
            "north",
            "北風",
            RECRUIT.to_vec(),
            "內建對手完全相同",
        ),
        ("alice", "my-bot", "北風", wasm("x"), "範本"),
    ] {
        repo.branch();
        repo.enter_with(account, name, shown, &bytes);
        repo.refused(account, expected);
    }
}

/// 只差大小寫的資料夾在 Windows 會混在一起，所以直接寫進 git。
#[test]
fn folders_differing_only_in_case_are_refused() {
    let repo = Repo::new("case");
    repo.branch();
    repo.enter("alice", "north", "北風");
    repo.stage("100644", "bots/Alice/manifest.toml");
    let why = result(repo.wargame(&["roster", "pr"])).unwrap_err();
    assert!(why.contains("只差大小寫的資料夾"), "{why}");
}

#[test]
fn a_program_that_crashes_is_refused() {
    let repo = Repo::new("crash");
    let crash = wat::parse_str(
        r#"(module (memory (export "memory") 1)
          (func (export "alloc") (param i32) (result i32) i32.const 0)
          (func (export "init") (param i32 i32) (result i64) unreachable)
          (func (export "turn") (param i32 i32) (result i64) unreachable))"#,
    );
    repo.branch();
    repo.enter_with("alice", "north", "北風", &crash.unwrap());
    repo.refused("alice", "20 場因為程式失敗而判負");
}
