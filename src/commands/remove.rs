use anyhow::Result;

use crate::cli::RemoveArgs;
use crate::config::Config;
use crate::error::usage;
use crate::paths::Paths;
use crate::sshkey;

pub fn run(paths: &Paths, args: &RemoveArgs) -> Result<()> {
    let mut config = Config::load(paths)?;
    let Some(position) = config
        .profiles
        .iter()
        .position(|profile| profile.id == args.id)
    else {
        return usage(format!("找不到身份 `{}`", args.id));
    };

    if config.active.as_deref() == Some(args.id.as_str()) {
        return usage(format!(
            "身份 `{}` 正在生效，不能直接删除。请先运行 `gitid off`，或 `gitid switch` 到其它身份后再删除。",
            args.id
        ));
    }

    let profile = config.profiles.remove(position);
    config.save(paths)?;
    println!("已从身份库删除 `{}`。", profile.id);

    if args.purge_key {
        match &profile.ssh_key {
            Some(key) if profile.managed_key => {
                let shared_with = config.profiles.iter().find(|other| {
                    other
                        .ssh_key
                        .as_deref()
                        .is_some_and(|other_key| sshkey::paths_same_file(key, other_key))
                });
                if let Some(other) = shared_with {
                    println!(
                        "仍有其它身份 `{}` 引用该密钥（包括链接/同一文件），已保留：{}",
                        other.id,
                        key.display()
                    );
                } else {
                    sshkey::remove_key_pair(key).map_err(|err| {
                        anyhow::anyhow!(
                            "身份记录已删除，但清理 gitid 生成的密钥失败：{err:#}。请手动检查 {}",
                            key.display()
                        )
                    })?;
                    println!("已删除 gitid 生成的密钥对：{}", key.display());
                    println!("其公钥也已从本地删除；如已上传到托管账号，请到账号设置中手动移除。");
                }
            }
            Some(key) => {
                println!(
                    "该身份使用通过 --key 引入的外部密钥，已保留：{}",
                    key.display()
                );
            }
            None => println!("该身份没有 SSH 密钥，无需清理。"),
        }
    }
    Ok(())
}
