//! 用真的 git repo 檢查參賽 PR。連結與子模組直接寫進 git 物件，所以在 Windows 也能測。
mod common;

use std::fs;

use common::{RECRUIT, Repo, custom, result};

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
