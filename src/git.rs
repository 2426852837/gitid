use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{bail, Context, Result};

use crate::paths;

#[derive(Debug, Clone, Default)]
pub struct RepoContext {
    pub local_user_name: Option<String>,
    pub local_user_email: Option<String>,
    pub local_ssh_command: Option<String>,
    pub https_remotes: Vec<(String, String)>,
}

fn run(args: Vec<OsString>) -> Result<Output> {
    Command::new("git").args(&args).output().with_context(|| {
        format!(
            "无法执行 git（参数：{}）；请确认 Git 已安装并在 PATH 中",
            command_display(&args)
        )
    })
}

fn command_display(args: &[OsString]) -> String {
    args.iter()
        .map(|arg| arg.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

fn output_text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout)
        .trim_end_matches(['\r', '\n'])
        .to_string()
}

fn failure_message(args: &[OsString], output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    if stderr.is_empty() {
        format!(
            "git {} 失败（退出码 {:?}）",
            command_display(args),
            output.status.code()
        )
    } else {
        format!(
            "git {} 失败（退出码 {:?}）：\n{stderr}",
            command_display(args),
            output.status.code()
        )
    }
}

fn checked(args: Vec<OsString>) -> Result<String> {
    let output = run(args.clone())?;
    if !output.status.success() {
        bail!(failure_message(&args, &output));
    }
    Ok(output_text(&output))
}

fn optional(args: Vec<OsString>) -> Result<Option<String>> {
    let output = run(args.clone())?;
    if output.status.success() {
        return Ok(Some(output_text(&output)));
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(1) && stderr.trim().is_empty() {
        return Ok(None);
    }
    bail!(failure_message(&args, &output));
}

fn config_query(modes: &[&str], key: &str) -> Result<Option<String>> {
    let mut args = vec![OsString::from("config")];
    args.extend(modes.iter().map(OsString::from));
    args.push(OsString::from("--get"));
    args.push(OsString::from(key));
    optional(args)
}

/// 读取全局层配置并展开 include。
pub fn global_get_includes(key: &str) -> Result<Option<String>> {
    config_query(&["--global", "--includes"], key)
}

fn local_get(key: &str) -> Result<Option<String>> {
    config_query(&["--local"], key)
}

pub fn global_get_all(key: &str) -> Result<Vec<String>> {
    let args = vec![
        OsString::from("config"),
        OsString::from("--global"),
        OsString::from("--get-all"),
        OsString::from(key),
    ];
    let output = run(args.clone())?;
    if output.status.success() {
        let text = output_text(&output);
        if text.is_empty() {
            Ok(Vec::new())
        } else {
            Ok(text.lines().map(ToOwned::to_owned).collect())
        }
    } else if output.status.code() == Some(1)
        && String::from_utf8_lossy(&output.stderr).trim().is_empty()
    {
        Ok(Vec::new())
    } else {
        bail!(failure_message(&args, &output));
    }
}

pub fn add_global(key: &str, value: &str) -> Result<()> {
    checked(vec![
        OsString::from("config"),
        OsString::from("--global"),
        OsString::from("--add"),
        OsString::from(key),
        OsString::from(value),
    ])?;
    Ok(())
}

pub fn unset_all_global_fixed(key: &str, value: &str) -> Result<()> {
    checked(vec![
        OsString::from("config"),
        OsString::from("--global"),
        OsString::from("--unset-all"),
        OsString::from("--fixed-value"),
        OsString::from(key),
        OsString::from(value),
    ])?;
    Ok(())
}

/// 返回全局配置中与 path 等价的所有实际 include.path 值（去重）。
pub fn global_include_values_for(path: &Path) -> Result<Vec<String>> {
    let variants = paths::git_config_path_variants(path)?;
    let mut matched = Vec::new();
    for value in global_get_all("include.path")? {
        if variants.contains(&value) && !matched.contains(&value) {
            matched.push(value);
        }
    }
    Ok(matched)
}

pub fn global_has_include(path: &Path) -> Result<bool> {
    Ok(!global_include_values_for(path)?.is_empty())
}

/// Ask Git which global file it actually reads. This avoids assuming that
/// `HOME` (used by Git for Windows/Git Bash) and `USERPROFILE` (used by the
/// home crate) point at the same file.
pub fn global_config_origin() -> Result<Option<PathBuf>> {
    let args = vec![
        OsString::from("config"),
        OsString::from("--global"),
        OsString::from("--show-origin"),
        OsString::from("--name-only"),
        OsString::from("--null"),
        OsString::from("--list"),
    ];
    let output = run(args.clone())?;
    if !output.status.success() {
        bail!(failure_message(&args, &output));
    }
    let mut origin = None;
    for field in output.stdout.split(|byte| *byte == 0) {
        let field = String::from_utf8_lossy(field);
        if let Some(path) = field.strip_prefix("file:") {
            if !path.is_empty() {
                origin = Some(PathBuf::from(path));
            }
        }
    }
    Ok(origin)
}

/// 让 Git 自己展开 `~`，从而取得 Git 实际使用的 HOME。
///
/// Windows 的 home crate 使用 USERPROFILE，而 Git for Windows 使用 HOME；
/// 两者可能不同。不能把二者当成同一个路径来备份或回滚全局配置。
pub fn home_dir() -> Result<PathBuf> {
    let args = vec![
        OsString::from("-c"),
        OsString::from("gitidprobe.home=~"),
        OsString::from("config"),
        OsString::from("--type=path"),
        OsString::from("--get"),
        OsString::from("gitidprobe.home"),
    ];
    let output = run(args.clone())?;
    if !output.status.success() {
        bail!(failure_message(&args, &output));
    }
    let value = output_text(&output);
    if value.is_empty() {
        bail!("git 返回了空的 HOME 路径");
    }
    paths::absolute_path(Path::new(&value))
}

pub fn author_ident_raw() -> Result<String> {
    checked(vec![
        OsString::from("var"),
        OsString::from("GIT_AUTHOR_IDENT"),
    ])
}

fn local_https_remotes() -> Result<Vec<(String, String)>> {
    let args = vec![
        OsString::from("config"),
        OsString::from("--local"),
        OsString::from("--get-regexp"),
        OsString::from(r"^remote\..*\.(url|pushurl)$"),
    ];
    let output = run(args.clone())?;
    if !output.status.success() {
        if output.status.code() == Some(1)
            && String::from_utf8_lossy(&output.stderr).trim().is_empty()
        {
            return Ok(Vec::new());
        }
        bail!(failure_message(&args, &output));
    }

    let mut result = Vec::new();
    for line in output_text(&output).lines() {
        let Some((key, value)) = line.split_once(char::is_whitespace) else {
            continue;
        };
        let lower = value.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://") {
            result.push((key.to_string(), value.to_string()));
        }
    }
    Ok(result)
}

/// 只检查当前目录所在的仓库；不会扫描磁盘上的其它仓库。
pub fn repo_context() -> Result<Option<RepoContext>> {
    let output = run(vec![
        OsString::from("rev-parse"),
        OsString::from("--is-inside-work-tree"),
    ])?;
    if !output.status.success() || output_text(&output) != "true" {
        return Ok(None);
    }
    Ok(Some(RepoContext {
        local_user_name: local_get("user.name")?,
        local_user_email: local_get("user.email")?,
        local_ssh_command: local_get("core.sshCommand")?,
        https_remotes: local_https_remotes()?,
    }))
}
