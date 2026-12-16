//! 起動：部品を組み立ててサーバーを立て、ブラウザで画面を開く。

use std::net::SocketAddr;
use std::sync::Arc;

use rust_ocr::app::{AppPaths, build_loaders, build_ocr};
use rust_ocr::http::{AppState, router};
use rust_ocr::jobs::JobManager;
use tokio::sync::Notify;

const DEFAULT_PORT: u16 = 8765;
const PORT_TRIES: u16 = 10;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let full_speed = rust_ocr::power::keep_full_speed();
    tracing::debug!(
        "logical_cpus={} full_speed={full_speed}",
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0)
    );

    // GPU の確認：rust-ocr.exe --gpu-check 保存先 画像…（gpu-check.bat から）
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--gpu-check") => return gpu_check(&args[2..]),
        Some("--bench-cpu") => return bench_cpu(&args[2..]),
        _ => {}
    }

    let port: u16 = std::env::var("RUST_OCR_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT);
    let open_browser = std::env::var("RUST_OCR_NO_BROWSER").is_err();

    // すでに起動していれば、画面だけ開いて終わる（run.bat の二度押し対策）
    if already_running(port).await {
        let url = format!("http://127.0.0.1:{port}/");
        println!("すでに起動しています。画面を開きます：{url}");
        if open_browser {
            let _ = webbrowser::open(&url);
        }
        return Ok(());
    }

    let paths = AppPaths::discover();
    println!("画面のフォルダ：{}", paths.web.display());
    let loaders = build_loaders(&paths);
    let ocr = build_ocr(&paths, rust_ocr::ocr::device::Accel::from_env());
    match &ocr {
        Ok(p) => {
            println!("OCR エンジン：{}", p.engine.name());
            if let Some(o) = &p.orienter {
                println!("ページの向き：{}（横向き・逆さまのページを自動で直します）", o.name());
            }
        }
        Err(r) => println!("OCR エンジンを準備できませんでした：{r}"),
    }
    for f in loaders.formats().iter().filter(|f| !f.available) {
        println!("使えない形式：{}（{}）", f.name, f.reason.clone().unwrap_or_default());
    }

    let shutdown = Arc::new(Notify::new());
    let state = AppState { jobs: JobManager::start(ocr, loaders.clone()), loaders, shutdown: shutdown.clone() };
    let app = router(state, paths.web.clone());

    let (listener, bound) = bind(port).await?;
    let url = format!("http://127.0.0.1:{bound}/");
    println!("\n起動しました：{url}\nこの画面を閉じるとアプリも終わります（Ctrl+C でも終了）。\n");
    if open_browser {
        let _ = webbrowser::open(&url);
    }

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = shutdown.notified() => {}
            }
            println!("終了します。");
        })
        .await?;
    Ok(())
}

fn gpu_check(args: &[String]) -> anyhow::Result<()> {
    let (Some(out), images) = (args.first(), &args[1.min(args.len())..]) else {
        println!("使い方：rust-ocr.exe --gpu-check 結果の保存先 画像ファイル…");
        return Ok(());
    };
    if images.is_empty() {
        println!("使い方：rust-ocr.exe --gpu-check 結果の保存先 画像ファイル…");
        return Ok(());
    }
    let paths = AppPaths::discover();
    let images: Vec<&std::path::Path> = images.iter().map(std::path::Path::new).collect();
    match rust_ocr::gpu_check::run(&paths, &images) {
        Ok(text) => {
            let summary = text.split("――― 以下").next().unwrap_or(&text);
            println!("\n{summary}");
            std::fs::write(out, &text)?;
            println!("結果（読み取った文字を含む）を保存しました：{out}");
        }
        Err(e) => println!("確認できませんでした：{e}"),
    }
    Ok(())
}

/// gpu-check の子プロセス：標準の部品の CPU で読み、結果を JSON 1 行で出す。
fn bench_cpu(args: &[String]) -> anyhow::Result<()> {
    let Some(image) = args.first() else { anyhow::bail!("画像を指定してください") };
    let paths = AppPaths::discover();
    match rust_ocr::gpu_check::bench_cpu(&paths, std::path::Path::new(image)) {
        Ok(json) => println!("{json}"),
        Err(e) => anyhow::bail!(e),
    }
    Ok(())
}

/// 127.0.0.1 だけで待ち受ける（ほかの PC からは使えない）。使用中なら次の番号を試す。
async fn bind(port: u16) -> anyhow::Result<(tokio::net::TcpListener, u16)> {
    let mut last_err = None;
    for p in port..port.saturating_add(PORT_TRIES) {
        match tokio::net::TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], p))).await {
            Ok(l) => return Ok((l, p)),
            Err(e) => last_err = Some(e),
        }
    }
    Err(anyhow::anyhow!("待ち受けの番号 {port}〜{} がすべて使用中です：{:?}", port + PORT_TRIES - 1, last_err))
}

/// 指定の番号で、このアプリがすでに動いているか。
async fn already_running(port: u16) -> bool {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let Ok(Ok(mut s)) = tokio::time::timeout(
        std::time::Duration::from_millis(300),
        tokio::net::TcpStream::connect(SocketAddr::from(([127, 0, 0, 1], port))),
    )
    .await
    else {
        return false;
    };
    let req = "GET /api/status HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n";
    if s.write_all(req.as_bytes()).await.is_err() {
        return false;
    }
    let mut buf = vec![0u8; 512];
    let n = tokio::time::timeout(std::time::Duration::from_millis(800), s.read(&mut buf)).await;
    matches!(n, Ok(Ok(n)) if String::from_utf8_lossy(&buf[..n]).contains("rust-ocr"))
}
