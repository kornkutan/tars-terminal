// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::Result;
use gpui::{
    App, AppContext, Bounds, DisplayId, KeyBinding, Pixels, Point, Size, TitlebarOptions,
    WindowBounds, WindowOptions, actions, point, px, size,
};
use gpui_platform::application;

mod app;
mod config;
mod menu;
mod pane;
mod session;
mod stats;
mod terminal;

actions!(tars, [Quit, NewWindow]);

static CHECK_FONTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static WINDOW_ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn main() -> Result<()> {
    let args = Args::parse();
    let startup = match args.working_directory {
        Some(path) if path.is_dir() => pane::Startup::Directory(path),
        Some(path) => {
            eprintln!(
                "{} is not a directory, starting in the home directory",
                path.display()
            );
            pane::Startup::Home
        }
        None => pane::Startup::RestoreSession,
    };
    stats::init(args.stats);
    CHECK_FONTS.store(args.check_fonts, std::sync::atomic::Ordering::Relaxed);

    application()
        .with_assets(assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut App| {
            stats::mark("platform-up");
            config::write_defaults_if_missing();
            settings::init(cx);
            config::load_settings(cx);
            stats::mark("settings");
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            stats::mark("themes");
            release_channel::init(app_version(), cx);
            load_embedded_fonts(cx);
            stats::mark("fonts");

            cx.on_action(|_: &Quit, cx: &mut App| {
                stats::report();
                cx.quit();
            });
            cx.on_action(|_: &NewWindow, cx: &mut App| {
                if let Err(error) = open_window(cx, pane::Startup::Home, None, None, None) {
                    eprintln!("failed to open window: {error:#}");
                }
            });
            cx.on_app_quit(|cx: &mut App| {
                app::save_session(cx);
                async {}
            })
            .detach();
            if let Some(seconds) = std::env::var("TARS_QUIT")
                .ok()
                .and_then(|value| value.parse::<u64>().ok())
            {
                cx.spawn(async move |cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(seconds))
                        .await;
                    stats::report();
                    cx.update(|cx| cx.quit());
                })
                .detach();
            }

            cx.clear_key_bindings();
            bind_builtin_keys(cx);
            let user_bindings = config::load_keymap(cx);
            if std::env::var("TARS_DEBUG").is_ok() {
                config::debug_state(cx, user_bindings.len());
            }
            cx.bind_keys(user_bindings);

            let mut command = std::env::var("TARS_COMMAND").ok();
            let mut startup = Some(startup);
            let mut opened = 0;
            for entry in session::load().unwrap_or_default().windows {
                let start = startup.take().unwrap_or(pane::Startup::RestoreSession);
                match open_window(cx, start, Some(entry.id), entry.bounds, command.take()) {
                    Ok(()) => opened += 1,
                    Err(error) => eprintln!("failed to open window: {error:#}"),
                }
            }
            if opened == 0 {
                let start = startup.take().unwrap_or(pane::Startup::Home);
                if let Err(error) = open_window(cx, start, None, None, command.take()) {
                    eprintln!("failed to open window: {error:#}");
                    cx.quit();
                }
            }
            if std::env::var("TARS_HEADLESS").is_err() {
                cx.activate(true);
            }
            stats::mark("window-open");
        });

    Ok(())
}

fn bind_builtin_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewWindow, None),
        KeyBinding::new("cmd-=", menu::FontBigger, None),
        KeyBinding::new("cmd-shift-=", menu::FontBigger, None),
        KeyBinding::new("cmd--", menu::FontSmaller, None),
        KeyBinding::new("cmd-0", menu::FontReset, None),
        KeyBinding::new("cmd-m", menu::Minimize, None),
    ]);
    menu::init(cx);
    terminal::bind_keys(cx);
    pane::bind_keys(cx);
    terminal::bind_search_keys(cx);
}

fn window_origin() -> Option<Point<Pixels>> {
    let value = std::env::var("TARS_WINDOW_ORIGIN").ok()?;
    let (x, y) = value.split_once(',')?;
    Some(point(
        px(x.trim().parse().ok()?),
        px(y.trim().parse().ok()?),
    ))
}

fn open_window_count(cx: &App) -> f32 {
    cx.windows()
        .iter()
        .filter(|handle| handle.downcast::<app::AppView>().is_some())
        .count() as f32
}

fn headless_origin(cx: &App) -> Option<Point<Pixels>> {
    if let Some(origin) = window_origin() {
        return Some(origin);
    }
    let primary = cx.primary_display()?.id();
    let display = cx
        .displays()
        .into_iter()
        .find(|display| display.id() != primary)?;
    Some(display.bounds().origin)
}

fn headless_bounds(cx: &App, size: Size<Pixels>) -> Bounds<Pixels> {
    let offset = px(40.) * open_window_count(cx);
    match headless_origin(cx) {
        Some(origin) => Bounds::new(point(origin.x + offset, origin.y + offset), size),
        None => Bounds::centered(None, size, cx),
    }
}

fn live_display(cx: &App, raw: u64) -> Option<DisplayId> {
    cx.displays()
        .into_iter()
        .map(|display| display.id())
        .find(|id| u64::from(*id) == raw)
}

fn next_window_id() -> u64 {
    let id = WINDOW_ID_SEQ
        .load(Ordering::Relaxed)
        .max(session::next_window_id());
    WINDOW_ID_SEQ.store(id + 1, Ordering::Relaxed);
    id
}

fn load_embedded_fonts(cx: &App) {
    let asset_source = cx.asset_source();
    let Ok(font_paths) = asset_source.list("fonts") else {
        eprintln!("no bundled fonts found");
        return;
    };
    let mut fonts = Vec::new();
    for path in font_paths.iter().filter(|path| path.ends_with(".ttf")) {
        match asset_source.load(path) {
            Ok(Some(bytes)) => fonts.push(bytes),
            Ok(None) => eprintln!("missing font asset: {path}"),
            Err(error) => eprintln!("failed to load font {path}: {error:#}"),
        }
    }
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("failed to register fonts: {error:#}");
        return;
    }
    // Enumerating system fonts costs about 125 ms, so it sits behind its own flag.
    if CHECK_FONTS.load(std::sync::atomic::Ordering::Relaxed)
        && cx.text_system().all_font_names().is_empty()
    {
        eprintln!("text system reports no fonts");
    }
}

fn open_window(
    cx: &mut App,
    startup: pane::Startup,
    window_id: Option<u64>,
    saved: Option<session::WindowBounds>,
    command: Option<String>,
) -> Result<()> {
    if std::env::var("TARS_DEBUG").is_ok() {
        for (index, item) in cx.displays().iter().enumerate() {
            eprintln!(
                "[debug] display {index} id {:?} bounds {:?}",
                item.id(),
                item.bounds()
            );
        }
    }
    let id = match window_id {
        Some(id) => {
            WINDOW_ID_SEQ.fetch_max(id + 1, Ordering::Relaxed);
            id
        }
        None => next_window_id(),
    };
    let default_size = size(px(1100.), px(700.));
    let headless = std::env::var("TARS_HEADLESS").is_ok();
    let keep_saved_placement = !headless || std::env::var("TARS_SAVED_BOUNDS").is_ok();
    let (bounds, display_id) = if keep_saved_placement {
        let bounds = saved
            .map(|saved| {
                Bounds::new(
                    point(px(saved.x as f32), px(saved.y as f32)),
                    size(px(saved.width as f32), px(saved.height as f32)),
                )
            })
            .or_else(|| window_origin().map(|origin| Bounds::new(origin, default_size)))
            .unwrap_or_else(|| Bounds::centered(None, default_size, cx));
        let display_id = saved
            .and_then(|saved| saved.display_id)
            .and_then(|raw| live_display(cx, raw));
        (bounds, display_id)
    } else {
        (headless_bounds(cx, default_size), None)
    };
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id,
            titlebar: Some(TitlebarOptions {
                title: Some("TARS Terminal".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(10.))),
            }),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| app::AppView::new(window, cx, startup, id, command)),
    )?;
    handle.update(cx, |_, window, _| window.activate_window())?;
    Ok(())
}

fn app_version() -> semver::Version {
    env!("CARGO_PKG_VERSION")
        .parse()
        .expect("package version is valid semver")
}

struct Args {
    stats: bool,
    check_fonts: bool,
    working_directory: Option<PathBuf>,
}

impl Args {
    fn parse() -> Self {
        let mut stats = false;
        let mut check_fonts = false;
        let mut working_directory = None;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--stats" => stats = true,
                "--check-fonts" => check_fonts = true,
                "--version" | "-V" => {
                    println!("tars {}", env!("CARGO_PKG_VERSION"));
                    std::process::exit(0);
                }
                "--working-directory" | "-d" => match args.next() {
                    Some(path) => working_directory = Some(PathBuf::from(path)),
                    None => eprintln!("{arg} needs a directory path"),
                },
                "--help" | "-h" => {
                    println!(
                        "tars [--stats] [--check-fonts] [--version] [--working-directory <path>]"
                    );
                    std::process::exit(0);
                }
                other => eprintln!("ignoring unknown argument: {other}"),
            }
        }
        Args {
            stats,
            check_fonts,
            working_directory,
        }
    }
}
