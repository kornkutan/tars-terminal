use anyhow::Result;
use gpui::{
    App, AppContext, BorrowAppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds,
    WindowOptions, actions, point, px, size,
};
use gpui_platform::application;

mod app;
mod stats;

actions!(tars, [Quit, NewWindow]);

const DEFAULT_SETTINGS: &str = r#"{
    "theme": "One Dark",
    "ui_font_family": "IBM Plex Sans",
    "buffer_font_family": "Lilex"
}"#;

fn main() -> Result<()> {
    let args = Args::parse();
    stats::init(args.stats);

    application()
        .with_assets(assets::Assets)
        .with_quit_mode(gpui::QuitMode::Explicit)
        .run(move |cx: &mut App| {
            stats::mark("platform-up");
            settings::init(cx);
            stats::mark("settings");
            let result = cx.update_global::<settings::SettingsStore, _>(|store, cx| {
                store.set_user_settings(DEFAULT_SETTINGS, cx)
            });
            if let Some(error) = result.parse_error() {
                eprintln!("default settings rejected: {error}");
            }
            theme_settings::init(theme::LoadThemes::All(Box::new(assets::Assets)), cx);
            stats::mark("themes");
            release_channel::init(semver::Version::new(0, 1, 0), cx);
            load_embedded_fonts(cx);
            stats::mark("fonts");

            cx.on_action(|_: &Quit, cx: &mut App| {
                stats::report();
                cx.quit();
            });
            cx.on_action(|_: &NewWindow, cx: &mut App| {
                if let Err(error) = open_window(cx) {
                    eprintln!("failed to open window: {error:#}");
                }
            });
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-n", NewWindow, None),
            ]);

            if let Err(error) = open_window(cx) {
                eprintln!("failed to open window: {error:#}");
                cx.quit();
            }
            cx.activate(true);
            stats::mark("window-open");
        });

    Ok(())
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
    crate::stats::mark("font-read");
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        eprintln!("failed to register fonts: {error:#}");
    }
    crate::stats::mark("font-register");
}

fn open_window(cx: &mut App) -> Result<()> {
    let bounds = Bounds::centered(None, size(px(1100.), px(700.)), cx);
    let handle = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("TARS Terminal".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(12.), px(12.))),
            }),
            ..Default::default()
        },
        |window, cx| cx.new(|cx| app::AppView::new(window, cx)),
    )?;
    handle.update(cx, |_, window, _| window.activate_window())?;
    Ok(())
}

struct Args {
    stats: bool,
}

impl Args {
    fn parse() -> Self {
        let mut stats = false;
        for arg in std::env::args().skip(1) {
            match arg.as_str() {
                "--stats" => stats = true,
                "--help" | "-h" => {
                    println!("tars [--stats]");
                    std::process::exit(0);
                }
                other => eprintln!("ignoring unknown argument: {other}"),
            }
        }
        Args { stats }
    }
}
