//! Estado de proceso/agente y su indicador compacto ([`StatusDot`]).
//!
//! El estado nunca se comunica solo con color: [`TabStatus::label`] da el
//! texto accesible y [`TabStatus::icon`] un glifo distinto por estado.

use std::time::Duration;

use crate::gpui::{
    Animation, AnimationExt as _, App, Hsla, IntoElement, ParentElement, RenderOnce, Styled,
    Window, div, pulsating_between,
};
use crate::theme::{self, UiTokens};

use super::Tone;
use super::icon::{Icon, IconSize};

/// Periodo del pulso de "atención".
const ATTENTION_PULSE: Duration = Duration::from_millis(1400);

/// Estado visual de una pestaña o agente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabStatus {
    /// Proceso hijo en ejecución.
    Running,
    /// Agente trabajando.
    Working,
    /// Agente esperando al usuario.
    Attention,
    /// Agente terminado.
    Finished,
    /// Agente con error.
    Error,
    /// Agente inactivo.
    Idle,
    /// Proceso terminado.
    Stopped,
}

/// Alias semántico para el estado de un agente.
pub type AgentStatus = TabStatus;

impl TabStatus {
    /// Todos los estados, en orden de prioridad descendente.
    pub const ALL: [Self; 7] = [
        Self::Attention,
        Self::Working,
        Self::Error,
        Self::Finished,
        Self::Running,
        Self::Idle,
        Self::Stopped,
    ];

    /// Etiqueta accesible.
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "En ejecución",
            Self::Working => "Trabajando",
            Self::Attention => "Atención",
            Self::Finished => "Terminado",
            Self::Error => "Error",
            Self::Idle => "Inactivo",
            Self::Stopped => "Detenido",
        }
    }

    /// Tono del estado.
    pub fn tone(self) -> Tone {
        match self {
            Self::Running | Self::Finished => Tone::Success,
            Self::Working => Tone::Accent,
            Self::Attention => Tone::Warning,
            Self::Error => Tone::Danger,
            Self::Idle | Self::Stopped => Tone::Neutral,
        }
    }

    /// Color del punto de estado: como el tono, salvo `Stopped`, que usa el
    /// texto sutil para distinguirse de `Idle`.
    pub fn color(self, ui: UiTokens) -> Hsla {
        match self {
            Self::Stopped => ui.subtle,
            status => status.tone().color(ui),
        }
    }

    /// `true` cuando el icono debe girar (trabajo en curso).
    pub const fn is_spinning(self) -> bool {
        matches!(self, Self::Working)
    }

    /// `true` cuando el estado se pinta con su icono en vez de un punto:
    /// así «Terminado» no se confunde con «En ejecución» ni «Detenido» con
    /// «Inactivo» aunque no se distingan los colores.
    pub const fn uses_icon(self) -> bool {
        matches!(
            self,
            Self::Working | Self::Finished | Self::Error | Self::Stopped
        )
    }

    /// `true` cuando el punto debe pulsar para pedir atención.
    pub const fn is_pulsing(self) -> bool {
        matches!(self, Self::Attention)
    }

    /// Icono que distingue el estado sin depender del color.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Running => crate::icons::PLAYER_PLAY,
            Self::Working => crate::icons::LOADER,
            Self::Attention => crate::icons::ALERT_CIRCLE,
            Self::Finished => crate::icons::CIRCLE_CHECK,
            Self::Error => crate::icons::CIRCLE_X,
            Self::Idle => crate::icons::CIRCLE,
            Self::Stopped => crate::icons::STOP,
        }
    }
}

/// Punto de estado compacto para pestañas y filas.
///
/// `Working` se pinta como spinner con el acento; `Finished`, `Error` y
/// `Stopped` con su icono; `Attention` es un punto que pulsa; `Running` e
/// `Idle`, un punto del color del estado. Ocupa siempre el mismo carril
/// (`metrics.icon_sm()`) para que el texto vecino no salte al cambiar.
#[derive(IntoElement, Clone, Copy, Debug)]
pub struct StatusDot {
    status: TabStatus,
    plain: bool,
}

impl StatusDot {
    /// Crea el indicador de un estado.
    pub fn new(status: TabStatus) -> Self {
        Self {
            status,
            plain: false,
        }
    }

    /// Solo puntos, sin iconos ni spinner, para acompañar a una etiqueta
    /// que ya nombra el estado: `Working` late con un anillo, `Idle` es un
    /// aro hueco y el resto, un punto del color del estado.
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }
}

impl RenderOnce for StatusDot {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let state = theme::state(cx);
        let metrics = state.metrics;
        let color = self.status.color(state.theme.ui);
        let (lane_size, dot_size) = metrics.status_dot_lane();
        let lane = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(lane_size);
        if self.plain {
            return plain_dot(lane, dot_size, self.status, color, metrics);
        }
        if self.status.uses_icon() {
            return lane.child(
                Icon::new(self.status.icon())
                    .size(IconSize::Sm)
                    .color(color)
                    .spin(self.status.is_spinning()),
            );
        }
        let dot = div()
            .size(dot_size)
            .rounded(metrics.radius_full())
            .bg(color);
        if self.status.is_pulsing() {
            // Punto fijo y anillo que late alrededor: se ve sin depender de
            // que el punto desaparezca.
            let ring = div()
                .absolute()
                .inset_0()
                .rounded(metrics.radius_full())
                .border_1()
                .border_color(color)
                .with_animation(
                    "status-dot-pulse",
                    Animation::new(ATTENTION_PULSE)
                        .repeat()
                        .with_easing(pulsating_between(0.15, 0.9)),
                    |ring, delta| ring.opacity(delta),
                );
            return lane.relative().child(ring).child(dot);
        }
        lane.child(dot)
    }
}

/// Punto del modo [`StatusDot::plain`].
fn plain_dot(
    lane: crate::gpui::Div,
    dot_size: crate::gpui::Pixels,
    status: TabStatus,
    color: crate::gpui::Hsla,
    metrics: crate::metrics::UiMetrics,
) -> crate::gpui::Div {
    let dot = div().size(dot_size).rounded(metrics.radius_full());
    match status {
        TabStatus::Idle => lane.child(dot.border_1().border_color(color)),
        TabStatus::Working => {
            let ring = div()
                .absolute()
                .inset_0()
                .rounded(metrics.radius_full())
                .border_1()
                .border_color(color)
                .with_animation(
                    "status-dot-working",
                    Animation::new(ATTENTION_PULSE)
                        .repeat()
                        .with_easing(pulsating_between(0.1, 0.9)),
                    |ring, delta| ring.opacity(delta),
                );
            lane.relative().child(ring).child(dot.bg(color))
        }
        _ => lane.child(dot.bg(color)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_has_its_own_label_and_icon() {
        let mut labels = std::collections::HashSet::new();
        let mut icons = std::collections::HashSet::new();
        for state in TabStatus::ALL {
            assert!(!state.label().is_empty());
            assert!(labels.insert(state.label()), "etiqueta duplicada");
            assert!(icons.insert(state.icon()), "icono duplicado");
        }
        assert_eq!(labels.len(), TabStatus::ALL.len());
    }

    #[test]
    fn dot_colors_follow_the_state_tokens() {
        let ui = crate::theme::Theme::fallback().ui;
        assert_eq!(TabStatus::Working.color(ui), ui.accent);
        assert_eq!(TabStatus::Attention.color(ui), ui.warning);
        assert_eq!(TabStatus::Finished.color(ui), ui.success);
        assert_eq!(TabStatus::Error.color(ui), ui.danger);
        assert_eq!(TabStatus::Idle.color(ui), ui.muted);
        assert_eq!(TabStatus::Stopped.color(ui), ui.subtle);
    }

    #[test]
    fn only_working_spins_and_only_attention_pulses() {
        for state in TabStatus::ALL {
            assert_eq!(state.is_spinning(), state == TabStatus::Working);
            assert_eq!(state.is_pulsing(), state == TabStatus::Attention);
        }
    }
}
