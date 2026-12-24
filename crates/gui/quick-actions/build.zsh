#!/bin/zsh -f
emulate -L zsh
set -eu
umask 077
usage() {
    print -u2 '用法：zsh build.zsh (--build 输出目录 | --install) [zip-list 路径]'
    exit 2
}
case ${1:-} in
    --install) out=$HOME/Library/Services ;;
    --build) [[ -n ${2:-} ]] || usage; out=${2:a}; shift ;;
    *) usage ;;
esac
(( $# <= 2 )) || usage
cli=''
if (( $# == 2 )); then
    [[ -f $2 && -x $2 ]] || { print -u2 '请提供可执行的 zip-list 路径'; exit 2; }
    cli=${2:a}
fi
source_dir=${0:A:h}
/bin/mkdir -p "$out"
names=('用轻解压打开' '轻解压到当前位置' '轻解压到同名文件夹' '轻解压到指定位置')
modes=(open here folder choose)
for name in $names; do
    bundle=$out/$name.workflow
    [[ ! -e $bundle && ! -L $bundle ]] || { print -u2 -r -- "已存在，停止创建：$bundle"; exit 1; }
done
for i in {1..4}; do
    name=$names[i]
    mode=$modes[i]
    bundle=$out/$name.workflow
    /bin/mkdir "$bundle"
    contents=$bundle/Contents
    /bin/mkdir "$contents"
    info=$contents/Info.plist
    flow=$contents/document.wflow
    /bin/cp -n "$source_dir/Info.plist" "$info"
    /bin/cp -n "$source_dir/document.wflow" "$flow"
    /usr/bin/plutil -insert CFBundleIdentifier -string "local.zipnames.gui.$mode" "$info"
    /usr/bin/plutil -insert CFBundleName -string "$name" "$info"
    /usr/bin/plutil -insert NSServices.0.NSMenuItem.default -string "$name" "$info"
    script="set -- ${(qq)mode} ${(qq)cli} \"\$@\""$'\n'"$(<"$source_dir/action.zsh")"
    /usr/bin/plutil -insert actions.0.action.ActionParameters.COMMAND_STRING -string "$script" "$flow"
    /usr/bin/plutil -lint "$info" "$flow"
done
