use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use std::{env, io};

use playdqmj1_engine::SurfaceSource;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::x11::EventLoopBuilderExtX11;
use winit::window::WindowId;

use super::{AppEvent, NativeApp};
use crate::scratch::Scratch;

const TEST: &str = "app::window_tests::a_client_whose_picture_never_returns_ends_with_its_cause";
const INNER: &str = "PLAYDQMJ1_TEST_WINDOW";
const LONGEST: Duration = Duration::from_secs(20);

#[derive(Debug)]
struct Blinded {
    app: NativeApp,
    start: Instant,
    is_late: bool,
}

impl ApplicationHandler<AppEvent> for Blinded {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.app.resumed(event_loop);
        if let Some(windows) = self.app.windows.as_mut() {
            let refused = SurfaceSource::new(|_| Err(String::from("refused by the test")));
            windows.display.replace_main(refused.replaceable());
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        self.app.window_event(event_loop, id, event);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.app.about_to_wait(event_loop);
        if self.start.elapsed() > LONGEST {
            self.is_late = true;
            event_loop.exit();
        }
    }

    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.app.exiting(event_loop);
    }
}

fn lose_the_picture() -> Result<(), String> {
    let event_loop = EventLoop::with_user_event()
        .with_x11()
        .with_any_thread(true)
        .build()
        .map_err(|err| err.to_string())?;
    let mut blinded = Blinded {
        app: NativeApp::new(None, false, event_loop.create_proxy()),
        start: Instant::now(),
        is_late: false,
    };
    event_loop
        .run_app(&mut blinded)
        .map_err(|err| err.to_string())?;
    assert!(!blinded.is_late);
    let failure = blinded.app.into_failure().unwrap_or_default();
    assert!(failure.starts_with("the picture did not come back, gpu device: "));
    assert!(failure.ends_with("refused by the test"), "{failure}");
    Ok(())
}

struct Screen(Child);

impl Screen {
    fn open() -> io::Result<(Self, String)> {
        let mut screen = Self(
            Command::new("Xvfb")
                .args(["-displayfd", "1", "-nolisten", "tcp"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?,
        );
        let mut number = String::new();
        if let Some(output) = screen.0.stdout.take() {
            BufReader::new(output).read_line(&mut number)?;
        }
        Ok((screen, format!(":{}", number.trim())))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }
}

#[test]
#[ignore = "requires Xvfb and a software GPU adapter such as Mesa lavapipe"]
fn a_client_whose_picture_never_returns_ends_with_its_cause() -> Result<(), String> {
    if env::var_os(INNER).is_some() {
        return lose_the_picture();
    }
    let home = Scratch::new("window").map_err(|err| err.to_string())?;
    let (_screen, display) = Screen::open().map_err(|err| format!("Xvfb: {err}"))?;
    let program = env::current_exe().map_err(|err| err.to_string())?;
    let ended = Command::new(program)
        .args(["--exact", TEST, "--include-ignored"])
        .envs([(INNER, "1"), ("DISPLAY", display.as_str())])
        .envs(["XDG_CONFIG_HOME", "XDG_RUNTIME_DIR"].map(|name| (name, home.path())))
        .env_remove("WAYLAND_DISPLAY")
        .output()
        .map_err(|err| err.to_string())?;
    let output = String::from_utf8_lossy(&ended.stdout);
    assert!(ended.status.success(), "{output}");
    assert!(output.contains("1 passed"), "{output}");
    Ok(())
}
