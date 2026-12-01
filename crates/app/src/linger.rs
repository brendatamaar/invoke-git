//! A condition on disk that is only news once it lasts. An editor's
//! `git status` holds `index.lock` for a moment and a read can land in that
//! moment; a banner for it would flash on and off. A leftover lock, or reads
//! that keep failing, still show after `GRACE`.

use std::time::Duration;

use gpui::{Context, Task};

/// How long a condition must hold before it is shown.
pub const GRACE: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Linger {
    shown: bool,
    /// Running while the condition holds but is not shown yet.
    timer: Option<Task<()>>,
}

impl Linger {
    /// Whether the condition has held for `GRACE`.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Feeds the condition as the newest read has it. `field` finds this
    /// value in the view again when the grace period ends.
    pub fn set<V: 'static>(
        &mut self,
        holds: bool,
        field: fn(&mut V) -> &mut Linger,
        cx: &mut Context<V>,
    ) {
        if !holds {
            self.shown = false;
            self.timer = None;
            return;
        }
        if self.shown || self.timer.is_some() {
            return;
        }
        self.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GRACE).await;
            this.update(cx, |view, cx| {
                let linger = field(view);
                // Still holding: the condition was not dropped meanwhile.
                if linger.timer.take().is_some() {
                    linger.shown = true;
                    cx.notify();
                }
            })
            .ok();
        }));
    }
}
