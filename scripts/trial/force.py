"""force.py <src> <late|fix|late+fix> : say a Runner's loss 1.2 s after its process ended; and the candidate fix."""
import pathlib, sys
f = pathlib.Path(sys.argv[1]) / "crates/pdo/tests/test_extension/runners.rs"
s = f.read_text()
def sub(a, b):
    global s
    assert s.count(a) == 1, (a, s.count(a)); s = s.replace(a, b)
if "fix" in sys.argv[2]:
    sub("""    relinked: Arc<Mutex<Option<TcpStream>>>,
}

""", """    relinked: Arc<Mutex<Option<TcpStream>>>,
    /// Stopped for another process of the same Runner: its end is no loss.
    replaced: Arc<AtomicBool>,
}

""")
    sub("""            return Ok(link);
        }
        let listener = TcpListener::bind""", """            return Ok(link);
        }
        // The daemon may have opened the link again between the end of a process and the loss said
        // of it: that start still runs. Left alone, it would stop all that runs on the root it
        // shares with the next one.
        if let Some(former) = self.0.spawned.lock().unwrap().get(runner) {
            let mut child = former.child.lock().unwrap();
            if matches!(child.try_wait(), Ok(None)) {
                former.replaced.store(true, Ordering::SeqCst);
                stop_child(&mut child);
            }
        }
        let listener = TcpListener::bind""")
    sub("""        std::thread::spawn(move || loop {
            // blocking: a thread of its own watches the Runner process""", """        let replaced = Arc::new(AtomicBool::new(false));
        let was_replaced = replaced.clone();
        std::thread::spawn(move || loop {
            // blocking: a thread of its own watches the Runner process""")
    sub("""            if exited {
                inbound.closed("the Runner process exited");
""", """            if exited {
                if was_replaced.load(Ordering::SeqCst) {
                    return;
                }
                inbound.closed("the Runner process exited");
""")
    sub("""                relinked: Arc::default(),
            },""", """                relinked: Arc::default(),
                replaced,
            },""")
if "late" in sys.argv[2]:
    sub("""                if let Some(host) = host.lock().unwrap().clone() {
                    host.runner_lost(&name, "its process exited");""", """                std::thread::sleep(Duration::from_millis(1200));
                if let Some(host) = host.lock().unwrap().clone() {
                    host.runner_lost(&name, "its process exited");""")
sub("""            "--reconnect-ms".to_string(),
            "1000".to_string(),""", """            "--reconnect-ms".to_string(),
            "300".to_string(),""")
f.write_text(s); print(sys.argv)
