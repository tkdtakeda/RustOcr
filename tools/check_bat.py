"""Windows の .bat を、cmd.exe が読めない書き方になっていないか確かめる（Linux でも動く）。

確かめること：
  - ASCII だけ（日本語は cmd.exe の文字コードで化けるため、表示は PowerShell 側で行う）
  - 改行が CRLF
  - if (...) / for (...) の括弧の中にラベル（:name）を置いていない（置くと bat 全体が読めず、窓がすぐ閉じる）
  - goto / call の飛び先のラベルがある

使い方: python3 tools/check_bat.py [ファイル...]（省略時はリポジトリ直下の *.bat）
"""

import pathlib
import re
import sys


def check(path: pathlib.Path) -> list[str]:
    errors = []
    data = path.read_bytes()
    try:
        text = data.decode("ascii")
    except UnicodeDecodeError:
        return [f"{path.name}: ASCII 以外の文字があります"]
    if re.search(rb"(?<!\r)\n", data):
        errors.append(f"{path.name}: 改行が CRLF でない行があります")
    labels = set()
    jumps = []
    depth = 0
    for no, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line.lower().startswith("rem ") or line.startswith("::"):
            continue
        if line.startswith(":"):
            if depth > 0:
                errors.append(f"{path.name}:{no}: 括弧の中にラベル {line} があります")
            labels.add(line[1:].split()[0].lower())
            continue
        for m in re.finditer(r"\b(?:goto|call)\s+:(\w+)", line, re.IGNORECASE):
            jumps.append((no, m.group(1).lower()))
        # echo の中の括弧（^ で逃がしたものを含む）は数えない
        code = re.sub(r"\^.", "", line)
        if not re.match(r"echo[\s.]", code, re.IGNORECASE):
            code = re.sub(r"'[^']*'|\"[^\"]*\"", "", code)
            depth += code.count("(") - code.count(")")
            depth = max(depth, 0)
    if depth != 0:
        errors.append(f"{path.name}: 括弧が閉じていません")
    for no, label in jumps:
        if label not in labels and label != "eof":
            errors.append(f"{path.name}:{no}: 飛び先 :{label} がありません")
    return errors


def main() -> int:
    root = pathlib.Path(__file__).resolve().parent.parent
    files = [pathlib.Path(a) for a in sys.argv[1:]] or sorted(root.glob("*.bat"))
    errors = [e for f in files for e in check(f)]
    for e in errors:
        print(e)
    print(f"{len(files)} 個の bat を確認：{'問題なし' if not errors else f'{len(errors)} 件の問題'}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
