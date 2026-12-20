# zip-list v0.3

列出 ZIP 内的目录与文件名，保留中央目录顺序和重名条目。只读，不解压，也不改写压缩包。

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
