use crate::config::Config;
use crate::paths::Paths;

pub fn run(paths: &Paths) -> anyhow::Result<()> {
    let config = Config::load(paths)?;
    if config.profiles.is_empty() {
        println!("尚未添加任何身份。");
        println!("可以先运行：gitid add <ID> --name <NAME> --email <EMAIL>");
        return Ok(());
    }

    println!("  启用\tID\t姓名\t邮箱\tSSH 密钥");
    for profile in &config.profiles {
        let active = if config.active.as_deref() == Some(profile.id.as_str()) {
            "*"
        } else {
            ""
        };
        let key = match &profile.ssh_key {
            Some(path) => {
                let text = path.display().to_string();
                if path.is_file() {
                    text
                } else {
                    format!("{text} (missing)")
                }
            }
            None => "(none)".to_string(),
        };
        println!(
            "{active}\t{}\t{}\t{}\t{key}",
            profile.id, profile.name, profile.email
        );
    }
    Ok(())
}
