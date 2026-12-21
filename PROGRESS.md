# 轻解压项目交接

更新于 2026-12-21。分支 `main`，代码基线 `b3aaa1f`。当前暂停新功能开发。桌面端为 v0.7.0，`zip-names` 和 `zip-list` 的包版本仍为 v0.6.0，属于预期状态。本次存档是本地 commit，未打 tag、未推送。

## 1. 项目目标与架构

让用户在解压前看清真实输出路径，修复旧 ZIP 的中文文件名乱码，再安全解压 ZIP 和 7z。原压缩包保持不变，已有文件和目录不覆盖、不合并。命令行和桌面端共用一套核心逻辑。

Rust 2024 Cargo Workspace，根目录 `Cargo.toml` 将 CLI 设为默认成员。直接 `cargo run -- …` 会启动 CLI，测试所有 crate 要加 `--workspace`。

| 路径与包名 | 职责和关键入口 | 核心依赖 |
|---|---|---|
| `crates/core` · `zip-names` | `src/lib.rs` 识别格式、列名和解析 ZIP 原名，`scoring.rs` 做编码评分，`extract.rs` 共用规划、限额、进度与发布流程 | `zip =9.10.0`、`sevenz-rust2 0.29`、`encoding_rs`、`chardetng`、`crc32fast`、`rustix`、`getrandom`、`anyhow` |
| `crates/cli` · `zip-list` | `src/main.rs` 处理列表、预览、解压参数、密码、终端进度和 Ctrl+C | `zip-names`、`clap`、`rpassword`、`ctrlc`、`zeroize`、`anyhow` |
| `crates/gui` · `zip-gui` | `src/main.rs` 管理窗口与交互，`job.rs` 在后台线程调用核心库，`fonts.rs` 选择并检查中文字形，`gui_tests.rs` 模拟窗口输入 | `zip-names`、`eframe/egui 0.33`、`rfd`、`ttf-parser`、`zeroize` |

核心库入口为 `detect_format`、`list_archive`、`extract_archive`。`ArchiveFormat` 区分 ZIP 和 7z。`ExtractOptions` 传入编码、密码、预览标志和大小限制，返回的 `ExtractionPlan.paths` 相对于选定的输出父目录。旧 ZIP 专用 API 仍可用。

`crates/core/src/extract/zip_backend.rs` 与 `seven.rs` 分别提供格式元数据和内容流。`extract.rs` 负责统一规划，`extract/output.rs` 负责目录访问、暂存、回滚和独占发布。新增入口应复用这条路径，避免不同端对同一压缩包得出不同结果。

## 2. 已完成版本

| 版本 | Git 存档 | 已完成内容 |
|---|---|---|
| v0.1 | `a61a913` | 建立工作区，读取 ZIP 原始文件名，检测编码并只读列名。 |
| v0.2 | `7b49a94` | 支持 Unicode Path、`--encoding` 和可重建的样本回归。 |
| v0.3 | `f05a277` | 多候选评分、短文件名识别、歧义提示，语料扩至 32 个样本。 |
| v0.4 + v0.5.0 | `8a91795` | 两版合并存档。智能目录规划、`--dry-run`、安全解压 Stored/Deflate ZIP、过滤元数据、避让重名、失败回滚。 |
| v0.5.1 | `7259e8e` | WinZip AES、ZipCrypto、隐藏密码输入和管道读取、进度、取消、可配置总字节数与条目数。 |
| v0.6.0 | `557af4b` | 统一压缩格式接口，纯 Rust 7z，支持常见 LZMA/LZMA2、Copy、固实与非固实块、加密内容和加密头。 |
| v0.7.0 | `b3aaa1f` | macOS 桌面 MVP，拖放或选文件、自动预览、编码下拉切换、密码遮挡、选择目标、后台解压进度与取消、中文字体检查、应用打包和 9 项 GUI 测试。 |

## 3. 关键技术决策

### ZIP 文件名

1. 优先按 ZIP 通用标志 bit 11 的 UTF-8 声明读取。其次使用中央目录 `0x7075` Unicode Path，要求版本为 1、原名字节 CRC32 匹配、名称严格符合 UTF-8。
2. 其余条目才应用手动编码。自动模式对整包未声明名称进行统一评分。`UTF-8`、`GBK/GB18030`、`Big5`、`Shift_JIS` 和 `chardetng` 推荐编码共同参与。考虑严格解码结果、常用字和文字连贯性，异常混用与控制字符扣分。只检查 UTF-8 合法性会误判 GBK 的「图片」等短名称。
3. 与最高分相差不超过 1 且解码结果不同的候选进入 `Listing.ambiguous`。CLI 警告写入 stderr，保留 stdout 的编码行与文件名列表。GUI 切换候选后重新生成预览。手动编码不会覆盖明确的 Unicode 声明。
4. `ZipArchive` 可能合并重名或改写原名字节。保留 `ZipIterable` 中央目录回退，防止丢条目。它属于不稳定 API，因此精确锁定 `zip` 版本。升级前重跑重名、异常扩展字段、加密、CRC 和名称语料测试。

### 共用解压与安全边界

- 按内容签名识别格式，保留带前缀的自解压 ZIP 兼容。7z 原生 Unicode 名称标为 UTF-16LE，不接受 `--encoding`。加密头需要密码才能预览，GUI 通过 `HeaderPasswordRequired` 判断是否弹出解锁流程，避免依赖错误文案。
- 先校验路径和文件类型，再过滤 `__MACOSX`、`.DS_Store`、`._*`。单文件直接输出，唯一根目录保留原结构，多顶层按包名套目录。外部重名自动编号，包内重复路径及文件与目录冲突直接拒绝。
- 禁止绝对路径、穿越、反斜杠、冒号、控制字符、替换字符、符号链接及特殊文件。逐级 `NOFOLLOW`，在目标父目录暂存，检查实际长度和格式提供的校验信息，最后用 `NOREPLACE` 发布。避免改成先检查存在性再覆盖写入。
- 7z 固实块必须按原始索引顺序消费。整个块只有过滤数据流时可直接跳过，不需要该块的密码，也不校验其内容。与保留文件共享的固实块仍需解码元数据并计入预算。空文件和空目录仍要保留。进度只统计实际写入量。
- 回调在规划阶段可报告 `(0, 0)`，复制阶段报告已写和总字节数。返回 `false` 请求取消。GUI 用后台线程、原子进度和消息通道，避免阻塞绘制。100% 之后仍可能发生校验或发布失败，成功状态以核心库最终结果为准。

### 设计参考

- `ouch` 的 CLI 交互，`unar` 的智能目录策略。
- [piesi 编码实现](https://github.com/OpenFabrica/piesi/blob/HEAD/crates/piesi-core/src/encoding.rs) 的多候选评分思路，[XDZip 文件名设计](https://github.com/xiaodaozhi/xdzip/blob/HEAD/docs/engineering/filename-encoding.md) 的编码与安全处理思路。
- HatchZip 的原包就地缩减只作前期调研参考。本项目保留原包。以上为设计参考，实际依赖以各 crate 的 `Cargo.toml` 和 `Cargo.lock` 为准。

## 4. 交接验证与复现

2026-12-21 在 macOS 的存档前工作区执行 `cargo test --workspace`，64 项通过，0 项失败。其中 GUI 9 项、CLI 29 项、核心库 26 项。此前 v0.7.0 已通过格式检查、Clippy、Release 打包及本机签名验证。下列命令从项目根目录执行。

```sh
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --locked
python3 tests/corpus/check.py target/debug/zip-list
cargo run --locked -- extract tests/corpus/mixed.zip --dry-run -d target/demo
cargo run --locked -p zip-gui -- tests/corpus/ambiguous_gbk.zip
sh crates/gui/package-macos.sh
```

应用位于 `target/release/轻解压.app`。`target/` 已忽略，`cargo clean` 会移除应用包，新检出后需重新打包。详细用法见 `README.md`。密码用 `--password` 隐藏输入或 `--password-stdin` 管道传入，不要把密码写入命令行参数或日志。

## 5. 遗留问题与注意事项

- 上次语料评测为自动 31/32、手动 26/26。`ambiguous_utf8.zip` 和 `ambiguous_gbk.zip` 字节完全相同，`C2 A9` 可对应 `©` 或 `漏`。自动选择只能满足一个预期，应保留歧义提示和手动切换。合成样本结果不能代表真实成功率，整包混用多种旧编码仍可能误判。短外文名称也可能出现多余提示。
- 桌面端目前一次处理一个包。已看过实际 macOS 窗口，拖放与编码切换主要靠 egui 模拟输入验证。Finder 真拖放、系统文件选择器、真实大包取消和关闭窗口的组合流程尚未逐项人工验收。密码框遮挡不代表系统或第三方库内存中完全没有密码副本。
- 默认上限为 100,000 条目、8 GiB。ZIP 中央目录起点到文件末尾最多 64 MiB。输出路径最多 128 层、4096 字节，单段 255 字节。7z 文件头解析及各字典或模型分别使用 128 MiB 预算，进程总内存可能更高。条目数在 7z 头解析后检查。取消为协作式，头解析期间不会立即响应。
- 预览不验证文件内容、不预留空间或名称。磁盘变化、大小写和 Unicode 等价冲突可能令执行结果变化。macOS 的 `/tmp`、`/var` 常为链接，目标路径需使用真实目录。崩溃、断电或强制退出可能留下暂存内容。
- 安全解压面向 macOS 和 Linux，本轮只在 macOS 验证。桌面应用是本机临时签名，尚未 Apple 公证。依赖系统中文字体，可用 `ZIP_GUI_FONT` 指向支持中文的字体。特殊字形覆盖取决于字体。
- 暂未支持 RAR、TAR/GZ、分卷、批量队列。按当前决定跳过这些格式，未开始相关开发。

## 6. 下一步计划

**建议下一版为 v0.7.1，先做 macOS 桌面端实机验收与稳定性修复。** 这是交接建议，尚未排期或开工。恢复工作前先确认用户是否已有验收反馈。

第一件事是用 Finder 把 `tests/corpus/ambiguous_gbk.zip` 的副本拖入打包后的应用，目标选新建的空测试目录。确认自动预览 `©.txt`，切换 GBK 后变成 `漏.txt`，预览阶段目录仍为空。点“智能解压”，确认只生成 `漏.txt`，保留原压缩包。用“选择文件”再走一次，检查重名编号和预览一致。记录 macOS 版本、复现步骤和实际差异。

随后检查加密头 7z 的错误密码重试、大包解压中取消与关闭窗口、原文件保护和暂存清理。先为发现的问题补回归测试，再做修复。按既有验收节奏，下一版代码完成后先留在工作区，等待验收再提交。
