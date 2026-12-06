// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::PathBuf;

use anyhow::Result;
use gpui::{
    App, AppContext, Bounds, KeyBinding, Pixels, Point, TitlebarOptions, WindowBounds,
    WindowOptions, actions, point, px, size,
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
                if let Err(error) = open_window(cx, pane::Startup::Home) {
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

            if let Err(error) = open_window(cx, startup) {
                eprintln!("failed to open window: {error:#}");
                cx.quit();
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

fn open_window(cx: &mut App, startup: pane::Startup) -> Result<()> {
    if std::env::var("TARS_DEBUG").is_ok() {
        for (index, item) in cx.displays().iter().enumerate() {
            eprintln!(
                "[debug] display {index} id {:?} bounds {:?}",
                item.id(),
                item.bounds()
            );
        }
    }
    let size = size(px(1100.), px(700.));
    let bounds = window_origin()
        .map(|origin| Bounds::new(origin, size))
        .unwrap_or_else(|| Bounds::centered(None, size, cx));
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("TARS Terminal".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(10.))),
            }),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| app::AppView::new(window, cx, startup)),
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
