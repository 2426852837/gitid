use anyhow::{anyhow, Context, Result};

use crate::config::Config;
use crate::error::usage;
use crate::fsutil;
use crate::git;
use crate::gitconfig::{self, GitconfigBackup};
use crate::paths::Paths;
use crate::profile::Profile;

pub fn run(paths: &Paths, id: &str) -> Result<()> {
    let mut config = Config::load(paths)?;
    let Some(profile) = config
        .profiles
        .iter()
        .find(|profile| profile.id == id)
        .cloned()
    else {
        return usage(format!(
            "找不到身份 `{id}`。请先运行 `gitid add {id} --name <NAME> --email <EMAIL>` 或 `gitid list` 查看已有身份。"
        ));
    };

    if let Some(key) = &profile.ssh_key {
        if !key.is_file() {
            return usage(format!(
                "身份 `{}` 的私钥不存在：{}。未修改任何配置；请恢复该文件，或重新添加/删除该身份。",
                profile.id,
                key.display()
            ));
        }
    }

    let active_file = paths.active_file.clone();
    let active_text = crate::paths::git_config_path_text(&active_file)?;
    let old_active = fsutil::read_optional(&active_file)?;
    let had_include = git::global_has_include(&active_file)?;

    // 只有即将改动主 Git 配置时才需要落盘备份。
    let backup = if had_include {
        None
    } else {
        Some(gitconfig::backup_global_config(paths)?)
    };

    let mut wrote_active = false;
    let rendered = gitconfig::render_active(&profile)?;
    let result = (|| -> Result<()> {
        fsutil::atomic_write(&active_file, rendered.as_bytes(), 0o600)
            .with_context(|| format!("无法写入生效配置 {}", active_file.display()))?;
        wrote_active = true;
        if !had_include {
            git::add_global("include.path", &active_text)
                .context("无法把 gitid 的 include.path 挂载到 Git 全局配置")?;
        }
        gitconfig::verify_global_profile(&profile).context("Git 全局生效值与目标身份不一致")?;
        if !had_include && backup.as_ref().is_some_and(|backup| !backup.existed()) {
            config.gitconfig_created = true;
        }
        config.active = Some(profile.id.clone());
        config.save(paths)?;
        Ok(())
    })();

    if let Err(err) = result {
        let mut rollback_errors = Vec::new();
        if let Some(backup) = &backup {
            if let Err(rollback_err) = restore_main(backup) {
                rollback_errors.push(format!("恢复 Git 全局配置：{rollback_err:#}"));
            }
        }
        if wrote_active {
            if let Err(rollback_err) =
                fsutil::restore_optional_file(&active_file, old_active.as_deref(), 0o600)
            {
                rollback_errors.push(format!("恢复生效配置：{rollback_err:#}"));
            }
        }

        if rollback_errors.is_empty() {
            let backup_hint = backup
                .as_ref()
                .and_then(|backup| backup.backup_path.as_ref())
                .map(|path| format!("原 Git 全局配置备份：{}。", path.display()))
                .unwrap_or_default();
            return Err(err.context(format!(
                "切换失败，已恢复到切换前的状态。{backup_hint}如果错误是生效值被其它配置覆盖，请检查 Git 全局配置中已有 [include] 段或后续 user/core 配置的位置；将 gitid 的 include 放在最后再试。"
            )));
        }
        let backup_hint = backup
            .as_ref()
            .and_then(|backup| backup.backup_path.as_ref())
            .map(|path| format!("原 Git 全局配置备份：{}。", path.display()))
            .unwrap_or_default();
        return Err(anyhow!(
            "切换失败：{err:#}；并且回滚未完全成功：{}。{backup_hint}",
            rollback_errors.join("；")
        ));
    }

    print_success(&profile, &backup);
    let context = super::repo_context_lossy();
    super::print_repo_warnings(&context);
    Ok(())
}

fn restore_main(backup: &GitconfigBackup) -> Result<()> {
    backup
        .restore()
        .with_context(|| format!("无法从备份恢复 Git 全局配置 {}", backup.main_path.display()))
}

fn print_success(profile: &Profile, backup: &Option<GitconfigBackup>) {
    println!(
        "已切换到身份 `{}`：{} <{}>。",
        profile.id, profile.name, profile.email
    );
    match &profile.ssh_key {
        Some(key) => {
            println!("SSH 私钥: {}（compat 模式）", key.display());
            println!(
                "提示: 如果 SSH 配置在主机规则中显式指定了 IdentityFile，兼容模式仍可能尝试该密钥；请用 `ssh -T git@github.com` 等命令确认实际账号。"
            );
        }
        None => {
            println!("SSH 密钥: 该身份未配置密钥，推送认证仍由现有 SSH 配置/agent 决定。");
        }
    }
    if let Some(backup) = backup {
        if let Some(path) = &backup.backup_path {
            println!("已备份原 Git 全局配置到 {}。", path.display());
        }
    }
}
