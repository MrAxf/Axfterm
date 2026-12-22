//! Controles de las filas: el que pide la tabla de ajustes, con el estado de
//! sliders y selectores de fuente.

use axf_config::{Config, ranges};
use axf_ui::components::{SegmentedControl, SelectField, SliderField, SwitchField};
use axf_ui::gpui::component::IndexPath;
use axf_ui::gpui::component::select::{SearchableVec, SelectEvent, SelectState};
use axf_ui::gpui::component::slider::{SliderEvent, SliderState};
use axf_ui::gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString,
    Styled as _, Subscription, Window, div,
};
use axf_ui::theme;

use super::catalog::{CURSOR_STYLES, Control, DEFAULT_FONT, FontSlot, Setting, SliderSlot};
use super::draft::{FINE_STEP, IMAGE_MEMORY_STEP, SCAN_STEP, SCROLLBACK_STEP, SettingsDraft};
use super::{FontSelect, SettingsView, Sliders};

impl SettingsView {
    /// Control de un ajuste de la tabla.
    pub(super) fn control(
        &self,
        setting: &'static Setting,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let config = self.draft.config();
        let enabled = setting.enabled(config);
        let view = cx.entity().downgrade();
        match setting.control {
            Control::Switch { get, set } => {
                let live = setting.live;
                SwitchField::new(format!("settings-{}", setting.key))
                    .checked(get(config))
                    .disabled(!enabled)
                    .accessibility_label(setting.label)
                    .on_click(move |checked, _, cx| {
                        view.update(cx, |this, cx| {
                            set(&mut this.draft, *checked);
                            if live {
                                this.preview(cx);
                            }
                            cx.notify();
                        })
                        .ok();
                    })
                    .into_any_element()
            }
            Control::Slider(slot) => div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(metrics.spacing_md())
                .w(metrics.settings_slider_width())
                .child(div().flex_1().min_w_0().child(
                    SliderField::new(self.sliders.get(slot), setting.label).disabled(!enabled),
                ))
                .child(
                    div()
                        .flex_shrink_0()
                        .w(metrics.font_size * 4.5)
                        .text_right()
                        .whitespace_nowrap()
                        .text_size(metrics.text_sm())
                        .text_color(ui.muted)
                        .child((setting.show)(config)),
                )
                .into_any_element(),
            Control::Font(slot) => {
                let select = match slot {
                    FontSlot::Ui => &self.ui_font,
                    FontSlot::Terminal => &self.term_font,
                };
                div()
                    .flex_shrink_0()
                    .w(metrics.settings_select_width())
                    .child(
                        SelectField::new(select)
                            .full_width()
                            .search_placeholder("Buscar una fuente")
                            .accessibility_label(setting.label),
                    )
                    .into_any_element()
            }
            Control::CursorStyle => SegmentedControl::new("settings-cursor-style")
                .options(CURSOR_STYLES.map(|(_, label)| label))
                .selected(
                    CURSOR_STYLES
                        .iter()
                        .position(|(style, _)| *style == config.terminal.cursor_style)
                        .unwrap_or(0),
                )
                .on_select(move |index, _, cx| {
                    let Some((style, _)) = CURSOR_STYLES.get(*index).copied() else {
                        return;
                    };
                    view.update(cx, |this, cx| {
                        this.draft.set_cursor_style(style);
                        this.preview(cx);
                        cx.notify();
                    })
                    .ok();
                })
                .into_any_element(),
            Control::ReadOnly => div()
                .min_w_0()
                .max_w(metrics.settings_slider_width())
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .font_family(theme::state(cx).fonts.mono.clone())
                .text_size(metrics.text_sm())
                .text_color(ui.muted)
                .child((setting.show)(config))
                .into_any_element(),
            // Los pinta su sección.
            Control::Theme | Control::Variant | Control::Exclude => div().into_any_element(),
        }
    }
}

impl Sliders {
    fn get(&self, slot: SliderSlot) -> &Entity<SliderState> {
        match slot {
            SliderSlot::UiSize => &self.ui_size,
            SliderSlot::UiScale => &self.ui_scale,
            SliderSlot::TermSize => &self.term_size,
            SliderSlot::LineHeight => &self.line_height,
            SliderSlot::Scrollback => &self.scrollback,
            SliderSlot::ImageMemory => &self.image_memory,
            SliderSlot::Scan => &self.scan,
        }
    }
}

fn new_slider(
    range: (f32, f32),
    step: f32,
    value: f32,
    cx: &mut Context<'_, SettingsView>,
) -> Entity<SliderState> {
    cx.new(|_| {
        SliderState::new()
            .min(range.0)
            .max(range.1)
            .step(step)
            .default_value(value)
    })
}

/// Cambia el borrador mientras se arrastra y aplica la vista previa al
/// soltar (o en cada paso de teclado).
fn bind(
    state: &Entity<SliderState>,
    apply: fn(&mut SettingsDraft, f32),
    preview: bool,
    cx: &mut Context<'_, SettingsView>,
) -> Subscription {
    cx.subscribe(state, move |this, _, event: &SliderEvent, cx| {
        let (value, release) = match event {
            SliderEvent::Change(value) => (value.end(), false),
            SliderEvent::Release(value) => (value.end(), true),
        };
        apply(&mut this.draft, value);
        if release && preview {
            this.preview(cx);
        }
        cx.notify();
    })
}

fn bounds(range: std::ops::RangeInclusive<f32>) -> (f32, f32) {
    (*range.start(), *range.end())
}

/// Crea los sliders con los valores del borrador.
pub(super) fn sliders(
    draft: &SettingsDraft,
    cx: &mut Context<'_, SettingsView>,
    subscriptions: &mut Vec<Subscription>,
) -> Sliders {
    let config = draft.config();
    let scan = ranges::SCAN_INTERVAL_MS;
    let image_memory = ranges::IMAGE_MEMORY_MB;
    let sliders = Sliders {
        ui_size: new_slider(bounds(ranges::UI_FONT_SIZE), 1.0, config.ui.font_size, cx),
        ui_scale: new_slider(bounds(ranges::UI_SCALE), FINE_STEP, config.ui.scale, cx),
        term_size: new_slider(
            bounds(ranges::TERMINAL_FONT_SIZE),
            1.0,
            config.terminal.font_size,
            cx,
        ),
        line_height: new_slider(
            bounds(ranges::TERMINAL_LINE_HEIGHT),
            FINE_STEP,
            config.terminal.line_height,
            cx,
        ),
        scrollback: new_slider(
            (0.0, axf_config::MAX_SCROLLBACK_LINES as f32),
            SCROLLBACK_STEP as f32,
            config.terminal.scrollback_lines as f32,
            cx,
        ),
        image_memory: new_slider(
            (*image_memory.start() as f32, *image_memory.end() as f32),
            IMAGE_MEMORY_STEP as f32,
            config.terminal.image_memory_mb as f32,
            cx,
        ),
        scan: new_slider(
            (*scan.start() as f32, *scan.end() as f32),
            SCAN_STEP as f32,
            config.agents.scan_interval_ms as f32,
            cx,
        ),
    };
    subscriptions.extend([
        bind(&sliders.ui_size, SettingsDraft::set_ui_font_size, true, cx),
        bind(&sliders.ui_scale, SettingsDraft::set_ui_scale, true, cx),
        bind(
            &sliders.term_size,
            SettingsDraft::set_terminal_font_size,
            true,
            cx,
        ),
        bind(
            &sliders.line_height,
            SettingsDraft::set_line_height,
            true,
            cx,
        ),
        bind(
            &sliders.scrollback,
            SettingsDraft::set_scrollback,
            false,
            cx,
        ),
        bind(
            &sliders.image_memory,
            SettingsDraft::set_image_memory,
            false,
            cx,
        ),
        bind(&sliders.scan, SettingsDraft::set_scan_interval, false, cx),
    ]);
    sliders
}

/// Lleva los sliders a los valores de `config`.
pub(super) fn sync_sliders(
    sliders: &Sliders,
    config: &Config,
    window: &mut Window,
    cx: &mut Context<'_, SettingsView>,
) {
    let values = [
        (&sliders.ui_size, config.ui.font_size),
        (&sliders.ui_scale, config.ui.scale),
        (&sliders.term_size, config.terminal.font_size),
        (&sliders.line_height, config.terminal.line_height),
        (&sliders.scrollback, config.terminal.scrollback_lines as f32),
        (
            &sliders.image_memory,
            config.terminal.image_memory_mb as f32,
        ),
        (&sliders.scan, config.agents.scan_interval_ms as f32),
    ];
    for (state, value) in values {
        state.update(cx, |state, cx| state.set_value(value, window, cx));
    }
}

/// Selector de fuente: «Recomendada» y las familias instaladas.
pub(super) fn font_select(
    families: &[String],
    current: Option<&str>,
    window: &mut Window,
    cx: &mut Context<'_, SettingsView>,
) -> FontSelect {
    let mut items: Vec<SharedString> = vec![DEFAULT_FONT.into()];
    items.extend(families.iter().cloned().map(SharedString::from));
    let selected = font_index(&items, current);
    cx.new(|cx| {
        SelectState::new(
            SearchableVec::new(items),
            Some(IndexPath::new(selected)),
            window,
            cx,
        )
        .searchable(true)
    })
}

fn font_index(items: &[SharedString], current: Option<&str>) -> usize {
    current
        .and_then(|family| {
            items
                .iter()
                .position(|item| item.as_ref().eq_ignore_ascii_case(family))
        })
        .unwrap_or(0)
}

/// Aplica la familia elegida y la vista previa.
pub(super) fn on_font(
    select: &FontSelect,
    cx: &mut Context<'_, SettingsView>,
    apply: fn(&mut SettingsDraft, Option<String>),
) -> Subscription {
    cx.subscribe(
        select,
        move |this, _, event: &SelectEvent<SearchableVec<SharedString>>, cx| {
            let SelectEvent::Confirm(value) = event;
            let family = value
                .as_ref()
                .filter(|value| value.as_ref() != DEFAULT_FONT)
                .map(ToString::to_string);
            apply(&mut this.draft, family);
            this.preview(cx);
            cx.notify();
        },
    )
}

/// Selecciona en el selector la familia de la config.
pub(super) fn sync_font(
    select: &FontSelect,
    current: Option<&str>,
    window: &mut Window,
    cx: &mut Context<'_, SettingsView>,
) {
    let value = SharedString::from(current.unwrap_or(DEFAULT_FONT).to_owned());
    select.update(cx, |state, cx| state.set_selected_value(&value, window, cx));
}
