"""Rebuild deterministic ZIP fixtures using only Python's standard library."""
from pathlib import Path
from struct import pack
from zlib import crc32

ROOT = Path(__file__).resolve().parent


def field(tag, data):
    return pack('<HH', tag, len(data)) + data


def entry(name, codec='utf-8', *, flag=False, unicode=None, fault='', central_only=False):
    raw = name.encode(codec)
    extra = b''
    expected = name
    if unicode is not None:
        crc = crc32(raw) ^ int(fault == 'crc')
        text = b'\xff' if fault == 'invalid' else unicode.encode()
        data = pack('<BI', 2 if fault == 'version' else 1, crc) + text
        extra = field(0xcafe, b'ab') + field(0x7075, data[:3] if fault == 'short' else data)
        if not fault and not flag:
            expected = unicode
    return raw, (2048 if flag else 0), extra, central_only, expected


def write_zip(path, entries):
    local = bytearray()
    directory = bytearray()
    for raw, flags, extra, central_only, _ in entries:
        local_extra = b'' if central_only else extra
        common = pack('<5H3I', 20, flags, 0, 0, 33, 0, 0, 0)
        directory += b'PK\x01\x02' + pack('<H', 20) + common
        directory += pack('<5H2I', len(raw), len(extra), 0, 0, 0, 0, len(local)) + raw + extra
        local += b'PK\x03\x04' + common + pack('<HH', len(raw), len(local_extra)) + raw + local_extra
    end = pack('<4s4H2IH', b'PK\x05\x06', 0, 0, len(entries), len(entries), len(directory), len(local), 0)
    path.write_bytes(local + directory + end)


cases = {
    'ascii': ('-', [entry('notes.txt')]),
    'utf8': ('-', [entry('中文目录/旅行🌏.txt', flag=True)]),
    'utf8_unmarked': ('utf-8', [entry('无标记的中文文件名.txt')]),
    'gbk': ('gbk', [entry('简体中文资料/使用说明书.txt', 'gbk')]),
    'gb18030': ('gb18030', [entry('中文扩展字符𠀀.txt', 'gb18030')]),
    'big5': ('big5', [entry('繁體中文資料夾/測試報告.txt', 'big5')]),
    'sjis': ('shift_jis', [entry('日本語のファイル名と説明書.txt', 'shift_jis')]),
    'short_gbk': ('gbk', [entry('图片.jpg', 'gbk')]),
    'unicode_path': ('-', [entry('fallback.txt', unicode='真实名称🌸.txt')]),
    'central_only': ('-', [entry('short.txt', unicode='仅中央目录.txt', central_only=True)]),
    'flag_first': ('-', [entry('优先.txt', flag=True, unicode='次选.txt')]),
    'mixed': ('gbk', [entry('中文测试文件及说明.txt', 'gbk'), entry('旅行🌏.txt', flag=True),
                      entry('legacy.txt', unicode='旧档案.txt'), entry('图片.jpg', 'gbk')]),
    'duplicates': ('-', [entry('x', unicode='甲'), entry('x', unicode='乙')]),
}
for fault in ('crc', 'version', 'invalid', 'short'):
    cases['bad_' + fault] = ('gbk', [entry('中文文件原始名称.txt', 'gbk', unicode='错误名称', fault=fault)])

cases.update({
    'short_drawing': ('gbk', [entry('图纸.dwg', 'gbk')]),
    'short_notice': ('gbk', [entry('通知.pdf', 'gbk')]),
    'short_study': ('gbk', [entry('学习.txt', 'gbk')]),
    'short_novel': ('gbk', [entry('小说.epub', 'gbk')]),
    'short_greek': ('utf-8', [entry('φως.txt')]),
    'short_cyrillic': ('utf-8', [entry('дом.txt')]),
    'short_docs': ('gbk', [entry('文档.pdf', 'gbk')]),
    'short_album': ('gbk', [entry('相册/', 'gbk'), entry('相册/照片.jpg', 'gbk')]),
    'short_big5': ('big5', [entry('資料.txt', 'big5')]),
    'short_kana': ('shift_jis', [entry('さくら.jpg', 'shift_jis')]),
    'short_utf8': ('utf-8', [entry('图片.jpg')]),
    'short_accent': ('utf-8', [entry('café.txt')]),
    'short_emoji': ('utf-8', [entry('🌏.txt')]),
    # Identical raw bytes C2 A9, different intended readings. No guess can satisfy both.
    'ambiguous_utf8': ('utf-8', [entry('©.txt')]),
    'ambiguous_gbk': ('gbk', [entry('漏.txt', 'gbk')]),
})

if __name__ == '__main__':
    rows = []
    for key, (codec, entries) in cases.items():
        write_zip(ROOT / (key + '.zip'), entries)
        rows.append('\t'.join([key, codec, *(item[-1] for item in entries)]))
    (ROOT / 'expected.tsv').write_text('\n'.join(rows) + '\n', encoding='utf-8')
