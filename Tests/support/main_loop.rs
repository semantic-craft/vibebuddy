use sonori_macos_sys::NativeEventLoopBridge;
use std::{sync::mpsc, thread, time::Duration};

pub fn pump_until<T>(rx: &mpsc::Receiver<T>, limit: Duration) -> T {
    let (done, stop) = mpsc::channel::<()>();
    thread::scope(|scope| {
        let watchdog = scope.spawn(move || stop.recv_timeout(limit));
        let _done = done;
        loop {
            assert!(
                !watchdog.is_finished(),
                "native callback exceeded {limit:?}"
            );
            match rx.try_recv() {
                Ok(value) => return value,
                Err(mpsc::TryRecvError::Disconnected) => panic!("native worker disconnected"),
                Err(mpsc::TryRecvError::Empty) => {
                    NativeEventLoopBridge::pump_main_run_loop_briefly(Duration::from_millis(10));
                }
            }
        }
    })
}
