use clap::{Parser, Subcommand};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// 查看 ZIP 文件名、预览输出路径或安全解压。直接传 ZIP 路径只会列出名称。
#[derive(Parser)]
#[command(
    version,
    subcommand_negates_reqs = true,
    subcommand_precedence_over_arg = true
)]
struct Args {
    /// ZIP 文件路径（只读列表）
    #[arg(required = true)]
    archive: Option<PathBuf>,
    /// 指定未声明编码的文件名所用的编码（如 GBK、Big5、Shift_JIS）
    #[arg(long, global = true)]
    encoding: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// 列出修复后的名称，不写文件
    List { archive: PathBuf },
    /// 智能解压，默认输出到 ZIP 所在目录
    Extract {
        archive: PathBuf,
        /// 输出父目录
        #[arg(short = 'd', long = "dir", alias = "output")]
        dir: Option<PathBuf>,
        /// 仅预览最终路径，不创建文件或目录
        #[arg(long)]
        dry_run: bool,
    },
}

fn report(
    out: &mut impl Write,
    encoding: &str,
    manual: bool,
    ambiguous: &[&str],
) -> io::Result<()> {
    if !ambiguous.is_empty() {
        eprintln!(
            "文件名编码有歧义，暂用 {}。候选编码为 {}。可用 --encoding <编码> 手动切换。",
            encoding,
            ambiguous.join("、")
        );
    }
    let label = if manual {
        "指定编码"
    } else {
        "检测编码"
    };
    writeln!(out, "{label}：{encoding}")
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let encoding = args.encoding.as_deref();
    let mut out = io::stdout().lock();
    let command = match (args.archive, args.command) {
        (Some(archive), None) => Command::List { archive },
        (None, Some(command)) => command,
        _ => anyhow::bail!("请指定一个 ZIP 文件，子命令应放在文件路径前"),
    };
    match command {
        Command::List { archive } => {
            let listing = zip_names::list_zip_with_encoding(archive, encoding)?;
            report(
                &mut out,
                listing.encoding,
                encoding.is_some(),
                &listing.ambiguous,
            )?;
            for name in listing.names {
                writeln!(out, "{name}")?;
            }
        }
        Command::Extract {
            archive,
            dir,
            dry_run,
        } => {
            let destination = dir
                .as_deref()
                .or_else(|| archive.parent())
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let plan = zip_names::extract_zip(&archive, destination, encoding, dry_run)?;
            report(&mut out, plan.encoding, encoding.is_some(), &plan.ambiguous)?;
            let action = if dry_run {
                "预览（未写入）"
            } else {
                "解压完成"
            };
            writeln!(
                out,
                "{action}：{} 个条目，{} 字节，跳过 {} 个元数据条目",
                plan.paths.len(),
                plan.total_bytes,
                plan.skipped
            )?;
            for path in plan.paths {
                writeln!(out, "{}", destination.join(path).display())?;
            }
        }
    }
    Ok(())
}
