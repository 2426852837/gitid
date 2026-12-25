use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "gitid",
    version,
    about = "在多套 Git 提交身份与 SSH 密钥之间全局切换",
    after_help = "身份仅在全局层生效；当前仓库的 local 配置、HTTPS remote 和 SSH 的显式 IdentityFile 优先级更高。"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// 添加一个 Git 身份（不会自动切换）
    Add(AddArgs),
    /// 列出身份
    List,
    /// 全局切换到指定身份
    Switch { id: String },
    /// 查看当前身份和实际生效状态
    Current,
    /// 从身份库删除身份；默认保留密钥
    Remove(RemoveArgs),
    /// 解除 gitid 的全局接管并恢复原始 Git 配置
    Off,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    /// 身份 ID，只能包含 ASCII 字母、数字、下划线和连字符
    pub id: String,
    /// Git 提交用户名
    #[arg(long, value_name = "NAME")]
    pub name: String,
    /// Git 提交邮箱
    #[arg(long, value_name = "EMAIL")]
    pub email: String,
    /// 复用已有私钥，不生成新密钥
    #[arg(long, value_name = "PATH", conflicts_with = "no_key")]
    pub key: Option<PathBuf>,
    /// 只记录身份，不关联 SSH 密钥
    #[arg(long)]
    pub no_key: bool,
}

#[derive(Debug, Args)]
pub struct RemoveArgs {
    pub id: String,
    /// 同时删除 gitid 生成的公私钥；通过 --key 引入的外部密钥永远不会被删除
    #[arg(long)]
    pub purge_key: bool,
}
