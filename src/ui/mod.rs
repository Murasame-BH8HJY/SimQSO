mod app;
mod text_input;
mod theme;

use std::borrow::Cow;

use gpui::{
    App, AppContext, Bounds, QuitMode, TaskExt, TitlebarOptions, WindowAppearance, WindowBounds,
    WindowOptions, px, size,
};
use gpui_platform::application;

use crate::{prefs::Theme, store::Store};

pub use app::QsoApp;

const UI_FONT_BYTES: &[u8] = include_bytes!("../../assets/fonts/SourceHanSansCN-VF.otf");

fn load_ui_font(cx: &App) -> bool {
    match cx
        .text_system()
        .add_fonts(vec![Cow::Borrowed(UI_FONT_BYTES)])
    {
        Ok(()) => true,
        Err(error) => {
            eprintln!("无法加载思源黑体，将使用系统回退字体：{error:#}");
            false
        }
    }
}

pub fn run() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            load_ui_font(cx);
            app::register_keybindings(cx);

            let window_options = WindowOptions {
                focus: true,
                show: true,
                titlebar: Some(TitlebarOptions {
                    title: Some("SimQSO — 通联日志".into()),
                    ..Default::default()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1280.0), px(820.0)),
                    cx,
                ))),
                window_min_size: Some(size(px(1080.0), px(640.0))),
                app_id: Some("io.simqso.SimQSO".to_owned()),
                ..Default::default()
            };

            match Store::open_default() {
                Ok(store) => {
                    theme::install_theme(cx, store.theme());
                    cx.set_window_appearance(Some(match store.theme() {
                        Theme::Dark => WindowAppearance::Dark,
                        Theme::Light => WindowAppearance::Light,
                    }));
                    cx.open_window(window_options, move |window, cx| {
                        cx.new(|cx| QsoApp::new(store, window, cx))
                    })
                    .detach_and_log_err(cx);
                }
                Err(error) => {
                    theme::install_theme(cx, Theme::Dark);
                    cx.set_window_appearance(Some(WindowAppearance::Dark));
                    let message = format!("{error:#}");
                    cx.open_window(
                        WindowOptions {
                            focus: true,
                            show: true,
                            titlebar: Some(TitlebarOptions {
                                title: Some("SimQSO — 启动失败".into()),
                                ..Default::default()
                            }),
                            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                                None,
                                size(px(620.0), px(360.0)),
                                cx,
                            ))),
                            ..window_options
                        },
                        move |_, cx| cx.new(|cx| app::StartupError::new(message, cx)),
                    )
                    .detach_and_log_err(cx);
                }
            }

            cx.activate(true);
        });
}
