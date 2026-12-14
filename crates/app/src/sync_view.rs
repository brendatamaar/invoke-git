//! Fetch, pull and push on screen: the buttons in the header of a repo tab,
//! and the strip under it that shows a network operation in progress (with
//! Cancel), asks for credentials in the app, and offers the next step after
//! a rejected push. The decisions are in `sync`; the work is the core's.

use gpui::{
    AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window, deferred, div, px,
};
use invoke_core::{
    DEFAULT_DIRECT_PUSH_MAX_COMMITS, Event, Notice, OpId, OpPhase, PullMode, PushReviewContext,
    RunningOp, Tracking, parse_protected_branches, review_reason_text, review_required,
};
use tokens::{
    RADIUS_MD, ROW_LIST, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, TEXT_CODE_SMALL, TEXT_SMALL,
};
use ui::convert::hsla;
use ui::{Banner, BannerKind, Button, IconName, TextStyleExt, ThemeExt};

use crate::auth_prompt::{AuthEvent, AuthPromptView};
use crate::linger::Linger;
use crate::session::RepoSession;
use crate::sync::{self, Plan};

fn plan_of(session: &Entity<RepoSession>, cx: &gpui::App) -> Option<Plan> {
    sync::plan(&session.read(cx).state)
}

fn deliver(session: &Entity<RepoSession>, event: Event, cx: &mut gpui::App) {
    session.update(cx, |session, cx| session.deliver(event, cx));
}

/// The credential popover: a little narrower than a dialog.
const AUTH_POPOVER_W: f32 = tokens::DIALOG - 4.0 * tokens::SPACE_4;

/// The choices in the Pull menu, in the order shown.
const PULL_MODES: [(PullMode, &str, IconName, &str); 3] = [
    (
        PullMode::Merge,
        "sync-pull-merge",
        IconName::Pull,
        "Merge when the branches have diverged",
    ),
    (
        PullMode::FastForwardOnly,
        "sync-pull-ff-only",
        IconName::Pull,
        "Stop when the branches have diverged",
    ),
    (
        PullMode::Rebase,
        "sync-pull-rebase",
        IconName::Rebase,
        "Replay local commits on top",
    ),
];

fn mode_title(mode: PullMode) -> &'static str {
    match mode {
        PullMode::Merge => "Fast-forward if possible",
        PullMode::FastForwardOnly => "Fast-forward only",
        PullMode::Rebase => "Rebase",
    }
}

/// The label of a button that may be running its operation.
pub fn busy_label(busy: Option<&sync::Busy>, idle: String) -> String {
    busy.map_or(idle, |busy| busy.label.clone())
}

/// `button` while `busy` runs: a spinner, what it is doing in the tooltip,
/// and Cancel on hover until a cancel has been asked for.
pub fn while_busy(button: Button, busy: &sync::Busy, session: &Entity<RepoSession>) -> Button {
    let mut button = button
        .loading(true)
        .tooltip(busy.detail.clone())
        .progress(busy.fraction);
    if !busy.cancelling {
        let (session, op) = (session.clone(), busy.op);
        button = button.on_cancel(move |_, _, cx| {
            deliver(&session, Event::OpCancelRequested(op), cx);
        });
    }
    button
}

/// What the buttons ask the tab to do besides running git.
pub enum SyncEvent {
    /// Open the pre-push review (task 21); the review has the Push button.
    Review,
    /// Attempt a direct push, automatically routing to Review if safety rules
    /// require it (force push, unresolved to-dos, protected branch, etc.).
    PushDirect {
        /// `true` when triggered from "Push now" or `Ctrl+Shift+P`.
        explicit: bool,
    },
}

/// Fetch, Pull and Push for the branch that is checked out.
pub struct SyncButtons {
    session: Entity<RepoSession>,
    pull_menu_open: bool,
    push_menu_open: bool,
    suppress_primary: bool,
    _observe: Subscription,
}

impl EventEmitter<SyncEvent> for SyncButtons {}

impl SyncButtons {
    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&session, |this, _, cx| {
            this.pull_menu_open = false;
            this.push_menu_open = false;
            cx.notify();
        });
        Self {
            session,
            pull_menu_open: false,
            push_menu_open: false,
            suppress_primary: false,
            _observe: observe,
        }
    }

    /// Suppresses primary accent styling on Push/Pull while another primary CTA (Commit) is ready.
    pub fn set_suppress_primary(&mut self, suppress: bool) {
        self.suppress_primary = suppress;
    }

    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pull_menu_open || self.push_menu_open {
            self.pull_menu_open = false;
            self.push_menu_open = false;
            cx.notify();
            return true;
        }
        false
    }
}

impl Render for SyncButtons {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let state = &self.session.read(cx).state;
        let busy = state.ops.running.is_some();
        let running = sync::busy(state);
        let running_in = |slot| running.as_ref().filter(|running| running.slot == slot);
        // An operation started from a menu has no button of its own: it gets
        // one here while it runs.
        let other = running_in(sync::Slot::Other).map(|running| {
            while_busy(
                Button::new("sync-other-busy", running.label.clone()).ghost(),
                running,
                &self.session,
            )
        });
        let plan = plan_of(&self.session, cx);
        // A paused operation owns the repo: the core refuses these until it ends.
        if plan.as_ref().is_some_and(|plan| !plan.can_fetch()) {
            return div()
                .flex()
                .items_center()
                .gap(px(SPACE_2))
                .children(other)
                .child(
                    div()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_muted))
                        .child("Fetch, pull and push are paused until this is finished"),
                )
                .into_any_element();
        }
        let ready = plan.is_some() && !busy;
        let (can_pull, can_push) = plan
            .as_ref()
            .map(|plan| (plan.can_pull(), plan.can_push()))
            .unwrap_or_default();
        let pull_mode = crate::persist::pull_mode();
        let behind = plan.as_ref().map_or(0, Plan::behind);
        let ahead = plan.as_ref().map_or(0, Plan::ahead);
        let publishes = plan.as_ref().is_some_and(Plan::publishes);
        let settings = crate::settings_view::current(cx);
        let protected = parse_protected_branches(&settings.protected_branches);
        let sync_review_reason = plan.as_ref().filter(|p| p.can_push()).and_then(|plan| {
            let target = plan.push_target()?;
            let ctx = PushReviewContext {
                target_branch: &target.branch.0,
                force_with_lease: false,
                publishes: plan.publishes() || matches!(plan.tracking, Some(Tracking::Gone)),
                ahead: plan.ahead(),
                behind: plan.behind(),
                unresolved_todos: Some(0),
                protected_branches: &protected,
                max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
            };
            review_required(settings.review_before_push, false, &ctx)
        });
        let direct_main_click = can_push && sync_review_reason.is_none();
        let pull_label = if behind > 0 {
            format!("Pull · {behind}")
        } else {
            "Pull".to_owned()
        };
        let push_label = if direct_main_click {
            if publishes {
                "Publish".to_owned()
            } else if ahead > 0 {
                format!("Push · {ahead}")
            } else {
                "Push".to_owned()
            }
        } else if publishes && can_push {
            "Review & publish".to_owned()
        } else if ahead > 0 {
            format!("Review & push · {ahead}")
        } else {
            "Review & push".to_owned()
        };
        let push_tooltip = if direct_main_click {
            plan.as_ref()
                .and_then(Plan::push_target)
                .map(|target| {
                    format!(
                        "Push directly to {} (opens review if open to-dos remain)",
                        sync::remote_text(&target)
                    )
                })
                .unwrap_or_default()
        } else if let Some(reason) = &sync_review_reason {
            review_reason_text(reason)
        } else {
            String::new()
        };
        let fetch_event = plan.as_ref().and_then(Plan::fetch);
        let pull_events = plan
            .as_ref()
            .map(|plan| plan.pull(pull_mode))
            .unwrap_or_default();
        let pull_tooltip = match plan.as_ref() {
            Some(plan) => match (plan.pull_source(), plan.upstream.is_none()) {
                (Some(from), true) => format!(
                    "Track {0} and pull ({1})",
                    sync::remote_text(from),
                    mode_title(pull_mode).to_lowercase()
                ),
                (Some(from), false) => format!(
                    "Pull {0} ({1})",
                    sync::remote_text(from),
                    mode_title(pull_mode).to_lowercase()
                ),
                (None, _) => match &plan.local {
                    Some(local) => format!("{}/{} does not exist", plan.remote, local.0),
                    None => "Check out a branch to pull".to_owned(),
                },
            },
            None => String::new(),
        };
        let (s1, s2) = (self.session.clone(), self.session.clone());
        let review = cx.entity();
        let push_is_primary =
            !self.suppress_primary && ready && can_push && (ahead > 0 || publishes);
        let pull_is_primary =
            !self.suppress_primary && ready && can_pull && behind > 0 && !push_is_primary;

        let toggle = cx.entity();
        let pulling = running_in(sync::Slot::Pull);
        let mut pull_btn = Button::new("sync-pull", busy_label(pulling, pull_label))
            .icon(IconName::Pull)
            .tooltip(pull_tooltip)
            .disabled(!ready || !can_pull)
            .on_click(move |_, _, cx| {
                for event in pull_events.iter().cloned() {
                    deliver(&s2, event, cx);
                }
            })
            .menu(
                "sync-pull-more",
                "Choose what Pull does",
                !ready,
                move |_, _, cx| {
                    toggle.update(cx, |this, cx| {
                        this.pull_menu_open = !this.pull_menu_open;
                        this.push_menu_open = false;
                        cx.notify();
                    })
                },
            )
            .menu_open(self.pull_menu_open && ready);
        if pull_is_primary {
            pull_btn = pull_btn.primary();
        }
        if let Some(pulling) = pulling {
            pull_btn = while_busy(pull_btn, pulling, &self.session);
        }

        let close_out = cx.entity();
        let menu_items = PULL_MODES.map(|(mode, id, icon, description)| {
            let close = cx.entity();
            ui::MenuItem::new(id, icon, mode_title(mode))
                .description(description)
                .active(mode == pull_mode)
                .on_click(move |_, _, cx| {
                    crate::persist::set_pull_mode(mode);
                    close.update(cx, |this, cx| {
                        this.pull_menu_open = false;
                        cx.notify();
                    });
                })
        });
        let pull_group = div()
            .relative()
            .flex()
            .items_center()
            .child(pull_btn)
            .children((self.pull_menu_open && ready).then(|| {
                deferred(
                    ui::menu_surface("sync-pull-popover", SIDEBAR, cx)
                        .absolute()
                        .top(px(ROW_LIST + SPACE_1))
                        .right(px(0.))
                        .on_mouse_down_out(move |_, _, cx| {
                            cx.stop_propagation();
                            close_out.update(cx, |this, cx| {
                                this.pull_menu_open = false;
                                cx.notify();
                            });
                        })
                        .child(ui::menu_label("PULL BUTTON RUNS", cx))
                        .children(menu_items),
                )
            }));

        let pushing = running_in(sync::Slot::Push);
        let push_toggle = cx.entity();
        let push_click = review.clone();
        let mut push_btn = Button::new("sync-push", busy_label(pushing, push_label))
            .icon(IconName::Push)
            .tooltip(push_tooltip)
            .disabled(!ready || !can_push)
            .on_click(move |_, _, cx| {
                push_click.update(cx, |_, cx| {
                    if direct_main_click {
                        cx.emit(SyncEvent::PushDirect { explicit: false });
                    } else {
                        cx.emit(SyncEvent::Review);
                    }
                })
            })
            .menu(
                "sync-push-more",
                "Push options",
                !ready || !can_push,
                move |_, _, cx| {
                    push_toggle.update(cx, |this, cx| {
                        this.push_menu_open = !this.push_menu_open;
                        this.pull_menu_open = false;
                        cx.notify();
                    })
                },
            )
            .menu_open(self.push_menu_open && ready && can_push);
        if push_is_primary {
            push_btn = push_btn.primary();
        }
        if let Some(pushing) = pushing {
            push_btn = while_busy(push_btn, pushing, &self.session);
        }
        let close_push_out = cx.entity();
        let open_review = cx.entity();
        let run_push_now = cx.entity();
        let push_group = div()
            .relative()
            .flex()
            .items_center()
            .child(push_btn)
            .children((self.push_menu_open && ready && can_push).then(|| {
                deferred(
                    ui::menu_surface("sync-push-popover", SIDEBAR, cx)
                        .absolute()
                        .top(px(ROW_LIST + SPACE_1))
                        .right(px(0.))
                        .on_mouse_down_out(move |_, _, cx| {
                            cx.stop_propagation();
                            close_push_out.update(cx, |this, cx| {
                                this.push_menu_open = false;
                                cx.notify();
                            });
                        })
                        .child(ui::menu_label("PUSH ACTIONS", cx))
                        .child(
                            ui::MenuItem::new("sync-push-review", IconName::Lines, "Review & push")
                                .description(
                                    "Inspect commits, diff, and to-do notes before pushing",
                                )
                                .active(!direct_main_click)
                                .on_click(move |_, _, cx| {
                                    open_review.update(cx, |this, cx| {
                                        this.push_menu_open = false;
                                        cx.emit(SyncEvent::Review);
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            ui::MenuItem::new("sync-push-now", IconName::Push, "Push now")
                                .description("Push directly when safe (Ctrl+Shift+P)")
                                .active(direct_main_click)
                                .on_click(move |_, _, cx| {
                                    run_push_now.update(cx, |this, cx| {
                                        this.push_menu_open = false;
                                        cx.emit(SyncEvent::PushDirect { explicit: true });
                                        cx.notify();
                                    });
                                }),
                        ),
                )
            }));

        let fetching = running_in(sync::Slot::Fetch);
        let mut fetch_btn = Button::new("sync-fetch", busy_label(fetching, "Fetch".to_owned()))
            .icon(IconName::Fetch)
            .ghost()
            .disabled(!ready)
            .on_click(move |_, _, cx| {
                if let Some(event) = fetch_event.clone() {
                    deliver(&s1, event, cx);
                }
            });
        if let Some(fetching) = fetching {
            fetch_btn = while_busy(fetch_btn, fetching, &self.session);
        }

        div()
            .flex()
            .items_center()
            .gap(px(SPACE_2))
            .children(other)
            .child(fetch_btn)
            .child(pull_group)
            .child(push_group)
            .into_any_element()
    }
}

/// The strip under the header: a network operation, its credential question,
/// the choices after a rejected push.
pub struct SyncStrip {
    session: Entity<RepoSession>,
    /// The question on screen, with the operation and the prompt it is for.
    auth: Option<(OpId, invoke_core::AuthPrompt, Entity<AuthPromptView>)>,
    focus_prompt: bool,
    /// The user pressed "Force push…" and has not answered yet.
    confirm_force: bool,
    show_rejection_output: bool,
    /// The user pressed "Remove lock file…" and has not answered yet.
    confirm_lock: bool,
    /// Another process's `index.lock`, once it has lasted.
    lock_held: Linger,
    _observe: Subscription,
}

impl SyncStrip {
    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&session, |this, _, cx| this.session_changed(cx));
        Self {
            session,
            auth: None,
            focus_prompt: false,
            confirm_force: false,
            show_rejection_output: false,
            confirm_lock: false,
            lock_held: Linger::default(),
            _observe: observe,
        }
    }

    fn rejected(&self, cx: &Context<Self>) -> bool {
        matches!(
            self.session.read(cx).state.notice,
            Some(Notice::PushRejected { .. })
        )
    }

    fn session_changed(&mut self, cx: &mut Context<Self>) {
        if !self.rejected(cx) {
            self.confirm_force = false;
            self.show_rejection_output = false;
        }
        let lock = sync::lock_to_offer(&self.session.read(cx).state);
        if !lock {
            self.confirm_lock = false;
        }
        // An editor's `git status` holds the lock for a moment: only a lock
        // that stays is worth a banner.
        let mut held = std::mem::take(&mut self.lock_held);
        held.set(lock, |strip: &mut Self| &mut strip.lock_held, cx);
        self.lock_held = held;
        let wanted = match &self.session.read(cx).state.ops.running {
            Some(RunningOp {
                id,
                request,
                phase: OpPhase::AwaitingAuth(prompt),
            }) => Some((*id, prompt.clone(), sync::what(request))),
            _ => None,
        };
        match wanted {
            Some((op, prompt, what)) => {
                let same = self
                    .auth
                    .as_ref()
                    .is_some_and(|(have, asked, _)| *have == op && *asked == prompt);
                if !same {
                    let view = cx.new(|cx| {
                        let view = AuthPromptView::new(prompt.clone(), cx);
                        match what {
                            Some(what) => view.with_context(what),
                            None => view,
                        }
                    });
                    cx.subscribe(&view, move |this, _, event: &AuthEvent, cx| {
                        this.auth = None;
                        let event = match event {
                            AuthEvent::Answer(answer) => Event::AuthAnswered(op, answer.clone()),
                            AuthEvent::Cancel => Event::OpCancelRequested(op),
                        };
                        deliver(&this.session, event, cx);
                    })
                    .detach();
                    self.auth = Some((op, prompt, view));
                    self.focus_prompt = true;
                }
            }
            None => self.auth = None,
        }
        cx.notify();
    }

    fn send(&mut self, event: Option<Event>, cx: &mut Context<Self>) {
        self.confirm_force = false;
        if let Some(event) = event {
            deliver(&self.session, event, cx);
        }
        cx.notify();
    }
}

impl Render for SyncStrip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        if std::mem::take(&mut self.focus_prompt)
            && let Some((_, _, view)) = self.auth.clone()
        {
            view.update(cx, |view, cx| view.focus(window, cx));
        }
        let state = &self.session.read(cx).state;
        let plan = sync::plan(state);
        let mut column = div().flex().flex_col().gap(px(SPACE_2));
        let mut any = false;

        // The operation's own button shows it running; only git's question
        // for credentials needs room, as a popover hanging from the header's
        // right end, where that button sits.
        let auth = self.auth.as_ref().map(|(_, _, view)| {
            div().relative().h(px(0.)).child(deferred(
                div()
                    .id("sync-auth-popover")
                    .occlude()
                    .absolute()
                    .top(px(SPACE_1))
                    .right(px(SPACE_3))
                    .w(px(AUTH_POPOVER_W))
                    .rounded(px(RADIUS_MD))
                    .shadow(ui::convert::shadows(p.shadow_overlay))
                    .child(view.clone()),
            ))
        });

        if let Some(Notice::PushRejected { failure, .. }) = &state.notice {
            any = true;
            let details = &failure.details;
            let target = plan.as_ref().and_then(Plan::push_target);
            if self.confirm_force {
                let (yes, no) = (cx.entity(), cx.entity());
                let remote = target.as_ref().map(sync::remote_text).unwrap_or_default();
                let force = plan.as_ref().and_then(|plan| plan.push(true));
                column = column.child(
                    Banner::new(
                        BannerKind::Warning,
                        format!(
                            "Force push replaces {remote} with your branch, but only if nobody has pushed there since you last fetched. Commits on the remote that you do not have are lost."
                        ),
                    )
                    .action(
                        Button::new("force-yes", "Force push")
                            .danger()
                            .disabled(force.is_none())
                            .on_click(move |_, _, cx| {
                                yes.update(cx, |this, cx| this.send(force.clone(), cx))
                            }),
                    )
                    .action(
                        Button::new("force-no", "Cancel")
                            .ghost()
                            .on_click(move |_, _, cx| no.update(cx, |this, cx| this.send(None, cx))),
                    ),
                );
            } else {
                let (fetch, rebase, force, dismiss) =
                    (cx.entity(), cx.entity(), cx.entity(), cx.entity());
                let fetch_event = plan.as_ref().and_then(Plan::fetch);
                let rebase_events = plan
                    .as_ref()
                    .map(|plan| plan.pull(PullMode::Rebase))
                    .unwrap_or_default();
                let can_rebase = !rebase_events.is_empty();
                let target_name = target
                    .as_ref()
                    .map(sync::remote_text)
                    .unwrap_or_else(|| "the remote branch".into());
                column = column.child(
                    Banner::new(
                        BannerKind::Warning,
                        format!("Push rejected. {target_name} has changed. Fetch to refresh the comparison."),
                    )
                    .action(
                        Button::new("rejected-fetch", "Fetch")
                            .disabled(fetch_event.is_none())
                            .on_click(move |_, _, cx| {
                                fetch.update(cx, |this, cx| this.send(fetch_event.clone(), cx))
                            }),
                    )
                    .action(
                        Button::new("rejected-rebase", "Pull with rebase")
                            .disabled(!can_rebase)
                            .on_click(move |_, _, cx| {
                                rebase.update(cx, |this, cx| {
                                    for event in rebase_events.iter().cloned() {
                                        this.send(Some(event), cx);
                                    }
                                })
                            }),
                    )
                    .action(
                        Button::new("rejected-force", "Force push…")
                            .ghost()
                            .on_click(move |_, _, cx| {
                                force.update(cx, |this, cx| {
                                    this.confirm_force = true;
                                    cx.notify();
                                })
                            }),
                    )
                    .action(Button::new("rejected-dismiss", "Dismiss").ghost().on_click(
                        move |_, _, cx| {
                            dismiss
                                .update(cx, |this, cx| this.send(Some(Event::NoticeDismissed), cx))
                        },
                    ))
                    .action(
                        Button::new("rejected-output", if self.show_rejection_output { "Hide Git output" } else { "Git output" })
                            .ghost()
                            .tooltip(crate::notice::headline(details))
                            .disabled(details.is_empty())
                            .on_click(cx.listener(|strip, _, _, cx| {
                                strip.show_rejection_output = !strip.show_rejection_output;
                                cx.notify();
                            })),
                    ),
                );
                if self.show_rejection_output {
                    column = column.child(
                        div()
                            .id("push-rejected-output")
                            .overflow_y_scroll()
                            .max_h(px(SIDEBAR))
                            .px(px(SPACE_3))
                            .py(px(SPACE_2))
                            .text_style(&TEXT_CODE_SMALL, cx)
                            .child(details.clone()),
                    );
                }
            }
        }

        if sync::lock_to_offer(state) && self.lock_held.shown() {
            any = true;
            let (ask, yes, no) = (cx.entity(), cx.entity(), cx.entity());
            column = column.child(if self.confirm_lock {
                Banner::new(
                    BannerKind::Warning,
                    "Remove the lock file? Do this only if no other git program is working in this repository. If one is, it may be damaged.",
                )
                .action(
                    Button::new("lock-yes", "Remove lock file")
                        .danger()
                        .on_click(move |_, _, cx| {
                            yes.update(cx, |this, cx| {
                                this.confirm_lock = false;
                                this.send(Some(Event::RemoveStaleLockRequested), cx)
                            })
                        }),
                )
                .action(Button::new("lock-no", "Cancel").ghost().on_click(
                    move |_, _, cx| {
                        no.update(cx, |this, cx| {
                            this.confirm_lock = false;
                            cx.notify();
                        })
                    },
                ))
            } else {
                Banner::new(
                    BannerKind::Warning,
                    "Another git process is running in this repository, so changes wait. If a git program was cancelled or crashed, its lock file may be left over.",
                )
                .action(
                    Button::new("lock-ask", "Remove lock file…")
                        .ghost()
                        .on_click(move |_, _, cx| {
                            ask.update(cx, |this, cx| {
                                this.confirm_lock = true;
                                cx.notify();
                            })
                        }),
                )
            });
        }

        div().children(auth).children(any.then(|| {
            div()
                .p(px(SPACE_2))
                .bg(hsla(p.bg_panel))
                .border_b_1()
                .border_color(hsla(p.line))
                .child(column)
        }))
    }
}
