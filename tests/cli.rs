use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use gitid::gitconfig::ssh_command_for;
use gitid::paths::git_config_path_text;
use tempfile::TempDir;

const BASE_GITCONFIG: &str = "[user]\n\tname = Original User\n\temail = original@example.com\n[init]\n\tdefaultBranch = main\n";

struct Sandbox {
    _temp: TempDir,
    root: PathBuf,
    home: PathBuf,
    config_dir: PathBuf,
    gitconfig: PathBuf,
    appdata: PathBuf,
    plain: PathBuf,
    explicit_gitconfig_env: bool,
    xdg_config_home: Option<PathBuf>,
}

impl Sandbox {
    fn new() -> Self {
        Self::with_layout("home", "config")
    }

    fn with_layout(home_name: &str, config_name: &str) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(temp.path()).unwrap();
        #[cfg(windows)]
        let root = {
            // fs::canonicalize on Windows returns a verbatim \\?\ path.
            // Git for Windows does not treat that form like a normal drive path.
            let text = root.to_string_lossy().into_owned();
            if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
                PathBuf::from(format!(r"\\{rest}"))
            } else if let Some(rest) = text.strip_prefix(r"\\?\") {
                PathBuf::from(rest)
            } else {
                root
            }
        };
        let home = root.join(home_name);
        let config_dir = root.join(config_name);
        let gitconfig = home.join(".gitconfig");
        let appdata = root.join("appdata");
        let plain = root.join("plain");
        let xdg_config_home = Some(root.join("xdg"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&plain).unwrap();
        fs::write(&gitconfig, BASE_GITCONFIG).unwrap();
        Self {
            _temp: temp,
            root,
            home,
            config_dir,
            gitconfig,
            appdata,
            plain,
            explicit_gitconfig_env: true,
            xdg_config_home,
        }
    }

    fn with_gitconfig_discovery() -> Self {
        let mut sandbox = Self::new();
        sandbox.explicit_gitconfig_env = false;
        sandbox
    }

    fn configure(&self, command: &mut Command, cwd: &Path) {
        command
            .current_dir(cwd)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("GITID_CONFIG_DIR", &self.config_dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("APPDATA", &self.appdata)
            .env("GIT_CEILING_DIRECTORIES", &self.root);
        if let Some(xdg) = &self.xdg_config_home {
            command.env("XDG_CONFIG_HOME", xdg);
        } else {
            command.env_remove("XDG_CONFIG_HOME");
        }
        if self.explicit_gitconfig_env {
            command.env("GIT_CONFIG_GLOBAL", &self.gitconfig);
        } else {
            command.env_remove("GIT_CONFIG_GLOBAL");
        }
        for name in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_CONFIG",
            "GIT_CONFIG_COUNT",
            "GIT_CONFIG_PARAMETERS",
            "GIT_CONFIG_SYSTEM",
            "GIT_SSH",
            "GIT_SSH_COMMAND",
            "GIT_AUTHOR_NAME",
            "GIT_AUTHOR_EMAIL",
            "GIT_COMMITTER_NAME",
            "GIT_COMMITTER_EMAIL",
            "EMAIL",
        ] {
            command.env_remove(name);
        }
    }

    fn gitid_command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_gitid"));
        self.configure(&mut command, cwd);
        command.args(args);
        command
    }

    fn git_command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut command = Command::new("git");
        self.configure(&mut command, cwd);
        command.args(args);
        command
    }

    fn git_output(&self, cwd: &Path, args: &[&str]) -> Output {
        self.git_command(cwd, args).output().unwrap()
    }

    fn git_ok(&self, cwd: &Path, args: &[&str]) -> Output {
        let output = self.git_output(cwd, args);
        assert_success(&format!("git {args:?}"), &output);
        output
    }

    fn git_stdout(&self, cwd: &Path, args: &[&str]) -> String {
        stdout(&self.git_ok(cwd, args))
    }

    fn run(&self, args: &[&str]) -> Output {
        self.gitid_command(&self.plain, args).output().unwrap()
    }

    fn run_in(&self, cwd: &Path, args: &[&str]) -> Output {
        self.gitid_command(cwd, args).output().unwrap()
    }

    fn ok(&self, args: &[&str]) -> Output {
        let output = self.run(args);
        assert_success(&format!("gitid {args:?}"), &output);
        output
    }

    fn ok_in(&self, cwd: &Path, args: &[&str]) -> Output {
        let output = self.run_in(cwd, args);
        assert_success(&format!("gitid {args:?}"), &output);
        output
    }

    fn add(&self, id: &str, name: &str, email: &str) -> Output {
        self.ok(&["add", id, "--name", name, "--email", email])
    }

    fn switch(&self, id: &str) -> Output {
        self.ok(&["switch", id])
    }

    fn active_file(&self) -> PathBuf {
        self.config_dir.join("active.gitconfig")
    }

    fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    fn generated_key(&self, id: &str) -> PathBuf {
        self.home.join(".ssh").join(format!("id_ed25519_{id}"))
    }

    fn var(&self, cwd: &Path) -> String {
        self.git_stdout(cwd, &["var", "GIT_AUTHOR_IDENT"])
    }

    fn init_repo(&self, name: &str) -> PathBuf {
        let repo = self.root.join(name);
        fs::create_dir_all(&repo).unwrap();
        self.git_ok(&repo, &["init", "-q"]);
        repo
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches(['\r', '\n'])
        .to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

fn assert_success(label: &str, output: &Output) {
    assert!(
        output.status.success(),
        "{label} failed with {:?}\nstdout:\n{}\nstderr:\n{}",
        output.status.code(),
        stdout(output),
        stderr(output)
    );
}

fn assert_failure(label: &str, output: &Output) -> String {
    assert!(
        !output.status.success(),
        "{label} unexpectedly succeeded\nstdout:\n{}\nstderr:\n{}",
        stdout(output),
        stderr(output)
    );
    stderr(output)
}

fn toml_value(path: &Path) -> toml::Value {
    toml::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn public_path(private: &Path) -> PathBuf {
    PathBuf::from(format!("{}.pub", private.display()))
}

fn make_external_key(path: &Path) {
    let status = Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-f"])
        .arg(path)
        .args(["-N", "", "-C", "external@example.com"])
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn add_generates_a_key_but_does_not_activate() {
    let sandbox = Sandbox::new();
    let output = sandbox.add("work", "Work User", "work@example.com");
    let text = stdout(&output);
    assert!(text.contains("ssh-ed25519"));
    assert!(text.contains("gitid switch work"));

    let key = sandbox.generated_key("work");
    assert!(key.is_file());
    let public = fs::read_to_string(public_path(&key)).unwrap();
    assert!(public.starts_with("ssh-ed25519 "));
    assert!(!sandbox.active_file().exists());
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Original User <original@example.com> "));

    let config = toml_value(&sandbox.config_file());
    assert_eq!(config["profiles"][0]["id"].as_str(), Some("work"));
    assert_eq!(config["profiles"][0]["managed_key"].as_bool(), Some(true));
    assert!(config.get("active").is_none());

    #[cfg(unix)]
    {
        assert_eq!(mode(&key), 0o600);
        assert_eq!(mode(&sandbox.config_dir), 0o700);
        assert_eq!(mode(&sandbox.config_file()), 0o600);
    }

    let list = stdout(&sandbox.ok(&["list"]));
    assert!(list.contains("work"));
    assert!(!list.lines().any(|line| line.starts_with('*')));
}

#[test]
fn switch_updates_effective_identity_and_off_restores_bytes() {
    let sandbox = Sandbox::new();
    let baseline = fs::read(&sandbox.gitconfig).unwrap();
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.add("personal", "Personal User", "personal@example.com");

    let switched = sandbox.switch("work");
    assert!(stdout(&switched).contains("已切换到身份 `work`"));
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Work User <work@example.com> "));

    let active_path = sandbox.active_file();
    let active_text = fs::read_to_string(&active_path).unwrap();
    assert!(active_text.contains("[user]"));
    assert!(active_text.contains("[core]"));
    let expected_ssh = ssh_command_for(&sandbox.generated_key("work")).unwrap();
    assert_eq!(
        sandbox.git_stdout(
            &sandbox.plain,
            &[
                "config",
                "--global",
                "--includes",
                "--get",
                "core.sshCommand"
            ]
        ),
        expected_ssh
    );
    // `--global` 读取默认不展开 include：主配置原值不变，生效值来自 included 文件。
    assert_eq!(
        sandbox.git_stdout(
            &sandbox.plain,
            &["config", "--global", "--get", "user.name"]
        ),
        "Original User"
    );
    let includes = sandbox.git_stdout(
        &sandbox.plain,
        &["config", "--global", "--get-all", "include.path"],
    );
    assert_eq!(includes, git_config_path_text(&active_path).unwrap());

    sandbox.switch("personal");
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Personal User <personal@example.com> "));
    let includes_after_switch = sandbox.git_stdout(
        &sandbox.plain,
        &["config", "--global", "--get-all", "include.path"],
    );
    assert_eq!(includes_after_switch.lines().count(), 1);
    assert!(fs::read_to_string(&active_path)
        .unwrap()
        .contains("Personal User"));

    sandbox.switch("work");
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Work User <work@example.com> "));
    let backups = fs::read_dir(sandbox.config_dir.join("backups"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("gitconfig.")
        })
        .count();
    assert_eq!(backups, 1, "只有首次修改主 Git 配置时才应写备份");

    let off = sandbox.ok(&["off"]);
    assert!(stdout(&off).contains("已关闭 gitid"));
    assert_eq!(fs::read(&sandbox.gitconfig).unwrap(), baseline);
    assert!(!active_path.exists());
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Original User <original@example.com> "));
    let config = toml_value(&sandbox.config_file());
    assert!(config.get("active").is_none());
    assert_eq!(config["profiles"].as_array().unwrap().len(), 2);

    let second_off = sandbox.ok(&["off"]);
    assert!(stdout(&second_off).contains("已经处于 off 状态"));
    assert_eq!(fs::read(&sandbox.gitconfig).unwrap(), baseline);
}

#[test]
fn switch_rejects_missing_key_without_any_changes() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    fs::remove_file(sandbox.generated_key("work")).unwrap();
    let gitconfig_before = fs::read(&sandbox.gitconfig).unwrap();
    let config_before = fs::read(sandbox.config_file()).unwrap();

    let output = sandbox.run(&["switch", "work"]);
    let error = assert_failure("switch with missing key", &output);
    assert!(error.contains("私钥不存在"));
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(fs::read(&sandbox.gitconfig).unwrap(), gitconfig_before);
    assert_eq!(fs::read(sandbox.config_file()).unwrap(), config_before);
    assert!(!sandbox.active_file().exists());
    assert!(!sandbox.config_dir.join("backups").exists());
}

#[test]
fn invalid_and_duplicate_adds_are_rejected() {
    let sandbox = Sandbox::new();
    for args in [
        vec!["add", "bad/id", "--name", "A", "--email", "a@example.com"],
        vec!["add", "work", "--name", "A", "--email", "not-an-email"],
        vec!["add", "work", "--name", "A", "--email", "a @example.com"],
    ] {
        let output = sandbox.run(&args);
        assert_eq!(output.status.code(), Some(2));
        assert_failure("invalid add", &output);
    }
    assert!(!sandbox.config_dir.exists());

    sandbox.add("work", "Work User", "work@example.com");
    let output = sandbox.run(&[
        "add",
        "work",
        "--name",
        "Other",
        "--email",
        "other@example.com",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(assert_failure("duplicate add", &output).contains("已存在"));
    let config = toml_value(&sandbox.config_file());
    assert_eq!(config["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(config["profiles"][0]["name"].as_str(), Some("Work User"));
}

#[test]
fn remove_protects_active_and_generated_keys() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.add("personal", "Personal User", "personal@example.com");
    sandbox.switch("work");
    let work_key = sandbox.generated_key("work");

    let output = sandbox.run(&["remove", "work"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(assert_failure("remove active", &output).contains("正在生效"));
    assert!(work_key.exists());
    assert_eq!(
        toml_value(&sandbox.config_file())["profiles"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    sandbox.ok(&["off"]);
    let removed = sandbox.ok(&["remove", "work", "--purge-key"]);
    assert!(stdout(&removed).contains("已删除 gitid 生成的密钥对"));
    assert!(!work_key.exists());
    assert!(!public_path(&work_key).exists());
    let remaining = toml_value(&sandbox.config_file());
    assert_eq!(remaining["profiles"].as_array().unwrap().len(), 1);
    assert_eq!(remaining["profiles"][0]["id"].as_str(), Some("personal"));

    let personal_key = sandbox.generated_key("personal");
    sandbox.ok(&["remove", "personal"]);
    assert!(personal_key.is_file());
    assert!(!toml_value(&sandbox.config_file())["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|profile| profile["id"].as_str() == Some("personal")));
}

#[test]
fn imported_key_is_never_deleted_by_purge() {
    let sandbox = Sandbox::new();
    let external = sandbox.root.join("external key");
    make_external_key(&external);
    let external_text = external.to_str().unwrap();
    sandbox.ok(&[
        "add",
        "external",
        "--name",
        "External User",
        "--email",
        "external@example.com",
        "--key",
        external_text,
    ]);
    let config = toml_value(&sandbox.config_file());
    assert_eq!(config["profiles"][0]["managed_key"].as_bool(), Some(false));

    let removed = sandbox.ok(&["remove", "external", "--purge-key"]);
    assert!(stdout(&removed).contains("外部密钥"));
    assert!(external.is_file());
    assert!(public_path(&external).is_file());
    assert!(!toml_value(&sandbox.config_file())["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|profile| profile["id"].as_str() == Some("external")));
}

#[test]
fn preexisting_include_that_breaks_override_is_rolled_back() {
    let sandbox = Sandbox::new();
    let other = sandbox.root.join("other.gitconfig");
    fs::write(&other, "[core]\n\tpager = cat\n").unwrap();
    let preceding = format!(
        "[include]\n\tpath = {}\n[user]\n\tname = Original User\n\temail = original@example.com\n",
        git_config_path_text(&other).unwrap()
    );
    fs::write(&sandbox.gitconfig, &preceding).unwrap();
    sandbox.add("work", "Work User", "work@example.com");
    let gitconfig_before = fs::read(&sandbox.gitconfig).unwrap();

    let output = sandbox.run(&["switch", "work"]);
    let error = assert_failure("switch with earlier include", &output);
    assert!(error.contains("切换失败"), "{error}");
    assert!(error.contains("已恢复"), "{error}");
    assert_eq!(fs::read(&sandbox.gitconfig).unwrap(), gitconfig_before);
    assert!(!sandbox.active_file().exists());
    assert!(toml_value(&sandbox.config_file()).get("active").is_none());
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Original User <original@example.com> "));
}

#[test]
fn no_key_profile_omits_core_and_current_warns() {
    let sandbox = Sandbox::new();
    sandbox.ok(&[
        "add",
        "plain",
        "--name",
        "Plain User",
        "--email",
        "plain@example.com",
        "--no-key",
    ]);
    sandbox.switch("plain");
    let active = fs::read_to_string(sandbox.active_file()).unwrap();
    assert!(active.contains("[user]"));
    assert!(!active.contains("[core]"));
    assert!(!active.contains("sshCommand"));
    assert_eq!(
        sandbox
            .git_output(
                &sandbox.plain,
                &[
                    "config",
                    "--global",
                    "--includes",
                    "--get",
                    "core.sshCommand"
                ]
            )
            .status
            .code(),
        Some(1)
    );

    let list = stdout(&sandbox.ok(&["list"]));
    assert!(list.lines().any(|line| line.starts_with("*\tplain\t")));
    let current = sandbox.ok(&["current"]);
    assert!(stdout(&current).contains("当前身份: plain (Plain User <plain@example.com>)"));
    assert!(stderr(&current).contains("未管理 SSH 密钥"));
}

#[test]
fn current_warns_about_local_overrides_and_https_remotes() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.switch("work");
    let repo = sandbox.init_repo("repo");
    sandbox.git_ok(&repo, &["config", "user.name", "Local Override"]);
    sandbox.git_ok(
        &repo,
        &[
            "remote",
            "add",
            "origin",
            "https://example.invalid/team/repo.git",
        ],
    );

    let output = sandbox.ok_in(&repo, &["current"]);
    let out = stdout(&output);
    let err = stderr(&output);
    assert!(out.contains("Git 全局署名: Work User <work@example.com>"));
    assert!(out.contains("Local Override <work@example.com>"));
    assert!(err.contains("local 覆盖"), "{err}");
    assert!(err.contains("user.name"), "{err}");
    assert!(err.contains("HTTP(S)"), "{err}");
    assert!(err.contains("remote.origin.url"), "{err}");
}

#[test]
fn current_warns_when_later_global_config_overrides_gitid() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.switch("work");

    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(&sandbox.gitconfig)
        .unwrap();
    use std::io::Write;
    writeln!(
        file,
        "[user]\n\tname = Manual Override\n\temail = work@example.com"
    )
    .unwrap();

    let current = sandbox.ok(&["current"]);
    assert!(stderr(&current).contains("全局生效署名与 `work` 不一致"));
    assert!(stdout(&current).contains("Manual Override <work@example.com>"));
}

#[test]
fn paths_with_spaces_and_single_quotes_work_end_to_end() {
    let sandbox = Sandbox::with_layout("home with 'space", "config with 'space");
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.switch("work");
    let key = sandbox.generated_key("work");
    assert!(key.is_file());
    let command = sandbox.git_stdout(
        &sandbox.plain,
        &[
            "config",
            "--global",
            "--includes",
            "--get",
            "core.sshCommand",
        ],
    );
    assert!(command.contains("IdentitiesOnly=yes"));
    assert!(command.contains("IdentityAgent=none"));

    #[cfg(unix)]
    {
        let shell_line = format!("{command} -F /dev/null -G github.com");
        let output = Command::new("sh")
            .args(["-c", &shell_line])
            .env("HOME", &sandbox.home)
            .output()
            .unwrap();
        assert_success("sh -c core.sshCommand -G", &output);
        assert!(
            stdout(&output).contains(key.to_str().unwrap()),
            "ssh -G did not list the quoted key path:\n{}\n{}",
            stdout(&output),
            stderr(&output)
        );
    }
}

#[test]
fn backups_are_private_and_capped_at_ten() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    for _ in 0..7 {
        sandbox.switch("work");
        sandbox.ok(&["off"]);
    }
    let backups_dir = sandbox.config_dir.join("backups");
    let mut backups: Vec<PathBuf> = fs::read_dir(&backups_dir)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("gitconfig."))
        })
        .collect();
    backups.sort();
    assert_eq!(backups.len(), 10);
    #[cfg(unix)]
    for backup in &backups {
        assert_eq!(mode(backup), 0o600, "{}", backup.display());
    }
}

#[test]
fn off_removes_a_global_gitconfig_that_gitid_created() {
    let sandbox = Sandbox::with_gitconfig_discovery();
    fs::remove_file(&sandbox.gitconfig).unwrap();
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.switch("work");
    assert!(sandbox.gitconfig.is_file());
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Work User <work@example.com> "));

    sandbox.ok(&["off"]);
    assert!(!sandbox.gitconfig.exists());
    let config = toml_value(&sandbox.config_file());
    assert!(config.get("active").is_none());
    assert!(config.get("gitconfig_created").is_none());
}

#[test]
fn purge_preserves_a_managed_key_that_another_profile_still_uses() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    let key = sandbox.generated_key("work");
    let alias = sandbox.root.join("shared key alias");
    fs::hard_link(&key, &alias).unwrap();
    sandbox.ok(&[
        "add",
        "reuse",
        "--name",
        "Reuse User",
        "--email",
        "reuse@example.com",
        "--key",
        alias.to_str().unwrap(),
    ]);
    sandbox.switch("reuse");

    let removed = sandbox.ok(&["remove", "work", "--purge-key"]);
    let text = stdout(&removed);
    assert!(text.contains("已保留"), "{text}");
    assert!(text.contains("reuse"), "{text}");
    assert!(key.is_file());
    assert!(alias.is_file());
    assert!(public_path(&key).is_file());
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Reuse User <reuse@example.com> "));
}

#[cfg(unix)]
#[test]
fn rollback_and_off_preserve_a_symlinked_global_gitconfig() {
    use std::os::unix::fs::symlink;

    let sandbox = Sandbox::new();
    let target = sandbox.root.join("dotfiles-gitconfig");
    let other = sandbox.root.join("other.gitconfig");
    fs::write(&other, "[core]\n\tpager = cat\n").unwrap();
    let conflict = format!(
        "[include]\n\tpath = {}\n[user]\n\tname = Original User\n\temail = original@example.com\n",
        git_config_path_text(&other).unwrap()
    );
    fs::write(&target, &conflict).unwrap();
    fs::remove_file(&sandbox.gitconfig).unwrap();
    symlink(&target, &sandbox.gitconfig).unwrap();
    sandbox.add("work", "Work User", "work@example.com");
    let before = fs::read(&target).unwrap();

    let output = sandbox.run(&["switch", "work"]);
    let error = assert_failure("switch through a conflicting symlink", &output);
    assert!(error.contains("切换失败"), "{error}");
    assert!(fs::symlink_metadata(&sandbox.gitconfig)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(&sandbox.gitconfig).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), before);
    assert!(!sandbox.active_file().exists());

    fs::write(&target, BASE_GITCONFIG).unwrap();
    let baseline = fs::read(&target).unwrap();
    sandbox.switch("work");
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Work User <work@example.com> "));
    assert!(fs::symlink_metadata(&sandbox.gitconfig)
        .unwrap()
        .file_type()
        .is_symlink());

    sandbox.ok(&["off"]);
    assert!(fs::symlink_metadata(&sandbox.gitconfig)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(fs::read_link(&sandbox.gitconfig).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), baseline);
}

#[test]
fn backup_pruning_ignores_foreign_files_and_protects_the_current_backup() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    let backups_dir = sandbox.config_dir.join("backups");
    fs::create_dir_all(&backups_dir).unwrap();
    let future = std::time::SystemTime::now() + std::time::Duration::from_secs(60 * 60 * 24 * 365);
    for index in 0..10 {
        let path = backups_dir.join(format!("gitconfig.99999999999999999999.{index:02}"));
        fs::write(&path, "future clock backup").unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(future)
            .unwrap();
    }
    let foreign = backups_dir.join("gitconfig.000-user-file");
    fs::write(&foreign, "keep me").unwrap();
    let original = fs::read(&sandbox.gitconfig).unwrap();

    let output = sandbox.switch("work");
    let text = stdout(&output);
    let marker = "已备份原 Git 全局配置到 ";
    let backup_path = text
        .split_once(marker)
        .unwrap_or_else(|| panic!("no backup path in output: {text}"))
        .1
        .split('。')
        .next()
        .unwrap();
    let backup_path = Path::new(backup_path);
    assert!(backup_path.is_file(), "new backup was pruned: {text}");
    assert_eq!(fs::read(backup_path).unwrap(), original);
    assert!(foreign.is_file());
    let regular_count = fs::read_dir(&backups_dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .count();
    assert_eq!(regular_count, 11, "10 backups plus the unrelated file");
}

#[cfg(windows)]
#[test]
fn windows_appdata_only_global_config_is_found_rolled_back_and_restored() {
    let mut sandbox = Sandbox::with_gitconfig_discovery();
    sandbox.xdg_config_home = None;
    fs::remove_file(&sandbox.gitconfig).unwrap();
    let appdata_config = sandbox.appdata.join("Git").join("config");
    fs::create_dir_all(appdata_config.parent().unwrap()).unwrap();
    let other = sandbox.root.join("other.gitconfig");
    fs::write(&other, "[core]\n\tpager = cat\n").unwrap();
    let conflict = format!(
        "[include]\n\tpath = {}\n[user]\n\tname = Original User\n\temail = original@example.com\n",
        git_config_path_text(&other).unwrap()
    );
    fs::write(&appdata_config, &conflict).unwrap();
    sandbox.add("work", "Work User", "work@example.com");
    let before = fs::read(&appdata_config).unwrap();

    let output = sandbox.run(&["switch", "work"]);
    let error = assert_failure("switch with AppData config conflict", &output);
    assert!(error.contains("切换失败"), "{error}");
    assert_eq!(fs::read(&appdata_config).unwrap(), before);
    assert!(!sandbox.gitconfig.exists());
    assert!(!sandbox.active_file().exists());

    fs::write(&appdata_config, BASE_GITCONFIG).unwrap();
    let baseline = fs::read(&appdata_config).unwrap();
    sandbox.switch("work");
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Work User <work@example.com> "));
    assert!(!sandbox.gitconfig.exists());
    let includes = sandbox.git_stdout(
        &sandbox.plain,
        &["config", "--global", "--get-all", "include.path"],
    );
    assert_eq!(
        includes,
        git_config_path_text(&sandbox.active_file()).unwrap()
    );

    sandbox.ok(&["off"]);
    assert_eq!(fs::read(&appdata_config).unwrap(), baseline);
    assert!(!sandbox.gitconfig.exists());
}

#[cfg(windows)]
#[test]
fn windows_off_removes_a_legacy_backslash_include_path() {
    let sandbox = Sandbox::new();
    sandbox.add("work", "Work User", "work@example.com");
    sandbox.switch("work");
    let active = sandbox.active_file();
    let normalized = git_config_path_text(&active).unwrap();
    let raw = active.to_str().unwrap().to_string();
    assert_ne!(raw, normalized, "Windows raw paths should use backslashes");

    // 模拟旧版本 gitid 写入的原始反斜杠 include.path。
    sandbox.git_ok(
        &sandbox.plain,
        &[
            "config",
            "--global",
            "--unset-all",
            "--fixed-value",
            "include.path",
            &normalized,
        ],
    );
    sandbox.git_ok(
        &sandbox.plain,
        &["config", "--global", "--add", "include.path", &raw],
    );
    let includes = sandbox.git_stdout(
        &sandbox.plain,
        &["config", "--global", "--get-all", "include.path"],
    );
    assert_eq!(includes, raw);

    sandbox.ok(&["off"]);
    let remaining = sandbox.git_output(
        &sandbox.plain,
        &["config", "--global", "--get-all", "include.path"],
    );
    assert_eq!(remaining.status.code(), Some(1));
    assert!(!active.exists());
    assert!(toml_value(&sandbox.config_file()).get("active").is_none());
    assert!(sandbox
        .var(&sandbox.plain)
        .starts_with("Original User <original@example.com> "));
}
