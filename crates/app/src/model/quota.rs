//! Cuota de la suscripción de cada agente, para los botones de la sidebar.
//!
//! La lectura de disco corre en el executor de fondo; el hilo de UI solo
//! recibe el resultado. Sin red (ver `axf_agents::quota`).

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use axf_agents::{AgentKind, Quota, QuotaPaths, has_quota_source, read_quota};
use axf_ui::gpui::Context;

use super::AppModel;

/// Cada cuánto se relee la cuota.
const REFRESH: Duration = Duration::from_secs(60);

impl AppModel {
    /// Cuota conocida de un agente.
    pub(crate) fn quota(&self, kind: &AgentKind) -> Option<&Quota> {
        self.quotas.get(kind)
    }

    /// Relee la cuota ahora y luego cada [`REFRESH`].
    pub(super) fn start_quota_refresh(&mut self, cx: &mut Context<'_, Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                let kinds = this.update(cx, |model, _| model.quota_kinds());
                let Ok(kinds) = kinds else {
                    break;
                };
                let read = cx
                    .background_executor()
                    .spawn(async move { read_all(kinds) })
                    .await;
                if this
                    .update(cx, |model, cx| {
                        if model.quotas != read {
                            model.quotas = read;
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
    }

    /// Agentes con fuente de cuota; vacío si el usuario la desactivó.
    fn quota_kinds(&self) -> Vec<AgentKind> {
        if !self.config.agents.show_quota {
            return Vec::new();
        }
        self.agents
            .registry()
            .specs()
            .iter()
            .map(|spec| spec.id.clone())
            .filter(has_quota_source)
            .collect()
    }
}

fn read_all(kinds: Vec<AgentKind>) -> HashMap<AgentKind, Quota> {
    if kinds.is_empty() {
        return HashMap::new();
    }
    let paths = QuotaPaths::from_env();
    let now = SystemTime::now();
    kinds
        .into_iter()
        .filter_map(|kind| read_quota(&kind, &paths, now).map(|quota| (kind, quota)))
        .collect()
}
