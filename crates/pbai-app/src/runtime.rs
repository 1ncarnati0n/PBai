use std::future::Future;
use std::sync::Arc;

use tokio::runtime::Runtime;

/// Background multi-threaded Tokio runtime bridge so network and streaming tasks
/// never block the GPUI UI thread.
#[derive(Clone)]
pub struct TokioBridge {
    rt: Arc<Runtime>,
}

impl TokioBridge {
    pub fn new() -> anyhow::Result<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        Ok(Self { rt: Arc::new(rt) })
    }

    pub fn spawn<F>(&self, fut: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        self.rt.spawn(fut);
    }
}
