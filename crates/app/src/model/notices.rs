//! Avisos in-app (toasts): errores de config, agentes que piden atención…
//!
//! Se descartan solos tras unos segundos; los errores duran más.

use std::time::Duration;

use axf_ui::gpui::Context;

use super::AppModel;

/// Máximo de avisos visibles a la vez.
const MAX_NOTICES: usize = 4;
const INFO_TTL: Duration = Duration::from_secs(5);
const ERROR_TTL: Duration = Duration::from_secs(12);

/// Un aviso visible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) id: u64,
    pub(crate) text: String,
    pub(crate) detail: Option<String>,
    pub(crate) error: bool,
    /// Pestaña a la que lleva hacer clic, si la hay.
    pub(crate) tab: Option<axf_workspace::TabId>,
}

impl AppModel {
    /// Aviso informativo.
    pub(crate) fn notify_info(
        &mut self,
        text: impl Into<String>,
        detail: Option<String>,
        tab: Option<axf_workspace::TabId>,
        cx: &mut Context<'_, Self>,
    ) {
        self.push_notice(text.into(), detail, false, tab, cx);
    }

    /// Aviso de error o configuración inválida.
    pub(crate) fn notify_warning(&mut self, text: impl Into<String>, cx: &mut Context<'_, Self>) {
        let text = text.into();
        tracing::warn!("{text}");
        self.push_notice(text, None, true, None, cx);
    }

    /// Cierra un aviso.
    pub(crate) fn dismiss_notice(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        let before = self.notices.len();
        self.notices.retain(|notice| notice.id != id);
        if self.notices.len() != before {
            cx.notify();
        }
    }

    fn push_notice(
        &mut self,
        text: String,
        detail: Option<String>,
        error: bool,
        tab: Option<axf_workspace::TabId>,
        cx: &mut Context<'_, Self>,
    ) {
        self.next_notice += 1;
        let id = self.next_notice;
        self.notices.push(Notice {
            id,
            text,
            detail,
            error,
            tab,
        });
        if self.notices.len() > MAX_NOTICES {
            self.notices.remove(0);
        }
        let ttl = if error { ERROR_TTL } else { INFO_TTL };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ttl).await;
            this.update(cx, |model, cx| model.dismiss_notice(id, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }
}
