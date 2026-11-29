//! Waiting for the GPU to catch up with everything asked of it so far.
//!
//! A browser compiles a render pipeline in its GPU process after `createRenderPipeline` returns,
//! so a page can be "ready" while the GPU is still busy compiling: on a software GPU that held its
//! frames back for seconds after start-up (wgpu renderer plan, checkpoint 6). The queue's
//! submitted-work callback comes only once everything before it is done, pipelines included, so
//! [`settled`] is when the renderer is truly ready to draw.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// Finishes when `queue` has done everything submitted and created before the call.
pub fn settled(queue: &wgpu::Queue) -> impl Future<Output = ()> + 'static + use<> {
    let state = Arc::new(Mutex::new(SettleState::default()));
    let notify = Arc::clone(&state);
    queue.on_submitted_work_done(move || {
        let mut state = notify.lock().unwrap_or_else(|e| e.into_inner());
        state.done = true;
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    });
    SettleFuture { state }
}

#[derive(Default)]
struct SettleState {
    done: bool,
    waker: Option<Waker>,
}

struct SettleFuture {
    state: Arc<Mutex<SettleState>>,
}

impl Future for SettleFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.done {
            Poll::Ready(())
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}
