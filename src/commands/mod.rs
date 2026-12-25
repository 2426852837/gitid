mod add;
mod current;
mod list;
mod off;
mod remove;
mod switch;

use crate::cli::{Cli, Command};
use crate::git::{self, RepoContext};
use crate::paths::Paths;

pub fn run(cli: Cli, paths: &Paths) -> anyhow::Result<()> {
    match cli.command {
        Command::Add(args) => add::run(paths, &args),
        Command::List => list::run(paths),
        Command::Switch { id } => switch::run(paths, &id),
        Command::Current => current::run(paths),
        Command::Remove(args) => remove::run(paths, &args),
        Command::Off => off::run(paths),
    }
}

fn repo_context_lossy() -> Option<RepoContext> {
    match git::repo_context() {
        Ok(context) => context,
        Err(err) => {
            eprintln!("提示: 无法检查当前仓库的 local 配置：{err:#}");
            None
        }
    }
}

fn print_repo_warnings(context: &Option<RepoContext>) {
    let Some(context) = context else {
        return;
    };
    let mut overrides = Vec::new();
    if context.local_user_name.is_some() {
        overrides.push("user.name");
    }
    if context.local_user_email.is_some() {
        overrides.push("user.email");
    }
    if context.local_ssh_command.is_some() {
        overrides.push("core.sshCommand");
    }
    if !overrides.is_empty() {
        eprintln!(
            "警告: 当前仓库存在 local 覆盖（{}）；gitid 的全局切换不会覆盖它们。",
            overrides.join("、")
        );
    }
    for (key, _) in &context.https_remotes {
        eprintln!(
            "警告: 当前仓库的 {key} 使用 HTTP(S)；core.sshCommand 不会改变 HTTPS 认证，只影响提交署名。"
        );
    }
}

fn author_pair(name: Option<&str>, email: Option<&str>) -> String {
    match (name, email) {
        (Some(name), Some(email)) => format!("{name} <{email}>"),
        (Some(name), None) => format!("{name} <邮箱未设置>"),
        (None, Some(email)) => format!("<name 未设置> <{email}>"),
        (None, None) => "(未设置)".to_string(),
    }
}
