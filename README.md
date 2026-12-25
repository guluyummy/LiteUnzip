# 轻解压 LiteUnzip

[简体中文](README.md) · [English](README.en.md)

仅支持 macOS。可预览压缩包、修复 ZIP 中文文件名乱码，按需安全解压 ZIP、7z、RAR（含分卷）、TAR、GZ、XZ、BZ2 及压缩 TAR。支持中英文双语界面与原生独立偏好设置窗口。

当前桌面版 `zip-gui` 为 **v0.10.0**，命令行工具 `zip-list` 和核心库 `zip-names` 均为 `v0.6.0`。

### 获取应用

在 GitHub Actions 的 **Release** 成功运行记录中下载与本机架构匹配的产物。解开 Actions 的外层压缩包后，双击其中的 `LiteUnzip-v版本-macOS-架构.zip`，将得到的 `轻解压.app` 拖到“应用程序”。GitHub 的 **Source code (zip)** 只包含项目源码。当前工作流只构建 Apple Silicon（`arm64`），不含 Intel 切片。默认采用临时签名，未经 Apple 公证，系统可能阻止打开。请仅使用来源可信的构建。

## macOS 桌面版

桌面入口位于 `crates/gui`，用 eframe/egui 显示窗口，通过 `rfd` 打开系统文件和目录选择器。GUI 和 CLI 共用 `zip-names` 核心库。直接运行 `cargo run -- …` 仍会启动 CLI。开发和验收可在工作区根目录执行以下命令。

```sh
cargo run --locked -p zip-gui
cargo run --locked -p zip-gui -- tests/corpus/ambiguous_gbk.zip
cargo test --locked -p zip-gui
```

在 macOS 上运行 `sh crates/gui/package-macos.sh`，然后在 Finder 里双击 `target/release/轻解压.app`。此应用包面向本机构建，使用本地临时签名，未做 Apple 公证。`cargo clean` 会删除生成的应用包。

1. 拖入一个或多个压缩包，或点“选择文件”。默认解压到各自原包所在目录，可点“更改”为队列统一指定目录。预览不会写入解压结果。
2. 展开目录树，搜索文件或目录，勾选要解压的内容。搜索只过滤显示，勾选仅对当前包有效。ZIP 可在“编码”下拉菜单切换。用第二条命令打开示例后，切换 GBK 可将 `©.txt` 改为 `漏.txt`。7z 和 RAR 使用后端提供的 Unicode 文件名，不提供 ZIP 编码切换。
3. 内容加密时在密码框输入密码。7z 或 RAR 若连文件名也加密，需要先点“解锁预览”。
4. 点“智能解压”“解压所选”或“批量解压”。速度和剩余时间为估算值。批量按顺序处理，同目录的同组 RAR 分卷会合并排队。可取消当前任务或取消全部，已完成的输出保留。展开队列可查看失败原因，或在 Finder 中显示成功结果。

用“偏好设置”（`⌘,`）打开原生独立设置窗口，实时切换外观（跟随系统 / 浅色 / 深色）与界面语言（中文 / English），并保存默认目录、ZIP 编码、元数据过滤、同名目录折叠和成功后打开目录或关闭窗口的选项。偏好保存在 `~/Library/Application Support/local.zipnames.gui/preferences`。界面使用系统中文字体，也可通过 `ZIP_GUI_FONT` 指定支持中文的 TTF、OTF 或 TTC 文件。若找不到合适字体，程序会提示配置字体并退出。

### Finder 打开方式和快速操作

应用声明为支持格式的可选打开方式。要更改某类文件的默认应用，在 Finder 选中样本，打开“显示简介”→“打开方式”，选“轻解压”后点“全部更改”。系统可能按扩展名分别管理关联。

安装应用后，可从源码根目录执行 `zsh -f crates/gui/quick-actions/build.zsh --install`，将四个可选工作流装入 `~/Library/Services`。需要密码或调整编码时选“用轻解压打开”。直接解压到当前位置、同名文件夹或指定位置会调用应用内 `Contents/Helpers/zip-list`，采用 CLI 默认值，不读取 GUI 偏好，遇错停止。多版本共存、冲突处理与卸载见 [Finder 快速操作](crates/gui/quick-actions/README.md)。

## 命令行与流式格式

直接传压缩包路径或使用 `list` 只列出名称。只有 `extract` 在未指定 `--dry-run` 时才会写入解压结果。源压缩包保持不变。

```sh
cargo run --locked -- list 资料.tar.xz
cargo run --locked -- extract 资料.tar.gz --dry-run -d output
cargo run --locked -- extract 日志.txt.bz2 -d output
```

单文件 GZ、XZ、BZ2 以去掉最后一个扩展名的包名输出。压缩 TAR 可用 `.tar.gz`、`.tgz`、`.tar.xz`、`.txz`、`.tar.bz2`、`.tbz2` 等名称。程序结合压缩流标识、扩展名和 TAR 头判断格式，误用压缩 TAR 后缀可能导致解析失败。TAR 仅接受 UTF-8 路径、普通文件、目录及指向包内的安全相对符号链接，拒绝越界/绝对符号链接、硬链接、稀疏文件和特殊文件。支持有限的 GNU 长文件名和局部 PAX 扩展，单个扩展头数据最多 64 KiB。XZ 解码内存限制为 128 MiB。纯 `.tar` 预览直接跳过数据区，压缩流预览需要读完整个流；TAR 中未选条目也计入总量限制。

## 7z 快速使用

```sh
cargo run -- list 资料.7z
cargo run -- extract 资料.7z --dry-run -d output
cargo run -- extract 资料.7z --progress -d output
```

7z 由纯 Rust 的 `sevenz-rust2` 读取，运行时不调用外部程序。原生名称使用 UTF-16LE，保留中文和 emoji。`--encoding` 仅用于 ZIP。固实压缩包内的文件共享数据块，即使跳过中间的元数据文件，也需要按顺序解码以获取后续内容。

## RAR 与分卷 RAR

拖入一个 `.rar` 或通过“选择文件”打开。仅内容加密时可先看文件名，解压时再输入密码。文件头加密时，先输入密码并解锁预览。命令行中，普通 `list` 无法读取加密文件头，请改用带密码的预览。

```sh
cargo run --locked -- list 资料.rar
cargo run --locked -- extract 资料.rar --dry-run -d output
cargo run --locked -- extract 资料.rar -d output
cargo run --locked -- extract 加密.rar --dry-run --password -d output
cargo run --locked -- extract 加密.rar --password -d output
cargo run --locked -- extract 资料.part1.rar --dry-run -d output
cargo run --locked -- extract 资料.part1.rar -d output
```

分卷请保留原名，将 `资料.part1.rar`、`资料.part2.rar`（含 WinRAR 自解压 SFX 首卷 `.part01.rar`/`.exe`）或通用分段分卷（`.7z.001`、`.zip.001`、`.tar.gz.001` 等）全部放在同一目录，打开任意卷即可自动定位首卷。缺卷时先补齐，勿逐卷解压。桌面端默认上限为 `256 GiB` / `500,000` 条目，支持大型游戏与镜像分卷包。当前源码通过 [本地补丁](vendor/unrar-ng-0.7.7/PATCH.md) 修复了分卷 RAR5 换卷时可能出现的崩溃。请保留完整的 `vendor` 目录并重新构建。

## 核心库接口

`zip_names::detect_format` 返回对应的 `ArchiveFormat`，包括单文件压缩流和压缩 TAR。`list_archive` 统一列出名称，`extract_archive` 以 `ExtractOptions` 接收预览、密码和资源限制。回调接收已处理字节数和总字节数，返回 `false` 请求取消。原有 ZIP 专用函数继续可用。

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

`-d` 或 `--dir` 指定输出父目录，省略时使用压缩包所在目录。`--dry-run` 预览条目数、声明的解压字节数、跳过的元数据数量和每个输出路径，不创建目录。预览无法保证内容完整。实际执行会重新检查目标位置。如果磁盘状态有变化，最终路径可能与上次预览不同。

- `--select` 可重复指定。先完整预览，再去掉输出父目录前缀，逐项传入精确相对路径。例如预览显示 `output/旅行/照片/a.jpg` 时，用 `-d output --select '旅行/照片/a.jpg'`。目录条目只选自身。保留相同的目标和选项，编号变化后请重新预览。选择部分文件仍会检查整包路径，并保留原有包装目录。
- `--collapse-duplicate-dirs` 折叠单一顶层目录下连续同名的独占层级。`--named-folder` 强制使用压缩包同名目录，并处理与包名相同的根目录。已有目标仍会另行编号。
- `--keep-metadata`（别名 `--no-filter-metadata`）可保留下列默认过滤的 macOS 元数据文件。

| 包内结构 | 输出方式 |
|---|---|
| 只有 `报告.pdf` | 直接输出 `报告.pdf` |
| `照片/a.jpg` 与 `照片/b.jpg` | 保留 `照片/`，不重复套目录 |
| `旅行.zip` 内有 `照片/` 和 `说明.txt` | 一起放入 `旅行/` |
| `Demo.app.zip` 内仅有 `Contents/...` | 自动套回 `Demo.app/Contents/...` |
| 目标已有 `报告.pdf`、`照片/` 或 `Demo.app` | 使用 `报告 (1).pdf`、`照片 (1)/` 或 `Demo (1).app`，保留 macOS 包后缀，不合并、不覆盖 |

规划与执行共用修复后的路径。跳过 `__MACOSX`、`.DS_Store`、`._*` 等元数据，保留普通空目录，并安全还原普通文件的可执行权限位（`+x`，剥离 SUID/SGID/写风险位）。ZIP 与 TAR 允许包内安全相对符号链接（在所有普通文件落盘后延迟创建，支撑 macOS `.app` 内 Framework 结构），同时严格拒绝绝对路径链接、越界 `..` 链接、压缩包内重名、文件与目录冲突及路径穿越。

### 加密包、进度与取消

```sh
cargo run -- extract archive.zip --dry-run
cargo run -- extract archive.zip --password -d output
cargo run -- extract archive.zip --max-bytes 2GiB --max-entries 5000 --progress
```

- `--password` 在终端隐藏输入，参数后不跟密码。自动化可用 `--password-stdin` 从管道读一行，保留空格，去掉行尾 LF 或 CRLF。两种方式只能选一种。一个包内共用一个密码。ZIP 预览跳过密码输入。7z 和 RAR 文件头也可以加密，此时请用 `cargo run -- extract 资料.7z --dry-run --password` 查看路径，普通 `list` 无法读取加密头。7z 密码输入使用 UTF-8。预览不会验证文件内容。
- 终端默认向标准错误显示按字节计算的进度。用 `--progress` 在重定向时强制显示，用 `--no-progress` 关闭。进度达到 100% 只代表数据传输完成，请以命令退出状态确认是否发布成功。
- 解压过程中按 Ctrl+C 请求取消。程序在下一次检查时停止，并尝试清理暂存文件。此时退出码为 130。完成发布后无法撤销。
- `--max-bytes` 使用非负整数，单位可省略（字节）或指定 `B`、`KiB`、`MiB`、`GiB`。`--max-entries` 统计所有条目，包括被过滤的元数据。两项限制均只影响本次运行。

### 安全边界

- 预览和解压仅支持 macOS。ZIP 支持 Stored 和 Deflate ZIP，包含使用 WinZip AES 或传统 ZipCrypto 加密的条目。默认最多 100,000 个条目，中央目录起点到 ZIP 末尾最多 64 MiB，保留条目的声明解压总量默认不超过 8 GiB。路径最多 128 层、4096 字节，单段最多 255 字节，文件系统可能有更严格的限制。
- 7z 支持常见 LZMA/LZMA2 固实和非固实包、Copy 及 AES 加密。文件头解析和各解码字典或模型的内存预算分别为 128 MiB，进程总内存可能更高。仅包含被过滤数据流的独立块会直接跳过，无需为该块输入密码，也不校验其内容。共享固实块中必须解码的元数据仍计入 `--max-bytes`，预览和进度只统计实际输出。支持 `.7z.001` 等通用分段分卷；暂不支持依赖未启用编码器的 7z 包。
- RAR 使用 `unrar-ng`。解码数据按最多 64 KiB 的块传给写入端，单个文件可超过 1 GiB，总量受 `--max-bytes` 限制（默认 8 GiB）。写入过程中检查实际输出长度，完成后核对声明大小。分块大小不代表进程内存上限。条目数、总输出量和路径仍受共用安全检查约束。预览成功不保证密码正确、分卷齐全或内容完整。
- 输出路径使用 `/` 分隔。RAR 后端先将反斜杠规范化为 `/`。通用路径校验拒绝仍含反斜杠或冒号的路径。输出父目录不允许通过符号链接跳转。macOS 上遇到系统目录链接，请改用真实路径。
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

## ZIP 文件名解析顺序

1. ZIP 通用标志 bit 11 声明 UTF-8 时，按 UTF-8 读取原名。
2. 否则检查中央目录里的 Info-ZIP Unicode Path 扩展字段 `0x7075`。版本必须为 1，CRC32 必须匹配原始文件名字节，字段中的名称必须能严格解码为 UTF-8。无效字段回退到原始文件名。
3. 其余条目使用 `--encoding` 指定的编码。未指定时，综合 `chardetng` 的判断和多个候选编码的解码评分，整包选出一种编码。评分会考虑文字分布和异常字符。例如 GBK 的「图片」也能按 UTF-8 解出「ͼƬ」，但后者混用了不同文字系统。

标准输出保留首行编码和后续每行一个名称的格式。候选接近时，标准错误会列出当前选择和其他候选，退出码仍为 0。库调用方可以读取 `Listing.ambiguous`，首项为当前选择。手动指定编码会跳过评分，且不会覆盖前两步已明确的名称。多个旧编码混用的包可能无法一次修复所有文件名。

## Actions 构建与签名

**Release** 工作流支持手动构建和 `v*` 标签触发。它核对提交和版本、检查本地 RAR 依赖及 `open_archive.rs` 的 SHA-256、运行工作区测试，再单线程验证从首卷和第二卷打开 RAR5。更新补丁时需复核源码并同步工作流中的摘要。CI 在 `macos-15` 上使用原生 `aarch64-apple-darwin`，检查 GUI 和助手架构，解开最终 ZIP 验证签名并用内置助手读取测试包。只上传 Actions 产物，不创建 GitHub Release。

手动运行时可选 `signing`。仅在可信提交上启用凭据，所有密钥材料均通过 GitHub Actions Secrets 配置。

| 模式 | 行为与配置 |
|---|---|
| `adhoc`（默认，标签构建也使用） | 沿用打包脚本的临时签名，无需凭据。 |
| `developer-id` | 使用 `MAC_CERT_P12_BASE64`（含私钥的 Developer ID Application 证书包，Base64 编码）和 `MAC_CERT_PASSWORD`。临时钥匙串中导入身份，先签助手再签应用，启用强化运行时和时间戳。 |
| `notarize` | 在签名配置之外提供 App Store Connect 团队 API 密钥 `ASC_KEY_BASE64`（Base64 编码的 `.p8`）、`ASC_KEY_ID` 和 `ASC_ISSUER_ID`。提交应用到 Apple，等待接受并装订票据后重新归档。 |

显式请求正式签名或公证时，缺少所需凭据或验证失败会中止构建。无凭据时保持默认模式即可。

## 测试与样本

```sh
cargo test --workspace --locked
cargo build --locked
python3 tests/corpus/check.py target/debug/zip-list
```

`tests/corpus` 中的 ZIP 均由本项目合成，条目内容为空。运行 Rust 测试只需已附带的 ZIP，无需安装 Python。若需重建样本，运行 `python3 tests/corpus/generate.py`。脚本只依赖 Python 3 标准库，会覆盖同名样本及 `expected.tsv`。

`expected.tsv` 每行依次记录样本名、手动编码标签和按顺序排列的预期文件名。`-` 表示无须手动指定。`check.py` 分别报告自动模式和有标签的手动模式，另列歧义提示。只有进程成功退出且整包文件名逐行完全匹配才算通过。

`ambiguous_utf8.zip` 和 `ambiguous_gbk.zip` 的字节完全相同。`C2 A9` 对应 UTF-8 的「©」或 GBK 的「漏」。两个预期都计入自动评分，确定性的程序最多匹配其中一个。Rust 测试要求两次自动输出一致且均提示歧义，并验证手动切换可分别得到两个预期名称。

## 许可证

本项目代码使用 [MIT 许可证](LICENSE)。第三方依赖遵循各自的许可条款，包括 UnRAR 的使用限制。
