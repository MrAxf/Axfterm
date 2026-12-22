//! Componentes propios de Axfterm.
//!
//! Son deliberadamente pequeños: composición de `div`/`svg` con los tokens y
//! métricas de `axf_ui`. Los componentes complejos (input, menú contextual,
//! diálogo, scrollbar) se proyectan desde gpui-kit con el mismo tema.

pub mod button;
pub mod empty;
pub mod icon;
pub mod icon_button;
pub mod input;
pub mod kbd;
pub mod launch_button;
pub mod list_row;
pub mod menu;
pub mod modal;
pub mod pill;
pub mod progress;
pub mod section_header;
pub mod segmented;
pub mod select;
pub mod slider;
pub mod split;
pub mod status;
pub mod surface;
pub mod switch;
pub mod tab;
pub mod toast;
pub mod tooltip;

use crate::gpui::{App, ClickEvent, Hsla, Pixels, Window};
use crate::metrics::UiMetrics;
use crate::theme::UiTokens;

/// Callback de una acción de componente.
pub type ClickHandler = std::rc::Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub use button::{Button, ButtonVariant};
pub use empty::EmptyState;
pub use icon::{Icon, IconSize, ProfileIcon, ProfileIconSource};
pub use icon_button::IconButton;
pub use input::{TextArea, TextField};
pub use kbd::Kbd;
pub use launch_button::{LaunchButton, quota_tone};
pub use list_row::ListRow;
pub use menu::{MenuEntry, PopupMenuExt};
pub use modal::Modal;
pub use pill::{Pill, StatusPill};
pub use progress::ProgressBar;
pub use section_header::SectionHeader;
pub use segmented::{SegmentOption, SegmentedControl};
pub use select::SelectField;
pub use slider::SliderField;
pub use split::SplitButton;
pub use status::{AgentStatus, StatusDot, TabStatus};
pub use surface::SurfaceExt;
pub use switch::SwitchField;
pub use tab::TabView;
pub use toast::{NoticeIcon, Toast, ToastLife, tone_soft};
pub use tooltip::{TooltipBubble, key_tooltip, text_tooltip};

/// Tamaño de un control.
///
/// La escala es deliberadamente pequeña y se deriva del tamaño base de la
/// fuente. Los valores coinciden con `Size::{XSmall, Small, Medium}` de
/// gpui-kit para que un control propio y uno proyectado nunca midan distinto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlSize {
    /// Chip, kbd o icon-button compacto.
    Xs,
    /// Botón, campo o selector por defecto.
    #[default]
    Sm,
    /// Acción principal de página.
    Md,
}

impl ControlSize {
    /// Altura del control.
    pub fn height(self, metrics: UiMetrics) -> Pixels {
        match self {
            Self::Xs => metrics.control_height_xs(),
            Self::Sm => metrics.control_height_sm(),
            Self::Md => metrics.control_height_md(),
        }
    }

    /// Icono adecuado al tamaño.
    pub fn icon(self, metrics: UiMetrics) -> Pixels {
        match self {
            Self::Xs => metrics.control_icon_xs(),
            Self::Sm => metrics.control_icon_sm(),
            Self::Md => metrics.control_icon_md(),
        }
    }

    /// Multiplicador del tamaño de fuente base.
    pub fn text_scale(self) -> f32 {
        match self {
            Self::Xs => 0.75,
            Self::Sm | Self::Md => 0.875,
        }
    }

    /// Padding horizontal.
    pub fn padding_x(self, metrics: UiMetrics) -> Pixels {
        match self {
            Self::Xs => metrics.spacing_xs(),
            Self::Sm => metrics.spacing_sm(),
            Self::Md => metrics.control_padding_md(),
        }
    }

    /// Separación entre icono y etiqueta, alineada con gpui-kit.
    pub fn icon_gap(self, metrics: UiMetrics) -> Pixels {
        match self {
            Self::Xs | Self::Sm => metrics.control_icon_gap_sm(),
            Self::Md => metrics.control_icon_gap_md(),
        }
    }

    /// Tamaño equivalente en gpui-kit.
    pub fn kit_size(self) -> crate::gpui::component::Size {
        use crate::gpui::component::Size;
        match self {
            Self::Xs => Size::XSmall,
            Self::Sm => Size::Small,
            Self::Md => Size::Medium,
        }
    }
}

/// Añade el cursor de mano a un control proyectado de gpui-kit.
pub fn with_hand<T: crate::gpui::Styled>(element: T) -> T {
    element.cursor_pointer()
}

/// Tono semántico de un control o píldora.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    /// Neutro.
    #[default]
    Neutral,
    /// Acento.
    Accent,
    /// Error.
    Danger,
    /// Advertencia.
    Warning,
    /// Éxito.
    Success,
    /// Información.
    Info,
}

impl Tone {
    /// Color de fondo/símbolo.
    pub fn color(self, ui: UiTokens) -> Hsla {
        match self {
            Self::Neutral => ui.muted,
            Self::Accent => ui.accent,
            Self::Danger => ui.danger,
            Self::Warning => ui.warning,
            Self::Success => ui.success,
            Self::Info => ui.info,
        }
    }

    /// Color de texto legible sobre `color(ui)` para badges sólidos.
    pub fn text(self, ui: UiTokens) -> Hsla {
        match self {
            Self::Neutral => ui.background,
            Self::Accent => ui.accent_text,
            Self::Danger => ui.danger_text,
            Self::Warning => ui.warning_text,
            Self::Success => ui.success_text,
            Self::Info => ui.info_text,
        }
    }

    /// Superficie de hover para un relleno con este tono.
    pub fn hover(self, ui: UiTokens) -> Hsla {
        match self {
            Self::Neutral => ui.surface_hover,
            Self::Accent => ui.accent_hover,
            tone => tone.color(ui).blend(ui.text.opacity(0.10)),
        }
    }

    /// Superficie pulsada para un relleno con este tono.
    pub fn active(self, ui: UiTokens) -> Hsla {
        match self {
            Self::Neutral => ui.surface_active,
            Self::Accent => ui.accent_active,
            tone => tone.color(ui).blend(ui.text.opacity(0.18)),
        }
    }
}
