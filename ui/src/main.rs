#![cfg_attr(windows, windows_subsystem = "windows")]

mod i18n;
mod keys;
mod protocol;

use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, IconName, Sizable, Theme, ThemeMode,
    button::{Button, ButtonVariants},
    h_flex,
    switch::Switch,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use i18n::{conflict_error, pref_label, set_shortcut_a11y, strings, theme_label};
use kotoha_core::{Lang, LangPref, ThemePref};
use protocol::{Incoming, Source, State, send};

gpui_kit::actions!(
    kotoha_settings,
    [
        AboutKotoha,
        RefreshSources,
        HideKotoha,
        HideOtherApps,
        ShowAllApps,
        QuitKotoha,
        MinimizeSettings,
        CloseSettings,
    ]
);

#[cfg(target_os = "macos")]
fn sync_macos_menus(cx: &App, lang: Lang, recording: bool) {
    let tr = strings(lang);
    cx.set_menus([
        Menu {
            name: "Kotoha".into(),
            items: vec![
                MenuItem::action(tr.menu_about, AboutKotoha).disabled(recording),
                MenuItem::separator(),
                MenuItem::action(tr.menu_refresh, RefreshSources).disabled(recording),
                MenuItem::separator(),
                MenuItem::action(tr.menu_hide, HideKotoha).disabled(recording),
                MenuItem::action(tr.menu_hide_others, HideOtherApps).disabled(recording),
                MenuItem::action(tr.menu_show_all, ShowAllApps).disabled(recording),
                MenuItem::separator(),
                MenuItem::action(tr.menu_quit, QuitKotoha).disabled(recording),
            ],
            disabled: false,
        },
        Menu {
            name: tr.menu_window.into(),
            items: vec![
                MenuItem::action(tr.menu_minimize, MinimizeSettings).disabled(recording),
                MenuItem::action(tr.menu_close, CloseSettings).disabled(recording),
            ],
            disabled: false,
        },
    ]);
}

#[cfg(not(target_os = "macos"))]
fn sync_macos_menus(_: &App, _: Lang, _: bool) {}

fn apply_theme(pref: ThemePref, window: Option<&mut Window>, cx: &mut App) {
    let override_appearance = match pref {
        ThemePref::Auto => None,
        ThemePref::Light => Some(WindowAppearance::Light),
        ThemePref::Dark => Some(WindowAppearance::Dark),
    };
    cx.set_window_appearance(override_appearance);
    let target = match pref {
        ThemePref::Auto => window
            .as_ref()
            .map(|w| ThemeMode::from(w.appearance()))
            .unwrap_or_else(|| ThemeMode::from(cx.window_appearance())),
        ThemePref::Light => ThemeMode::Light,
        ThemePref::Dark => ThemeMode::Dark,
    };
    if cx.theme().mode != target {
        Theme::change(target, window, cx);
    }
}

struct Palette {
    window_bg: Hsla,
    group_bg: Hsla,
    border: Hsla,
    divider: Hsla,
    fg: Hsla,
    dim: Hsla,
    pill_bg: Hsla,
    pill_active_bg: Hsla,
    badge_active_bg: Hsla,
    badge_active_fg: Hsla,
    keycap_bg: Hsla,
    focus_ring: Hsla,
    warning: Hsla,
    ok: Hsla,
}

impl Palette {
    fn current(cx: &App) -> Self {
        let theme = cx.theme();
        let dark = theme.is_dark();
        Self {
            window_bg: if dark {
                rgb(0x1e1e20).into()
            } else {
                rgb(0xf5f5f7).into()
            },
            group_bg: if dark {
                rgb(0x27272a).into()
            } else {
                rgb(0xffffff).into()
            },
            border: if dark {
                rgba(0xffffff17).into()
            } else {
                rgba(0x00000014).into()
            },
            divider: if dark {
                rgba(0xffffff0f).into()
            } else {
                rgba(0x0000000d).into()
            },
            fg: theme.foreground,
            dim: theme.muted_foreground,
            pill_bg: if dark {
                rgba(0xffffff10).into()
            } else {
                rgba(0x00000009).into()
            },
            pill_active_bg: if dark {
                rgb(0x3a3a3f).into()
            } else {
                rgb(0xffffff).into()
            },
            badge_active_bg: if dark {
                rgb(0xe4e4e7).into()
            } else {
                rgb(0x27272a).into()
            },
            badge_active_fg: if dark {
                rgb(0x18181b).into()
            } else {
                rgb(0xffffff).into()
            },
            keycap_bg: if dark {
                rgb(0x313136).into()
            } else {
                rgb(0xf6f6f7).into()
            },
            focus_ring: if dark {
                rgb(0x7aa2f7).into()
            } else {
                rgb(0x2563eb).into()
            },
            warning: if dark {
                rgb(0xf59e0b).into()
            } else {
                rgb(0xb45309).into()
            },
            ok: if dark {
                rgb(0xa1a1aa).into()
            } else {
                rgb(0x52525b).into()
            },
        }
    }
}

struct Preferences {
    state: State,
    focus: FocusHandle,
    recording: Option<String>,
    #[cfg(target_os = "macos")]
    recorder: Option<(keys::mac::Monitor, Task<()>)>,
    error: String,
    show_about: bool,
}

impl Preferences {
    fn sync_chrome(&self, window: Option<&mut Window>, cx: &App) {
        sync_macos_menus(cx, self.state.lang, self.recording.is_some());
        if let Some(window) = window {
            window.set_window_title(strings(self.state.lang).window_title);
        }
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.recording.is_some() {
            send(&["cancel"]);
            self.finish_recording(cx);
            cx.notify();
        }
    }

    fn begin(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let already = self.recording.as_deref() == Some(id);
        self.cancel(cx);
        if !already {
            #[cfg(target_os = "macos")]
            if self.state.mac {
                self.start_mac_recorder(cx);
            }
            self.recording = Some(id.to_owned());
            self.focus.focus(window, cx);
            send(&["record", id]);
            sync_macos_menus(cx, self.state.lang, true);
            cx.notify();
        }
    }

    #[cfg(target_os = "macos")]
    fn start_mac_recorder(&mut self, cx: &mut Context<Self>) {
        use keys::mac::{Key, Monitor};
        let (tx, rx) = async_channel::unbounded();
        let Some(monitor) = Monitor::start(tx) else {
            return;
        };
        // Deliver on the GPUI main loop, outside AppKit's event callback.
        let task = cx.spawn(async move |view, cx| {
            while let Ok(key) = rx.recv().await {
                let done = view.update(cx, |this, cx| {
                    let Some(id) = this.recording.as_deref() else {
                        return true;
                    };
                    match key {
                        Key::Cancel => send(&["cancel"]),
                        Key::Clear => send(&["clear", id]),
                        Key::Set(code, flags) => {
                            send(&["set-mac", id, &code.to_string(), &flags.to_string()])
                        }
                        Key::Invalid => {
                            this.error = strings(this.state.lang).mac_modifier_required.into();
                            cx.notify();
                            return false;
                        }
                    }
                    this.finish_recording(cx);
                    cx.notify();
                    true
                });
                if done.unwrap_or(true) {
                    break;
                }
            }
        });
        self.recorder = Some((monitor, task));
    }

    fn finish_recording(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            self.recorder = None;
        }
        self.recording = None;
        self.error.clear();
        sync_macos_menus(cx, self.state.lang, false);
    }

    fn capture(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &event.keystroke;
        let mods = k.modifiers;
        let Some(id) = self.recording.clone() else {
            if !mods.modified() && matches!(k.key.as_str(), "escape" | "esc") && self.show_about {
                self.show_about = false;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            if self.state.mac && mods.platform && !mods.shift && !mods.control && !mods.alt {
                if k.key.eq_ignore_ascii_case("w") {
                    window.remove_window();
                } else if k.key.eq_ignore_ascii_case("q") {
                    send(&["quit"]);
                    cx.quit();
                } else if k.key.eq_ignore_ascii_case("r") {
                    send(&["refresh"]);
                } else if k.key.eq_ignore_ascii_case("m") {
                    window.minimize_window();
                } else {
                    return;
                }
                cx.stop_propagation();
            }
            return;
        };
        cx.stop_propagation();
        window.prevent_default();
        if event.is_held {
            return;
        }
        if !mods.modified() {
            match k.key.as_str() {
                "escape" | "esc" => {
                    self.cancel(cx);
                    return;
                }
                "delete" | "backspace" => {
                    send(&["clear", &id]);
                    self.finish_recording(cx);
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }
        match keys::parse(k, self.state.mac, self.state.lang) {
            Err(message) => self.error = message,
            Ok(shortcut) => {
                let text = shortcut.to_string();
                if let Some(other) = self
                    .state
                    .sources
                    .iter()
                    .find(|s| s.id != id && s.canonical == text)
                {
                    self.error = conflict_error(self.state.lang, &other.name);
                } else {
                    send(&["set", &id, &text]);
                    self.finish_recording(cx);
                }
            }
        }
        cx.notify();
    }

    fn row(
        &self,
        index: usize,
        source: &Source,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tr = strings(self.state.lang);
        let editing = self.recording.as_ref() == Some(&source.id);
        let can_select = self.state.mac;
        let id = source.id.clone();
        let record_id = id.clone();
        let remove_id = id.clone();

        let badge = div()
            .size(px(24.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if source.active {
                pal.badge_active_bg
            } else {
                pal.pill_bg
            })
            .text_color(if source.active {
                pal.badge_active_fg
            } else {
                pal.dim
            })
            .child(source.badge.clone());

        let name_row = h_flex()
            .gap(px(6.))
            .min_w_0()
            .items_center()
            .child(
                div()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(source.name.clone()),
            )
            .when(source.active, |e| {
                e.child(
                    div()
                        .flex_shrink_0()
                        .px(px(5.))
                        .py(px(0.5))
                        .rounded(px(4.))
                        .bg(pal.pill_bg)
                        .text_size(px(10.5))
                        .text_color(pal.dim)
                        .child(tr.active_tag),
                )
            });

        let subtitle = if source.problem.is_empty() {
            source.language.clone()
        } else if source.language.is_empty() {
            source.problem.clone()
        } else {
            format!("{} · {}", source.language, source.problem)
        };
        let has_subtitle = !subtitle.is_empty();
        let problem_color = if source.problem.is_empty() {
            pal.dim
        } else {
            pal.warning
        };

        let title = h_flex()
            .id(("source", index))
            .min_w_0()
            .flex_1()
            .gap(px(10.))
            .items_center()
            .child(badge)
            .child(
                v_flex()
                    .min_w_0()
                    .gap(px(1.))
                    .child(name_row)
                    .when(has_subtitle, |e| {
                        e.child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(problem_color)
                                .child(subtitle),
                        )
                    }),
            )
            .when(can_select, |e| {
                e.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cancel(cx);
                        send(&["select", &id]);
                    }))
            });

        let unbound = source.label.is_empty();
        let caption = if editing {
            tr.press_keys.to_owned()
        } else if unbound {
            tr.record_shortcut.to_owned()
        } else {
            source.label.clone()
        };

        let keycap_bg = if editing {
            pal.pill_active_bg
        } else {
            pal.keycap_bg
        };
        let keycap_border = if editing { pal.focus_ring } else { pal.border };
        let keycap_fg = if editing {
            pal.focus_ring
        } else if unbound {
            pal.dim
        } else {
            pal.fg
        };

        let record = div()
            .id(("shortcut", index))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .h(px(25.))
            .min_w(px(86.))
            .px(px(8.))
            .rounded(px(5.))
            .bg(keycap_bg)
            .border_1()
            .border_color(keycap_border)
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(keycap_fg)
            .cursor_pointer()
            .aria_label(set_shortcut_a11y(self.state.lang, &source.name))
            .on_click(cx.listener(move |this, _, window, cx| this.begin(&record_id, window, cx)))
            .child(caption);

        let remove = Button::new(("remove", index))
            .xsmall()
            .ghost()
            .icon(IconName::Close)
            .tooltip(if editing {
                tr.cancel_recording
            } else {
                tr.clear_shortcut
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                this.cancel(cx);
                if !editing {
                    send(&["clear", &remove_id]);
                }
            }));

        h_flex()
            .h(px(46.))
            .flex_shrink_0()
            .w_full()
            .items_center()
            .gap(px(6.))
            .px(px(12.))
            .when(index > 0, |e| e.border_t_1().border_color(pal.divider))
            .child(title)
            .child(record)
            .child(
                div()
                    .w(px(20.))
                    .flex()
                    .justify_center()
                    .when(editing || !unbound, |e| e.child(remove)),
            )
    }

    fn language_row(&self, pal: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tr = strings(self.state.lang);
        let active_pref = self.state.lang_pref;
        let lang = self.state.lang;
        let border = pal.border;
        let active_bg = pal.pill_active_bg;
        let fg = pal.fg;
        let dim = pal.dim;

        let segments = h_flex()
            .h(px(24.))
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(6.))
            .bg(pal.pill_bg)
            .children(LangPref::ALL.into_iter().enumerate().map(|(idx, pref)| {
                let selected = pref == active_pref;
                let code = pref.as_code();
                let label = pref_label(pref, lang);
                div()
                    .id(("lang-seg", idx))
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(20.))
                    .px(px(7.))
                    .rounded(px(4.5))
                    .text_size(px(11.5))
                    .cursor_pointer()
                    .when(selected, |e| {
                        e.bg(active_bg)
                            .border_1()
                            .border_color(border)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                    })
                    .when(!selected, |e| e.text_color(dim))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cancel(cx);
                        if this.state.lang_pref != pref {
                            send(&["lang", code]);
                        }
                    }))
                    .child(label)
            }));

        h_flex()
            .justify_between()
            .items_center()
            .h(px(36.))
            .px(px(12.))
            .text_size(px(13.))
            .child(tr.row_language)
            .child(segments)
    }

    fn theme_row(&self, pal: &Palette, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let tr = strings(self.state.lang);
        let active_pref = self.state.theme_pref;
        let lang = self.state.lang;
        let border = pal.border;
        let active_bg = pal.pill_active_bg;
        let fg = pal.fg;
        let dim = pal.dim;

        let segments = h_flex()
            .h(px(24.))
            .p(px(2.))
            .gap(px(2.))
            .rounded(px(6.))
            .bg(pal.pill_bg)
            .children(ThemePref::ALL.into_iter().enumerate().map(|(idx, pref)| {
                let selected = pref == active_pref;
                let code = pref.as_code();
                let label = theme_label(pref, lang);
                div()
                    .id(("theme-seg", idx))
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(20.))
                    .px(px(8.))
                    .rounded(px(4.5))
                    .text_size(px(11.5))
                    .cursor_pointer()
                    .when(selected, |e| {
                        e.bg(active_bg)
                            .border_1()
                            .border_color(border)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(fg)
                    })
                    .when(!selected, |e| e.text_color(dim))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.cancel(cx);
                        if this.state.theme_pref != pref {
                            send(&["theme", code]);
                        }
                    }))
                    .child(label)
            }));

        h_flex()
            .justify_between()
            .items_center()
            .h(px(36.))
            .px(px(12.))
            .border_t_1()
            .border_color(pal.divider)
            .text_size(px(13.))
            .child(tr.row_theme)
            .child(segments)
    }

    fn toggle(
        &self,
        id: &'static str,
        text: &'static str,
        checked: bool,
        enabled: bool,
        pal: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let tr = strings(self.state.lang);
        let switch = Switch::new(id)
            .checked(checked)
            .small()
            .disabled(!enabled)
            .accessibility_label(text)
            .on_click(cx.listener(move |this, new_value: &bool, _, cx| {
                this.cancel(cx);
                send(&[id, if *new_value { "1" } else { "0" }]);
            }));
        h_flex()
            .justify_between()
            .items_center()
            .h(px(36.))
            .px(px(12.))
            .border_t_1()
            .border_color(pal.divider)
            .text_size(px(13.))
            .when(!enabled, |e| e.text_color(pal.dim))
            .child(text)
            .when(id == "login" && self.state.login == 2, |e| {
                e.child(
                    Button::new("login-panel")
                        .xsmall()
                        .outline()
                        .label(tr.open_login_items)
                        .on_click(|_, _, _| send(&["login", "2"])),
                )
            })
            .when(id != "login" || self.state.login != 2, |e| e.child(switch))
    }

    fn message(&self, pal: &Palette) -> (String, Hsla, IconName) {
        let tr = strings(self.state.lang);
        if !self.error.is_empty() {
            return (self.error.clone(), pal.warning, IconName::CircleX);
        }
        if self.recording.is_some() {
            return (tr.recording_hint.into(), pal.focus_ring, IconName::Info);
        }
        if self.state.message.is_empty() {
            let text = if self.state.mac {
                tr.idle_hint_mac
            } else {
                tr.idle_hint_win
            };
            return (text.into(), pal.dim, IconName::Info);
        }
        let (color, icon) = match self.state.tone.as_str() {
            "ok" => (pal.ok, IconName::CircleCheck),
            "warning" | "error" => (pal.warning, IconName::TriangleAlert),
            _ => (pal.dim, IconName::Info),
        };
        (self.state.message.clone(), color, icon)
    }
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = Palette::current(cx);
        let tr = strings(self.state.lang);

        let inputs_header = h_flex()
            .px(px(3.))
            .mb(px(5.))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal.dim)
                    .child(tr.section_inputs),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_color(pal.dim)
                            .text_size(px(11.5))
                            .child(tr.column_shortcut),
                    )
                    .child(
                        Button::new("refresh")
                            .xsmall()
                            .ghost()
                            .icon(IconName::RefreshCw)
                            .tooltip(tr.refresh_tooltip)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel(cx);
                                send(&["refresh"]);
                            })),
                    ),
            );

        let rows = (0..self.state.sources.len())
            .map(|i| {
                let s = &self.state.sources[i];
                self.row(i, s, &pal, cx)
            })
            .collect::<Vec<_>>();

        let sources = v_flex()
            .id("inputs")
            .w_full()
            .min_h_0()
            .overflow_y_scroll()
            .bg(pal.group_bg)
            .border_1()
            .border_color(pal.border)
            .rounded(px(8.))
            .children(rows)
            .when(self.state.sources.is_empty(), |e| {
                e.child(
                    div()
                        .px(px(12.))
                        .py(px(14.))
                        .text_size(px(12.))
                        .text_color(pal.dim)
                        .child(tr.empty_inputs),
                )
            });

        let (text, color, symbol) = self.message(&pal);
        let note = h_flex()
            .min_h(px(26.))
            .mt(px(6.))
            .mb(px(8.))
            .px(px(3.))
            .flex_shrink_0()
            .items_center()
            .gap(px(6.))
            .text_color(color)
            .text_size(px(11.5))
            .child(Icon::new(symbol).xsmall())
            .child(div().flex_1().min_w_0().truncate().child(text));

        let general_header = div()
            .px(px(3.))
            .mb(px(5.))
            .flex_shrink_0()
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal.dim)
            .child(tr.section_general);

        let general_card = v_flex()
            .flex_shrink_0()
            .bg(pal.group_bg)
            .border_1()
            .border_color(pal.border)
            .rounded(px(8.))
            .child(self.language_row(&pal, cx))
            .child(self.theme_row(&pal, cx))
            .when(self.state.mac, |e| {
                e.child(self.toggle("icon", tr.row_icon, self.state.icon, true, &pal, cx))
                    .child(self.toggle(
                        "badge",
                        tr.row_badge,
                        self.state.badge && self.state.icon,
                        self.state.icon,
                        &pal,
                        cx,
                    ))
                    .child(self.toggle("hint", tr.row_hint, self.state.hint, true, &pal, cx))
                    .child(self.toggle(
                        "login",
                        tr.row_login,
                        self.state.login == 1,
                        true,
                        &pal,
                        cx,
                    ))
            });

        let foot = h_flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .mt(px(10.))
            .px(px(3.))
            .child(
                div()
                    .text_color(pal.dim)
                    .text_size(px(11.))
                    .child(concat!("Kotoha ", env!("CARGO_PKG_VERSION"))),
            )
            .child(
                Button::new("quit")
                    .ghost()
                    .xsmall()
                    .label(tr.quit_app)
                    .on_click(|_, _, cx| {
                        send(&["quit"]);
                        cx.quit();
                    }),
            );

        v_flex()
            .track_focus(&self.focus)
            .size_full()
            .bg(pal.window_bg)
            .text_color(pal.fg)
            .text_size(px(13.))
            .px(px(16.))
            .pt(px(10.))
            .pb(px(10.))
            .capture_key_down(cx.listener(Self::capture))
            .when(self.show_about, |e| {
                e.child(
                    h_flex()
                        .flex_shrink_0()
                        .items_center()
                        .justify_between()
                        .mb(px(8.))
                        .px(px(12.))
                        .py(px(7.))
                        .bg(pal.group_bg)
                        .border_1()
                        .border_color(pal.border)
                        .rounded(px(7.))
                        .child(
                            v_flex()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(concat!(
                                            "Kotoha ",
                                            env!("CARGO_PKG_VERSION"),
                                            "  ·  © 2026"
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(pal.dim)
                                        .child(tr.about_summary),
                                ),
                        )
                        .child(
                            Button::new("close-about")
                                .xsmall()
                                .ghost()
                                .icon(IconName::Close)
                                .tooltip(tr.close)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_about = false;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(inputs_header)
            .child(sources)
            .child(note)
            .child(general_header)
            .child(general_card)
            .child(div().flex_1())
            .child(foot)
    }
}

fn main() {
    if !std::env::args().any(|s| s == "--host") {
        let lang = std::env::var("LANG")
            .ok()
            .map(|tag| Lang::from_tag(&tag))
            .unwrap_or(Lang::En);
        eprintln!("{}", strings(lang).cli_only_via_host);
        return;
    }
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || protocol::read(std::io::stdin().lock(), tx));
    let state = loop {
        match rx.recv_blocking() {
            Ok(Incoming::Snapshot(s)) => break s,
            Ok(Incoming::Focus | Incoming::Active(_)) => continue,
            Err(_) => return,
        }
    };
    let initial_lang = state.lang;
    let initial_theme = state.theme_pref;
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            apply_theme(initial_theme, None, cx);
            cx.set_app_identity("dev.shiinakin.Kotoha.Settings", "Kotoha");
            #[cfg(target_os = "macos")]
            {
                cx.set_activation_policy(ActivationPolicy::Regular);
                cx.bind_keys([
                    KeyBinding::new("cmd-r", RefreshSources, None),
                    KeyBinding::new("cmd-h", HideKotoha, None),
                    KeyBinding::new("alt-cmd-h", HideOtherApps, None),
                    KeyBinding::new("cmd-q", QuitKotoha, None),
                    KeyBinding::new("cmd-m", MinimizeSettings, None),
                    KeyBinding::new("cmd-w", CloseSettings, None),
                ]);
                cx.on_action(|_: &RefreshSources, _| send(&["refresh"]));
                cx.on_action(|_: &HideKotoha, cx| cx.hide());
                cx.on_action(|_: &HideOtherApps, cx| cx.hide_other_apps());
                cx.on_action(|_: &ShowAllApps, cx| cx.unhide_other_apps());
                cx.on_action(|_: &QuitKotoha, cx| {
                    send(&["quit"]);
                    cx.quit();
                });
                cx.on_action(|_: &MinimizeSettings, cx| {
                    if let Some(window) = cx.active_window() {
                        let _ = window.update(cx, |_, window, _| window.minimize_window());
                    }
                });
                cx.on_action(|_: &CloseSettings, cx| {
                    if let Some(window) = cx.active_window() {
                        let _ = window.update(cx, |_, window, _| window.remove_window());
                    }
                });
                sync_macos_menus(cx, initial_lang, false);
            }
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit()
                }
            })
            .detach();
            let rows = state.sources.len().clamp(1, 5) as f32;
            let base = if state.mac { 384. } else { 240. };
            let frame = size(px(468.), px(base + rows * 46.));
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, frame, cx))),
                window_min_size: Some(size(px(440.), px(base + 46.))),
                titlebar: Some(TitlebarOptions {
                    title: Some(strings(initial_lang).window_title.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                apply_theme(initial_theme, Some(window), cx);
                cx.activate(true);
                let entity = cx.new(move |cx: &mut Context<Preferences>| {
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    cx.observe_window_appearance(window, |this, window, cx| {
                        if this.state.theme_pref == ThemePref::Auto {
                            let target = ThemeMode::from(window.appearance());
                            if cx.theme().mode != target {
                                Theme::change(target, Some(window), cx);
                            }
                            cx.notify();
                        }
                    })
                    .detach();
                    cx.observe_window_activation(window, |this, window, cx| {
                        if !window.is_window_active() {
                            this.cancel(cx);
                        }
                    })
                    .detach();
                    cx.spawn_in(window, async move |view, cx| {
                        while let Ok(msg) = rx.recv().await {
                            let result = view.update_in(cx, |this, window, cx| match msg {
                                Incoming::Active(id) => {
                                    this.state.set_active(&id);
                                    cx.notify();
                                }
                                Incoming::Focus => {
                                    cx.activate(true);
                                    window.activate_window();
                                }
                                Incoming::Snapshot(state) => {
                                    if this.recording.as_ref().is_some_and(|id| {
                                        !state.sources.iter().any(|s| s.id == *id)
                                    }) {
                                        this.cancel(cx);
                                    }
                                    let lang_changed = this.state.lang != state.lang;
                                    let theme_changed = this.state.theme_pref != state.theme_pref;
                                    this.state = state;
                                    if lang_changed {
                                        this.sync_chrome(Some(window), cx);
                                    }
                                    if theme_changed {
                                        apply_theme(this.state.theme_pref, Some(window), cx);
                                    }
                                    cx.notify();
                                }
                            });
                            if result.is_err() {
                                return;
                            }
                        }
                        let _ = view.update_in(cx, |_, _, cx| cx.quit());
                    })
                    .detach();
                    Preferences {
                        state,
                        focus,
                        recording: None,
                        #[cfg(target_os = "macos")]
                        recorder: None,
                        error: String::new(),
                        show_about: false,
                    }
                });
                // GPUI dispatches bound actions before capture_key_down. During
                // recording let the raw event through without running commands.
                let recorder = entity.downgrade();
                cx.intercept_keystrokes(move |_, _, cx| {
                    if recorder
                        .upgrade()
                        .is_some_and(|v| v.read(cx).recording.is_some())
                    {
                        cx.stop_propagation();
                    }
                })
                .detach();
                let weak = entity.downgrade();
                cx.on_action(move |_: &AboutKotoha, cx| {
                    if let Some(view) = weak.upgrade() {
                        view.update(cx, |this, cx| {
                            this.show_about = !this.show_about;
                            cx.notify();
                        });
                    }
                });
                entity
            });
            cx.spawn(async move |cx| match opened.await {
                Ok(_) => send(&["ready"]),
                Err(e) => {
                    eprintln!("Kotoha: {e}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
