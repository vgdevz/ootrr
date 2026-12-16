use std::sync::{Mutex as Mx, MutexGuard as MG};

static LOCK: Mx<()> = Mx::new(());

pub fn hold() -> MG<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
pub fn waits<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let held: MG<'static, ()> = hold();
    let (tx, rx): (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>) = std::sync::mpsc::channel();
    let t: std::thread::JoinHandle<T> = std::thread::spawn(move || {
        tx.send(()).unwrap();
        work()
    });
    rx.recv().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let early: bool = t.is_finished();
    drop(held);
    let out: T = t.join().unwrap();
    assert!(!early, "the writer ended while another writer held the data lock");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_holder_waits_for_the_first() {
        let n: std::sync::Arc<std::sync::atomic::AtomicUsize> = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let m: std::sync::Arc<std::sync::atomic::AtomicUsize> = std::sync::Arc::clone(&n);
        waits(move || {
            let _g: MG<'static, ()> = hold();
            m.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
        assert_eq!(n.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
