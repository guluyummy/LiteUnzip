# zip-list v0.2

列出 ZIP 内的目录与文件名，保留中央目录顺序和重名条目。只读，不解压，也不改写压缩包。

## 从工作区根目录运行

```sh
cargo run -- tests/corpus/mixed.zip
cargo run -- --encoding gbk tests/corpus/short_gbk.zip
cargo run -- --encoding big5 tests/corpus/big5.zip
cargo run -- --encoding shift_jis tests/corpus/sjis.zip
cargo run -- --help
```

把样本路径换成自己的 ZIP 路径即可。路径包含空格时用双引号包住。

## 文件名解析顺序

1. ZIP 通用标志 bit 11 声明 UTF-8 时，按 UTF-8 读取原名。
2. 否则检查中央目录里的 Info-ZIP Unicode Path 扩展字段 `0x7075`。版本必须为 1，CRC32 必须匹配原始文件名字节，扩展名内容必须能严格解码为 UTF-8。无效字段回退到原始文件名。
3. 其余条目使用 `--encoding` 指定的编码。未指定时用 `chardetng` 对这组文件名统一检测。首行编码描述这组条目的解码方式，同一包内仍可有单独声明的 Unicode 名称。

短文件名可能有多种合法解读。例如 `short_gbk.zip` 中的 `CD BC C6 AC` 按 GBK 解码是「图片」，按 UTF-8 解码是「ͼƬ」。遇到这种情况可以用 `--encoding gbk` 复查。未声明的条目共用一个编码，包含多种旧编码的包可能无法一次修复所有文件名。

## 测试与样本

```sh
cargo test --workspace --locked
cargo build --locked
python3 tests/corpus/check.py target/debug/zip-list
```

`tests/corpus` 中的 ZIP 均由本项目合成，条目内容为空。运行 Rust 测试只需已附带的 ZIP，无需安装 Python。若需重建样本，运行 `python3 tests/corpus/generate.py`。脚本只依赖 Python 3 标准库，会覆盖同名样本及 `expected.tsv`。

`expected.tsv` 每行依次记录样本名、手动编码标签和按顺序排列的预期文件名。`-` 表示无须手动指定。`check.py` 分别报告自动模式和有指定标签的手动模式。只有进程成功退出且整包文件名逐行完全匹配才算通过。自动模式报告包含有歧义的短名称，Rust 回归测试对该样本只要求手动模式正确。
