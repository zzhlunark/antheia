use super::{Job, Workbench};

#[cfg(windows)]
#[derive(Default)]
pub(super) struct UpdateState {
    staged: Option<crate::auto_update::StagedUpdate>,
    staged_manual: bool,
    check_started: bool,
    manual_requested: bool,
    restart_requested: bool,
    phase: UpdatePhase,
}

#[cfg(windows)]
#[derive(Default)]
enum UpdatePhase {
    #[default]
    Idle,
    Checking,
    Downloading {
        version: String,
        received: u64,
        total: u64,
    },
    Installing {
        version: String,
    },
    Ready {
        version: String,
    },
    Failed(String),
}

#[cfg(windows)]
pub(super) enum UpdateProgress {
    Indeterminate,
    Determinate(f64),
}

#[cfg(windows)]
pub(super) struct UpdateStatus {
    pub text: String,
    pub progress: Option<UpdateProgress>,
    pub busy: bool,
    pub failed: bool,
}

#[cfg(windows)]
impl UpdateState {
    pub(super) fn status(&self) -> Option<UpdateStatus> {
        let status = match &self.phase {
            UpdatePhase::Idle => return None,
            UpdatePhase::Checking => UpdateStatus {
                text: "正在检查更新…".into(),
                progress: Some(UpdateProgress::Indeterminate),
                busy: true,
                failed: false,
            },
            UpdatePhase::Downloading {
                version,
                received,
                total,
            } => {
                let fraction = if *total == 0 {
                    0.0
                } else {
                    (*received as f64 / *total as f64).clamp(0.0, 1.0)
                };
                UpdateStatus {
                    text: format!(
                        "正在下载 Antheia {} · {:.0}%（{:.1} / {:.1} MB）",
                        version.trim_start_matches('v'),
                        fraction * 100.0,
                        *received as f64 / 1_048_576.0,
                        *total as f64 / 1_048_576.0
                    ),
                    progress: Some(UpdateProgress::Determinate(fraction)),
                    busy: true,
                    failed: false,
                }
            }
            UpdatePhase::Installing { version } => UpdateStatus {
                text: format!(
                    "Antheia {} 下载完成，正在安装并重启…",
                    version.trim_start_matches('v')
                ),
                progress: Some(UpdateProgress::Determinate(1.0)),
                busy: true,
                failed: false,
            },
            UpdatePhase::Ready { version } => UpdateStatus {
                text: format!(
                    "Antheia {} 已下载，关闭应用后自动安装",
                    version.trim_start_matches('v')
                ),
                progress: Some(UpdateProgress::Determinate(1.0)),
                busy: false,
                failed: false,
            },
            UpdatePhase::Failed(error) => UpdateStatus {
                text: format!("更新失败：{error}"),
                progress: None,
                busy: false,
                failed: true,
            },
        };
        Some(status)
    }

    pub(super) fn has_staged(&self) -> bool {
        self.staged.is_some()
    }

    fn failed(&self) -> bool {
        matches!(self.phase, UpdatePhase::Failed(_))
    }
}

impl Workbench {
    /// 手动检查更新；Windows 上找到新版后直接下载、安装并重启。
    pub(crate) fn check_update(&mut self) {
        self.show_settings = true;
        self.settings_tab = 5;
        #[cfg(windows)]
        {
            self.schedule_manual_auto_update();
        }
        #[cfg(not(windows))]
        {
            self.toast("正在检查更新…");
            let post = self.post();
            std::thread::spawn(move || {
                post(match crate::update::check() {
                    Ok(Some(v)) => Job::UpdateFound(v, true),
                    Ok(None) => {
                        Job::Toast(format!("已是最新版本 {}", crate::update::CURRENT_VERSION))
                    }
                    Err(e) => Job::Toast(format!("检查更新失败：{e}")),
                });
            });
        }
    }

    #[cfg(windows)]
    fn schedule_manual_auto_update(&mut self) {
        self.update.restart_requested = true;
        if self.update.staged.is_some() {
            self.request_update_restart();
            return;
        }
        if self.update.check_started {
            self.update.manual_requested = true;
            return;
        }
        self.update.check_started = true;
        self.update.manual_requested = true;
        self.update.phase = UpdatePhase::Checking;
        self.spawn_update(false);
    }

    #[cfg(windows)]
    fn spawn_update(&self, manual: bool) {
        let post = self.post();
        let progress = self.post();
        std::thread::spawn(move || {
            let result = crate::auto_update::check_and_stage_with_progress(
                |version, received, total| {
                    progress(Job::UpdateProgress {
                        version: version.to_string(),
                        received,
                        total,
                    });
                },
            );
            post(Job::AutoUpdateFinished { result, manual });
        });
    }

    pub(super) fn schedule_startup_update(&mut self) {
        #[cfg(windows)]
        if self.settings.auto_update {
            self.schedule_auto_update();
            return;
        }
        self.schedule_version_check();
    }

    fn schedule_version_check(&mut self) {
        #[cfg(windows)]
        if !self.settings.check_updates || self.update.check_started {
            return;
        }
        #[cfg(not(windows))]
        if !self.settings.check_updates {
            return;
        }
        #[cfg(windows)]
        {
            self.update.check_started = true;
            if self.update.manual_requested {
                self.update.phase = UpdatePhase::Checking;
            }
        }
        let post = self.post();
        std::thread::spawn(move || {
            let result = crate::update::check();
            #[cfg(windows)]
            post(Job::StartupVersionChecked(result));
            #[cfg(not(windows))]
            if let Ok(Some(version)) = result {
                post(Job::UpdateFound(version, false));
            }
        });
    }

    #[cfg(windows)]
    pub(super) fn startup_version_checked(&mut self, result: Result<Option<String>, String>) {
        self.update.check_started = false;
        let manual = std::mem::take(&mut self.update.manual_requested);
        if self.settings.auto_update {
            self.update.manual_requested = manual;
            self.schedule_startup_update();
            return;
        }
        match result {
            Ok(Some(version)) if manual || self.settings.check_updates => {
                if manual {
                    self.update.phase = UpdatePhase::Idle;
                }
                self.post()(Job::UpdateFound(version, manual));
            }
            Ok(None) if manual => {
                self.update.phase = UpdatePhase::Idle;
                self.toast(format!("已是最新版本 {}", crate::update::CURRENT_VERSION));
            }
            Err(error) if manual => {
                self.update.phase = UpdatePhase::Failed(error.clone());
                self.toast(format!("检查更新失败：{error}"));
            }
            _ => {}
        }
    }

    #[cfg(windows)]
    fn schedule_auto_update(&mut self) {
        if !self.settings.auto_update || self.update.check_started || self.update.staged.is_some() {
            return;
        }
        self.update.check_started = true;
        self.update.phase = UpdatePhase::Checking;
        self.spawn_update(false);
    }

    #[cfg(windows)]
    pub(super) fn update_progress(&mut self, version: String, received: u64, total: u64) {
        self.update.phase = UpdatePhase::Downloading {
            version,
            received,
            total,
        };
    }

    #[cfg(windows)]
    pub(super) fn auto_update_finished(
        &mut self,
        result: Result<Option<crate::auto_update::StagedUpdate>, String>,
        manual: bool,
    ) {
        self.update.check_started = false;
        let manual = std::mem::take(&mut self.update.manual_requested) || manual;
        let restart = manual && std::mem::take(&mut self.update.restart_requested);
        match result {
            Ok(Some(update)) if manual || self.settings.auto_update => {
                let version = update.version.clone();
                self.update.staged_manual = manual;
                if let Some(previous) = self.update.staged.replace(update) {
                    crate::auto_update::discard(previous);
                }
                self.update.phase = UpdatePhase::Ready {
                    version: version.clone(),
                };
                if restart {
                    if self.request_close_window() {
                        self.closing = true;
                    } else if !self.update.failed() {
                        self.update.phase = UpdatePhase::Ready { version };
                    }
                }
            }
            Ok(Some(update)) => {
                let version = update.version.clone();
                crate::auto_update::discard(update);
                self.update.phase = UpdatePhase::Idle;
                if manual || self.settings.check_updates {
                    self.post()(Job::UpdateFound(version, manual));
                }
            }
            Ok(None) if manual => {
                self.update.phase = UpdatePhase::Idle;
                self.toast(format!("已是最新版本 {}", crate::update::CURRENT_VERSION));
            }
            Ok(None) => self.update.phase = UpdatePhase::Idle,
            Err(error) if manual => {
                self.update.phase = UpdatePhase::Failed(error.clone());
                self.toast(format!("检查更新失败：{error}"));
            }
            Err(_) if self.settings.check_updates => {
                self.update.phase = UpdatePhase::Idle;
                self.schedule_version_notice();
            }
            Err(_) => self.update.phase = UpdatePhase::Idle,
        }
    }

    #[cfg(windows)]
    fn schedule_version_notice(&self) {
        let post = self.post();
        std::thread::spawn(move || {
            if let Ok(Some(version)) = crate::update::check() {
                post(Job::UpdateFound(version, false));
            }
        });
    }

    pub(super) fn update_preference_changed(&mut self) {
        #[cfg(windows)]
        if !self.settings.auto_update {
            if self.update.staged.is_some() && !self.update.staged_manual {
                if let Some(update) = self.update.staged.take() {
                    crate::auto_update::discard(update);
                }
                self.update.phase = UpdatePhase::Idle;
            }
            if self.settings.check_updates {
                self.schedule_version_check();
            }
            return;
        }
        self.schedule_startup_update();
    }

    #[cfg(windows)]
    pub(crate) fn start_staged_update(&mut self) -> bool {
        let Some(update) = self.update.staged.take() else {
            return true;
        };
        let version = update.version.clone();
        self.update.phase = UpdatePhase::Installing {
            version: version.clone(),
        };
        match crate::auto_update::start_after_exit(&update) {
            Ok(()) => true,
            Err(error) => {
                crate::auto_update::discard(update);
                self.update.staged_manual = false;
                self.update.phase = UpdatePhase::Failed(error.clone());
                self.toast(format!("无法启动自动更新：{error}"));
                false
            }
        }
    }

    #[cfg(windows)]
    fn request_update_restart(&mut self) {
        let version = self
            .update
            .staged
            .as_ref()
            .map(|update| update.version.clone())
            .unwrap_or_default();
        if self.request_close_window() {
            self.closing = true;
        } else if !self.update.failed() {
            self.update.phase = UpdatePhase::Ready { version };
        }
    }

    #[cfg(windows)]
    pub(super) fn update_restart_cancelled(&mut self) {
        self.update.restart_requested = false;
        if let Some(update) = &self.update.staged {
            self.update.phase = UpdatePhase::Ready {
                version: update.version.clone(),
            };
        }
    }
}
