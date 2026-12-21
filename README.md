# 轻解压 v0.7.0 · zip-list v0.6.0

## macOS 桌面版

桌面入口位于 `crates/gui`，用 eframe/egui 显示窗口，通过 `rfd` 打开系统文件和目录选择器。GUI 和 CLI 共用 `zip-names` 核心库。直接运行 `cargo run -- …` 仍会启动 CLI。开发和验收可在工作区根目录执行以下命令。

```sh
cargo run --locked -p zip-gui
cargo run --locked -p zip-gui -- tests/corpus/ambiguous_gbk.zip
cargo test --locked -p zip-gui
```

在 macOS 上运行 `sh crates/gui/package-macos.sh`，然后在 Finder 里双击 `target/release/轻解压.app`。此应用包面向本机构建，使用本地临时签名，未做 Apple 公证。`cargo clean` 会删除生成的应用包。

1. 拖入一个 ZIP 或 7z，或点“选择文件”。默认解压到原包所在目录，可点“更改”另选。预览不会写文件。
2. ZIP 有多个编码候选时，展开“文件名”下拉菜单切换。用第二条命令打开示例后，切换 GBK 可将 `©.txt` 改为 `漏.txt`。7z 使用原生 Unicode。
3. 内容加密时在密码框输入密码。7z 若连文件名也加密，需要先点“解锁预览”。
4. 点“智能解压”后查看进度。点“取消”或在解压中关闭窗口会请求停止，等待核心库完成清理。成功后列表显示实际落盘的相对路径。

每次处理一个压缩包。界面使用系统中文字体，也可通过 `ZIP_GUI_FONT` 指定支持中文的 TTF、OTF 或 TTC 文件。若找不到合适字体，程序会提示配置字体并退出。

按文件内容识别 ZIP 和 7z。直接传压缩包路径或使用 `list` 只列出名称。只有 `extract` 在未指定 `--dry-run` 时才会写入解压结果。源压缩包保持不变。

## 7z 快速使用

```sh
cargo run -- list 资料.7z
cargo run -- extract 资料.7z --dry-run -d output
cargo run -- extract 资料.7z --progress -d output
```

7z 由纯 Rust 的 `sevenz-rust2` 读取，运行时不调用外部程序。原生名称使用 UTF-16LE，保留中文和 emoji。`--encoding` 仅用于 ZIP。固实压缩包内的文件共享数据块，即使跳过中间的元数据文件，也需要按顺序解码以获取后续内容。

## 核心库接口

`zip_names::detect_format` 识别 `ArchiveFormat::Zip` 或 `ArchiveFormat::SevenZ`。`list_archive` 统一列出名称，`extract_archive` 以 `ExtractOptions` 接收预览、密码和资源限制。回调接收已处理字节数和总字节数，返回 `false` 请求取消。原有 ZIP 专用函数继续可用。

```rust
use std::path::Path;
use zip_names::{ExtractOptions, extract_archive, list_archive};

fn preview(path: &Path) -> anyhow::Result<()> {
    let listing = list_archive(path, None)?;
    let options = ExtractOptions { dry_run: true, ..Default::default() };
    let plan = extract_archive(path, Path::new("output"), &options, |_, _| true)?;
    println!("{} 个条目，预计输出 {} 字节", listing.names.len(), plan.total_bytes);
    Ok(())
}
```

## 预览和解压

```sh
cargo run -- list tests/corpus/mixed.zip
cargo run -- extract tests/corpus/mixed.zip --dry-run -d target/demo
cargo run -- extract tests/corpus/mixed.zip -d target/demo
cargo run -- extract tests/corpus/ambiguous_gbk.zip --encoding gbk -d target/demo
cargo run -- extract --help
```

`-d` 或 `--dir` 指定输出父目录，省略时使用压缩包所在目录。`--dry-run` 预览条目数、声明的解压字节数、跳过的元数据数量和每个输出路径，不创建目录，不读取文件内容做 CRC 校验。实际执行会重新检查目标位置。如果磁盘状态有变化，最终路径可能与上次预览不同。

| 包内结构 | 输出方式 |
|---|---|
| 只有 `报告.pdf` | 直接输出 `报告.pdf` |
| `照片/a.jpg` 与 `照片/b.jpg` | 保留 `照片/`，不重复套目录 |
| `旅行.zip` 内有 `照片/` 和 `说明.txt` | 一起放入 `旅行/` |
| 目标已有 `报告.pdf` 或 `照片/` | 使用 `报告 (1).pdf` 或 `照片 (1)/`，不合并、不覆盖 |

规划与执行共用修复后的路径。跳过 `__MACOSX`、`.DS_Store`、`._*` 等元数据，保留普通空目录。遇到未知编码建议先预览，再用 `--encoding` 确认。压缩包内重名、文件与目录冲突、路径穿越、绝对路径和符号链接会导致解压失败。

### 加密包、进度与取消

```sh
cargo run -- extract archive.zip --dry-run
cargo run -- extract archive.zip --password -d output
cargo run -- extract archive.zip --max-bytes 2GiB --max-entries 5000 --progress
```

- `--password` 在终端隐藏输入，参数后不跟密码。自动化可用 `--password-stdin` 从管道读一行，保留空格，去掉行尾 LF 或 CRLF。两种方式只能选一种。一个包内共用一个密码。ZIP 预览跳过密码输入。7z 文件头也可以加密，此时请用 `cargo run -- extract 资料.7z --dry-run --password` 查看路径，普通 `list` 无法读取加密头。7z 密码输入使用 UTF-8。预览不会验证文件内容。
- 终端默认向标准错误显示按字节计算的进度。用 `--progress` 在重定向时强制显示，用 `--no-progress` 关闭。进度达到 100% 只代表数据传输完成，请以命令退出状态确认是否发布成功。
- 解压过程中按 Ctrl+C 请求取消。程序在下一次检查时停止，并尝试清理暂存文件。此时退出码为 130。完成发布后无法撤销。
- `--max-bytes` 使用非负整数，单位可省略（字节）或指定 `B`、`KiB`、`MiB`、`GiB`。`--max-entries` 统计所有条目，包括被过滤的元数据。两项限制均只影响本次运行。

### 安全边界

- 预览和解压目前面向 macOS 与 Linux，支持 Stored 和 Deflate ZIP，包含使用 WinZip AES 或传统 ZipCrypto 加密的条目。默认最多 100,000 个条目，中央目录起点到 ZIP 末尾最多 64 MiB，保留条目的声明解压总量默认不超过 8 GiB。路径最多 128 层、4096 字节，单段最多 255 字节，文件系统可能有更严格的限制。
- 7z 支持常见 LZMA/LZMA2 固实和非固实包、Copy 及 AES 加密。文件头解析和各解码字典或模型的内存预算分别为 128 MiB，进程总内存可能更高。仅包含被过滤数据流的独立块会直接跳过，无需为该块输入密码，也不校验其内容。共享固实块中必须解码的元数据仍计入 `--max-bytes`，预览和进度只统计实际输出。暂不支持分卷及依赖未启用编码器的 7z 包。
- 输出路径使用 `/` 分隔。为避免平台差异，包含反斜杠或冒号的路径会拒绝。输出父目录不允许通过符号链接跳转。macOS 上遇到系统目录链接，请改用真实路径。
- 先在输出父目录中暂存，完整读取并在格式提供相应校验信息时完成长度和校验检查后才发布。ZIP 和 7z 的条目若全部被过滤，程序不创建输出目录，也不读取或校验条目内容。正常报错时会尝试清理暂存内容和新建的空父目录，强制终止或断电可能留下暂存目录。预览不会预留输出名称或检查实际可用磁盘空间。

## 从工作区根目录运行

```sh
cargo run -- tests/corpus/short_gbk.zip
cargo run -- tests/corpus/ambiguous_gbk.zip
cargo run -- --encoding gbk tests/corpus/ambiguous_gbk.zip
cargo run -- --encoding utf-8 tests/corpus/ambiguous_gbk.zip
cargo run -- --encoding big5 tests/corpus/big5.zip
cargo run -- --encoding shift_jis tests/corpus/sjis.zip
cargo run -- --help
```

把样本路径换成自己的 ZIP 路径即可。路径包含空格时用双引号包住。

## 文件名解析顺序

1. ZIP 通用标志 bit 11 声明 UTF-8 时，按 UTF-8 读取原名。
2. 否则检查中央目录里的 Info-ZIP Unicode Path 扩展字段 `0x7075`。版本必须为 1，CRC32 必须匹配原始文件名字节，字段中的名称必须能严格解码为 UTF-8。无效字段回退到原始文件名。
3. 其余条目使用 `--encoding` 指定的编码。未指定时，综合 `chardetng` 的判断和多个候选编码的解码评分，整包选出一种编码。评分会考虑文字分布和异常字符。例如 GBK 的「图片」也能按 UTF-8 解出「ͼƬ」，但后者混用了不同文字系统。

标准输出保留首行编码和后续每行一个名称的格式。候选接近时，标准错误会列出当前选择和其他候选，退出码仍为 0。库调用方可以读取 `Listing.ambiguous`，首项为当前选择。手动指定编码会跳过评分，且不会覆盖前两步已明确的名称。多个旧编码混用的包可能无法一次修复所有文件名。

## 测试与样本

```sh
cargo test --workspace --locked
cargo build --locked
python3 tests/corpus/check.py target/debug/zip-list
```

`tests/corpus` 中的 ZIP 均由本项目合成，条目内容为空。运行 Rust 测试只需已附带的 ZIP，无需安装 Python。若需重建样本，运行 `python3 tests/corpus/generate.py`。脚本只依赖 Python 3 标准库，会覆盖同名样本及 `expected.tsv`。

`expected.tsv` 每行依次记录样本名、手动编码标签和按顺序排列的预期文件名。`-` 表示无须手动指定。`check.py` 分别报告自动模式和有标签的手动模式，另列歧义提示。只有进程成功退出且整包文件名逐行完全匹配才算通过。

`ambiguous_utf8.zip` 和 `ambiguous_gbk.zip` 的字节完全相同。`C2 A9` 对应 UTF-8 的「©」或 GBK 的「漏」。两个预期都计入自动评分，确定性的程序最多匹配其中一个。Rust 测试要求两次自动输出一致且均提示歧义，并验证手动切换可分别得到两个预期名称。
