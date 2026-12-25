use std::fs;

use anyhow::{anyhow, Result};

use crate::config::Config;
use crate::fsutil;
use crate::git;
use crate::gitconfig;
use crate::paths::Paths;

pub fn run(paths: &Paths) -> Result<()> {
    let mut config = Config::load(paths)?;
    let active_file = paths.active_file.clone();
    let include_values = git::global_include_values_for(&active_file)?;
    let old_active = fsutil::read_optional(&active_file)?;
    let had_include = !include_values.is_empty();
    let had_active_flag = config.active.take();
    let had_created_flag = config.gitconfig_created;
    config.gitconfig_created = false;

    if !had_include && old_active.is_none() && had_active_flag.is_none() && !had_created_flag {
        println!("gitid 已经处于 off 状态。");
        return Ok(());
    }

    let backup = if had_include {
        Some(gitconfig::backup_global_config(paths)?)
    } else {
        None
    };
    let mut removed_active = false;
    let result = (|| -> Result<()> {
        if had_include {
            for value in &include_values {
                git::unset_all_global_fixed("include.path", value)
                    .map_err(|err| err.context("无法移除 gitid 的 include.path"))?;
            }
            if had_created_flag {
                let main_path = &backup
                    .as_ref()
                    .expect("had_include 时必然有 Git 全局配置备份")
                    .main_path;
                // 只删除 gitid 自己新建且现在仅剩空白的文件；用户新增的配置永不删除。
                if fs::read(main_path)
                    .map(|bytes| bytes.iter().all(u8::is_ascii_whitespace))
                    .unwrap_or(false)
                {
                    fsutil::remove_file_if_exists(main_path)?;
                }
            }
        }
        if old_active.is_some() {
            fsutil::remove_file_if_exists(&active_file)?;
            removed_active = true;
        }
        if had_active_flag.is_some() || had_created_flag {
            config.save(paths)?;
        }
        Ok(())
    })();

    if let Err(err) = result {
        let mut rollback_errors = Vec::new();
        if let Some(backup) = &backup {
            if let Err(rollback_err) = backup.restore() {
                rollback_errors.push(format!("恢复 Git 全局配置：{rollback_err:#}"));
            }
        }
        if removed_active {
            if let Err(rollback_err) =
                fsutil::restore_optional_file(&active_file, old_active.as_deref(), 0o600)
            {
                rollback_errors.push(format!("恢复生效配置：{rollback_err:#}"));
            }
        }
        if rollback_errors.is_empty() {
            return Err(err.context("gitid off 失败，已恢复到操作前的状态"));
        }
        return Err(anyhow!(
            "gitid off 失败：{err:#}；并且回滚未完全成功：{}",
            rollback_errors.join("；")
        ));
    }

    println!("已关闭 gitid：移除了 gitid 的 include、生效配置文件，并保留身份库。");
    let name = git::global_get_includes("user.name")?;
    let email = git::global_get_includes("user.email")?;
    println!(
        "当前 Git 全局署名: {}",
        super::author_pair(name.as_deref(), email.as_deref())
    );
    Ok(())
}
