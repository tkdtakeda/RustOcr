"""試験用の PDF（tests/fixtures/）を作る。

pdf-rotated.pdf：回転指定（/Rotate 0・90・180・270）付きのページと、表示範囲（CropBox）を
原点からずらしたページ。どれも表示すると文字がまっすぐ読める（ページの回転と逆向きに文字を書いてある）。PDF の文字の位置が、描いた画像の
位置と合うか（src/input/pdf.rs の試験）に使う。

使い方: python3 tools/make_pdf_fixtures.py   （fpdf2 と pypdf が必要）
"""

import io
import pathlib

from fpdf import FPDF
from pypdf import PdfReader, PdfWriter
from pypdf.generic import RectangleObject

OUT = pathlib.Path(__file__).resolve().parent.parent / "tests" / "fixtures" / "pdf-rotated.pdf"


W, H = 595.28, 841.89  # A4（ポイント）


def to_fpdf(rotate: int, x: float, y: float) -> tuple[float, float]:
    """表示したとき（回した後）の左上原点の位置を、回す前のページ（fpdf の左上原点）の位置にする。"""
    return {
        0: (x, y),
        90: (y, H - x),
        180: (W - x, H - y),
        270: (W - y, x),
    }[rotate]


def base_pdf(rotations: list[int]) -> bytes:
    """表示したときに文字がまっすぐ読めるよう、ページの回転と逆向きに文字を書いておく（実際の横向きの表の PDF と同じ作り）。"""
    pdf = FPDF(format="A4", unit="pt")
    pdf.set_font("Helvetica", size=14)
    for i, rotate in enumerate(rotations):
        pdf.add_page()
        wide = rotate in (90, 270)
        texts = [(40, 60, f"Page {i + 1} title")]
        texts += [(60, 160 + row * 40, f"{row + 1}   22.131   21.889   22.005") for row in range(4)]
        texts.append((500, 500) + ("bottom right note",) if wide else (300, 700, "bottom right note"))
        for x, y, text in texts:
            fx, fy = to_fpdf(rotate, x, y)
            with pdf.rotation(rotate, fx, fy):
                pdf.text(fx, fy, text)
    return bytes(pdf.output())


def main() -> None:
    settings = [(0, None), (90, None), (180, None), (270, None), (90, (20, 30, 575, 812))]
    reader = PdfReader(io.BytesIO(base_pdf([r for r, _ in settings])))
    writer = PdfWriter()
    for page, (rotate, crop) in zip(reader.pages, settings):
        if rotate:
            page.rotate(rotate)
        if crop:
            page.cropbox = RectangleObject(crop)
        writer.add_page(page)
    OUT.parent.mkdir(parents=True, exist_ok=True)
    with OUT.open("wb") as f:
        writer.write(f)
    print(f"{OUT} を作りました（{len(settings)} ページ）")


if __name__ == "__main__":
    main()
