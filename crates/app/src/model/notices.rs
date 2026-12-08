//! Avisos in-app (toasts): errores de config, agentes que piden atención…
//!
//! Se descartan solos tras unos segundos; los errores duran más. Cada aviso
//! queda además en un historial acotado ([`NoticeLog`]) que se consulta desde
//! el botón de notificaciones de la barra de estado.

use std::collections::VecDeque;
use std::time::{Duration, SystemTime};

use axf_ui::gpui::Context;

use super::AppModel;

/// Máximo de avisos visibles a la vez.
const MAX_NOTICES: usize = 4;
/// Máximo de avisos que guarda el historial.
const MAX_LOGGED: usize = 50;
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

/// Un aviso del historial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoggedNotice {
    pub(crate) notice: Notice,
    /// Momento en que se emitió.
    pub(crate) at: SystemTime,
}

/// Historial de avisos, el más reciente primero, con recuento de no leídos.
#[derive(Clone, Debug, Default)]
pub(crate) struct NoticeLog {
    entries: VecDeque<LoggedNotice>,
    unread: usize,
    unread_errors: usize,
}

impl NoticeLog {
    /// Registra un aviso (no leído); descarta los más antiguos si sobra.
    pub(crate) fn push(&mut self, notice: Notice, at: SystemTime) {
        if notice.error {
            self.unread_errors += 1;
        }
        self.entries.push_front(LoggedNotice { notice, at });
        self.entries.truncate(MAX_LOGGED);
        self.unread = (self.unread + 1).min(self.entries.len());
        self.unread_errors = self.unread_errors.min(self.unread);
    }

    /// Avisos, el más reciente primero.
    pub(crate) fn entries(&self) -> impl Iterator<Item = &LoggedNotice> {
        self.entries.iter()
    }

    /// `true` si no hay ninguno.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Avisos sin leer.
    pub(crate) fn unread(&self) -> usize {
        self.unread
    }

    /// `true` si alguno de los no leídos es un error.
    pub(crate) fn has_unread_errors(&self) -> bool {
        self.unread_errors > 0
    }

    /// Marca todo como leído. Devuelve `true` si algo cambió.
    pub(crate) fn mark_read(&mut self) -> bool {
        let changed = self.unread > 0;
        self.unread = 0;
        self.unread_errors = 0;
        changed
    }

    /// Vacía el historial.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.mark_read();
    }
}

impl AppModel {
    /// Marca el historial como leído (al abrir el popover).
    pub(crate) fn mark_notices_read(&mut self, cx: &mut Context<'_, Self>) {
        if self.notice_log.mark_read() {
            cx.notify();
        }
    }

    /// Vacía el historial de avisos.
    pub(crate) fn clear_notice_log(&mut self, cx: &mut Context<'_, Self>) {
        self.notice_log.clear();
        cx.notify();
    }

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
        let notice = Notice {
            id,
            text,
            detail,
            error,
            tab,
        };
        self.notice_log.push(notice.clone(), SystemTime::now());
        self.notices.push(notice);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(id: u64, error: bool) -> Notice {
        Notice {
            id,
            text: format!("aviso {id}"),
            detail: None,
            error,
            tab: None,
        }
    }

    #[test]
    fn log_is_newest_first_and_bounded() {
        let mut log = NoticeLog::default();
        for id in 0..(MAX_LOGGED as u64 + 5) {
            log.push(notice(id, false), SystemTime::UNIX_EPOCH);
        }
        assert_eq!(log.entries().count(), MAX_LOGGED);
        assert_eq!(log.entries().next().map(|e| e.notice.id), Some(54));
        assert_eq!(log.unread(), MAX_LOGGED);
    }

    #[test]
    fn reading_and_clearing_reset_the_counters() {
        let mut log = NoticeLog::default();
        log.push(notice(1, false), SystemTime::UNIX_EPOCH);
        log.push(notice(2, true), SystemTime::UNIX_EPOCH);
        assert_eq!(log.unread(), 2);
        assert!(log.has_unread_errors());
        assert!(log.mark_read());
        assert!(!log.mark_read());
        assert_eq!(log.unread(), 0);
        assert!(!log.has_unread_errors());
        assert!(!log.is_empty());
        log.push(notice(3, false), SystemTime::UNIX_EPOCH);
        log.clear();
        assert!(log.is_empty());
        assert_eq!(log.unread(), 0);
    }
}
