//! 画面を開かずに動く診断用の起動方法（bat から呼ぶ）。
//!
//! - `RustOcr.exe --gpu-check 保存先 画像…`：GPU で速くなるかを確かめる（gpu-check.bat）
//! - `RustOcr.exe --bench-cpu 画像`：上の確認の子プロセス（標準の部品の CPU で読む）
//!
//! 新しい診断は `COMMANDS` に 1 行足せば増やせる。

use std::path::Path;

use rust_ocr::app::AppPaths;

type Command = fn(&[String]) -> i32;

const COMMANDS: [(&str, Command); 2] = [("--gpu-check", gpu_check), ("--bench-cpu", bench_cpu)];

/// 診断の指定があれば実行して終了コードを返す。無ければ `None`（画面を開く）。
pub fn run(args: &[String]) -> Option<i32> {
    let name = args.get(1)?;
    let (_, command) = COMMANDS.iter().find(|(n, _)| n == name)?;
    attach_console();
    Some(command(&args[2..]))
}

fn gpu_check(args: &[String]) -> i32 {
    const USAGE: &str = "使い方：RustOcr.exe --gpu-check 結果の保存先 画像ファイル…";
    let Some((out, images)) = args.split_first() else {
        println!("{USAGE}");
        return 2;
    };
    if images.is_empty() {
        println!("{USAGE}");
        return 2;
    }
    let paths = AppPaths::discover();
    let images: Vec<&Path> = images.iter().map(Path::new).collect();
    match rust_ocr::gpu_check::run(&paths, &images) {
        Ok(text) => {
            let summary = text.split("――― 以下").next().unwrap_or(&text);
            println!("\n{summary}");
            if let Err(e) = std::fs::write(out, &text) {
                println!("結果を保存できませんでした：{e}");
                return 1;
            }
            println!("結果（読み取った文字を含む）を保存しました：{out}");
            0
        }
        Err(e) => {
            println!("確認できませんでした：{e}");
            1
        }
    }
}

/// gpu-check の子プロセス：標準の部品の CPU で読み、結果を JSON 1 行で出す。
fn bench_cpu(args: &[String]) -> i32 {
    let Some(image) = args.first() else {
        eprintln!("画像を指定してください");
        return 2;
    };
    match rust_ocr::gpu_check::bench_cpu(&AppPaths::discover(), Path::new(image)) {
        Ok(json) => {
            println!("{json}");
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

/// 画面用の exe（コンソール窓を持たない）でも、bat の窓に文字を出せるようにする。
/// 出力先がすでにある（パイプで受け取る子プロセスなど）ときは何もしない。
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE};
    // SAFETY: どちらも引数に値を渡すだけの Win32 API で、失敗しても害はない（出力が出ないだけ）。
    unsafe {
        let out = GetStdHandle(STD_OUTPUT_HANDLE);
        if out.is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

#[cfg(not(windows))]
fn attach_console() {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_or_missing_argument_opens_the_window() {
        assert_eq!(run(&["RustOcr".into()]), None);
        assert_eq!(run(&["RustOcr".into(), "invoice.png".into()]), None);
    }

    #[test]
    fn gpu_check_without_images_shows_usage() {
        assert_eq!(run(&["RustOcr".into(), "--gpu-check".into(), "out.txt".into()]), Some(2));
    }
}
