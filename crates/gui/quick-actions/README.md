# Finder 快速操作

在 macOS 仓库根目录运行 `sh crates/gui/package-macos.sh`，生成 `target/release/轻解压.app`。应用包包含 `Contents/Helpers/zip-list`。使用默认工作流时，请将新版应用放在“应用程序”等系统能识别的位置。

三个解压操作每次运行时通过 Launch Services 查询 `local.zipnames.gui`，使用系统选中的应用内的 CLI。若装有多个版本或旧版缺少 CLI，可在生成命令末尾指定可执行文件。工作流会保存指定路径的绝对形式，移动该文件后需要重新生成。

## 仅生成和验证

以下命令在 zsh 中使用刚打包的 CLI，无需安装应用或服务。

```zsh
out=$(mktemp -d)
out=${out:A}
cli="$PWD/target/release/轻解压.app/Contents/Helpers/zip-list"
zsh -f crates/gui/quick-actions/build.zsh --build "$out" "$cli"
cp tests/corpus/ascii.zip "$out/中文 示例.zip"
automator -i "$out/中文 示例.zip" "$out/轻解压到同名文件夹.workflow"
test -f "$out/中文 示例/notes.txt"
```

这里使用临时目录的物理路径。核心拒绝通过符号链接写入，例如 `/var` 指向 `/private/var`。省略 `"$cli"` 即可生成自动定位应用的工作流。生成器用 `plutil` 校验每个工作流。可在同一目录再次运行生成命令验证冲突保护。

## 可选安装

仅在需要安装时运行下列命令。

```zsh
zsh -f crates/gui/quick-actions/build.zsh --install
```

安装位置为 `~/Library/Services`。任一同名文件、目录或符号链接已存在时，生成器会在创建四个工作流前停止。更新时先将旧工作流移到其他目录备份。可从 Finder 的“快速操作”或“服务”菜单启用。卸载时只移走自己生成的四个 `.workflow`。

| 操作 | 行为 |
| --- | --- |
| 用轻解压打开 | 用 `open -b local.zipnames.gui` 传递全部选中文件，适合需要密码、预览或手动调整编码的压缩包。 |
| 轻解压到当前位置 | 逐个使用压缩包所在目录作为输出父目录。 |
| 轻解压到同名文件夹 | 使用压缩包所在目录作为输出父目录，追加 `--named-folder`，由核心统一处理目录命名、同名根目录和冲突。 |
| 轻解压到指定位置 | 弹出一次目录选择器，取消时不解压。 |

解压调用 `zip-list extract "$archive" --dir "$destination" --no-progress`，沿用 CLI 默认设置和安全发布逻辑，不读取 GUI 偏好。遇错停止后续任务，保留先前成功的输出。同名文件夹模式需要支持 `--named-folder` 的 CLI，工作流自身不会预建目录。
