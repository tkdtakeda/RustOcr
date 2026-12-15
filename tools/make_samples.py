"""サンプルデータ（web/samples/）を作る。乱数の種を固定しているので、毎回同じものができる。

使い方：
    pip install pillow fpdf2
    python tools/make_samples.py --gothic <ゴシック体.ttf> --hand <手書き風.ttf>

  --gothic  印字に使う日本語フォント（例：IPAゴシック ipag.ttf、Windows なら C:/Windows/Fonts/meiryo.ttc）
  --hand    手書き風のフォント（例：Google Fonts の Yomogi-Regular.ttf。無ければ --gothic を揺らして代用）
"""

import argparse
import random
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont, ImageOps

SEED = 20261215
OUT = Path(__file__).resolve().parent.parent / "web" / "samples"
W, H = 1240, 1754  # A4・150 dpi


def font(path, size):
    return ImageFont.truetype(str(path), size)


def page():
    return Image.new("RGB", (W, H), "white")


def invoice(g):
    im = page()
    d = ImageDraw.Draw(im)
    d.text((W // 2, 110), "御 請 求 書", font=font(g, 64), fill="black", anchor="mm")
    d.text((90, 220), "株式会社 青空商事 御中", font=font(g, 40), fill="black")
    d.line((90, 272, 640, 272), fill="black", width=2)
    d.text((W - 90, 220), "2026年12月15日", font=font(g, 30), fill="black", anchor="ra")
    d.text((W - 90, 270), "請求番号 INV-2026-1215", font=font(g, 26), fill="black", anchor="ra")
    d.text((W - 90, 330), "みなと文具株式会社", font=font(g, 30), fill="black", anchor="ra")
    d.text((W - 90, 372), "東京都港区海岸1-2-3", font=font(g, 24), fill="black", anchor="ra")
    d.text((90, 420), "下記のとおりご請求申し上げます。", font=font(g, 30), fill="black")
    d.text((90, 490), "ご請求金額  ¥23,320（税込）", font=font(g, 44), fill="black")
    cols = [90, 600, 760, 940, W - 90]
    heads = ["品名", "数量", "単価", "金額"]
    rows = [
        ["コピー用紙 A4 500枚", "10", "480", "4,800"],
        ["トナーカートリッジ 黒", "2", "8,200", "16,400"],
        ["クリアファイル 20枚入", "3", "300", "900"],
        ["小計", "", "", "22,100"],
        ["消費税（10%）", "", "", "2,210"],
    ]
    y0, rh = 600, 70
    for r in range(len(rows) + 2):
        d.line((cols[0], y0 + r * rh, cols[-1], y0 + r * rh), fill="black", width=2)
    for c in cols:
        d.line((c, y0, c, y0 + (len(rows) + 1) * rh), fill="black", width=2)
    f = font(g, 30)
    for i, h in enumerate(heads):
        d.text(((cols[i] + cols[i + 1]) // 2, y0 + rh // 2), h, font=f, fill="black", anchor="mm")
    for r, row in enumerate(rows, start=1):
        for i, v in enumerate(row):
            y = y0 + r * rh + rh // 2
            if i == 0:
                d.text((cols[0] + 16, y), v, font=f, fill="black", anchor="lm")
            else:
                d.text((cols[i + 1] - 16, y), v, font=f, fill="black", anchor="rm")
    d.text((90, 1110), "お振込先：みなと銀行 本店営業部 普通 1234567", font=font(g, 28), fill="black")
    d.text((90, 1160), "お支払期限：2027年1月31日", font=font(g, 28), fill="black")
    return im


def table(g):
    im = page()
    d = ImageDraw.Draw(im)
    d.text((W // 2, 100), "御 見 積 書", font=font(g, 56), fill="black", anchor="mm")
    cols = [80, 200, 640, 800, 960, W - 80]
    heads = ["No.", "項目", "数量", "単位", "金額"]
    rows = [["1", "ノートパソコン", "5", "台", "650,000"], ["2", "液晶モニター 24型", "5", "台", "125,000"],
            ["3", "設定作業", "1", "式", "50,000"], ["4", "保守（1年）", "5", "台", "60,000"],
            ["", "合計", "", "", "885,000"]]
    y0, rh = 220, 64
    f = font(g, 28)
    for r in range(len(rows) + 2):
        d.line((cols[0], y0 + r * rh, cols[-1], y0 + r * rh), fill="black", width=2)
    for c in cols:
        d.line((c, y0, c, y0 + (len(rows) + 1) * rh), fill="black", width=2)
    for i, h in enumerate(heads):
        d.text(((cols[i] + cols[i + 1]) // 2, y0 + rh // 2), h, font=f, fill="black", anchor="mm")
    for r, row in enumerate(rows, start=1):
        for i, v in enumerate(row):
            y = y0 + r * rh + rh // 2
            anchor = "lm" if i in (1,) else "mm" if i in (0, 3) else "rm"
            x = cols[i] + 14 if anchor == "lm" else (cols[i] + cols[i + 1]) // 2 if anchor == "mm" else cols[i + 1] - 14
            d.text((x, y), v, font=f, fill="black", anchor=anchor)
    return im.crop((0, 0, W, 720))


def vertical(g):
    im = Image.new("RGB", (900, 1100), "white")
    d = ImageDraw.Draw(im)
    f = font(g, 44)
    cols = ["吾輩は猫である。", "名前はまだ無い。", "どこで生れたか", "とんと見当がつかぬ。"]
    for c, text in enumerate(cols):
        x = 760 - c * 120
        for i, ch in enumerate(text):
            if ch in "。、":
                d.text((x + 22, 80 + i * 56 - 18), ch, font=f, fill="black")
            else:
                d.text((x, 80 + i * 56), ch, font=f, fill="black")
    return im


def handwriting(g, hand, rnd):
    im = Image.new("RGB", (1100, 900), (252, 250, 243))
    d = ImageDraw.Draw(im)
    for y in range(140, 880, 90):  # 罫線
        d.line((50, y, 1050, y), fill=(190, 205, 225), width=2)
    lines = ["12/15 打ち合わせメモ", "・見積書を金曜までに送る", "・会議室 3F-B 14:00〜", "・担当 たなか 090-1234-5678", "・資料は5部コピー", "忘れずに！"]
    for li, text in enumerate(lines):
        x = 70 + rnd.randint(-8, 8)
        base = 120 + li * 90
        for ch in text:
            size = rnd.randint(40, 50)
            glyph = Image.new("RGBA", (size * 2, size * 2), (0, 0, 0, 0))
            gd = ImageDraw.Draw(glyph)
            gd.text((size // 2, size // 3), ch, font=font(hand, size), fill=(25, 40, 110, 255))
            glyph = glyph.rotate(rnd.uniform(-6, 6), resample=Image.BICUBIC)
            im.paste(glyph, (x - size // 2, base - size - rnd.randint(-4, 4)), glyph)
            x += int(size * (0.62 if ch.isascii() else 0.98)) + rnd.randint(-2, 3)
    return im


def photo(inv, rnd):
    im = inv.resize((W // 2 * 2 // 2, H // 2 * 2 // 2)).convert("RGB")
    im = im.resize((900, 1273))
    im = im.rotate(-4, resample=Image.BICUBIC, expand=True, fillcolor=(120, 110, 100))
    w, h = im.size
    # 斜めから撮ったような台形の歪み
    coeffs = perspective_coeffs([(0, 0), (w, 0), (w, h), (0, h)], [(30, 10), (w - 10, 40), (w - 40, h - 10), (0, h - 30)])
    im = im.transform((w, h), Image.PERSPECTIVE, coeffs, Image.BICUBIC, fillcolor=(120, 110, 100))
    # 左上が明るく右下が暗い、なめらかな影
    vert = Image.linear_gradient("L").resize((w, h))
    horiz = Image.linear_gradient("L").rotate(90, expand=True).resize((w, h))
    shade = ImageOps.invert(Image.blend(vert, ImageOps.mirror(horiz), 0.5)).point(lambda v: 150 + v * 105 // 255)
    im = Image.composite(im, Image.new("RGB", (w, h), (40, 35, 30)), shade)
    noise = Image.effect_noise((w, h), 18).convert("RGB")
    im = Image.blend(im, noise, 0.07).filter(ImageFilter.GaussianBlur(0.6))
    return im


def perspective_coeffs(src, dst):
    # dst の点 → src の点 への変換係数（PIL の PERSPECTIVE は出力→入力）
    a = []
    b = []
    for (x, y), (u, v) in zip(dst, src):
        a.append([x, y, 1, 0, 0, 0, -u * x, -u * y])
        a.append([0, 0, 0, x, y, 1, -v * x, -v * y])
        b.extend([u, v])
    return solve(a, b)


def solve(a, b):
    n = len(b)
    m = [row[:] + [b[i]] for i, row in enumerate(a)]
    for c in range(n):
        p = max(range(c, n), key=lambda r: abs(m[r][c]))
        m[c], m[p] = m[p], m[c]
        for r in range(n):
            if r != c:
                f = m[r][c] / m[c][c]
                m[r] = [x - f * y for x, y in zip(m[r], m[c])]
    return [m[i][n] / m[i][i] for i in range(n)]


def letter(g):
    im = Image.new("RGB", (1100, 760), "white")
    d = ImageDraw.Draw(im)
    text = ["お知らせ", "年末年始の営業について", "12月29日から1月3日まで休業いたします。",
            "1月4日（月）より通常どおり営業いたします。", "ご不便をおかけしますが、よろしくお願いいたします。"]
    for i, t in enumerate(text):
        d.text((80, 70 + i * 120), t, font=font(g, 52 if i == 0 else 34), fill="black")
    return im


def fax_pages(g):
    p1 = Image.new("L", (1240, 900), 255)
    d = ImageDraw.Draw(p1)
    d.text((620, 90), "FAX 送付状", font=font(g, 60), fill=0, anchor="mm")
    for i, t in enumerate(["宛先：青空商事 総務部 御中", "送信元：みなと文具 営業部", "枚数：本状を含め 2 枚", "件名：納品日のご連絡"]):
        d.text((100, 220 + i * 90), t, font=font(g, 38), fill=0)
    p2 = Image.new("L", (1240, 900), 255)
    d = ImageDraw.Draw(p2)
    for i, t in enumerate(["ご注文の品は12月20日（日）に納品いたします。", "受け取りのご担当者さまをお知らせください。", "お問い合わせ：03-1234-5678"]):
        d.text((100, 160 + i * 110), t, font=font(g, 38), fill=0)
    return [p.point(lambda v: 255 if v > 128 else 0, mode="1") for p in (p1, p2)]


def text_pdf(g, path):
    from fpdf import FPDF

    pdf = FPDF()
    pdf.add_font("jp", "", str(g))
    pdf.add_page()
    pdf.set_font("jp", size=20)
    pdf.cell(0, 14, "文字データ入りの PDF", new_x="LMARGIN", new_y="NEXT")
    pdf.set_font("jp", size=13)
    for t in ["この PDF には文字が入っているので、OCR をせずに取り出せます。", "そのため、速くて正確です。",
              "「読み取り設定」で外すと、画像として OCR し直せます。"]:
        pdf.cell(0, 10, t, new_x="LMARGIN", new_y="NEXT")
    pdf.add_page()
    pdf.set_font("jp", size=13)
    pdf.cell(0, 10, "2 ページ目：ページごとに結果が分かれます。", new_x="LMARGIN", new_y="NEXT")
    pdf.output(str(path))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--gothic", required=True)
    ap.add_argument("--hand")
    a = ap.parse_args()
    g = Path(a.gothic)
    hand = Path(a.hand) if a.hand else g
    rnd = random.Random(SEED)
    OUT.mkdir(parents=True, exist_ok=True)

    inv = invoice(g)
    inv.save(OUT / "invoice.png", optimize=True)
    table(g).save(OUT / "table.png", optimize=True)
    vertical(g).save(OUT / "vertical.png", optimize=True)
    handwriting(g, hand, rnd).save(OUT / "handwriting.png", optimize=True)
    photo(inv, rnd).save(OUT / "photo.jpg", quality=82)
    letter(g).rotate(180).save(OUT / "upside-down.png", optimize=True)
    # 斜めに取り込んだスキャン：見積書を反時計回りに 5° 傾ける（傾いたままだと表の読む順が崩れる）
    table(g).rotate(5, resample=Image.Resampling.BICUBIC, expand=True, fillcolor="white").point(lambda v: min(v, 246)).save(OUT / "skewed.png", optimize=True)
    # 横向きに取り込んだスキャン：見積書を時計回りに 90° 回し、紙の地色を少し付ける
    table(g).transpose(Image.Transpose.ROTATE_270).point(lambda v: min(v, 246)).save(OUT / "sideways.png", optimize=True)
    f1, f2 = fax_pages(g)
    f1.save(OUT / "fax-2pages.tif", compression="group4", save_all=True, append_images=[f2], dpi=(150, 150))
    scan1 = letter(g).convert("L").point(lambda v: min(255, v + 12)).convert("RGB")
    scan2 = vertical(g).convert("RGB")
    scan1.save(OUT / "scan-2pages.pdf", resolution=150, save_all=True, append_images=[scan2])
    text_pdf(g, OUT / "text-layer.pdf")
    for p in sorted(OUT.iterdir()):
        print(f"{p.name:22s} {p.stat().st_size // 1024:6d} KB")


if __name__ == "__main__":
    main()
