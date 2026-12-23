//! The command line, and the viewer started from it.

use std::{ffi::OsString, path::PathBuf};

use zelazo::{
    app::{Answer, Clock, Executor, InlineExecutor, Runtime, ThreadPool, message_log_wanted},
    assets::SharedAssets,
    ir::named_enum,
    protocol::Server,
    shell::{
        Shell, WheelStep, WindowMode, WindowOptions,
        cli::{self, CliError, Common, Mode},
    },
    test::Harness,
};

use crate::{
    APP_NAME,
    app::{Msg, Start, Viewer},
    config::{self, Config, FileError, Saved, SavedWindow},
    icons, panic_log, pictures,
    services::{Services, report},
    view,
};

/// How much larger or smaller one notch of the wheel makes the picture.
const ZOOM_OF_A_NOTCH: f32 = 1.375;
/// Units of the wheel that double a zoom (`Element::wheel_zooms`).
const UNITS_TO_DOUBLE: f32 = 400.0;
const MIN_SIZE: (u32, u32) = (260, 120);
/// The threads of the application: decoding, the folder, the clipboard.
const LEAST_WORKERS: usize = 4;

const USAGE: &str = "Fast and minimal image viewer

usage: imagia-viewer [OPTIONS] [PATH]

  PATH                  a picture, or a folder to show the first picture of

  -f, --folders N       show N folders of the path in the title
  -a, --absolute        show the whole path in the title
      --version         print the version
  -h, --help            print this

for tests and scripts:
      --png FILE        write one picture of the window to a file instead of opening it
      --window WxH      size of the window
      --stdio, --mcp, --control SOCKET|127.0.0.1:PORT    serve the control protocol of zelazo";

named_enum! {
    enum Flag: "option" {
        Folders => "--folders",
        FoldersShort => "-f",
        Absolute => "--absolute",
        AbsoluteShort => "-a",
        Version => "--version",
    }
}

#[derive(Default)]
struct Arguments {
    common: Common,
    path: Option<PathBuf>,
    folders: Option<u32>,
    version: bool,
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Arguments, CliError> {
    let mut parsed = Arguments::default();
    let mut only_paths = false;
    let mut args = args.into_iter();
    while let Some(raw) = args.next() {
        let option = raw
            .to_str()
            .filter(|text| !only_paths && text.starts_with('-') && text.len() > 1);
        let Some(option) = option else {
            if parsed.path.replace(PathBuf::from(raw)).is_some() {
                return Err(CliError::app("only one picture or folder can be opened"));
            }
            continue;
        };
        if option == "--" {
            only_paths = true;
            continue;
        }
        let mut rest = args.by_ref().map(|value| value.to_string_lossy().into_owned());
        if parsed.common.take(option, &mut rest)? {
            continue;
        }
        match cli::own::<Flag>(option)? {
            Flag::Folders | Flag::FoldersShort => parsed.folders = Some(cli::parsed(option, &mut rest)?),
            Flag::Absolute | Flag::AbsoluteShort => parsed.folders = Some(u32::MAX),
            Flag::Version => parsed.version = true,
        }
    }
    Ok(parsed)
}

fn usage() -> String {
    let shown = |path: Option<PathBuf>| path.map_or_else(|| "none".to_owned(), |path| path.display().to_string());
    format!(
        "{USAGE}\n\nconfiguration: {}\nstate:         {}\npanics:        {}",
        shown(config::config_path()),
        shown(config::saved_path()),
        shown(panic_log::path()),
    )
}

/// A broken file is reported and counts as missing: it is no reason not to show a picture.
fn read_or_report<T>(
    path: Option<PathBuf>,
    read: impl Fn(&std::path::Path) -> Result<Option<T>, FileError>,
) -> Option<T> {
    read(&path?).unwrap_or_else(|error| {
        report(&error.to_string());
        None
    })
}

/// Runs the command line; the result is what to print.
pub fn run(args: impl IntoIterator<Item = OsString>) -> Result<String, CliError> {
    let arguments = parse(args)?;
    if arguments.common.help {
        return Ok(usage());
    }
    if arguments.version {
        return Ok(format!("{APP_NAME} {}", env!("CARGO_PKG_VERSION")));
    }
    match arguments.common.mode()? {
        Mode::Window { control, debug_overlay } => {
            open_window(&arguments, |options| WindowOptions {
                control,
                debug_overlay,
                ..options
            })?;
            Ok(String::new())
        }
        Mode::Picture(picture) => {
            let mut harness = headless(&arguments);
            // The window has a size only once it was drawn, and the picture is read after that.
            harness.display_list()?;
            harness.settle();
            cli::picture(harness, &picture)
        }
        Mode::Serve(how) => cli::serve(Server::new(headless(&arguments)), how).map(|()| String::new()),
        Mode::Explore(request) => cli::explore_shrinking(|| headless(&arguments), &request, cli::Data::Mock),
        Mode::Film(request) => cli::film_plain(|| headless(&arguments), &request),
    }
}

/// The viewer without a window, the user's files and the machine's trash and clipboard left alone.
fn headless(arguments: &Arguments) -> Harness<Viewer> {
    let mut config = Config::default();
    config.title.displayed_folders = arguments.folders.unwrap_or_default();
    let size = arguments.common.size.unwrap_or_else(|| {
        let area = SavedWindow::default();
        (area.win_w, area.win_h)
    });
    let start = Start {
        clock: Clock::default(),
        assets: SharedAssets::new(),
        config,
        saved: Some(Saved::default()),
        services: Services::inert(),
        path: arguments.path.clone(),
        capacity: pictures::default_capacity(),
    };
    harness(start, Box::new(InlineExecutor::new())).size(size.0, size.1)
}

fn window_options(config: &Config, area: &SavedWindow, common: &Common) -> WindowOptions {
    WindowOptions {
        title: APP_NAME.to_owned(),
        app_id: Some(APP_NAME.to_owned()),
        app_name: Some(APP_NAME.to_owned()),
        icon: icons::window_icon(),
        min_size: Some(MIN_SIZE),
        position: Some((area.win_x, area.win_y)),
        maximized: area.maximized,
        mode: if config.window.start_fullscreen {
            WindowMode::Fullscreen
        } else {
            WindowMode::Resizable
        },
        no_zoom_keys: true,
        wheel_step: WheelStep::new(UNITS_TO_DOUBLE * ZOOM_OF_A_NOTCH.log2()).unwrap_or(WheelStep::DEFAULT),
        ..common.window_options()
    }
}

/// The viewer in a harness, with the pictures it draws.
pub fn harness(start: Start, executor: Box<dyn Executor<Answer<Msg>>>) -> Harness<Viewer> {
    let (clock, assets) = (start.clock.clone(), start.assets.clone());
    view::add_checkerboards(&assets);
    let runtime = Runtime::new(Viewer::new(start), executor, clock);
    Harness::with_runtime(runtime).assets(assets.or(icons::assets()))
}

fn open_window(arguments: &Arguments, finish: impl FnOnce(WindowOptions) -> WindowOptions) -> Result<(), CliError> {
    let mut config = read_or_report(config::config_path(), Config::read).unwrap_or_default();
    if let Some(folders) = arguments.folders {
        config.title.displayed_folders = folders;
    }
    let saved = read_or_report(config::saved_path(), Saved::read);
    let area = config.window_area(saved.as_ref().unwrap_or(&Saved::default()));
    let options = finish(window_options(&config, &area, &arguments.common));
    let size = arguments.common.size.unwrap_or((area.win_w, area.win_h));
    let mut shell = Shell::new()?;
    shell.warm_up(options.renderer);
    let workers = std::thread::available_parallelism().map_or(LEAST_WORKERS, |count| count.get().max(LEAST_WORKERS));
    let start = Start {
        clock: Clock::default(),
        assets: SharedAssets::new(),
        config,
        saved,
        services: Services::real(config::saved_path()),
        path: arguments.path.clone(),
        capacity: pictures::default_capacity(),
    };
    let executor = ThreadPool::new(workers, Some(&shell.waker()));
    let mut harness = harness(start, Box::new(executor)).size(size.0, size.1);
    let keep_log = message_log_wanted(options.control.is_some());
    harness.runtime_mut().keep_log(keep_log);
    harness.runtime_mut().defer_views();
    shell.run(Server::new(harness), options)?;
    Ok(())
}
