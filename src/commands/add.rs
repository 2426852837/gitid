use std::fs;

use crate::cli::AddArgs;
use crate::config::Config;
use crate::error::{usage, UsageError};
use crate::paths::Paths;
use crate::profile::{validate_fields, validate_id, Profile};
use crate::sshkey;

pub fn run(paths: &Paths, args: &AddArgs) -> anyhow::Result<()> {
    validate_id(&args.id).map_err(UsageError)?;
    let name = args.name.trim().to_string();
    let email = args.email.trim().to_string();
    validate_fields(&name, &email).map_err(UsageError)?;

    let mut config = Config::load(paths)?;
    if config.profiles.iter().any(|profile| profile.id == args.id) {
        return usage(format!(
            "身份 `{}` 已存在。请换一个 ID，或先运行 `gitid remove {}`。",
            args.id, args.id
        ));
    }

    let (ssh_key, managed_key, generated_cleanup) = if args.no_key {
        (None, false, None)
    } else if let Some(input) = &args.key {
        let key = paths.resolve_input_path(input)?;
        let metadata = fs::metadata(&key).map_err(|err| {
            UsageError(format!(
                "无法使用 --key 指定的私钥 {}：{err}。请检查路径是否存在。",
                key.display()
            ))
        })?;
        if !metadata.is_file() {
            return usage(format!("--key 指定的路径不是文件：{}", key.display()));
        }
        if key.to_str().is_none() {
            return usage(format!("私钥路径不是有效的 Unicode：{}", key.display()));
        }
        sshkey::warn_if_permissions_too_open(&key);
        (Some(key), false, None)
    } else {
        let key = sshkey::generated_key_path(paths, &args.id);
        let public = sshkey::public_key_path(&key);
        if fs::symlink_metadata(&key).is_ok() || fs::symlink_metadata(&public).is_ok() {
            return usage(format!(
                "目标密钥文件已存在：{}。为防覆盖，请换一个 ID，或用 --key 复用已有私钥，或使用 --no-key。",
                key.display()
            ));
        }
        sshkey::generate(&key, &email)?;
        (Some(key.clone()), true, Some(key))
    };

    let profile = Profile {
        id: args.id.clone(),
        name,
        email,
        ssh_key,
        managed_key,
    };
    profile.validate().map_err(UsageError)?;
    config.profiles.push(profile.clone());

    if let Err(err) = config.save(paths) {
        if let Some(key) = generated_cleanup {
            if let Err(cleanup_err) = sshkey::remove_key_pair(&key) {
                eprintln!(
                    "警告: 身份写入失败，且清理刚生成的密钥失败：{cleanup_err:#}。请手动检查 {}",
                    key.display()
                );
            }
        }
        return Err(err);
    }

    println!(
        "已添加身份 `{}`（{} <{}>）。它尚未生效。",
        profile.id, profile.name, profile.email
    );

    match (&profile.ssh_key, profile.managed_key) {
        (Some(key), _) => {
            println!("请将下面的公钥添加到对应 Git 托管账号的 SSH Keys：");
            match sshkey::public_key_text(key) {
                Ok(Some(public)) => println!("{public}"),
                Ok(None) => eprintln!(
                    "未能读取公钥文件 {}；请手动确认该密钥的公钥。",
                    sshkey::public_key_path(key).display()
                ),
                Err(err) => eprintln!("警告: 身份已添加，但读取公钥失败：{err:#}"),
            }
            println!(
                "在公钥上传并生效前，用该身份推送会被拒绝。确认后运行 `gitid switch {}`。",
                profile.id
            );
        }
        (None, _) => {
            println!(
                "未关联 SSH 密钥；该身份的推送认证不由 gitid 管理。确认后运行 `gitid switch {}`。",
                profile.id
            );
        }
    }
    if profile.ssh_key.is_some() && !profile.managed_key {
        println!("该身份复用已有私钥；gitid 永不删除由 --key 引入的外部密钥。");
    }
    Ok(())
}
