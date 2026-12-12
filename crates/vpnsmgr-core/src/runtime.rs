//! The tokio runtime that performs network I/O for the API client.

pub struct Runtime(tokio::runtime::Runtime);

impl Runtime {
    pub fn new() -> std::io::Result<Self> {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("vpnsmgr-net")
            .enable_all()
            .build()
            .map(Runtime)
    }

    pub fn handle(&self) -> tokio::runtime::Handle {
        self.0.handle().clone()
    }
}
