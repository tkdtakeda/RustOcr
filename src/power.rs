//! Windows の省電力制御（EcoQoS）でこのアプリが遅くならないようにする。
//!
//! Windows 11 は、前面にないプロセス（ブラウザを見ている間の本アプリなど）を「後ろで動く処理」とみなし、
//! 省電力コア・低いクロックで動かすことがある。高性能コアと省電力コアが混在するノート PC で、
//! 同じ計算が前面のとき（gpu-check：7.0 秒）より約 1.8 倍遅くなった（アプリ：12.5〜13.3 秒）。
//! 読み取りは利用者が待っている処理なので、このプロセスだけ速さの制限を外すよう OS に伝える。
//! 環境変数 `RUST_OCR_ALLOW_THROTTLE=1` で従来どおり（比較用）。Windows 以外では何もしない。

/// 速さの制限を外すよう OS に頼む。結果（成否）を返す。
pub fn keep_full_speed() -> bool {
    if std::env::var("RUST_OCR_ALLOW_THROTTLE").is_ok() {
        return false;
    }
    imp::keep_full_speed()
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling, SetProcessInformation,
    };

    pub fn keep_full_speed() -> bool {
        // ControlMask で「実行速度」を自分で決めると宣言し、StateMask を 0（制限しない）にする
        let state = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: 0,
        };
        // SAFETY: 自プロセスの疑似ハンドルと、正しい大きさの構造体を渡すだけ
        unsafe {
            SetProcessInformation(
                GetCurrentProcess(),
                ProcessPowerThrottling,
                &state as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
            ) != 0
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn keep_full_speed() -> bool {
        false
    }
}
