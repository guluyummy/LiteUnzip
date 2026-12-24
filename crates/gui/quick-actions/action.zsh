#!/bin/zsh -f
# Embedded in each workflow by build.zsh. Finder paths arrive as individual arguments.
emulate -L zsh
set -eu
mode=$1
cli=$2
shift 2
(( $# )) || exit 0
for archive in "$@"; do
    [[ $archive == /* && -f $archive ]] || { print -u2 -r -- "请选择文件：$archive"; exit 1; }
done
if [[ $mode == open ]]; then
    exec /usr/bin/open -b local.zipnames.gui "$@"
fi
if [[ -z $cli ]]; then
    app=$(/usr/bin/osascript -l JavaScript -e 'ObjC.import("AppKit")
        const url = $.NSWorkspace.sharedWorkspace.URLForApplicationWithBundleIdentifier("local.zipnames.gui")
        url.isNil() ? "" : ObjC.unwrap(url.path)')
    [[ -n $app ]] || { print -u2 '找不到轻解压，请安装应用或在生成工作流时指定 zip-list 路径'; exit 1; }
    cli=$app/Contents/Helpers/zip-list
fi
[[ $cli == /* && -f $cli && -x $cli ]] || { print -u2 -r -- "找不到可执行的 zip-list：$cli"; exit 1; }
extract_args=()
case $mode in
    here) ;;
    folder) extract_args=(--named-folder) ;;
    choose)
        destination=$(/usr/bin/osascript -e 'try' \
            -e 'return POSIX path of (choose folder with prompt "选择解压目录")' \
            -e 'on error number -128' -e 'return ""' -e 'end try')
        [[ -n $destination ]] || exit 0
        ;;
    *) print -u2 '未知的快速操作'; exit 2 ;;
esac
for archive in "$@"; do
    [[ $mode == choose ]] || destination=${archive:h}
    "$cli" extract "$archive" --dir "$destination" --no-progress "${extract_args[@]}"
done
