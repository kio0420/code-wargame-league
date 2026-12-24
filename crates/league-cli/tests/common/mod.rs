//! 測試用的 git repo 與參賽資料夾。
#![allow(dead_code)]
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use sha2::Digest;

pub const RECRUIT: &[u8] = include_bytes!("../../../../bots/_builtin/wasm/recruit.wasm");

pub struct Repo(pub PathBuf);

impl Repo {
    /// 只有平台檔案的 repo，`main` 分支指向它。
    pub fn new(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join("repos")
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
        repo.write(
            "seasons/current.toml",
            include_bytes!("../../../../seasons/current.toml"),
        );
        repo.commit();
        repo
    }

    pub fn git(&self, args: &[&str]) -> String {
        let out = Command::new("git")
            .current_dir(&self.0)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            // 種子來自 commit 雜湊，所以時間也要固定，每次測試才會打同樣的比賽。
            .env("GIT_AUTHOR_DATE", "2027-01-01T00:00:00Z")
            .env("GIT_COMMITTER_DATE", "2027-01-01T00:00:00Z")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?} {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().into()
    }

    pub fn write(&self, path: &str, bytes: &[u8]) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    pub fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "x"]);
    }

    /// 從 `main` 開始一個新的 PR。
    pub fn branch(&self) {
        self.git(&["checkout", "-q", "-f", "-B", "pr", "main"]);
    }

    /// 把目前的 PR 合併進 `main`。
    pub fn merge(&self) {
        self.git(&["branch", "-f", "main", "pr"]);
    }

    pub fn wargame(&self, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_wargame"));
        command.current_dir(&self.0).args(args).output().unwrap()
    }

    pub fn review(&self, author: &str, extra: &[&str]) -> Result<String, String> {
        let args = [
            "review", "--base", "main", "--head", "pr", "--author", author,
        ];
        result(self.wargame(&[&args, extra].concat()))
    }

    pub fn refused(&self, author: &str, expected: &str) {
        self.commit();
        let why = self.review(author, &[]).unwrap_err();
        assert!(why.contains(expected), "{expected}：{why}");
        assert!(
            !why.contains("panicked") && !why.contains('\u{1b}'),
            "{why:?}"
        );
    }

    /// 寫入合格的參賽資料夾。`name` 不同，程式的雜湊也不同。
    pub fn enter(&self, account: &str, name: &str, shown: &str) {
        self.enter_with(account, name, shown, &custom(RECRUIT, name));
    }

    pub fn enter_with(&self, account: &str, name: &str, shown: &str, wasm: &[u8]) {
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
    pub fn stage(&self, mode: &str, path: &str) {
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

pub fn result(out: Output) -> Result<String, String> {
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).unwrap();
    match out.status.success() {
        true => Ok(text(&out.stdout)),
        false => Err(text(&out.stdout) + &text(&out.stderr)),
    }
}

/// 加上一段不影響行為的自訂區段。
pub fn custom(wasm: &[u8], name: &str) -> Vec<u8> {
    let size = [0, name.len() as u8 + 1, name.len() as u8];
    [wasm, &size, name.as_bytes()].concat()
}
