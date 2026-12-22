//! Binary entrypoint that wires all Psyonic workspace crates together.

mod paths;
mod runtime;

use std::time::Duration;

use iced::{Element, Size, Subscription, Task, time, window};
use psyonic_core::PlaybackState;
use psyonic_ui::{AppState, Message, view};

use crate::paths::resolve_app_paths;
use crate::runtime::AppRuntime;

fn startup_banner() -> String {
    format!(
        "Psyonic v{} (pure-Rust native desktop client, state: {:?})",
        env!("CARGO_PKG_VERSION"),
        PlaybackState::default()
    )
}

struct PsyonicApp {
    state: AppState,
    runtime: AppRuntime,
}

impl PsyonicApp {
    fn boot(runtime: AppRuntime) -> (Self, Task<Message>) {
        let task = runtime.boot_task();
        (
            Self {
                state: AppState::new(),
                runtime,
            },
            task,
        )
    }

    fn update(&mut self, msg: Message) -> Task<Message> {
        if matches!(msg, Message::Tick) {
            let polled = self.runtime.poll_tick();
            let mut tasks = Vec::new();
            for polled_msg in polled {
                for effect in self.state.reduce(polled_msg) {
                    tasks.push(self.runtime.execute_effect(effect));
                }
            }
            return Task::batch(tasks);
        }

        let effects = self.state.reduce(msg);
        if effects.is_empty() {
            return Task::none();
        }
        Task::batch(
            effects
                .into_iter()
                .map(|effect| self.runtime.execute_effect(effect)),
        )
    }

    fn view(&self) -> Element<'_, Message> {
        view(&self.state)
    }

    fn subscription(&self) -> Subscription<Message> {
        let _ = self;
        time::every(Duration::from_millis(250)).map(|_| Message::Tick)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().any(|arg| arg == "--version" || arg == "-V") {
        println!("{}", startup_banner());
        return Ok(());
    }

    let paths = resolve_app_paths()?;
    let runtime = AppRuntime::new(&paths)?;

    iced::application(
        move || PsyonicApp::boot(runtime.clone()),
        PsyonicApp::update,
        PsyonicApp::view,
    )
    .title("Psyonic")
    .theme(|app: &PsyonicApp| app.state.theme.iced_theme())
    .window(window::Settings {
        size: Size::new(1320.0, 820.0),
        ..window::Settings::default()
    })
    .subscription(PsyonicApp::subscription)
    .run()?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_banner_contains_name_and_version() {
        let banner = startup_banner();
        assert!(banner.contains("Psyonic"));
        assert!(banner.contains(env!("CARGO_PKG_VERSION")));
    }
}
