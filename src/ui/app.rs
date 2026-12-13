use std::{fs, path::PathBuf, time::Duration};

use chrono::{DateTime, Utc};
use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FocusHandle, Focusable, FontWeight,
    SharedString, Stateful, Subscription, Window, WindowAppearance, actions, div, prelude::*, px,
    relative, uniform_list,
};

use super::{
    text_input::{self, TextInput},
    theme::{Palette, active_theme, install_theme, mono_font, palette, ui_font},
};
use crate::{
    APP_VERSION, adif,
    model::{QslStatus, Qso, QsoForm},
    prefs::Theme,
    store::Store,
};

const SIDEBAR_WIDTH: f32 = 208.0;
const ROW_HEIGHT: f32 = 56.0;
const COL_TIME: f32 = 112.0;
const COL_CALL: f32 = 126.0;
const COL_BAND: f32 = 64.0;
const COL_FREQ: f32 = 90.0;
const COL_MODE: f32 = 76.0;
const COL_RST: f32 = 80.0;
const COL_GRID: f32 = 88.0;
const COL_QSL: f32 = 88.0;
const COL_ACTION: f32 = 56.0;

actions!(simqso, [DismissOverlay, FocusNextField, FocusPrevField]);

pub fn register_keybindings(cx: &mut App) {
    text_input::init(cx);
    cx.bind_keys([
        gpui::KeyBinding::new("escape", DismissOverlay, None),
        gpui::KeyBinding::new("tab", FocusNextField, None),
        gpui::KeyBinding::new("shift-tab", FocusPrevField, None),
    ]);
}

#[derive(Clone, Copy, Debug)]
enum NoticeKind {
    Info,
    Error,
}

struct Notice {
    kind: NoticeKind,
    text: SharedString,
}

struct EditorState {
    id: Option<u64>,
    date: Entity<TextInput>,
    time: Entity<TextInput>,
    callsign: Entity<TextInput>,
    band: Entity<TextInput>,
    frequency: Entity<TextInput>,
    mode: Entity<TextInput>,
    rst_sent: Entity<TextInput>,
    rst_received: Entity<TextInput>,
    power: Entity<TextInput>,
    grid: Entity<TextInput>,
    qth: Entity<TextInput>,
    rig: Entity<TextInput>,
    antenna: Entity<TextInput>,
    notes: Entity<TextInput>,
    qsl_status: QslStatus,
    error: Option<SharedString>,
}

impl EditorState {
    fn new(editing: Option<&Qso>, now: DateTime<Utc>, cx: &mut Context<QsoApp>) -> Self {
        let id = editing.map(|qso| qso.id);
        let form = editing
            .map(QsoForm::from_qso)
            .unwrap_or_else(|| QsoForm::new(now));

        Self {
            id,
            date: field(cx, form.utc_date, "2026-12-13", true),
            time: field(cx, form.utc_time, "14:30:00", true),
            callsign: field(cx, form.callsign, "JA1ABC", true),
            band: field(cx, form.band, "20m", true),
            frequency: field(cx, form.frequency_mhz, "14.074", true),
            mode: field(cx, form.mode, "SSB / FT8", true),
            rst_sent: field(cx, form.rst_sent, "59", true),
            rst_received: field(cx, form.rst_received, "59", true),
            power: field(cx, form.power_w, "100", true),
            grid: field(cx, form.grid_square, "PM95XR", true),
            qth: field(cx, form.qth, "Tokyo", false),
            rig: field(cx, form.rig, "IC-7300", false),
            antenna: field(cx, form.antenna, "Dipole", false),
            notes: field(cx, form.notes, "信号、天气、QSL 路径…", false),
            qsl_status: form.qsl_status,
            error: None,
        }
    }

    fn values(&self, cx: &App) -> QsoForm {
        QsoForm {
            utc_date: self.date.read(cx).text(),
            utc_time: self.time.read(cx).text(),
            callsign: self.callsign.read(cx).text(),
            band: self.band.read(cx).text(),
            frequency_mhz: self.frequency.read(cx).text(),
            mode: self.mode.read(cx).text(),
            rst_sent: self.rst_sent.read(cx).text(),
            rst_received: self.rst_received.read(cx).text(),
            power_w: self.power.read(cx).text(),
            grid_square: self.grid.read(cx).text(),
            qth: self.qth.read(cx).text(),
            rig: self.rig.read(cx).text(),
            antenna: self.antenna.read(cx).text(),
            qsl_status: self.qsl_status,
            notes: self.notes.read(cx).text(),
        }
    }

    fn fields(&self) -> [&Entity<TextInput>; 14] {
        [
            &self.date,
            &self.time,
            &self.callsign,
            &self.band,
            &self.frequency,
            &self.mode,
            &self.rst_sent,
            &self.rst_received,
            &self.power,
            &self.grid,
            &self.qth,
            &self.rig,
            &self.antenna,
            &self.notes,
        ]
    }

    fn notify_inputs(&self, cx: &mut App) {
        for field in self.fields() {
            field.update(cx, |_, cx| cx.notify());
        }
    }
}

fn field(
    cx: &mut Context<QsoApp>,
    content: String,
    placeholder: &'static str,
    mono: bool,
) -> Entity<TextInput> {
    cx.new(|cx| TextInput::new(content, placeholder, mono, true, cx))
}

pub struct QsoApp {
    store: Store,
    filter: Entity<TextInput>,
    visible: Vec<Qso>,
    editor: Option<EditorState>,
    pending_delete: Option<Qso>,
    notice: Option<Notice>,
    now_utc: DateTime<Utc>,
    focus_handle: FocusHandle,
    _filter_subscription: Subscription,
}

impl QsoApp {
    pub fn new(store: Store, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter =
            cx.new(|cx| TextInput::new("", "搜索呼号、波段、模式、网格或备注…", false, false, cx));
        let subscription = cx.observe(&filter, |this, _, cx| {
            this.refresh_visible(cx);
            cx.notify();
        });

        let mut app = Self {
            store,
            filter,
            visible: Vec::new(),
            editor: None,
            pending_delete: None,
            notice: None,
            now_utc: Utc::now(),
            focus_handle: cx.focus_handle(),
            _filter_subscription: subscription,
        };
        app.refresh_visible(cx);
        let filter_handle = app.filter.read(cx).focus_handle(cx);
        window.defer(cx, move |window, cx| {
            window.focus(&filter_handle, cx);
        });
        app.start_clock(cx);
        app
    }

    fn start_clock(&self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let alive = this
                    .update(cx, |this, cx| {
                        this.now_utc = Utc::now();
                        cx.notify();
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            }
        });
        task.detach();
    }

    fn refresh_visible(&mut self, cx: &App) {
        let query = self.filter.read(cx).text();
        let mut visible: Vec<Qso> = self
            .store
            .qsos()
            .iter()
            .filter(|qso| qso.matches(&query))
            .cloned()
            .collect();
        visible.sort_by(|a, b| b.utc.cmp(&a.utc).then_with(|| b.id.cmp(&a.id)));
        self.visible = visible;
    }

    fn focus_filter(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.filter.read(cx).focus_handle(cx), cx);
    }

    fn set_notice(&mut self, kind: NoticeKind, text: impl Into<SharedString>) {
        self.notice = Some(Notice {
            kind,
            text: text.into(),
        });
    }

    fn open_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut editor = EditorState::new(None, Utc::now(), cx);
        editor.error = None;
        self.pending_delete = None;
        self.notice = None;
        let handle = editor.callsign.read(cx).focus_handle(cx);
        self.editor = Some(editor);
        window.defer(cx, move |window, cx| {
            window.focus(&handle, cx);
        });
        cx.notify();
    }

    fn open_edit(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(qso) = self.store.qsos().iter().find(|qso| qso.id == id).cloned() else {
            self.set_notice(NoticeKind::Error, "该通联记录已不存在。");
            cx.notify();
            return;
        };

        let editor = EditorState::new(Some(&qso), self.now_utc, cx);
        let handle = editor.callsign.read(cx).focus_handle(cx);
        self.pending_delete = None;
        self.notice = None;
        self.editor = Some(editor);
        window.defer(cx, move |window, cx| {
            window.focus(&handle, cx);
        });
        cx.notify();
    }

    fn dismiss_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.take().is_some() {
            self.focus_filter(window, cx);
            cx.notify();
        }
    }

    fn save_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let form = editor.values(cx);
        let id = editor.id.unwrap_or(0);
        let is_edit = editor.id.is_some();
        let qso = match form.validate(id) {
            Ok(qso) => qso,
            Err(error) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.error = Some(error.into());
                }
                cx.notify();
                return;
            }
        };

        let callsign = qso.callsign.clone();
        let result = if is_edit {
            self.store.update(qso)
        } else {
            self.store.add(qso).map(|_| ())
        };

        match result {
            Ok(()) => {
                self.editor = None;
                self.refresh_visible(cx);
                self.set_notice(
                    NoticeKind::Info,
                    if is_edit {
                        format!("已更新 {callsign} 的通联记录。")
                    } else {
                        format!("已保存 {callsign} 的通联记录。")
                    },
                );
                self.focus_filter(window, cx);
            }
            Err(error) => {
                if let Some(editor) = self.editor.as_mut() {
                    editor.error = Some(format!("保存失败：{error:#}").into());
                }
            }
        }
        cx.notify();
    }

    fn show_delete_confirmation(&mut self, qso: Qso, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_delete = Some(qso);
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn cancel_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_delete = None;
        self.focus_filter(window, cx);
        cx.notify();
    }

    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(qso) = self.pending_delete.clone() else {
            return;
        };
        self.pending_delete = None;
        match self.store.delete(qso.id) {
            Ok(Some(_)) => {
                self.refresh_visible(cx);
                self.set_notice(
                    NoticeKind::Info,
                    format!("已删除 {} 的通联记录。", qso.callsign),
                );
            }
            Ok(None) => {
                self.set_notice(NoticeKind::Error, "该通联记录已不存在。");
            }
            Err(error) => {
                self.set_notice(NoticeKind::Error, format!("删除失败：{error:#}"));
            }
        }
        self.focus_filter(window, cx);
        cx.notify();
    }

    fn dismiss_overlay(&mut self, _: &DismissOverlay, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_some() {
            self.dismiss_editor(window, cx);
        } else if self.pending_delete.is_some() {
            self.cancel_delete(window, cx);
        } else if self.notice.take().is_some() {
            cx.notify();
        }
    }

    fn focus_next(&mut self, _: &FocusNextField, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrevField, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }

    fn switch_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        if self.store.theme() == theme {
            return;
        }

        match self.store.set_theme(theme) {
            Ok(()) => {
                install_theme(cx, theme);
                cx.set_window_appearance(Some(match theme {
                    Theme::Dark => WindowAppearance::Dark,
                    Theme::Light => WindowAppearance::Light,
                }));
                self.filter.update(cx, |_, cx| cx.notify());
                if let Some(editor) = self.editor.as_ref() {
                    editor.notify_inputs(cx);
                }
            }
            Err(error) => {
                self.set_notice(NoticeKind::Error, format!("无法保存主题：{error:#}"));
            }
        }
        cx.notify();
    }

    fn default_export_dir(&self) -> PathBuf {
        directories::UserDirs::new()
            .and_then(|dirs| dirs.document_dir().map(PathBuf::from))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| self.store.data_dir().to_path_buf())
    }

    fn start_import(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("导入 ADIF 文件".into()),
        });

        cx.spawn(async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    let message = format!("无法打开文件选择器：{error:#}");
                    this.update(cx, |this, cx| {
                        this.set_notice(NoticeKind::Error, message);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let Some(path) = picked else {
                return;
            };

            let parse_result = cx
                .background_executor()
                .spawn(async move {
                    let raw = fs::read_to_string(&path)
                        .map_err(|error| format!("无法读取 {}：{error}", path.display()))?;
                    adif::import_adi(&raw).map_err(|error| format!("ADIF 解析失败：{error:#}"))
                })
                .await;

            this.update(cx, |this, cx| match parse_result {
                Ok(outcome) => {
                    let imported_count = outcome.qsos.len();
                    if imported_count == 0 {
                        let detail = outcome
                            .warnings
                            .first()
                            .cloned()
                            .unwrap_or_else(|| "文件中没有可导入的记录。".to_owned());
                        this.set_notice(NoticeKind::Error, format!("导入失败：{detail}"));
                        cx.notify();
                        return;
                    }
                    let skipped = outcome.skipped;
                    let first_warning = outcome.warnings.first().cloned();
                    match this.store.import(outcome.qsos) {
                        Ok(count) => {
                            this.refresh_visible(cx);
                            let mut message = format!("已导入 {count} 条通联记录");
                            if skipped > 0 {
                                message.push_str(&format!("，跳过 {skipped} 条"));
                            }
                            message.push('。');
                            if let Some(warning) = first_warning {
                                message.push(' ');
                                message.push_str(&warning);
                            }
                            this.set_notice(NoticeKind::Info, message);
                        }
                        Err(error) => {
                            this.set_notice(NoticeKind::Error, format!("导入失败：{error:#}"));
                        }
                    }
                }
                Err(error) => {
                    this.set_notice(NoticeKind::Error, error);
                }
            })
            .ok();
        })
        .detach();
    }

    fn start_export(&mut self, cx: &mut Context<Self>) {
        if self.store.qsos().is_empty() {
            self.set_notice(NoticeKind::Error, "没有可导出的通联记录。");
            cx.notify();
            return;
        }

        let directory = self.default_export_dir();
        let filename = format!("simqso-{}.adi", Utc::now().format("%Y%m%d"));
        let receiver = cx.prompt_for_new_path(&directory, Some(&filename));
        let qsos = self.store.qsos().to_vec();
        let export_count = qsos.len();

        cx.spawn(async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(path))) => Some(path),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(error)) => {
                    let message = format!("无法打开保存对话框：{error:#}");
                    this.update(cx, |this, cx| {
                        this.set_notice(NoticeKind::Error, message);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let Some(path) = picked else {
                return;
            };
            let path = ensure_adi_extension(path);

            let write_result = cx
                .background_executor()
                .spawn(async move {
                    let adif = adif::export_adi(&qsos);
                    fs::write(&path, adif)
                        .map_err(|error| format!("无法写入 {}：{error}", path.display()))?;
                    Ok::<PathBuf, String>(path)
                })
                .await;

            this.update(cx, |this, _cx| match write_result {
                Ok(path) => {
                    let name = path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    this.set_notice(
                        NoticeKind::Info,
                        format!("已导出 {export_count} 条记录到 {name}。"),
                    );
                }
                Err(error) => {
                    this.set_notice(NoticeKind::Error, error);
                }
            })
            .ok();
        })
        .detach();
    }

    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = active_theme(cx);
        let p = palette(theme);

        let overlay = if let Some(editor) = self.editor.as_ref() {
            Some(self.render_editor(editor, p, cx).into_any_element())
        } else {
            self.pending_delete
                .as_ref()
                .map(|qso| self.render_delete_dialog(qso, p, cx).into_any_element())
        };

        div()
            .id("app-root")
            .relative()
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::dismiss_overlay))
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .flex()
            .size_full()
            .overflow_hidden()
            .bg(p.bg)
            .font_family(ui_font())
            .text_color(p.text)
            .text_size(px(14.))
            .child(self.render_sidebar(p, cx))
            .child(self.render_main(window, p, cx))
            .children(overlay)
    }

    fn render_sidebar(&self, p: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let total = self.store.qsos().len().to_string();
        let theme = self.store.theme();

        div()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(18.))
                    .pt(px(20.))
                    .pb(px(18.))
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .size(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .font_family(mono_font())
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .child("SQ"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .font_weight(FontWeight::BOLD)
                                    .text_size(px(17.))
                                    .child("SIMQSO"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(p.text_muted)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("AMATEUR RADIO LOGBOOK"),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(18.))
                    .pt(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_label("工作区 / WORKSPACE", p))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .h(px(42.))
                            .px(px(10.))
                            .bg(p.panel_alt)
                            .child(div().w(px(2.)).h(px(20.)).bg(p.accent))
                            .child(
                                div()
                                    .text_size(px(14.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("通联日志"),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .text_size(px(11.5))
                                    .text_color(p.text_muted)
                                    .child(total),
                            ),
                    ),
            )
            .child(div().flex_1())
            .child(
                div()
                    .px(px(18.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_label("数据 / DATA", p))
                    .child(
                        sidebar_button("import-adif", "导入 ADIF", "IN", p)
                            .on_click(cx.listener(|this, _, _, cx| this.start_import(cx))),
                    )
                    .child(
                        sidebar_button("export-adif", "导出 ADIF", "OUT", p)
                            .on_click(cx.listener(|this, _, _, cx| this.start_export(cx))),
                    ),
            )
            .child(
                div()
                    .px(px(18.))
                    .pb(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(section_label("外观 / THEME", p))
                    .child(
                        div()
                            .flex()
                            .h(px(34.))
                            .border_1()
                            .border_color(p.border)
                            .child(theme_segment("深色", Theme::Dark, theme, p, cx))
                            .child(theme_segment("浅色", Theme::Light, theme, p, cx)),
                    ),
            )
            .child(
                div()
                    .px(px(18.))
                    .py(px(12.))
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(9.))
                    .text_color(p.text_muted)
                    .child(div().font_family(mono_font()).child("OFFLINE"))
                    .child(
                        div()
                            .font_family(mono_font())
                            .child(format!("v{APP_VERSION}")),
                    ),
            )
    }

    fn render_main(
        &self,
        window: &mut Window,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total = self.store.qsos().len();
        let shown = self.visible.len();
        let time = self.now_utc.format("%H:%M:%S").to_string();
        let date = self.now_utc.format("%Y-%m-%d").to_string();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_end()
                    .justify_between()
                    .px(px(24.))
                    .pt(px(20.))
                    .pb(px(16.))
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(p.text_muted)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("AMATEUR RADIO / LOGBOOK"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(div().w(px(4.)).h(px(26.)).bg(p.accent))
                                    .child(
                                        div()
                                            .text_size(px(28.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child("通联日志"),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .text_color(p.text_muted)
                                    .child(format!("共 {total} 条记录 · 当前显示 {shown} 条")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_end()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(div().size(px(5.)).bg(p.accent))
                                    .child(
                                        div()
                                            .text_size(px(10.))
                                            .text_color(p.text_muted)
                                            .font_weight(FontWeight::MEDIUM)
                                            .child("UTC"),
                                    ),
                            )
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .text_size(px(24.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(time),
                            )
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .text_size(px(11.))
                                    .text_color(p.text_muted)
                                    .child(date),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .justify_between()
                    .px(px(24.))
                    .pt(px(14.))
                    .pb(px(14.))
                    .child(div().flex_1().max_w(px(560.)).child(self.filter.clone()))
                    .child(
                        div()
                            .id("add-qso")
                            .debug_selector(|| "add-qso".into())
                            .flex_shrink_0()
                            .h(px(38.))
                            .px(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(8.))
                            .bg(p.accent)
                            .text_color(p.accent_fg)
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .cursor_pointer()
                            .active(|style| style.opacity(0.8))
                            .on_click(cx.listener(|this, _, window, cx| this.open_new(window, cx)))
                            .child("新增 QSO")
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .font_weight(FontWeight::NORMAL)
                                    .text_size(px(15.))
                                    .child("+"),
                            ),
                    ),
            )
            .children(self.notice.as_ref().map(|notice| {
                let color = match notice.kind {
                    NoticeKind::Info => p.accent,
                    NoticeKind::Error => p.danger,
                };
                let background = match notice.kind {
                    NoticeKind::Info => p.accent_soft,
                    NoticeKind::Error => p.danger_soft,
                };
                div()
                    .id("notice-bar")
                    .mx(px(24.))
                    .mb(px(12.))
                    .h(px(38.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .bg(background)
                    .border_1()
                    .border_color(p.border)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.notice = None;
                        cx.notify();
                    }))
                    .child(div().w(px(3.)).h_full().bg(color))
                    .child(
                        div()
                            .px(px(10.))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(if matches!(notice.kind, NoticeKind::Error) {
                                p.danger
                            } else {
                                p.text
                            })
                            .child(notice.text.clone()),
                    )
                    .child(
                        div()
                            .px(px(10.))
                            .font_family(mono_font())
                            .text_size(px(14.))
                            .text_color(p.text_muted)
                            .child("×"),
                    )
            }))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .px(px(24.))
                    .pb(px(16.))
                    .child(self.render_table(window, p, cx)),
            )
            .child(
                div()
                    .h(px(32.))
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(24.))
                    .text_size(px(10.))
                    .text_color(p.text_muted)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .text_color(p.accent)
                                    .child("LOCAL"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .child(self.store.data_dir().display().to_string()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child("ADIF 3.1.4")
                            .child("UTF-8")
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .child(format!("SIMQSO / {APP_VERSION}")),
                            ),
                    ),
            )
    }

    fn render_table(
        &self,
        window: &mut Window,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let total = self.store.qsos().len();
        let visible_count = self.visible.len();
        let show_details = window.bounds().size.width >= px(1180.);

        let body = if visible_count == 0 {
            self.render_empty_state(total == 0, p).into_any_element()
        } else {
            div()
                .flex_1()
                .min_h_0()
                .child(
                    uniform_list(
                        "qso-table",
                        visible_count,
                        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                            let mut rows = Vec::with_capacity(range.len());
                            for index in range {
                                if let Some(qso) = this.visible.get(index).cloned() {
                                    rows.push(this.render_row(index, qso, p, show_details, cx));
                                }
                            }
                            rows
                        }),
                    )
                    .size_full(),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(p.border)
            .bg(p.panel)
            .overflow_hidden()
            .child(
                div()
                    .h(px(34.))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .bg(p.table_header)
                    .border_b_1()
                    .border_color(p.border)
                    .text_size(px(10.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text_muted)
                    .child(header_cell(COL_TIME, "UTC", p))
                    .child(header_cell(COL_CALL, "呼号 / CALL", p))
                    .child(header_cell(COL_BAND, "波段", p))
                    .child(header_cell(COL_FREQ, "频率 / MHz", p))
                    .child(header_cell(COL_MODE, "模式", p))
                    .when(show_details, |this| {
                        this.child(header_cell(COL_RST, "RST S/R", p))
                            .child(header_cell(COL_GRID, "网格", p))
                    })
                    .child(header_cell(COL_QSL, "QSL", p))
                    .when(show_details, |this| {
                        this.child(div().flex().flex_1().min_w_0().px(px(10.)).child("QTH"))
                    })
                    .when(!show_details, |this| this.child(div().flex_1()))
                    .child(header_cell(COL_ACTION, "", p)),
            )
            .child(body)
    }

    fn render_row(
        &self,
        index: usize,
        qso: Qso,
        p: Palette,
        show_details: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let qso_id = qso.id;
        let delete_qso = qso.clone();
        let background = if index.is_multiple_of(2) {
            p.panel
        } else {
            p.row_alt
        };
        let qsl_color = match qso.qsl_status {
            QslStatus::Unsent => p.text_faint,
            QslStatus::Sent => p.accent,
            QslStatus::Confirmed => p.success,
        };
        let frequency = qso.frequency_display();
        let qth = if qso.qth.is_empty() {
            "—".to_owned()
        } else {
            qso.qth.clone()
        };
        let row_id = SharedString::from(format!("qso-row-{qso_id}"));
        let delete_id = SharedString::from(format!("qso-delete-{qso_id}"));

        div()
            .id(row_id)
            .debug_selector(move || format!("qso-row-{qso_id}"))
            .h(px(ROW_HEIGHT))
            .w_full()
            .flex()
            .items_center()
            .flex_shrink_0()
            .bg(background)
            .border_b_1()
            .border_color(p.border)
            .cursor_pointer()
            .hover(move |style| style.bg(p.row_hover))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_edit(qso_id, window, cx);
            }))
            .child(
                div()
                    .w(px(COL_TIME))
                    .flex_shrink_0()
                    .px(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .font_family(mono_font())
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .child(qso.utc_date()),
                    )
                    .child(
                        div()
                            .font_family(mono_font())
                            .text_size(px(10.5))
                            .text_color(p.text_muted)
                            .child(qso.utc_time()),
                    ),
            )
            .child(
                div()
                    .w(px(COL_CALL))
                    .flex_shrink_0()
                    .px(px(10.))
                    .overflow_hidden()
                    .font_family(mono_font())
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(14.5))
                    .truncate()
                    .child(qso.callsign.clone()),
            )
            .child(
                div()
                    .w(px(COL_BAND))
                    .flex_shrink_0()
                    .px(px(10.))
                    .font_family(mono_font())
                    .text_size(px(12.))
                    .text_color(p.text_muted)
                    .child(qso.band.clone()),
            )
            .child(
                div()
                    .w(px(COL_FREQ))
                    .flex_shrink_0()
                    .px(px(10.))
                    .font_family(mono_font())
                    .text_size(px(12.))
                    .text_color(p.text_muted)
                    .child(frequency),
            )
            .child(
                div()
                    .w(px(COL_MODE))
                    .flex_shrink_0()
                    .px(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(13.5))
                    .truncate()
                    .child(qso.mode.clone()),
            )
            .when(show_details, |this| {
                this.child(
                    div()
                        .w(px(COL_RST))
                        .flex_shrink_0()
                        .px(px(10.))
                        .font_family(mono_font())
                        .text_size(px(11.))
                        .text_color(p.text_muted)
                        .truncate()
                        .child(qso.rst_display()),
                )
                .child(
                    div()
                        .w(px(COL_GRID))
                        .flex_shrink_0()
                        .px(px(10.))
                        .font_family(mono_font())
                        .text_size(px(11.))
                        .text_color(p.text_muted)
                        .truncate()
                        .child(if qso.grid_square.is_empty() {
                            "—".to_owned()
                        } else {
                            qso.grid_square.clone()
                        }),
                )
            })
            .child(
                div().w(px(COL_QSL)).flex_shrink_0().px(px(10.)).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().size(px(5.)).bg(qsl_color))
                        .child(
                            div()
                                .text_size(px(9.5))
                                .text_color(qsl_color)
                                .whitespace_nowrap()
                                .child(qso.qsl_status.label()),
                        ),
                ),
            )
            .when(show_details, |this| {
                this.child(
                    div().flex().flex_1().min_w_0().px(px(10.)).child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(p.text_muted)
                            .child(qth),
                    ),
                )
            })
            .when(!show_details, |this| this.child(div().flex_1()))
            .child(
                div()
                    .w(px(COL_ACTION))
                    .flex_shrink_0()
                    .px(px(8.))
                    .flex()
                    .justify_end()
                    .child(
                        div()
                            .id(delete_id)
                            .debug_selector(move || format!("qso-delete-{qso_id}"))
                            .h(px(24.))
                            .px(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .border_1()
                            .border_color(p.border)
                            .bg(p.panel)
                            .text_size(px(9.5))
                            .font_family(mono_font())
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.text_muted)
                            .cursor_pointer()
                            .hover(move |style| {
                                style
                                    .bg(p.danger_soft)
                                    .border_color(p.danger)
                                    .text_color(p.danger)
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.show_delete_confirmation(delete_qso.clone(), window, cx);
                            }))
                            .child("DEL"),
                    ),
            )
            .into_any_element()
    }

    fn render_empty_state(&self, no_records_at_all: bool, p: Palette) -> impl IntoElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(10.))
            .child(div().w(px(36.)).h(px(2.)).bg(p.accent))
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text_muted)
                    .child(if no_records_at_all {
                        "尚无通联记录"
                    } else {
                        "没有匹配的记录"
                    }),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.text_muted)
                    .child(if no_records_at_all {
                        "点击右上角“新增 QSO”，或从左侧导入 ADIF 文件。"
                    } else {
                        "尝试缩短搜索词，或清除搜索内容。"
                    }),
            )
    }

    fn render_editor(
        &self,
        editor: &EditorState,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let editing = editor.id.is_some();
        let title = if editing {
            "编辑通联记录"
        } else {
            "新增通联记录"
        };
        let subtitle = if let Some(id) = editor.id {
            format!("QSO ENTRY / #{id:04}")
        } else {
            "QSO ENTRY / NEW".to_owned()
        };
        let error = editor.error.clone();

        let field_row = |left: Div, right: Div| div().flex().gap(px(12.)).child(left).child(right);

        div()
            .id("editor-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.scrim)
            .child(
                div()
                    .w(px(800.))
                    .max_w(relative(0.94))
                    .h(relative(0.9))
                    .flex()
                    .flex_col()
                    .bg(p.panel)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow_2xl()
                    .child(div().h(px(3.)).w_full().flex_shrink_0().bg(p.accent))
                    .child(
                        div()
                            .h(px(70.))
                            .flex_shrink_0()
                            .px(px(24.))
                            .border_b_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .font_family(mono_font())
                                            .text_size(px(10.))
                                            .text_color(p.accent)
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(subtitle),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(20.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(title),
                                    ),
                            )
                            .child(
                                div()
                                    .id("close-editor")
                                    .size(px(32.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .border_1()
                                    .border_color(p.border)
                                    .text_size(px(15.))
                                    .text_color(p.text_muted)
                                    .font_family(mono_font())
                                    .cursor_pointer()
                                    .hover(move |style| {
                                        style.border_color(p.border_strong).bg(p.panel_alt)
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.dismiss_editor(window, cx)
                                    }))
                                    .child("×"),
                            ),
                    )
                    .child(
                        div()
                            .id("editor-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(24.))
                            .py(px(16.))
                            .flex()
                            .flex_col()
                            .gap(px(12.))
                            .child(field_row(
                                input_field("UTC 日期 / DATE", true, editor.date.clone(), p),
                                input_field("UTC 时间 / TIME", true, editor.time.clone(), p),
                            ))
                            .child(field_row(
                                input_field("呼号 / CALLSIGN", true, editor.callsign.clone(), p),
                                input_field("波段 / BAND", true, editor.band.clone(), p),
                            ))
                            .child(field_row(
                                input_field("频率 / FREQ MHz", false, editor.frequency.clone(), p),
                                input_field("模式 / MODE", true, editor.mode.clone(), p),
                            ))
                            .child(field_row(
                                input_field("RST 发送 / SENT", false, editor.rst_sent.clone(), p),
                                input_field(
                                    "RST 接收 / RECEIVED",
                                    false,
                                    editor.rst_received.clone(),
                                    p,
                                ),
                            ))
                            .child(field_row(
                                input_field("功率 / WATTS", false, editor.power.clone(), p),
                                input_field("网格 / GRID", false, editor.grid.clone(), p),
                            ))
                            .child(field_row(
                                input_field("QTH / 地点", false, editor.qth.clone(), p),
                                self.qsl_segmented(editor, p, cx),
                            ))
                            .child(field_row(
                                input_field("设备 / RIG", false, editor.rig.clone(), p),
                                input_field("天线 / ANTENNA", false, editor.antenna.clone(), p),
                            ))
                            .child(div().w_full().flex_shrink_0().child(input_field(
                                "备注 / NOTES",
                                false,
                                editor.notes.clone(),
                                p,
                            ))),
                    )
                    .child(
                        div()
                            .h(px(68.))
                            .flex_shrink_0()
                            .px(px(24.))
                            .border_t_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(16.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(11.5))
                                    .line_clamp(2)
                                    .text_color(if error.is_some() {
                                        p.danger
                                    } else {
                                        p.text_faint
                                    })
                                    .child(error.map(|error| error.to_string()).unwrap_or_else(
                                        || "TAB 切换字段 · ESC 关闭 · 时间均为 UTC".to_owned(),
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_shrink_0()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(secondary_button("cancel-editor", "取消", p).on_click(
                                        cx.listener(|this, _, window, cx| {
                                            this.dismiss_editor(window, cx)
                                        }),
                                    ))
                                    .child(
                                        primary_button(
                                            "save-editor",
                                            if editing {
                                                "保存修改"
                                            } else {
                                                "保存记录"
                                            },
                                            p,
                                        )
                                        .debug_selector(|| "save-qso".into())
                                        .on_click(
                                            cx.listener(|this, _, window, cx| {
                                                this.save_editor(window, cx)
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
    }

    fn qsl_segmented(&self, editor: &EditorState, p: Palette, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().h(px(38.)).gap(px(1.));
        for (index, status) in QslStatus::ALL.into_iter().enumerate() {
            let active = editor.qsl_status == status;
            let id = SharedString::from(format!("qsl-status-{index}"));
            row = row.child(
                div()
                    .id(id)
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(if active { p.accent } else { p.border })
                    .bg(if active { p.accent } else { p.field })
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if active { p.accent_fg } else { p.text_muted })
                    .cursor_pointer()
                    .when(!active, |style| {
                        style
                            .hover(move |style| style.bg(p.panel_alt).border_color(p.border_strong))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(editor) = this.editor.as_mut() {
                            editor.qsl_status = status;
                            editor.error = None;
                        }
                        cx.notify();
                    }))
                    .child(status.label()),
            );
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(5.))
            .child(field_label("QSL 状态 / STATUS", false, p))
            .child(row)
    }

    fn render_delete_dialog(
        &self,
        qso: &Qso,
        p: Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("delete-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.scrim)
            .child(
                div()
                    .w(px(460.))
                    .flex()
                    .flex_col()
                    .bg(p.panel)
                    .border_1()
                    .border_color(p.border_strong)
                    .shadow_2xl()
                    .child(div().h(px(3.)).w_full().bg(p.danger))
                    .child(
                        div()
                            .px(px(22.))
                            .pt(px(20.))
                            .pb(px(8.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .text_size(px(10.))
                                    .text_color(p.danger)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("DELETE QSO"),
                            )
                            .child(
                                div()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("删除这条通联记录？"),
                            ),
                    )
                    .child(
                        div()
                            .px(px(24.))
                            .pb(px(24.))
                            .text_size(px(12.5))
                            .text_color(p.text_muted)
                            .line_height(px(21.))
                            .child(format!(
                                "{} · {} · {} · {}。此操作不可撤销。",
                                qso.callsign,
                                qso.utc.format("%Y-%m-%d %H:%M:%SZ"),
                                qso.band,
                                qso.mode
                            )),
                    )
                    .child(
                        div()
                            .h(px(62.))
                            .px(px(24.))
                            .border_t_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap(px(8.))
                            .child(secondary_button("cancel-delete", "取消", p).on_click(
                                cx.listener(|this, _, window, cx| this.cancel_delete(window, cx)),
                            ))
                            .child(
                                div()
                                    .id("confirm-delete")
                                    .debug_selector(|| "confirm-delete".into())
                                    .h(px(34.))
                                    .px(px(16.))
                                    .flex()
                                    .items_center()
                                    .text_size(px(12.5))
                                    .border_1()
                                    .border_color(p.danger)
                                    .bg(p.danger_soft)
                                    .text_color(p.danger)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .cursor_pointer()
                                    .hover(move |style| style.bg(p.danger).text_color(p.panel))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.confirm_delete(window, cx)
                                    }))
                                    .child("删除"),
                            ),
                    ),
            )
    }
}

impl Render for QsoApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        QsoApp::render(self, window, cx)
    }
}

fn section_label(label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .text_size(px(9.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text_muted)
        .child(label)
}

fn header_cell(width: f32, label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .w(px(width))
        .flex_shrink_0()
        .h_full()
        .px(px(10.))
        .flex()
        .items_center()
        .border_r_1()
        .border_color(p.border)
        .child(label)
}

fn sidebar_button(
    id: &'static str,
    label: &'static str,
    meta: &'static str,
    p: Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(36.))
        .px(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .border_1()
        .border_color(p.border)
        .bg(p.panel)
        .text_color(p.text)
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(move |style| {
            style
                .bg(p.panel_alt)
                .border_color(p.border_strong)
                .text_color(p.text)
        })
        .active(|style| style.opacity(0.8))
        .child(label)
        .child(
            div()
                .font_family(mono_font())
                .text_size(px(9.5))
                .text_color(p.text_muted)
                .child(meta),
        )
}

fn theme_segment(
    label: &'static str,
    theme: Theme,
    active: Theme,
    p: Palette,
    cx: &mut Context<QsoApp>,
) -> impl IntoElement {
    let is_active = active == theme;
    let id = match theme {
        Theme::Dark => "theme-dark",
        Theme::Light => "theme-light",
    };
    div()
        .id(id)
        .debug_selector(move || match theme {
            Theme::Dark => "theme-dark".to_owned(),
            Theme::Light => "theme-light".to_owned(),
        })
        .flex_1()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(11.5))
        .font_weight(FontWeight::MEDIUM)
        .bg(if is_active { p.accent } else { p.panel })
        .text_color(if is_active { p.accent_fg } else { p.text_muted })
        .cursor_pointer()
        .when(!is_active, |style| {
            style.hover(move |style| style.bg(p.panel_alt).text_color(p.text))
        })
        .on_click(cx.listener(move |this, _, _, cx| this.switch_theme(theme, cx)))
        .child(label)
}

fn field_label(label: &'static str, required: bool, p: Palette) -> Div {
    div()
        .h(px(16.))
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(p.text_muted)
        .child(label)
        .when(required, |style| {
            style.child(div().text_color(p.accent).child("*"))
        })
}

fn input_field(label: &'static str, required: bool, input: Entity<TextInput>, p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(5.))
        .child(field_label(label, required, p))
        .child(input)
}

fn primary_button(id: impl Into<ElementId>, label: &'static str, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.))
        .px(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .bg(p.accent)
        .text_color(p.accent_fg)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(12.5))
        .cursor_pointer()
        .active(|style| style.opacity(0.8))
        .child(label)
}

fn secondary_button(id: impl Into<ElementId>, label: &'static str, p: Palette) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(34.))
        .px(px(16.))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(p.border)
        .text_color(p.text)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(12.5))
        .cursor_pointer()
        .hover(move |style| {
            style
                .border_color(p.border_strong)
                .bg(p.panel_alt)
                .text_color(p.text)
        })
        .child(label)
}

fn ensure_adi_extension(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("adi");
    }
    path
}

pub struct StartupError {
    message: String,
    focus_handle: FocusHandle,
}

impl StartupError {
    pub fn new(message: String, cx: &mut Context<Self>) -> Self {
        Self {
            message,
            focus_handle: cx.focus_handle(),
        }
    }
}

impl Render for StartupError {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let p = palette(Theme::Dark);
        div()
            .id("startup-error")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .bg(p.bg)
            .font_family(ui_font())
            .text_color(p.text)
            .child(
                div()
                    .w(px(520.))
                    .max_w(relative(0.9))
                    .flex()
                    .flex_col()
                    .bg(p.panel)
                    .border_1()
                    .border_color(p.border_strong)
                    .child(div().h(px(3.)).bg(p.danger))
                    .child(
                        div()
                            .p(px(22.))
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(
                                div()
                                    .font_family(mono_font())
                                    .text_size(px(10.))
                                    .text_color(p.danger)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child("STARTUP ERROR"),
                            )
                            .child(
                                div()
                                    .text_size(px(21.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("无法打开本地日志"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .line_height(px(21.))
                                    .text_color(p.text_muted)
                                    .child(self.message.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(p.text_muted)
                                    .child("为避免覆盖数据，程序不会在出错时自动创建新日志。"),
                            ),
                    )
                    .child(
                        div()
                            .p(px(16.))
                            .border_t_1()
                            .border_color(p.border)
                            .flex()
                            .justify_end()
                            .child(
                                primary_button("quit-after-error", "退出", p)
                                    .on_click(|_, _, cx| cx.quit()),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{
        Bounds, Modifiers, TestAppContext, VisualTestContext, WindowBounds, WindowOptions, point,
        px, size,
    };

    async fn harness_sized(
        cx: &mut TestAppContext,
        width: f32,
        height: f32,
    ) -> (tempfile::TempDir, Entity<QsoApp>, VisualTestContext) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open_at(dir.path().to_path_buf()).unwrap();
        cx.update(register_keybindings);
        let window = cx
            .update(|cx| {
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                            point(px(0.), px(0.)),
                            size(px(width), px(height)),
                        ))),
                        ..Default::default()
                    },
                    move |window, cx| cx.new(|cx| QsoApp::new(store, window, cx)),
                )
            })
            .await
            .unwrap();
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.run_until_parked();
        let app = window.root(&mut cx).unwrap();
        (dir, app, cx)
    }

    async fn harness(
        cx: &mut TestAppContext,
    ) -> (tempfile::TempDir, Entity<QsoApp>, VisualTestContext) {
        harness_sized(cx, 1280., 820.).await
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} should be laid out"));
        cx.simulate_click(bounds.center(), Modifiers::none());
    }

    fn open_new(app: &Entity<QsoApp>, cx: &mut VisualTestContext) {
        click(cx, "add-qso");
        let opened = app.read_with(cx, |app, _| app.editor.is_some());
        assert!(opened, "editor should open after clicking add");
    }

    fn fill_editor(
        app: &Entity<QsoApp>,
        cx: &mut VisualTestContext,
        callsign: &str,
        band: &str,
        mode: &str,
    ) {
        let fields = app.read_with(cx, |app, cx| {
            let editor = app.editor.as_ref().unwrap();
            [
                editor.callsign.read(cx).focus_handle(cx),
                editor.band.read(cx).focus_handle(cx),
                editor.mode.read(cx).focus_handle(cx),
            ]
        });
        for (handle, value) in fields.iter().zip([callsign, band, mode]) {
            cx.update(|window, cx| window.focus(handle, cx));
            cx.simulate_input(value);
        }
    }

    fn save_editor(app: &Entity<QsoApp>, cx: &mut VisualTestContext) {
        click(cx, "save-qso");
        let closed = app.read_with(cx, |app, _| app.editor.is_none());
        assert!(closed, "editor should close after a successful save");
    }

    fn create_qso(
        app: &Entity<QsoApp>,
        cx: &mut VisualTestContext,
        callsign: &str,
        band: &str,
        mode: &str,
    ) {
        open_new(app, cx);
        fill_editor(app, cx, callsign, band, mode);
        save_editor(app, cx);
    }

    #[gpui::test]
    async fn initial_focus_is_in_search(cx: &mut TestAppContext) {
        let (_dir, app, mut cx) = harness(cx).await;
        let focused = cx.update(|window, cx| {
            let app = app.read(cx);
            app.filter.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(focused, "search field should have focus at startup");
    }

    #[gpui::test]
    async fn tab_moves_between_editor_fields(cx: &mut TestAppContext) {
        let (_dir, app, mut cx) = harness(cx).await;
        open_new(&app, &mut cx);

        cx.update(|window, cx| {
            let editor = app.read(cx).editor.as_ref().unwrap();
            assert!(
                editor.callsign.read(cx).focus_handle(cx).is_focused(window),
                "callsign should be focused when the editor opens"
            );
        });

        cx.simulate_keystrokes("tab");
        let band_focused = cx.update(|window, cx| {
            let editor = app.read(cx).editor.as_ref().unwrap();
            editor.band.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(band_focused, "Tab should move focus to the band field");
    }

    #[gpui::test]
    async fn escape_closes_the_editor(cx: &mut TestAppContext) {
        let (_dir, app, mut cx) = harness(cx).await;
        open_new(&app, &mut cx);

        cx.simulate_keystrokes("escape");
        let closed = app.read_with(&cx, |app, _| app.editor.is_none());
        assert!(closed, "Escape should dismiss the editor");
        let focused = cx.update(|window, cx| {
            let app = app.read(cx);
            app.filter.read(cx).focus_handle(cx).is_focused(window)
        });
        assert!(
            focused,
            "search should regain focus after closing the editor"
        );
    }

    #[gpui::test]
    async fn creates_and_saves_a_qso_through_the_editor(cx: &mut TestAppContext) {
        let (dir, app, mut cx) = harness(cx).await;
        create_qso(&app, &mut cx, "ja1abc", "20m", "ft8");

        let saved = app.read_with(&cx, |app, _| {
            (
                app.editor.is_some(),
                app.store.qsos().len(),
                app.store.qsos().first().map(|qso| qso.callsign.clone()),
            )
        });
        assert_eq!(saved, (false, 1, Some("JA1ABC".to_owned())));

        let reloaded = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert_eq!(reloaded.qsos().len(), 1);
        assert_eq!(reloaded.qsos()[0].band, "20m");
        assert_eq!(reloaded.qsos()[0].mode, "FT8");
    }

    #[gpui::test]
    async fn search_filters_the_visible_rows(cx: &mut TestAppContext) {
        let (_dir, app, mut cx) = harness(cx).await;
        create_qso(&app, &mut cx, "ja1abc", "20m", "ft8");

        let filter = app.read_with(&cx, |app, cx| app.filter.read(cx).focus_handle(cx));
        cx.update(|window, cx| window.focus(&filter, cx));
        cx.simulate_input("zzz");

        let visible = app.read_with(&cx, |app, _| app.visible.len());
        assert_eq!(visible, 0);
    }

    #[gpui::test]
    async fn delete_requires_confirmation(cx: &mut TestAppContext) {
        let (dir, app, mut cx) = harness(cx).await;
        create_qso(&app, &mut cx, "ja1abc", "20m", "ft8");

        click(&mut cx, "qso-delete-1");
        let pending = app.read_with(&cx, |app, _| {
            app.pending_delete.as_ref().map(|qso| qso.callsign.clone())
        });
        assert_eq!(pending.as_deref(), Some("JA1ABC"));
        assert_eq!(
            app.read_with(&cx, |app, _| app.store.qsos().len()),
            1,
            "clicking delete must not remove data before confirmation"
        );

        click(&mut cx, "confirm-delete");
        let empty = app.read_with(&cx, |app, _| {
            (app.pending_delete.is_none(), app.store.qsos().len())
        });
        assert_eq!(empty, (true, 0));

        let reloaded = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert!(reloaded.qsos().is_empty());
    }

    #[gpui::test]
    async fn clicking_a_row_opens_that_record_for_editing(cx: &mut TestAppContext) {
        let (_dir, app, mut cx) = harness(cx).await;
        create_qso(&app, &mut cx, "ja1abc", "20m", "ft8");

        click(&mut cx, "qso-row-1");
        let editing = app.read_with(&cx, |app, _| {
            app.editor.as_ref().and_then(|editor| editor.id)
        });
        assert_eq!(editing, Some(1));
    }

    #[gpui::test]
    async fn edits_an_existing_qso(cx: &mut TestAppContext) {
        let (dir, app, mut cx) = harness(cx).await;
        create_qso(&app, &mut cx, "ja1abc", "20m", "ft8");

        click(&mut cx, "qso-row-1");
        let band = app.read_with(&cx, |app, cx| {
            app.editor.as_ref().unwrap().band.read(cx).focus_handle(cx)
        });
        cx.update(|window, cx| window.focus(&band, cx));
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("40m");
        click(&mut cx, "save-qso");

        let band = app.read_with(&cx, |app, _| app.store.qsos()[0].band.clone());
        assert_eq!(band, "40m");
        let reloaded = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert_eq!(reloaded.qsos()[0].band, "40m");
    }

    #[gpui::test]
    async fn compact_layout_can_still_create_records(cx: &mut TestAppContext) {
        let (_dir, app, mut cx) = harness_sized(cx, 900., 700.).await;
        create_qso(&app, &mut cx, "bg1xyz", "40m", "cw");

        let count = app.read_with(&cx, |app, _| app.store.qsos().len());
        assert_eq!(count, 1);
        assert!(cx.debug_bounds("qso-row-1").is_some());
        assert!(cx.debug_bounds("qso-delete-1").is_some());
    }

    #[gpui::test]
    async fn theme_choice_is_persisted(cx: &mut TestAppContext) {
        let (dir, app, mut cx) = harness(cx).await;

        click(&mut cx, "theme-light");
        assert_eq!(app.read_with(&cx, |app, _| app.store.theme()), Theme::Light);
        assert_eq!(
            cx.update(|_, cx| active_theme(cx)),
            Theme::Light,
            "the active palette should switch immediately"
        );

        click(&mut cx, "theme-dark");
        let reloaded = Store::open_at(dir.path().to_path_buf()).unwrap();
        assert_eq!(reloaded.theme(), Theme::Dark);
    }
}
