# RustOcr — 画像・PDF から文字を読み取る

画像（jpg / png / tif / pdf など）をドロップするだけで、PaddleOCR（PP-OCR）のモデルで文字を読み取ります。
画面はブラウザ（Edge など）、読み取りは手元の PC 上の Rust プログラムが行います。**ファイルは外部に送信しません。**
初回の準備が済めばインターネット接続は不要です。

## すぐ使う（Windows）

1. **`build.bat` をダブルクリック**
   - 初回だけ、モデルと DLL（約 77 MB。GPU 用を含む）を PyPI から取得し、ビルドします（数分）。
   - 終わると `dist\RustOcr` フォルダができ、「今すぐ起動するか」を聞かれます。
2. **`run.bat` をダブルクリック** → ブラウザで画面が開きます。
3. 画面にファイルをドロップ（または `Ctrl+V` で貼り付け／クリックして選択）→ 右上の青いボタンを押すだけ。

- 終了：画面右上の「︙ → 終了」、または黒いウインドウを閉じる。
- 使い方は画面の `?`（または `F1`）の取扱説明書に「3 分で使う」からまとめています。
- 動作確認用に、画面左下のフラスコ（サンプル）から 11 種類のサンプルを読み込めます。**サンプルだけを消す**ボタンもあります。

### ブラウザなしのデスクトップ版（試作・Rust だけで作成）

画面も Rust（GPUI）で作ったデスクトップ版を作っています（いまは段階 2）。ブラウザ版と同じ読み取りエンジンを使います。

1. **`build-desktop.bat` をダブルクリック**（初回は 5〜15 分。必要な Rust 1.100 を rustup で入れてから、それでビルドします。普段使いの Rust の版は変えません）
2. 終わると自動で起動します。次からは **`run-desktop.bat`**（ファイルをこの bat にドロップしても追加されます）。

- いまできること：ドロップ／`Ctrl+V`／`Ctrl+O`（選択）で追加、`Ctrl+Enter` で読み取り、`Esc` で中止、画像上の枠と文字一覧の対応（クリックで選択）、要確認の表示、PDF などの頁切替（`PageUp` / `PageDown`）、文字の検索（日本語入力可）、全文コピー。
- 直す・確かめる：行をダブルクリックか `Enter` で直す（`Enter` で確定して次の行へ、`Shift+Enter` で前の行へ、`Esc` でやめる）。`Space` で「確認済み」、`F8` で次の要確認の行へ。直した行は「元の読み取りに戻す」ができます（取り消しも可）。
- 文字の出どころ：画像の見出しに「PDF の文字」「OCR」を表示。PDF の文字の並びがおかしいときは「画像として読み直す」で、そのページだけ OCR し直せます（知らせの「元に戻す」で戻せます）。
- 出力：右上のボタンでクリップボード・txt・csv・json・md（`Ctrl+S`）。前回選んだ形式を覚えます。
- 読み取り設定（左端のアイコンか `Ctrl+,`）：速さと精度・向きの自動補正・PDF の文字を使うか・PDF の細かさ・捨てる行の基準・要確認の基準・表記の補正・出力のまとめ方。変えると自動で保存（`%APPDATA%\RustOcr\desktop-settings.json`）。
- 向き・傾きを直して読み直す：画像の下に出る帯から「左へ 90°」「右へ 90°」（`[` / `]`）、「傾き x.x°」で傾き補正の入り切り。そのページだけ読み直します。
- 元に戻す：`Ctrl+Z`（やり直しは `Ctrl+Y`）または知らせの「元に戻す」。行の直し・確認済み・ファイルを外す・読み直し・サンプルだけ消す・設定の変更・履歴を消す、が対象です。
- ファイルを外す：一覧の行の × か `Delete`（一覧を選んでいるとき。`↑` / `↓` で移動）。
- サンプル（左下のフラスコ）：11 種類を exe に内蔵。「すべて入れる」か 1 件ずつ入れ、「サンプルだけを消す」で自分のファイルを残して片付けられます。
- 履歴（左の時計）：いつ・何を・どの設定で読み取ったかを最大 50 件（読み取った文字は残しません。`%APPDATA%\RustOcr\desktop-history.json`）。
- 取扱説明書（左下の ? か `F1`）：脇に開くので、見ながら操作できます。`Esc` で閉じます。
- ブラウザ版は段階 3 で外します（それまでは両方を残します）。
- ビルドには Windows SDK（Visual Studio Build Tools の「C++ によるデスクトップ開発」に含まれる）の `fxc.exe` を使います。

### GPU で速くなるか確かめる（任意）

Intel Iris Xe などの内蔵 GPU でも、DirectML で読み取りを速くできることがあります（効果は PC によって違います）。

1. **調べたい画像を `gpu-check.bat` にドラッグ＆ドロップ**（複数可。1 枚 1〜3 分。結果は `gpu-check.txt` に保存）
2. 「CPU（標準の部品）」「CPU（GPU 版の部品）」「GPU（検出だけ）」「GPU（すべて）」の所要時間と、標準の CPU との文字の違い（文字数・割合）が表示されます。`gpu-check.txt` には方式ごとに読み取った文字も入ります。
3. 速い方式で使うには、起動前に環境変数 `RUST_OCR_DEVICE` を `gpu-det` か `gpu` にします（既定は CPU）。
   GPU を使えない PC では、自動で CPU に戻ります。

### 必要なもの

| 用途 | 必要なもの |
|---|---|
| ビルド | Rust（https://rustup.rs）と、Rust が案内する Visual Studio Build Tools（C++） |
| 実行 | Windows 10/11（64bit）、Microsoft Edge か Chrome |
| 別の PC で実行 | `dist\RustOcr` フォルダをそのままコピー。起動できない場合は「Visual C++ 再頒布可能パッケージ（2015-2022, x64）」を入れてください（ONNX Runtime が使います。ビルドした PC には入っています） |

### 手動でそろえる（社内プロキシ等で `build.bat` の取得に失敗する場合）

`scripts\fetch-deps.ps1` が行うことは次のとおりです。同じファイルを置けば `cargo build --release` だけで動きます。

| 置き場所 | ファイル | 取り出し元（PyPI の wheel = zip） |
|---|---|---|
| `models\` | `PP-OCRv6_det_small.onnx` / `PP-OCRv6_rec_small.onnx` / `ch_ppocr_mobile_v2.0_cls_mobile.onnx` | `rapidocr-3.10.1-py3-none-any.whl` の `rapidocr/models/` |
| `models\` | `rapid_orientation.onnx`（ページの向きの推定。無くても動き、自動では回さないだけ） | `rapid_orientation-0.0.11-py3-none-any.whl` の `rapid_orientation/models/` |
| `runtime\` | `onnxruntime.dll` / `onnxruntime_providers_shared.dll` | `onnxruntime-1.29.0-cp312-cp312-win_amd64.whl` の `onnxruntime/capi/` |
| `runtime\directml\` | `onnxruntime.dll` / `onnxruntime_providers_shared.dll` / `DirectML.dll`（GPU を使うときだけ。無くても CPU で動きます） | `onnxruntime_directml-1.24.4-cp312-cp312-win_amd64.whl` の `onnxruntime/capi/` |
| `runtime\` | `pdfium.dll` | `pypdfium2-5.15.2-py3-none-win_amd64.whl` の `pypdfium2_raw/` |

## 読める形式

| 形式 | 扱い |
|---|---|
| jpg / jpeg / png / bmp / gif / webp / tga / ico / pnm / qoi | そのまま読み取り（スマホ写真の向き＝EXIF も反映） |
| tif / tiff | 複数ページ・FAX（G3/G4）・CMYK にも対応 |
| pdf | 文字データ入りの PDF はそれを取り出す（速く正確）。スキャン PDF は画像にして読み取り |
| heic / avif | 未対応（理由と回避方法を画面に表示します） |

**ページの向き・傾き**：斜め（±45° まで）・横向き（90°）・逆さま（180°）に取り込んだページは、読み取る前に自動でまっすぐ・正しい向きに直します。傾いたままだと表の行や縦書きの列の読む順が崩れるためです。
- 傾きは、見つけた文字の行の向き（長さで重み付けした中央値）から求めます。0.5° 未満は直しません。
- 直さなかったページは、これまでと同じ速さです。直したページは文字の場所を探し直すため、1 ページあたり 0.4〜2 秒ほど余分にかかります（傾きが大きいほど画像が広がり、時間がかかります）。
- 違うときは、画像の上の「傾き ○° を補正」の札（押すと傾きを直さずに読み直す）や回転ボタン（`[` `]` キー）で、そのページだけ読み直せます。
- 位置情報（CSV・JSON の座標）は、直した後の画像が基準です（JSON には直した傾きと回した角度も入ります）。

**手書き文字について**：活字に比べると精度は下がります。確からしさが低い行には「要確認」の札が付くので、画像と見比べてその場で直してください（`F8` で次の要確認へ）。

## 起動オプション（環境変数）

| 変数 | 既定 | 内容 |
|---|---|---|
| `RUST_OCR_PORT` | 8765 | 使うポート（使用中なら次の番号を順に試します）。`127.0.0.1` にだけ公開します |
| `RUST_OCR_NO_BROWSER` | なし | `1` でブラウザを自動で開かない |
| `RUST_OCR_DEVICE` | `cpu` | `gpu-det`：文字の場所を探す処理だけ GPU、`gpu`：すべて GPU（DirectML）。使えなければ CPU |
| `RUST_OCR_ALLOW_THROTTLE` | なし | `1` で Windows の省電力制御（裏で動くアプリを遅くする）の解除をしない（比較用） |
| `RUST_LOG` | なし | `rust_ocr=debug` で、ページごとの工程別の所要時間（検出・傾き・向き・認識など）を表示。`run-debug.bat` で起動すると、これを `debug-log.txt` に書き出します |

## フォルダ構成

```
build.bat / run.bat        Windows 用のビルド・起動（ブラウザ版）
build-desktop.bat / run-desktop.bat  デスクトップ版（GPUI）のビルド・起動
run-debug.bat              工程別の所要時間を debug-log.txt に記録して起動
gpu-check.bat              GPU で速くなるかの確認（画像をドロップ）
scripts/                   fetch-deps.ps1（モデル・DLL 取得）/ make-dist.ps1（配布フォルダ作成）
src/                       Rust（バックエンド）
  main.rs                  起動・二重起動の検出・終了
  app.rs                   フォルダの探索、ONNX Runtime（CPU / GPU 版）の選択、エンジンと読み込み器の組み立て
  gpu_check.rs             CPU / GPU の速さと結果の比較（--gpu-check）
  power.rs                 Windows の省電力制御で遅くならないようにする
  http/                    API（/api/status, /api/jobs …）と画面ファイルの配信
  jobs/                    読み取りの受付・進み具合・取り消し（1 本の作業スレッド）
  input/                   形式ごとの読み込み器（raster / tiff / pdf / 未対応形式）
  ocr/                     OCR エンジンの抽象（OcrEngine）・図形処理・読み順
    device.rs              推論の装置（CPU / GPU）の選び方とセッションの作成
    resize.rs              画像の縮小（大きな画像は SIMD で速く）
    orientation.rs         ページの向きの抽象（PageOrienter）と回転
    skew.rs                ページの傾きの推定（文字の行の向きから）と補正
    doc_orientation.rs     向きの推定の実装（PP-LCNet・4 方向）
    ppocr/                 PP-OCR 実装（検出 det / 向き cls / 認識 rec）
web/                       画面（HTML + CSS + 素の JavaScript、ビルド不要）
  js/core/                 名前空間・イベントバス・登録簿・状態（Store）
  js/services/             API 呼び出し・読み取りの実行・ファイル受け付け
  js/features/             表記の補正・出力形式・サンプル・取扱説明書の中身
  js/ui/                   画面の各部品（上部バー・左レール・パネル・ビューア・文字一覧…）
  samples/                 サンプル（tools/make_samples.py で再生成できます）
  vendor/fontawesome/      Font Awesome Free 7.3.1（オフラインで使うため同梱）
tests/e2e.js               画面の通し確認（Playwright）
tests/fixtures/            試験用のファイル
tools/make_samples.py      サンプル画像・PDF の生成
tools/check_bat.py         bat が cmd.exe で読める書き方か確認（括弧の中のラベル・飛び先・改行など）
tools/make_pdf_fixtures.py 試験用の PDF（tests/fixtures/。回転指定・表示範囲のずれ）の生成
docs/                      レイアウト案 5 つと評価、残件
desktop/                   デスクトップ版（画面も Rust。GPUI / gpui-component）
  assets/icons/fa/         Font Awesome Free の SVG（実行ファイルに埋め込む）
  src/main.rs              起動・窓の作成
  src/ocr_service.rs       読み取りエンジン（src/ の jobs）を画面から使う窓口と、画面用のデータ
  src/model.rs             画面の状態（ファイル・選択・進み具合）。描画と分けて試験する
  src/theme.rs / icons.rs  色（ブラウザ版と同じ値）・アイコン
  src/ui/                  画面の各部品（app_view：全体と操作 / file_list / viewer / text_pane / toast）
```

## 機能を足すとき

登録簿に 1 つ足せば、画面・メニュー・取扱説明書に自動で出ます（既存のコードは書き換え不要）。

| 足したいもの | 足す場所 |
|---|---|
| 出力形式（例：Word） | `RO.exporters.register({...})` — `web/js/features/exporters.js` を参照 |
| 表記の補正（例：旧字体→新字体） | `RO.textFilters.register({...})` — `web/js/features/text-filters.js` |
| 左レールのパネル | `RO.panels.register({...})` — `web/js/ui/panels/` |
| 取扱説明書の章 | `RO.helpChapters.register({...})` — `web/js/features/help-content.js` |
| サンプル | `RO.sampleSets.register({...})` — `web/js/features/samples.js` |
| 入力形式（例：HEIC） | Rust の `DocumentLoader` を実装し `input::default_registry` に登録 |
| OCR エンジン（例：PaddleOCR-VL、GPU 版） | Rust の `OcrEngine` を実装し `app::build_ocr` で選ぶ |
| ページの向きの推定（別のモデル） | Rust の `PageOrienter` を実装し `app::build_ocr` で選ぶ |

## 開発者向け

```bash
cargo test --workspace --release
```

```bash
cargo run --release -p rust-ocr-desktop -- web/samples/invoice.png
```

```bash
RUST_OCR_NO_BROWSER=1 RUST_OCR_PORT=8799 cargo run --release
```

```bash
python3 tools/check_bat.py
```

```bash
node tests/e2e.js http://127.0.0.1:8799/ shots
```

Linux / macOS では `runtime/` に `libonnxruntime.so|.dylib` と `libpdfium.so|.dylib` を置けば動きます。

## ライセンス（同梱・取得するもの）

| もの | ライセンス |
|---|---|
| PP-OCR モデル（PaddleOCR / RapidOCR 配布） | Apache-2.0 |
| 文書の向きの推定モデル（RapidAI rapid-orientation 配布） | Apache-2.0 |
| ONNX Runtime（CPU 版・DirectML 版） | MIT |
| DirectML（onnxruntime-directml 配布） | Microsoft DirectML ライセンス（再頒布可） |
| PDFium（pypdfium2 配布） | BSD-3-Clause / Apache-2.0 |
| Font Awesome Free | アイコン CC BY 4.0 / フォント SIL OFL 1.1 / コード MIT |
| サンプル生成に使うフォント（IPAゴシック・Yomogi） | IPA フォントライセンス / SIL OFL 1.1（生成物のみ同梱） |
