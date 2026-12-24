use clap::{Parser, Subcommand};
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;
use zip_names::ExtractOptions;

use std::path::{Path, PathBuf};

static CANCELLED: AtomicBool = AtomicBool::new(false);

/// 列出 ZIP、7z、RAR、TAR、GZ、XZ、BZ2 或压缩 TAR 文件名、预览路径或安全解压。直接传路径只列出名称。
#[derive(Parser)]
#[command(
    version,
    subcommand_negates_reqs = true,
    subcommand_precedence_over_arg = true
)]
struct Args {
    /// ZIP、7z、RAR、TAR、GZ、XZ、BZ2 或压缩 TAR 文件路径（只读列表）
    #[arg(required = true)]
    archive: Option<PathBuf>,
    /// 指定 ZIP 中未声明编码的文件名所用的编码（如 GBK、Big5、Shift_JIS）
    #[arg(long, global = true)]
    encoding: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// 列出修复后的名称，不写文件
    List { archive: PathBuf },
    /// 智能解压，默认输出到压缩包所在目录
    Extract {
        archive: PathBuf,
        /// 输出父目录
        #[arg(short = 'd', long = "dir", alias = "output")]
        dir: Option<PathBuf>,
        /// 仅预览最终路径，不创建文件或目录
        #[arg(long)]
        dry_run: bool,
        #[command(flatten)]
        settings: Settings,
    },
}

#[derive(clap::Args)]
struct Settings {
    /// 选择完整预览中相对输出父目录的条目路径，可重复使用
    #[arg(long = "select")]
    selected_paths: Option<Vec<PathBuf>>,
    /// 折叠连续同名的顶层目录
    #[arg(long)]
    collapse_duplicate_dirs: bool,
    /// 保留 macOS 元数据（__MACOSX、.DS_Store 和 ._*）
    #[arg(long, alias = "no-filter-metadata")]
    keep_metadata: bool,
    /// 始终解压到压缩包同名目录，合并重复的同名顶层目录
    #[arg(long)]
    named_folder: bool,
    /// 在终端隐藏输入压缩包密码，不接受命令行明文
    #[arg(long, conflicts_with = "password_stdin")]
    password: bool,
    /// 从管道或重定向的标准输入读取一行密码
    #[arg(long)]
    password_stdin: bool,
    /// 显示解压进度（终端默认显示）
    #[arg(long, conflicts_with = "no_progress")]
    progress: bool,
    /// 关闭进度显示
    #[arg(long)]
    no_progress: bool,
    /// 解压总量上限，支持 B、KiB、MiB、GiB 或纯字节数，默认 8 GiB
    #[arg(long, value_parser = parse_size)]
    max_bytes: Option<u64>,
    /// 压缩包条目数上限，默认 100000
    #[arg(long)]
    max_entries: Option<usize>,
}

fn parse_size(value: &str) -> Result<u64, String> {
    let value = value.trim().to_ascii_lowercase();
    let end = value.bytes().take_while(u8::is_ascii_digit).count();
    let factor = match value[end..].trim() {
        "" | "b" => 1,
        "kib" => 1 << 10,
        "mib" => 1 << 20,
        "gib" => 1 << 30,
        _ => return Err("单位应为 B、KiB、MiB 或 GiB".into()),
    };
    value[..end]
        .parse::<u64>()
        .ok()
        .and_then(|n| n.checked_mul(factor))
        .ok_or_else(|| "请输入有效的非负整数，数值不能超过 u64 字节范围".into())
}

fn read_password(settings: &Settings) -> anyhow::Result<Option<Zeroizing<Vec<u8>>>> {
    if settings.password {
        return Ok(Some(Zeroizing::new(
            rpassword::prompt_password("压缩包密码：")?.into_bytes(),
        )));
    }
    if !settings.password_stdin {
        return Ok(None);
    }
    anyhow::ensure!(
        !io::stdin().is_terminal(),
        "终端输入请使用 --password 以隐藏密码"
    );
    let mut line = Zeroizing::new(Vec::new());
    let len = io::stdin()
        .lock()
        .take(65539)
        .read_until(b'\n', &mut line)?;
    anyhow::ensure!(len > 0, "未从标准输入读到密码");
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    anyhow::ensure!(line.len() <= 65536, "密码输入过长");
    Ok(Some(line))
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
    let label = if encoding == "UTF-16LE" && !manual {
        "文件名编码"
    } else if manual {
        "指定编码"
    } else {
        "检测编码"
    };
    writeln!(out, "{label}：{encoding}")
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) if CANCELLED.load(Ordering::Relaxed) => {
            eprintln!("已取消解压");
            ExitCode::from(130)
        }
        Err(error) => {
            eprintln!("错误：{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let args = Args::parse();
    let encoding = args.encoding.as_deref();
    let mut out = io::stdout().lock();
    let command = match (args.archive, args.command) {
        (Some(archive), None) => Command::List { archive },
        (None, Some(command)) => command,
        _ => anyhow::bail!("请指定压缩文件，子命令应放在文件路径前"),
    };
    match command {
        Command::List { archive } => {
            let listing = zip_names::list_archive(&archive, encoding)?;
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
            settings,
        } => {
            let destination = dir
                .as_deref()
                .or_else(|| archive.parent())
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            // ZIP previews never need a password. 7z and RAR can also encrypt the index.
            let request_password = settings.password || settings.password_stdin;
            let password = if request_password
                && (!dry_run
                    || matches!(
                        zip_names::detect_format(&archive)?,
                        zip_names::ArchiveFormat::SevenZ | zip_names::ArchiveFormat::Rar
                    )) {
                read_password(&settings)?
            } else {
                None
            };
            let defaults = ExtractOptions::default();
            let options = ExtractOptions {
                encoding,
                dry_run,
                password: password.as_ref().map(|p| p.as_slice()),
                max_bytes: settings.max_bytes.unwrap_or(defaults.max_bytes),
                selected_paths: settings.selected_paths,
                collapse_duplicate_dirs: settings.collapse_duplicate_dirs,
                filter_metadata: !settings.keep_metadata,
                named_folder: settings.named_folder,
                max_entries: settings.max_entries.unwrap_or(defaults.max_entries),
            };
            ctrlc::set_handler(|| CANCELLED.store(true, Ordering::Relaxed))?;
            let tty = io::stderr().is_terminal();
            let show = !dry_run && !settings.no_progress && (settings.progress || tty);
            let mut last = None::<Instant>;
            let mut prior = None;
            let result =
                zip_names::extract_archive(&archive, destination, &options, |done, total| {
                    if CANCELLED.load(Ordering::Relaxed) {
                        return false;
                    }
                    if show
                        && total > 0
                        && prior != Some((done, total))
                        && (done == total
                            || last.is_none_or(|t| t.elapsed() >= Duration::from_millis(100)))
                    {
                        let pct = u128::from(done) * 100 / u128::from(total);
                        let end = if tty { "\r" } else { "\n" };
                        let _ = write!(io::stderr(), "解压进度 {pct:3}%  {done}/{total} 字节{end}");
                        prior = Some((done, total));
                        last = Some(Instant::now());
                    }
                    true
                });
            drop(password);
            if tty && prior.is_some() {
                eprintln!();
            }
            let plan = result?;
            report(&mut out, plan.encoding, encoding.is_some(), &plan.ambiguous)?;
            if plan.encrypted > 0 {
                writeln!(
                    out,
                    "加密条目：{}{}",
                    plan.encrypted,
                    if dry_run {
                        "（预览未校验文件内容，解压请使用 --password）"
                    } else {
                        ""
                    }
                )?;
            }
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
