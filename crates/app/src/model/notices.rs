//! Avisos in-app: errores de config, agentes que piden atención, git…
//!
//! Cada aviso entra en un historial acotado ([`NoticeLog`]) que se consulta
//! desde la campana de la barra de estado y, además, flota unos segundos
//! ([`LiveNotice`]). Los de atención no caducan: se van al visitar su pestaña
//! o al descartarlos. La cuenta atrás se pausa con el ratón sobre la pila.

use std::collections::VecDeque;
use std::time::{Duration, Instant, SystemTime};

use axf_agents::AgentState;
use axf_ui::components::Tone;
use axf_ui::gpui::{Context, Window};
use axf_ui::icons;
use axf_workspace::TabId;

use super::AppModel;

/// Máximo de avisos flotantes a la vez.
const MAX_LIVE: usize = 4;
/// Máximo de avisos que guarda el historial.
const MAX_LOGGED: usize = 50;
/// Un aviso igual dentro de esta ventana se agrupa (×N) en vez de repetirse.
const MERGE_WINDOW: Duration = Duration::from_secs(10 * 60);
/// Cadencia con la que caducan los avisos flotantes.
const TICK: Duration = Duration::from_millis(200);

/// Tono de un aviso: decide icono, color y cuánto flota.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NoticeTone {
    /// Informativo.
    Info,
    /// Algo terminó bien.
    Success,
    /// Un agente espera al usuario.
    Attention,
    /// Error.
    Error,
}

impl NoticeTone {
    /// Tono del componente.
    pub(crate) fn tone(self) -> Tone {
        match self {
            Self::Info => Tone::Info,
            Self::Success => Tone::Success,
            Self::Attention => Tone::Warning,
            Self::Error => Tone::Danger,
        }
    }

    /// Icono por defecto.
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Info => icons::INFO_CIRCLE,
            Self::Success => icons::CIRCLE_CHECK,
            Self::Attention => icons::ALERT_TRIANGLE,
            Self::Error => icons::ALERT_CIRCLE,
        }
    }

    /// Tiempo que flota; `None` = hasta que se atienda.
    pub(crate) fn ttl(self) -> Option<Duration> {
        match self {
            Self::Info | Self::Success => Some(Duration::from_secs(5)),
            Self::Error => Some(Duration::from_secs(12)),
            Self::Attention => None,
        }
    }
}

/// Acción de un aviso que no lleva a una pestaña.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoticeAction {
    /// Abrir `config.toml`.
    OpenConfig,
}

impl NoticeAction {
    /// Etiqueta del botón.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::OpenConfig => "Abrir",
        }
    }
}

/// Agente que originó un aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NoticeAgent {
    /// Icono del agente (id del registro).
    pub(crate) icon: String,
    /// Estado que lo provocó.
    pub(crate) state: AgentState,
}

/// Un aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) tone: NoticeTone,
    pub(crate) text: String,
    pub(crate) detail: Option<String>,
    /// Origen: «proyecto · pestaña».
    pub(crate) meta: Option<String>,
    /// Icono propio en lugar del del tono.
    pub(crate) icon: Option<&'static str>,
    pub(crate) agent: Option<NoticeAgent>,
    /// Pestaña a la que lleva, si la hay.
    pub(crate) tab: Option<TabId>,
    pub(crate) action: Option<NoticeAction>,
}

impl Notice {
    /// Aviso con un tono y un texto.
    pub(crate) fn new(tone: NoticeTone, text: impl Into<String>) -> Self {
        Self {
            tone,
            text: text.into(),
            detail: None,
            meta: None,
            icon: None,
            agent: None,
            tab: None,
            action: None,
        }
    }

    pub(crate) fn detail(mut self, detail: Option<String>) -> Self {
        self.detail = detail.filter(|detail| !detail.trim().is_empty());
        self
    }

    pub(crate) fn meta(mut self, meta: Option<String>) -> Self {
        self.meta = meta.filter(|meta| !meta.trim().is_empty());
        self
    }

    pub(crate) fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    pub(crate) fn agent(mut self, agent: NoticeAgent) -> Self {
        self.agent = Some(agent);
        self
    }

    pub(crate) fn tab(mut self, tab: Option<TabId>) -> Self {
        self.tab = tab;
        self
    }

    pub(crate) fn action(mut self, action: NoticeAction) -> Self {
        self.action = Some(action);
        self
    }

    /// Etiqueta de su acción principal, si tiene destino.
    pub(crate) fn target(&self) -> Option<&'static str> {
        match (self.tab, self.action) {
            (Some(_), _) => Some("Ir"),
            (None, Some(action)) => Some(action.label()),
            (None, None) => None,
        }
    }

    /// `true` si cuenta como el mismo aviso (para agruparlo).
    fn same_as(&self, other: &Self) -> bool {
        self.tone == other.tone
            && self.text == other.text
            && self.detail == other.detail
            && self.meta == other.meta
            && self.tab == other.tab
    }
}

/// Un aviso del historial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LoggedNotice {
    pub(crate) id: u64,
    pub(crate) notice: Notice,
    /// Última vez que se emitió.
    pub(crate) at: SystemTime,
    /// Veces que se ha emitido seguido.
    pub(crate) count: usize,
    pub(crate) read: bool,
}

/// Historial de avisos, el más reciente primero.
#[derive(Clone, Debug, Default)]
pub(crate) struct NoticeLog {
    entries: VecDeque<LoggedNotice>,
    next_id: u64,
}

impl NoticeLog {
    /// Registra un aviso (no leído) y devuelve su id. Uno igual y reciente se
    /// agrupa: sube su contador y pasa a ser el más reciente.
    pub(crate) fn push(&mut self, notice: Notice, at: SystemTime) -> u64 {
        let recent = |entry: &LoggedNotice| {
            at.duration_since(entry.at)
                .map_or(true, |age| age < MERGE_WINDOW)
        };
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.notice.same_as(&notice) && recent(entry))
            && let Some(mut entry) = self.entries.remove(index)
        {
            entry.count += 1;
            entry.at = at;
            entry.read = false;
            entry.notice = notice;
            let id = entry.id;
            self.entries.push_front(entry);
            return id;
        }
        self.next_id += 1;
        let id = self.next_id;
        self.entries.push_front(LoggedNotice {
            id,
            notice,
            at,
            count: 1,
            read: false,
        });
        self.entries.truncate(MAX_LOGGED);
        id
    }

    /// Avisos, el más reciente primero.
    pub(crate) fn entries(&self) -> impl Iterator<Item = &LoggedNotice> {
        self.entries.iter()
    }

    /// Un aviso por id.
    pub(crate) fn get(&self, id: u64) -> Option<&LoggedNotice> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// `true` si no hay ninguno.
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Número de avisos.
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Avisos sin leer.
    pub(crate) fn unread(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.read).count()
    }

    /// Tono más grave entre los no leídos: error antes que atención.
    pub(crate) fn unread_tone(&self) -> Option<NoticeTone> {
        let unread = || self.entries.iter().filter(|entry| !entry.read);
        [NoticeTone::Error, NoticeTone::Attention]
            .into_iter()
            .find(|tone| unread().any(|entry| entry.notice.tone == *tone))
            .or_else(|| unread().next().map(|entry| entry.notice.tone))
    }

    /// Marca todo como leído. Devuelve `true` si algo cambió.
    pub(crate) fn mark_read(&mut self) -> bool {
        self.mark_where(|_| true)
    }

    /// Marca como leídos los avisos de una pestaña.
    pub(crate) fn mark_tab_read(&mut self, tab: TabId) -> bool {
        self.mark_where(|entry| entry.notice.tab == Some(tab))
    }

    /// Marca un aviso como leído.
    pub(crate) fn mark_entry_read(&mut self, id: u64) -> bool {
        self.mark_where(|entry| entry.id == id)
    }

    fn mark_where(&mut self, matches: impl Fn(&LoggedNotice) -> bool) -> bool {
        let mut changed = false;
        for entry in self.entries.iter_mut().filter(|entry| matches(entry)) {
            changed |= !entry.read;
            entry.read = true;
        }
        changed
    }

    /// Quita un aviso. Devuelve `true` si existía.
    pub(crate) fn remove(&mut self, id: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|entry| entry.id != id);
        self.entries.len() != before
    }

    /// Vacía el historial.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }
}

/// Un aviso flotante y su cuenta atrás.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LiveNotice {
    /// Id en el historial.
    pub(crate) id: u64,
    ttl: Option<Duration>,
    /// Lo que quedaba al pausarse (o al llegar).
    left: Duration,
    /// Desde cuándo corre; `None` en pausa.
    resumed: Option<Instant>,
    /// Cambia al reanudarse o reiniciarse: la vista rehace la animación.
    pub(crate) generation: u64,
}

impl LiveNotice {
    fn new(id: u64, ttl: Option<Duration>, now: Option<Instant>) -> Self {
        Self {
            id,
            ttl,
            left: ttl.unwrap_or_default(),
            resumed: now,
            generation: 0,
        }
    }

    /// Lo que le queda; `None` si no caduca.
    pub(crate) fn remaining(&self, now: Instant) -> Option<Duration> {
        self.ttl?;
        let spent = self
            .resumed
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        Some(self.left.saturating_sub(spent))
    }

    /// Fracción de vida que le queda (1 = recién llegado).
    pub(crate) fn fraction(&self, now: Instant) -> Option<f32> {
        let ttl = self.ttl?.as_secs_f32().max(f32::EPSILON);
        Some(self.remaining(now)?.as_secs_f32() / ttl)
    }

    /// `true` si la cuenta corre.
    pub(crate) fn running(&self) -> bool {
        self.resumed.is_some()
    }

    fn expired(&self, now: Instant) -> bool {
        self.remaining(now).is_some_and(|left| left.is_zero())
    }

    fn pause(&mut self, now: Instant) {
        if let Some(left) = self.remaining(now) {
            self.left = left;
        }
        self.resumed = None;
    }

    fn resume(&mut self, now: Instant) {
        self.resumed = Some(now);
        self.generation += 1;
    }

    fn restart(&mut self, ttl: Option<Duration>, now: Option<Instant>) {
        self.ttl = ttl;
        self.left = ttl.unwrap_or_default();
        self.resumed = now;
        self.generation += 1;
    }
}

/// Pone `id` el primero de la pila. Si sobran, sale el más antiguo que no
/// espere al usuario (`waits` dice cuáles esperan).
fn push_live(
    live: &mut Vec<LiveNotice>,
    id: u64,
    ttl: Option<Duration>,
    now: Option<Instant>,
    waits: impl Fn(u64) -> bool,
) {
    let entry = match live.iter().position(|live| live.id == id) {
        Some(index) => {
            let mut entry = live.remove(index);
            entry.restart(ttl, now);
            entry
        }
        None => LiveNotice::new(id, ttl, now),
    };
    live.insert(0, entry);
    while live.len() > MAX_LIVE {
        let index = live
            .iter()
            .rposition(|live| !waits(live.id))
            .unwrap_or(live.len() - 1);
        live.remove(index);
    }
}

impl AppModel {
    /// Emite un aviso: al historial y a la pila flotante.
    pub(crate) fn push_notice(&mut self, notice: Notice, cx: &mut Context<'_, Self>) -> u64 {
        let ttl = notice.tone.ttl();
        let id = self.notice_log.push(notice, SystemTime::now());
        if self.notices.is_empty() {
            // Sin pila no hay ratón encima que la pause.
            self.notices_paused = false;
        }
        let now = Instant::now();
        let running = (!self.notices_paused).then_some(now);
        let log = &self.notice_log;
        push_live(&mut self.notices, id, ttl, running, |id| {
            log.get(id)
                .is_some_and(|entry| entry.notice.tone == NoticeTone::Attention)
        });
        if ttl.is_some() {
            self.ensure_notice_ticker(cx);
        }
        cx.notify();
        id
    }

    /// Aviso informativo.
    pub(crate) fn notify_info(
        &mut self,
        text: impl Into<String>,
        detail: Option<String>,
        tab: Option<TabId>,
        cx: &mut Context<'_, Self>,
    ) {
        let notice = Notice::new(NoticeTone::Info, text).detail(detail).tab(tab);
        self.push_notice(notice, cx);
    }

    /// Aviso de algo que terminó bien.
    pub(crate) fn notify_success(
        &mut self,
        text: impl Into<String>,
        detail: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        self.push_notice(Notice::new(NoticeTone::Success, text).detail(detail), cx);
    }

    /// Aviso de error.
    pub(crate) fn notify_warning(&mut self, text: impl Into<String>, cx: &mut Context<'_, Self>) {
        let text = text.into();
        tracing::warn!("{text}");
        self.push_notice(Notice::new(NoticeTone::Error, text), cx);
    }

    /// Error de `config.toml`, con la acción de abrirlo.
    pub(crate) fn notify_config_error(
        &mut self,
        text: impl Into<String>,
        detail: Option<String>,
        cx: &mut Context<'_, Self>,
    ) {
        let text = text.into();
        tracing::warn!("{text}");
        let notice = Notice::new(NoticeTone::Error, text)
            .detail(detail)
            .meta(Some("config.toml".to_owned()))
            .icon(icons::ALERT_TRIANGLE)
            .action(NoticeAction::OpenConfig);
        self.push_notice(notice, cx);
    }

    /// Quita un aviso de la pila flotante (sigue en el historial).
    pub(crate) fn dismiss_notice(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        let before = self.notices.len();
        self.notices.retain(|live| live.id != id);
        if self.notices.len() != before {
            cx.notify();
        }
    }

    /// Vacía la pila flotante.
    pub(crate) fn clear_live_notices(&mut self, cx: &mut Context<'_, Self>) {
        if !self.notices.is_empty() {
            self.notices.clear();
            cx.notify();
        }
    }

    /// Quita un aviso del historial y de la pila.
    pub(crate) fn remove_notice(&mut self, id: u64, cx: &mut Context<'_, Self>) {
        self.notices.retain(|live| live.id != id);
        self.notice_log.remove(id);
        cx.notify();
    }

    /// Pausa o reanuda la cuenta atrás de la pila (ratón encima).
    pub(crate) fn set_notices_paused(&mut self, paused: bool, cx: &mut Context<'_, Self>) {
        if self.notices_paused == paused {
            return;
        }
        self.notices_paused = paused;
        let now = Instant::now();
        for live in &mut self.notices {
            if paused {
                live.pause(now);
            } else {
                live.resume(now);
            }
        }
        cx.notify();
    }

    /// Marca el historial como leído (al cerrar el popover).
    pub(crate) fn mark_notices_read(&mut self, cx: &mut Context<'_, Self>) {
        if self.notice_log.mark_read() {
            cx.notify();
        }
    }

    /// Vacía el historial de avisos.
    pub(crate) fn clear_notice_log(&mut self, cx: &mut Context<'_, Self>) {
        self.notice_log.clear();
        self.notices.clear();
        cx.notify();
    }

    /// La pestaña ya está a la vista: sus avisos quedan leídos y dejan de
    /// flotar.
    pub(crate) fn read_tab_notices(&mut self, tab: TabId, cx: &mut Context<'_, Self>) {
        let log = &self.notice_log;
        let before = self.notices.len();
        self.notices.retain(|live| {
            log.get(live.id)
                .is_none_or(|entry| entry.notice.tab != Some(tab))
        });
        let dropped = self.notices.len() != before;
        if self.notice_log.mark_tab_read(tab) || dropped {
            cx.notify();
        }
    }

    /// Ejecuta la acción de un aviso: lo da por leído, deja de flotar y lleva
    /// a su pestaña. Devuelve la acción que debe despachar la vista.
    pub(crate) fn activate_notice(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<NoticeAction> {
        let notice = self.notice_log.get(id)?.notice.clone();
        self.notice_log.mark_entry_read(id);
        self.notices.retain(|live| live.id != id);
        cx.notify();
        if let Some(tab) = notice.tab {
            self.activate_tab(tab, window, cx);
            return None;
        }
        notice.action
    }

    /// Aviso flotante más reciente con destino.
    pub(crate) fn latest_notice_target(&self) -> Option<u64> {
        self.notices.iter().map(|live| live.id).find(|id| {
            self.notice_log
                .get(*id)
                .is_some_and(|entry| entry.notice.target().is_some())
        })
    }

    /// `true` si el agente de la pestaña aún espera al usuario.
    pub(crate) fn notice_pending(&self, notice: &Notice) -> bool {
        notice.tone == NoticeTone::Attention
            && notice
                .tab
                .is_some_and(|tab| self.agents.state(tab) == Some(AgentState::NeedsAttention))
    }

    fn ensure_notice_ticker(&mut self, cx: &mut Context<'_, Self>) {
        if self.notice_ticker {
            return;
        }
        self.notice_ticker = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let keep = this
                    .update(cx, |model, cx| model.expire_notices(cx))
                    .unwrap_or(false);
                if !keep {
                    break;
                }
            }
        })
        .detach();
    }

    /// Quita los avisos caducados. Devuelve `true` mientras quede alguno que
    /// caduque.
    fn expire_notices(&mut self, cx: &mut Context<'_, Self>) -> bool {
        let now = Instant::now();
        let before = self.notices.len();
        self.notices.retain(|live| !live.expired(now));
        if self.notices.len() != before {
            cx.notify();
        }
        let keep = self.notices.iter().any(|live| live.ttl.is_some());
        self.notice_ticker = keep;
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(text: &str, tone: NoticeTone) -> Notice {
        Notice::new(tone, text)
    }

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs)
    }

    #[test]
    fn log_is_newest_first_and_bounded() {
        let mut log = NoticeLog::default();
        for index in 0..(MAX_LOGGED + 5) {
            log.push(notice(&format!("aviso {index}"), NoticeTone::Info), at(0));
        }
        assert_eq!(log.len(), MAX_LOGGED);
        assert_eq!(
            log.entries().next().map(|entry| entry.notice.text.as_str()),
            Some("aviso 54")
        );
        assert_eq!(log.unread(), MAX_LOGGED);
    }

    #[test]
    fn repeated_notices_merge_while_recent() {
        let mut log = NoticeLog::default();
        let first = log.push(notice("push falló", NoticeTone::Error), at(0));
        log.push(notice("otro", NoticeTone::Info), at(1));
        log.mark_read();
        let again = log.push(notice("push falló", NoticeTone::Error), at(2));
        assert_eq!(first, again);
        assert_eq!(log.len(), 2);
        let top = log.entries().next().expect("hay avisos");
        assert_eq!((top.id, top.count, top.read), (first, 2, false));
        // Pasada la ventana, cuenta como uno nuevo.
        let later = log.push(notice("push falló", NoticeTone::Error), at(3 + 600));
        assert_ne!(later, first);
    }

    #[test]
    fn reading_by_tab_and_removing() {
        let mut log = NoticeLog::default();
        let tab = TabId::new(7);
        let agent = log.push(
            notice("Claude pide permiso", NoticeTone::Attention).tab(Some(tab)),
            at(0),
        );
        log.push(notice("config", NoticeTone::Error), at(1));
        assert_eq!(log.unread_tone(), Some(NoticeTone::Error));
        assert!(log.mark_tab_read(tab));
        assert!(!log.mark_tab_read(tab));
        assert_eq!(log.unread(), 1);
        assert!(log.remove(agent));
        assert!(!log.remove(agent));
        log.clear();
        assert!(log.is_empty());
        assert_eq!(log.unread_tone(), None);
    }

    #[test]
    fn overflow_keeps_notices_that_wait_for_the_user() {
        let now = Instant::now();
        let ttl = Some(Duration::from_secs(5));
        let mut live = Vec::new();
        push_live(&mut live, 1, None, Some(now), |_| false);
        for id in 2..=6 {
            push_live(&mut live, id, ttl, Some(now), |id| id == 1);
        }
        let ids: Vec<u64> = live.iter().map(|live| live.id).collect();
        assert_eq!(ids, vec![6, 5, 4, 1]);
        // Repetir uno lo sube y reinicia su cuenta.
        push_live(&mut live, 4, ttl, Some(now), |id| id == 1);
        assert_eq!(live[0].id, 4);
        assert_eq!(live[0].generation, 1);
    }

    #[test]
    fn countdown_pauses_and_resumes() {
        let start = Instant::now();
        let mut live = LiveNotice::new(1, Some(Duration::from_secs(10)), Some(start));
        let later = start + Duration::from_secs(4);
        assert_eq!(live.remaining(later), Some(Duration::from_secs(6)));
        live.pause(later);
        let much_later = later + Duration::from_secs(60);
        assert_eq!(live.remaining(much_later), Some(Duration::from_secs(6)));
        assert!(!live.expired(much_later));
        live.resume(much_later);
        assert!(live.expired(much_later + Duration::from_secs(6)));
        assert_eq!(LiveNotice::new(2, None, Some(start)).remaining(later), None);
    }
}
