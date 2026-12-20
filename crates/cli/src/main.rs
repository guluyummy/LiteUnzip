use clap::Parser;
use std::io::{self, Write};
use std::path::PathBuf;

/// 检测 ZIP 文件名编码并按原顺序列出条目
#[derive(Parser)]
struct Args {
    /// ZIP 文件路径
    archive: PathBuf,
}

fn main() -> anyhow::Result<()> {
    let listing = zip_names::list_zip(Args::parse().archive)?;
    let mut output = io::stdout().lock();
    writeln!(output, "检测编码：{}", listing.encoding)?;
    for name in listing.names {
        writeln!(output, "{name}")?;
    }
    Ok(())
}
