// SPDX-License-Identifier: GPL-3.0-or-later
use gpui::{
    App, AppContext as _, Bounds, Context, FontWeight, Menu, MenuItem, OsAction, Render,
    SystemMenuType, TitlebarOptions, Window, WindowBounds, WindowOptions, actions, div, prelude::*,
    px, size,
};
use theme::ActiveTheme;
use ui::StyledTypography as _;

use crate::{
    Quit, config,
    pane::{CloseTab, NewTab, NextTab, PreviousTab, SplitDown, SplitRight},
    terminal::{Clear, Copy, Paste, SelectAll},
};

actions!(
    tars,
    [
        About,
        FontBigger,
        FontSmaller,
        FontReset,
        ThemeLight,
        ThemeDark,
        ToggleRunningIndicator,
        Hide,
        HideOthers,
        ShowAll,
        Minimize,
        Zoom
    ]
);

const FONT_STEP: f32 = 1.;

pub fn init(cx: &mut App) {
    cx.on_action(|_: &About, cx| open_about(cx));
    cx.on_action(|_: &FontBigger, cx| config::set_font_size(config::font_size(cx) + FONT_STEP, cx));
    cx.on_action(|_: &FontSmaller, cx| {
        config::set_font_size(config::font_size(cx) - FONT_STEP, cx)
    });
    cx.on_action(|_: &FontReset, cx| config::set_font_size(config::DEFAULT_FONT_SIZE, cx));
    cx.on_action(|_: &ThemeLight, cx| set_theme(config::LIGHT_THEME, cx));
    cx.on_action(|_: &ThemeDark, cx| set_theme(config::DARK_THEME, cx));
    cx.on_action(|_: &ToggleRunningIndicator, cx| toggle_running_indicator(cx));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    set_menus(cx);
}

pub fn set_menus(cx: &mut App) {
    let dark = config::theme_is_dark(cx);
    cx.set_menus([
        Menu::new("TARS Terminal").items([
            MenuItem::action("About TARS Terminal", About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide TARS Terminal", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit TARS Terminal", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
            MenuItem::separator(),
            MenuItem::action("Clear Screen", Clear),
        ]),
        Menu::new("Settings").items([
            MenuItem::action("Font Bigger", FontBigger),
            MenuItem::action("Font Smaller", FontSmaller),
            MenuItem::action("Reset Font Size", FontReset),
            MenuItem::separator(),
            MenuItem::action("Light Theme", ThemeLight).checked(!dark),
            MenuItem::action("Dark Theme", ThemeDark).checked(dark),
            MenuItem::separator(),
            MenuItem::action("Running Indicator", ToggleRunningIndicator)
                .checked(config::running_indicator()),
        ]),
        Menu::new("Shell").items([
            MenuItem::action("New Tab", NewTab),
            MenuItem::action("Close Tab", CloseTab),
            MenuItem::separator(),
            MenuItem::action("Split Right", SplitRight),
            MenuItem::action("Split Down", SplitDown),
            MenuItem::separator(),
            MenuItem::action("Select Next Tab", NextTab),
            MenuItem::action("Select Previous Tab", PreviousTab),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
    ]);
}

fn set_theme(name: &'static str, cx: &mut App) {
    config::set_theme(name, cx);
    set_menus(cx);
}

fn toggle_running_indicator(cx: &mut App) {
    config::set_running_indicator(!config::running_indicator(), cx);
    set_menus(cx);
}

fn open_about(cx: &mut App) {
    for handle in cx.windows() {
        if let Some(handle) = handle.downcast::<AboutView>() {
            handle
                .update(cx, |_, window, _| window.activate_window())
                .ok();
            return;
        }
    }
    let size = size(px(340.), px(240.));
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
            titlebar: Some(TitlebarOptions {
                title: Some("About TARS Terminal".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        |_, cx| cx.new(|_| AboutView),
    )
    .ok();
}

struct AboutView;

impl Render for AboutView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .bg(colors.background)
            .text_color(colors.text)
            .text_ui(cx)
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("TARS Terminal"),
            )
            .child(
                div()
                    .text_color(colors.text_muted)
                    .child(format!("Version {}", env!("CARGO_PKG_VERSION"))),
            )
            .child(div().mt_2().child("A terminal for macOS"))
            .child(
                div()
                    .text_sm()
                    .text_color(colors.text_muted)
                    .child("Built on Zed's terminal engine and gpui"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(colors.text_muted)
                    .child("GPL-3.0-or-later"),
            )
    }
}
