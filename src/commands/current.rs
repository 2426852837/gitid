use anyhow::Result;

use crate::config::Config;
use crate::git;
use crate::gitconfig;
use crate::paths::Paths;

pub fn run(paths: &Paths) -> Result<()> {
    let config = Config::load(paths)?;
    let active_profile = match config.active.as_deref() {
        Some(id) => {
            let profile = config.profile(id);
            if profile.is_none() {
                eprintln!(
                    "警告: 身份库 active = `{id}`，但身份列表中找不到该身份；请重新 switch 或检查身份库。"
                );
            }
            profile
        }
        None => None,
    };

    if let Some(profile) = active_profile {
        println!(
            "当前身份: {} ({} <{}>)",
            profile.id, profile.name, profile.email
        );
    } else if let Some(id) = config.active.as_deref() {
        println!("当前身份: 记录异常 (active = {id})");
    } else {
        println!("当前身份: 未接管");
    }

    let global_name = git::global_get_includes("user.name")?;
    let global_email = git::global_get_includes("user.email")?;
    let global_ssh = git::global_get_includes("core.sshCommand")?;
    println!(
        "Git 全局署名: {}",
        super::author_pair(global_name.as_deref(), global_email.as_deref())
    );
    println!(
        "Git 全局 SSH 命令: {}",
        global_ssh
            .as_deref()
            .unwrap_or("(未设置：将使用现有 SSH/agent 默认配置)")
    );

    let actual = match git::author_ident_raw() {
        Ok(value) => {
            println!("当前目录实际署名: {value}");
            Some(value)
        }
        Err(err) => {
            eprintln!("警告: 无法读取当前目录的实际署名：{err:#}");
            None
        }
    };

    let has_include = git::global_has_include(&paths.active_file)?;
    if config.active.is_none() && has_include {
        eprintln!(
            "警告: 身份库没有 active，但 Git 全局配置仍包含 gitid 的 include；请运行 `gitid switch <ID>` 或 `gitid off`。"
        );
    }

    if let Some(profile) = active_profile {
        let name_ok = global_name.as_deref() == Some(profile.name.as_str());
        let email_ok = global_email.as_deref() == Some(profile.email.as_str());
        if !name_ok || !email_ok {
            eprintln!(
                "警告: Git 全局生效署名与 `{}` 不一致；可能有其它 Git 全局配置覆盖了 include，或身份库已过期。请重新 switch，或运行 off 后再检查。",
                profile.id
            );
        }
        if let Some(key) = &profile.ssh_key {
            let expected = gitconfig::ssh_command_for(key)?;
            if global_ssh.as_deref() != Some(expected.as_str()) {
                eprintln!(
                    "警告: Git 全局生效 SSH 命令与 `{}` 不一致；可能有其它 Git 全局配置覆盖了 include。",
                    profile.id
                );
            }
            if !key.is_file() {
                eprintln!(
                    "警告: 身份 `{}` 的私钥文件不存在：{}",
                    profile.id,
                    key.display()
                );
            }
        } else {
            eprintln!(
                "提示: 身份 `{}` 未管理 SSH 密钥，推送认证仍由现有 SSH 配置/agent 决定。",
                profile.id
            );
        }

        if let Some(actual) = &actual {
            let expected_prefix = format!("{} <{}> ", profile.name, profile.email);
            if !actual.starts_with(&expected_prefix) {
                eprintln!(
                    "警告: 当前目录的实际 Git 署名与 `{}` 不一致；可能有仓库级 local 覆盖或 GIT_AUTHOR_* 环境变量。",
                    profile.id
                );
            }
        }
    }

    let context = super::repo_context_lossy();
    super::print_repo_warnings(&context);
    Ok(())
}
