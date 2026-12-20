use clap::Parser;
use std::io::{self, Write};
use std::path::PathBuf;

/// 检测 ZIP 文件名编码并按原顺序列出条目
#[derive(Parser)]
#[command(version)]
struct Args {
    /// ZIP 文件路径
    archive: PathBuf,

    /// 指定未声明编码的文件名所用的编码（如 GBK、Big5、Shift_JIS）
    #[arg(long)]
    encoding: Option<String>,
}

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let listing = zip_names::list_zip_with_encoding(args.archive, args.encoding.as_deref())?;
    let mut output = io::stdout().lock();
    let label = if args.encoding.is_some() {
        "指定编码"
    } else {
        "检测编码"
    };
    writeln!(output, "{label}：{}", listing.encoding)?;
    for name in listing.names {
        writeln!(output, "{name}")?;
    }
    Ok(())
}
