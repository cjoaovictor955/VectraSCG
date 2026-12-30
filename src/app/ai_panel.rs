//! Central de IA: propostas não são autoridade; aprovação local valida cada ação.
use super::*;
use crate::{
    ai::{self, Config, Proposal, Protocol, Reply},
    mcp,
};
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
};

pub(super) struct ToolWait {
    call: Proposal,
    rx: mpsc::Receiver<Result<Value, String>>,
    since: Instant,
    timeout: Duration,
    generation: Option<u64>,
}
const AI_KEY_ID: &str = "ai_api_key_input";
const AI_PROMPT_ID: &str = "ai_prompt_input";
const AI_FILTER_ID: &str = "ai_model_filter";
const AI_MODEL_ID: &str = "ai_model_input";
const PROMPT_LIMIT: usize = 8192;
const PROMPT_STARTERS: [(&str, &str); 3] = [
    (
        "USB",
        "O Android não aparece por USB. O que devo verificar no cabo, no PC e no aparelho antes de tentar novamente?",
    ),
    (
        "Wi-Fi",
        "Como diferenciar a porta de pareamento da porta de conexão na depuração sem fio do Android?",
    ),
    (
        "Vídeo",
        "O espelhamento está lento. Como ajustar resolução, FPS e taxa de vídeo para reduzir o atraso sem perder legibilidade?",
    ),
];

fn clear_editor(ctx: &egui::Context, id: &str) {
    ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(egui::Id::new(id)));
}

#[derive(Default)]
struct ModelCatalog {
    ids: Vec<String>,
    filter: String,
    matches: Vec<usize>,
}

impl ModelCatalog {
    fn replace(&mut self, ids: Vec<String>) {
        self.ids = ids;
        self.refilter();
    }

    fn refilter(&mut self) {
        let folded = self.filter.to_lowercase();
        let terms: Vec<_> = folded.split_whitespace().collect();
        self.matches.clear();
        if terms.is_empty() {
            self.matches.extend(0..self.ids.len());
            return;
        }
        for (index, id) in self.ids.iter().enumerate() {
            let id = id.to_lowercase();
            if terms.iter().all(|term| id.contains(*term)) {
                self.matches.push(index);
            }
        }
    }

    fn picker(&mut self, ui: &mut egui::Ui, selected: &mut String) -> bool {
        if self.ids.is_empty() {
            return false;
        }
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            let mut edited = ui
                .add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .id(egui::Id::new(AI_FILTER_ID))
                        .hint_text("Filtrar por palavras do ID")
                        .char_limit(128),
                )
                .changed();
            if ui
                .add_enabled(!self.filter.is_empty(), egui::Button::new("Limpar filtro"))
                .clicked()
            {
                self.filter.clear();
                clear_editor(ui.ctx(), AI_FILTER_ID);
                edited = true;
            }
            if edited {
                self.refilter();
            }
            ui.label(format!(
                "{} de {} modelos",
                self.matches.len(),
                self.ids.len()
            ));
        });
        if self.matches.is_empty() {
            ui.label(
                "Nenhum modelo corresponde ao filtro. Tente menos palavras ou informe o ID abaixo.",
            );
            return false;
        }
        egui::ScrollArea::vertical()
            .id_salt("ai_model_list")
            .max_height(124.0)
            .show_rows(ui, 26.0, self.matches.len(), |ui, range| {
                for &index in &self.matches[range] {
                    let id = &self.ids[index];
                    let current = selected.as_str() == id.as_str();
                    let button = egui::Button::selectable(current, id.as_str()).truncate();
                    if ui
                        .add_sized([ui.available_width(), 26.0], button)
                        .on_hover_text(id)
                        .clicked()
                        && !current
                    {
                        selected.clone_from(id);
                        changed = true;
                    }
                }
            });
        changed
    }
}
enum AiRequest {
    Models,
    Prompt(String),
    Continue,
}

struct NetworkWait {
    request: AiRequest,
    rx: mpsc::Receiver<Result<Reply, String>>,
}

pub(super) struct AiState {
    pub config: Config,
    pub open: bool,
    pub(super) configure: bool,
    preset: usize,
    models: ModelCatalog,
    messages: Vec<Value>,
    display: VecDeque<(String, String)>,
    prompt: String,
    pub consent: bool,
    pub app_tools: bool,
    pub android: bool,
    pub code: bool,
    pub images: bool,
    pub files: bool,
    network: Option<NetworkWait>,
    continuation_pending: bool,
    token: Arc<AtomicBool>,
    pending: VecDeque<Proposal>,
    results: Vec<(Proposal, Value)>,
    tool: Option<ToolWait>,
    rounds: usize,
    status: String,
}
impl Default for AiState {
    fn default() -> Self {
        let mut config = Config::default();
        config.base = "https://api.openai.com/v1".into();
        Self {
            config,
            open: false,
            configure: true,
            preset: 0,
            models: ModelCatalog::default(),
            messages: Vec::new(),
            display: VecDeque::new(),
            prompt: String::new(),
            consent: false,
            app_tools: false,
            android: false,
            code: false,
            images: false,
            files: false,
            network: None,
            continuation_pending: false,
            token: ai::cancel_token(),
            pending: VecDeque::new(),
            results: Vec::new(),
            tool: None,
            rounds: 0,
            status: String::new(),
        }
    }
}
impl Drop for AiState {
    fn drop(&mut self) {
        self.token.store(true, Ordering::SeqCst);
    }
}
impl AiState {
    fn fill_draft(&mut self, text: &str) -> bool {
        if self.busy() || self.continuation_pending || !self.prompt.is_empty() {
            return false;
        }
        self.prompt.push_str(text);
        true
    }

    fn clear_draft(&mut self, ctx: &egui::Context) {
        ai::scrub_string(&mut self.prompt);
        clear_editor(ctx, AI_PROMPT_ID);
    }

    fn draft_editor(&mut self, ui: &mut egui::Ui, can_send: bool) -> bool {
        let idle = !self.busy();
        let mut focus = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Sugestões de rascunho");
            for (label, text) in PROMPT_STARTERS {
                if ui
                    .add_enabled(idle && self.prompt.is_empty(), egui::Button::new(label))
                    .on_hover_text(text)
                    .clicked()
                {
                    focus = self.fill_draft(text);
                }
            }
        });
        let editor = ui.add_enabled(
            idle,
            egui::TextEdit::multiline(&mut self.prompt)
                .id(egui::Id::new(AI_PROMPT_ID))
                .hint_text("Mensagem para a IA")
                .char_limit(PROMPT_LIMIT)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        if focus {
            editor.request_focus();
        }
        ui.horizontal_wrapped(|ui| {
            let send = ui
                .add_enabled(
                    can_send && !self.prompt.trim().is_empty(),
                    egui::Button::new("Enviar mensagem"),
                )
                .clicked();
            if ui
                .add_enabled(
                    idle && !self.prompt.is_empty(),
                    egui::Button::new("Limpar rascunho"),
                )
                .clicked()
            {
                self.clear_draft(ui.ctx());
            }
            ui.label(format!(
                "{} / {PROMPT_LIMIT} caracteres",
                self.prompt.chars().count()
            ));
            send
        })
        .inner
    }

    fn forget_models(&mut self, ctx: &egui::Context) {
        self.config.model.clear();
        self.models = ModelCatalog::default();
        clear_editor(ctx, AI_FILTER_ID);
        clear_editor(ctx, AI_MODEL_ID);
    }

    pub fn busy(&self) -> bool {
        self.network.is_some()
            || self.tool.is_some()
            || !self.pending.is_empty()
            || !self.results.is_empty()
    }
    pub fn blocks_reload(&self) -> bool {
        self.busy()
            || !self.messages.is_empty()
            || !self.config.key.is_empty()
            || !self.prompt.trim().is_empty()
            || self.continuation_pending
    }
    fn note(&mut self, role: &str, text: &str) {
        if self.display.len() == 32 {
            self.display.pop_front();
        }
        let mut preview: String = text.chars().take(12000).collect();
        if preview.len() < text.len() {
            preview.push_str("\n[Exibição abreviada; resposta completa mantida nesta conversa.]");
        }
        self.display.push_back((role.into(), preview));
    }
    pub(super) fn clear_conversation(&mut self) {
        self.token.store(true, Ordering::SeqCst);
        self.pending.clear();
        self.results.clear();
        self.messages.clear();
        self.display.clear();
        self.rounds = 0;
        self.continuation_pending = false;
        self.consent = false;
        self.app_tools = false;
        self.android = false;
        self.code = false;
        self.images = false;
        self.files = false;
    }
    pub(super) fn on_android_session_ended(&mut self, ctx: &egui::Context) {
        self.clear_conversation();
        self.clear_draft(ctx);
        clear_editor(ctx, AI_KEY_ID);
        self.status = "Sessão Android encerrada; conversa e permissões limpas.".into();
    }
    fn disconnect(&mut self, ctx: &egui::Context) {
        self.clear_conversation();
        ai::scrub_string(&mut self.config.key);
        self.forget_models(ctx);
        self.clear_draft(ctx);
        clear_editor(ctx, AI_KEY_ID);
        self.status = "Chave e conversa removidas da sessão.".into();
    }
    fn finish_result(&mut self, call: Proposal, result: Value) {
        self.results.push((call, result));
    }
    fn bound_history(
        &mut self,
        extra: Option<&Value>,
        reserve_slots: usize,
        preserve_display: bool,
    ) -> bool {
        fn weight(value: &Value) -> usize {
            match value {
                Value::String(s) => s.len(),
                Value::Array(items) => items.iter().fold(0usize, |sum, v| {
                    sum.saturating_add(weight(v)).saturating_add(16)
                }),
                Value::Object(items) => items.iter().fold(0usize, |sum, (k, v)| {
                    sum.saturating_add(k.len())
                        .saturating_add(weight(v))
                        .saturating_add(32)
                }),
                _ => 16,
            }
        }
        let bytes = self
            .messages
            .iter()
            .chain(extra)
            .fold(0usize, |sum, m| sum.saturating_add(weight(m)));
        if self.messages.len() + usize::from(extra.is_some()) + reserve_slots > 64
            || bytes > 24 * 1024 * 1024
        {
            let kept = preserve_display.then(|| std::mem::take(&mut self.display));
            self.clear_conversation();
            if let Some(display) = kept {
                self.display = display;
            }
            self.status =
                "Limite de contexto local atingido (64 mensagens / 24 MiB). Conversa encerrada; inicie nova conversa para continuar."
                    .into();
            false
        } else {
            true
        }
    }
    fn append_results(&mut self) {
        let results = std::mem::take(&mut self.results);
        let mut normal = Vec::new();
        let mut extras = Vec::new();
        for (call, result) in results {
            for message in ai::tool_result(self.config.protocol, &call, result) {
                if self.config.protocol == Protocol::OpenAi && message["role"] == "user" {
                    extras.push(message)
                } else {
                    normal.push(message)
                }
            }
        }
        if self.config.protocol == Protocol::OpenAi {
            self.messages.extend(normal);
            self.messages.extend(extras);
        } else {
            let field = if self.config.protocol == Protocol::Gemini {
                "parts"
            } else {
                "content"
            };
            let parts = normal
                .into_iter()
                .flat_map(|m| m[field].as_array().cloned().unwrap_or_default())
                .collect::<Vec<_>>();
            self.messages
                .push(if self.config.protocol == Protocol::Gemini {
                    json!({"role":"user","parts":parts})
                } else {
                    json!({"role":"user","content":parts})
                });
        }
    }
}
impl VectraApp {
    fn ai_tool_allowed(&self, name: &str) -> bool {
        if !self.ai.consent || !self.ai.app_tools {
            return false;
        }
        match name {
            "vectra_dev_diagnostics" | "vectra_dev_ui" => true,
            "vectra_dev_capture" => self.ai.images,
            "vectra_dev_files" | "vectra_dev_read" | "vectra_dev_search" | "vectra_dev_write"
            | "vectra_dev_cargo" => self.ai.code && self.mcp.is_some(),
            "vectra_status"
            | "vectra_devices"
            | "vectra_request_session"
            | "vectra_end_session"
            | "vectra_command"
            | "vectra_overview"
            | "vectra_apps"
            | "vectra_open_app"
            | "vectra_settings" => self.ai.android,
            "vectra_screen" => self.ai.android && self.ai.images,
            "vectra_upload" | "vectra_transfers" | "vectra_cancel_transfers" => {
                self.ai.android && self.ai.files
            }
            _ => false,
        }
    }
    fn ai_network(&mut self, ctx: &egui::Context, request: AiRequest) {
        let list = matches!(request, AiRequest::Models);
        if self.ai.network.is_some() || self.ai.tool.is_some() {
            return;
        }
        if !list && (!self.ai.consent || self.ai.token.load(Ordering::SeqCst)) {
            self.ai.status = "Autorize o envio e inicie uma nova mensagem.".into();
            return;
        }
        let prompt = match &request {
            AiRequest::Prompt(text) => Some(ai::user_message(self.ai.config.protocol, text)),
            AiRequest::Models | AiRequest::Continue => None,
        };
        if !list && !self.ai.bound_history(prompt.as_ref(), 1, false) {
            return;
        }
        let config = self.ai.config.clone();
        if let Err(error) = ai::base_url(&config) {
            self.ai.status = error;
            return;
        }
        let (messages, tools) = if list {
            (Vec::new(), Vec::new())
        } else {
            let mut messages = self.ai.messages.clone();
            messages.extend(prompt);
            let tools = if matches!(request, AiRequest::Continue) && self.ai.rounds >= 8 {
                Vec::new()
            } else {
                mcp::tools()
                    .iter()
                    .filter(|t| t["name"].as_str().is_some_and(|n| self.ai_tool_allowed(n)))
                    .cloned()
                    .collect::<Vec<_>>()
            };
            (messages, tools)
        };
        let token = self.ai.token.clone();
        let repaint = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.ai.network = Some(NetworkWait { request, rx });
        self.ai.status = if list {
            "Consultando modelos…".into()
        } else {
            "Aguardando resposta da IA…".into()
        };
        std::thread::spawn(move || {
            let result = if list {
                ai::models(&config, &token).map(Reply::Models)
            } else {
                ai::chat(&config, messages, &tools, &token).map(Reply::Turn)
            };
            let _ = tx.send(result);
            repaint.request_repaint();
        });
    }
    pub(super) fn poll_ai(&mut self, ctx: &egui::Context) {
        if self.ai.tool.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let reply = self.ai.network.as_ref().map(|wait| wait.rx.try_recv());
        if let Some(reply) = reply
            && !matches!(reply, Err(mpsc::TryRecvError::Empty))
        {
            let request = self.ai.network.take().unwrap().request;
            if !self.ai.token.load(Ordering::SeqCst) {
                match reply {
                    Ok(Ok(Reply::Models(models))) => {
                        self.ai.models.replace(models);
                        self.ai.status = format!(
                            "{} modelos retornados pela API. Listagem não garante quota ou ferramentas.",
                            self.ai.models.ids.len()
                        );
                    }
                    Ok(Ok(Reply::Turn(turn))) => {
                        if let AiRequest::Prompt(text) = &request {
                            self.ai
                                .messages
                                .push(ai::user_message(self.ai.config.protocol, text));
                            self.ai.note("Você", text);
                            self.ai.clear_draft(ctx);
                        }
                        self.ai.continuation_pending = false;
                        self.ai.messages.push(turn.assistant);
                        if !turn.text.is_empty() {
                            self.ai.note("IA", &turn.text);
                        }
                        let capped_rounds = self.ai.rounds >= 8 && !turn.calls.is_empty();
                        if !self.ai.bound_history(None, 0, true) {
                            return;
                        }
                        if capped_rounds {
                            self.ai.pending.clear();
                            self.ai.status =
                                "Limite de 8 rodadas atingido. Inicie nova conversa para continuar."
                                    .into();
                        } else {
                            self.ai.pending = turn.calls.into();
                            self.ai.status = if self.ai.pending.is_empty() {
                                "Resposta concluída.".into()
                            } else {
                                "A IA propôs ações. Revise e aprove cada uma.".into()
                            };
                        }
                    }
                    Ok(Err(error)) => self.ai.status = error,
                    Err(_) => self.ai.status = "Worker da API encerrou sem resposta.".into(),
                }
                if self.ai.continuation_pending && matches!(request, AiRequest::Continue) {
                    self.ai.status.push_str(
                        " Retome a resposta para reenviar somente os resultados aprovados.",
                    );
                }
            }
        }
        let result = self.ai.tool.as_ref().map(|t| t.rx.try_recv());
        let expired = self
            .ai
            .tool
            .as_ref()
            .is_some_and(|t| t.since.elapsed() > t.timeout);
        if expired || matches!(result, Some(Ok(_) | Err(mpsc::TryRecvError::Disconnected))) {
            let wait = self.ai.tool.take().unwrap();
            if self.ai.token.load(Ordering::SeqCst) {
                return;
            }
            if expired {
                self.ai.clear_conversation();
                self.ai.status =
                    "Prazo da ação excedido. Conversa interrompida. A ação aceita pode terminar."
                        .into();
                return;
            }
            let result = if !self.ai_tool_allowed(&wait.call.name) {
                Err("Permissão revogada; resultado descartado.".into())
            } else if wait.generation.is_some_and(|g| !self.bridge.is_current(g)) {
                Err("Sessão Android mudou; resultado antigo descartado.".into())
            } else {
                match result {
                    Some(Ok(value)) => value,
                    _ => Err("Ação encerrou sem resposta.".into()),
                }
            };
            self.ai.finish_result(
                wait.call,
                result.unwrap_or_else(|error| ai::error_result(&error)),
            );
        }
        if !self.ai.results.is_empty()
            && self.ai.pending.is_empty()
            && self.ai.tool.is_none()
            && self.ai.network.is_none()
        {
            if self.ai.token.load(Ordering::SeqCst) || !self.ai.consent {
                self.ai.results.clear();
                self.ai.messages.clear();
                self.ai.continuation_pending = false;
            } else {
                let results = std::mem::take(&mut self.ai.results);
                for (call, result) in results {
                    let result = if self.ai_tool_allowed(&call.name) {
                        result
                    } else {
                        ai::error_result("Permissão revogada; resultado descartado.")
                    };
                    self.ai.results.push((call, result));
                }
                self.ai.append_results();
                self.ai.rounds += 1;
                self.ai.continuation_pending = true;
                if !self.ai.bound_history(None, 0, true) {
                    return;
                }
                if self.ai.rounds > 8 {
                    self.ai.status =
                        "Limite de 8 rodadas atingido. Inicie nova conversa para continuar.".into();
                } else {
                    self.ai_network(ctx, AiRequest::Continue);
                }
            }
        }
    }
    fn approve_ai_tool(&mut self, ctx: &egui::Context) {
        let Some(call) = self.ai.pending.pop_front() else {
            return;
        };
        if !self.ai_tool_allowed(&call.name) || self.ai.token.load(Ordering::SeqCst) {
            self.ai.finish_result(
                call,
                ai::error_result("Permissão local ausente ou revogada."),
            );
            ctx.request_repaint();
            return;
        }
        let operation = match mcp::operation(&call.name, &call.args) {
            Ok(op) => op,
            Err(error) => {
                self.ai.finish_result(call, ai::error_result(&error));
                ctx.request_repaint();
                return;
            }
        };
        let generation = match &operation {
            mcp::Operation::Remote { session, .. } | mcp::Operation::Transfers(session) => {
                Some(*session)
            }
            _ => None,
        };
        let timeout = if matches!(
            &operation,
            mcp::Operation::Dev(crate::developer::Action::Cargo { .. })
        ) {
            Duration::from_secs(190)
        } else {
            Duration::from_secs(25)
        };
        let (reply, rx) = mpsc::channel();
        let token = self.ai.token.clone();
        if let mcp::Operation::Dev(action) = operation {
            let root = self.mcp.as_ref().unwrap().workspace.clone();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let result = crate::developer::Workspace::open(&root).and_then(|workspace| {
                    workspace.execute(action, &|| token.load(Ordering::SeqCst))
                });
                let _ = reply.send(result);
                repaint.request_repaint();
            });
        } else {
            self.handle_mcp(
                mcp::Call {
                    operation,
                    cancelled: token,
                    reply,
                },
                ctx,
            );
            if self.consent {
                self.ai.open = false;
            }
            if self.ai.token.load(Ordering::SeqCst) {
                ctx.request_repaint();
                return;
            }
        }
        self.ai.status = format!("Executando ação aprovada: {}", call.name);
        self.ai.tool = Some(ToolWait {
            call,
            rx,
            since: Instant::now(),
            timeout,
            generation,
        });
        ctx.request_repaint_after(Duration::from_millis(50));
    }
    pub(super) fn ai_summary(&mut self, ui: &mut egui::Ui) {
        section_heading(ui, VecIcon::Grid, "IA POR API", MINT);
        ui.label("OpenAI · Groq · xAI/Grok · Gemini · Claude · servidores locais · endereço personalizado");
        ui.label(RichText::new("Conversa, chave e permissões ficam só na memória. Ações exigem aprovação local. APIs podem cobrar pelo uso.").size(12.0).color(MUTED));
        ui.horizontal_wrapped(|ui| {
            if ui.add(egui::Button::new("Abrir central de IA")).clicked() {
                self.ai.open = true;
            }
            if self.ai.network.is_some() || self.ai.tool.is_some() {
                ui.spinner();
                ui.label("IA trabalhando");
            } else if !self.ai.pending.is_empty() || !self.ai.results.is_empty() {
                badge(ui, "IA aguardando aprovação local", AMBER);
            } else if !self.ai.config.model.is_empty() {
                ui.label(format!("Modelo: {}", self.ai.config.model));
            }
        });
    }
    pub(super) fn ai_dialog(&mut self, ctx: &egui::Context) {
        if !self.ai.open || self.consent || self.show_mcp || self.show_designs {
            return;
        }
        let mut open = true;
        egui::Window::new("Central de IA · APIs e permissões").id(egui::Id::new("ai_center")).open(&mut open)
            .default_pos(ctx.content_rect().center()-egui::vec2(420.0,320.0))
            .default_width(820.0)
            .default_height(640.0).max_width((ctx.content_rect().width()-50.0).max(280.0))
            .max_height((ctx.content_rect().height()-60.0).max(220.0)).vscroll(true).show(ctx,|ui|{
                ui.label("A chave não é salva. Alterar provedor/endereço/chave/modelo limpa a conversa e as permissões. Desconecte a IA para permitir recarga da interface sem perder dados.");
                ui.horizontal(|ui|{ui.selectable_value(&mut self.ai.configure,true,"Configurar API");ui.selectable_value(&mut self.ai.configure,false,"Conversa e ações");});
                if self.ai.configure {
                let idle=!self.ai.busy();
                let mut changed=false;let mut origin_changed=false;
                ui.add_enabled_ui(idle,|ui|{
                    let previous=self.ai.preset;
                    egui::ComboBox::from_label("Provedor").selected_text(["OpenAI","Groq","xAI / Grok","Gemini","Anthropic / Claude","Local (OpenAI compatível)","Personalizado"][self.ai.preset]).show_ui(ui,|ui|{
                        for (i,label) in ["OpenAI","Groq","xAI / Grok","Gemini","Anthropic / Claude","Local (OpenAI compatível)","Personalizado"].iter().enumerate(){ui.selectable_value(&mut self.ai.preset,i,*label);}
                    });
                    if previous!=self.ai.preset{
                        let (base,protocol)=match self.ai.preset {
                            0=>("https://api.openai.com/v1",Protocol::OpenAi),1=>("https://api.groq.com/openai/v1",Protocol::OpenAi),
                            2=>("https://api.x.ai/v1",Protocol::OpenAi),3=>("https://generativelanguage.googleapis.com/v1beta",Protocol::Gemini),
                            4=>("https://api.anthropic.com/v1",Protocol::Anthropic),5=>("http://127.0.0.1:1234/v1",Protocol::OpenAi),
                            _=>("",self.ai.config.protocol)
                        };self.ai.config.base=base.into();self.ai.config.protocol=protocol;origin_changed=true;
                    }
                    ui.label("URL base (HTTPS; HTTP somente loopback):");
                    origin_changed|=ui.add(egui::TextEdit::singleline(&mut self.ai.config.base).char_limit(2048).desired_width(f32::INFINITY)).changed();
                    egui::ComboBox::from_label("Protocolo").selected_text(self.ai.config.protocol.label()).show_ui(ui,|ui|{
                        for protocol in [Protocol::OpenAi,Protocol::Gemini,Protocol::Anthropic] {origin_changed|=ui.selectable_value(&mut self.ai.config.protocol,protocol,protocol.label()).changed();}
                    });
                    ui.label("Chave de API (opcional se o servidor permitir):");
                    let key_out = egui::TextEdit::singleline(&mut self.ai.config.key)
                        .id(egui::Id::new(AI_KEY_ID))
                        .password(true)
                        .char_limit(4096)
                        .desired_width(f32::INFINITY)
                        .show(ui);
                    let mut key_state = key_out.state;
                    key_state.clear_undoer();
                    key_state.store(ctx, key_out.response.id);
                    changed |= key_out.response.changed();
                    if origin_changed || changed {
                        if origin_changed {
                            ai::scrub_string(&mut self.ai.config.key);
                            clear_editor(ctx, AI_KEY_ID);
                        }
                        self.ai.clear_draft(ctx);
                        self.ai.forget_models(ctx);
                        self.ai.clear_conversation();
                    }
                    if ui.button("Consultar modelos desta API").clicked(){self.ai.token=ai::cancel_token();self.ai_network(ctx,AiRequest::Models);}
                    let model_selected = self.ai.models.picker(ui, &mut self.ai.config.model);
                    ui.add(egui::Slider::new(&mut self.ai.config.max_tokens,128..=16384).text("Limite de tokens de saída (custo varia por modelo)"));
                    ui.label("ID do modelo (também aceita entrada manual):");
                    let model_changed=ui.add(egui::TextEdit::singleline(&mut self.ai.config.model).id(egui::Id::new(AI_MODEL_ID)).char_limit(256).desired_width(f32::INFINITY)).changed();
                    if model_selected||model_changed {self.ai.clear_conversation();}
                });
                ui.label(RichText::new(&self.ai.status).color(AMBER));
                if ui.add_enabled(!self.ai.config.model.is_empty(),egui::Button::new("Continuar para conversa")).clicked(){self.ai.configure=false;}
                } else {
                ui.label(format!("Modelo: {}",if self.ai.config.model.is_empty() {"selecione em Configurar API"}else{&self.ai.config.model}));
                ui.separator();
                if ui.checkbox(&mut self.ai.consent,"Autorizo enviar conversa e resultados aprovados a esta API; pode haver cobrança.").changed()&&!self.ai.consent {self.ai.clear_conversation();}
                let scopes=[self.ai.app_tools,self.ai.android,self.ai.images,self.ai.files,self.ai.code];
                ui.checkbox(&mut self.ai.app_tools,"Permitir que a IA proponha ações (cada ação exige aprovação)");
                ui.add_enabled_ui(self.ai.app_tools,|ui|{
                    ui.checkbox(&mut self.ai.android,"Propor consulta/controle Android: dados autorizados, inclusive serial/endereço, podem ir à API");
                    ui.checkbox(&mut self.ai.images,"Permitir propostas de envio de imagens da interface/Android");
                    ui.checkbox(&mut self.ai.files,"Permitir propostas de cópias de arquivos PC → Android");
                    ui.add_enabled_ui(self.mcp.is_some(),|ui|{ui.checkbox(&mut self.ai.code,"Desenvolvedor: ler/editar código e executar Cargo no workspace explícito");});
                    ui.label(RichText::new("Código/Cargo tem os privilégios do desenvolvedor. Android exige também autorização manual da sessão; somente visualizar bloqueia entrada/cópias.").size(11.5).color(AMBER));
                });
                let current=[self.ai.app_tools,self.ai.android,self.ai.images,self.ai.files,self.ai.code];
                if scopes.iter().zip(current).any(|(old,new)|*old&&!new){self.ai.clear_conversation();self.ai.status="Permissão revogada; conversa e propostas limpas. Solicitações aceitas podem terminar.".into();}
                ui.horizontal_wrapped(|ui|{
                    if ui.button("Parar IA").clicked(){self.ai.clear_conversation();self.ai.status="Interrompido. Requisição HTTP em voo pode levar até 60 s para terminar. Ações aceitas não são desfeitas; cancele cópias em Transferências.".into();}
                    if ui.add_enabled(!self.ai.busy(),egui::Button::new("Nova conversa")).clicked(){self.ai.clear_conversation();self.ai.status="Conversa limpa; autorize os novos envios.".into();}
                    if ui.button("Desconectar / esquecer chave").clicked(){self.ai.disconnect(ctx);}
                });
                ui.label(RichText::new(&self.ai.status).color(AMBER));
                egui::ScrollArea::vertical().id_salt("ai_chat_history").max_height(220.0).stick_to_bottom(true).show(ui,|ui|{
                    for (role, text) in &self.ai.display {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(role).strong().color(MINT));
                            if role == "IA" && ui.small_button("Copiar resposta exibida").clicked() {
                                ctx.copy_text(text.clone());
                            }
                        });
                        ui.label(text);
                        ui.separator();
                    }
                });
                if let Some(call)=self.ai.pending.front() {
                    ui.separator();ui.label(RichText::new(format!("Ação proposta: {}",call.name)).strong().color(AMBER));
                    ui.label("Ao aprovar, a ação será executada e seu resultado permitido será enviado à API. Conteúdo da IA não substitui sua autorização.");
                    egui::ScrollArea::vertical().id_salt("ai_proposal_args").max_height(150.0).show(ui,|ui|{ui.label(RichText::new(serde_json::to_string_pretty(&call.args).unwrap_or_default()).monospace());});
                    ui.horizontal_wrapped(|ui|{
                        if ui.add_enabled(self.ai.tool.is_none()&&self.ai.consent,egui::Button::new("Aprovar esta ação")).clicked(){self.approve_ai_tool(ctx);}
                        if ui.add_enabled(self.ai.tool.is_none(),egui::Button::new("Recusar esta ação")).clicked()
                            && let Some(call)=self.ai.pending.pop_front(){self.ai.finish_result(call,ai::error_result("Operador recusou a ação. Não tente novamente sem solicitação."));ctx.request_repaint();}
                    });
                }
                ui.separator();
                let can_send = !self.ai.busy() && self.ai.consent && !self.ai.config.model.is_empty();
                if self.ai.continuation_pending {
                    if ui.add_enabled(can_send && self.ai.rounds <= 8, egui::Button::new("Retomar resposta"))
                        .on_hover_text("Reenvia os resultados aprovados à API. O provedor pode cobrar pela nova requisição.").clicked() {
                        self.ai_network(ctx, AiRequest::Continue);
                    }
                } else if self.ai.draft_editor(ui, can_send) {
                    let prompt = self.ai.prompt.trim().to_owned();
                    self.ai.token = ai::cancel_token();
                    self.ai.rounds = 0;
                    self.ai_network(ctx, AiRequest::Prompt(prompt));
                }
                }
                if self.ai.network.is_some()||self.ai.tool.is_some() {ui.spinner();ctx.request_repaint_after(Duration::from_millis(100));}
            });
        if !open {
            self.ai.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_search_preserves_ids_and_refreshes_matches_on_replacement() {
        let mut catalog = ModelCatalog::default();
        catalog.replace(vec!["Ágil/Pro-2".into(), "Ágil".into(), "Pro-2".into()]);
        assert_eq!(catalog.matches, [0, 1, 2]);
        catalog.filter = "  PRO-2  ágil  ".into();
        catalog.refilter();
        assert_eq!(catalog.matches, [0]);
        assert_eq!(catalog.ids[0], "Ágil/Pro-2");
        catalog.replace(vec!["Ágil".into()]);
        assert!(catalog.matches.is_empty());
        catalog.filter.clear();
        catalog.refilter();
        assert_eq!(catalog.matches, [0]);
    }

    #[test]
    fn disconnect_forgets_the_catalog_and_editor_history() {
        let ctx = egui::Context::default();
        let mut state = AiState::default();
        state.config.model = "fixture".into();
        state.models.filter = "fix".into();
        state.models.replace(vec!["fixture".into()]);
        state.fill_draft(PROMPT_STARTERS[0].1);
        let ids = [AI_MODEL_ID, AI_FILTER_ID, AI_PROMPT_ID];
        for id in ids {
            egui::text_edit::TextEditState::default().store(&ctx, egui::Id::new(id));
        }
        state.disconnect(&ctx);
        assert!(state.models.ids.is_empty() && state.models.matches.is_empty());
        assert!(state.models.filter.is_empty() && state.config.model.is_empty());
        assert!(state.prompt.is_empty());
        for id in ids {
            assert!(egui::text_edit::TextEditState::load(&ctx, egui::Id::new(id)).is_none());
        }
    }

    #[test]
    fn suggestions_only_fill_empty_idle_drafts_and_never_send() {
        let ctx = egui::Context::default();
        let mut state = AiState::default();
        let first = PROMPT_STARTERS[0].1;
        assert!(state.fill_draft(first));
        assert!(!state.fill_draft(PROMPT_STARTERS[1].1));
        assert_eq!(state.prompt, first);
        assert!(state.blocks_reload());
        assert!(!state.busy() && !state.consent && state.messages.is_empty());
        state.clear_draft(&ctx);
        assert!(state.prompt.is_empty() && !state.blocks_reload());
        state.continuation_pending = true;
        assert!(!state.fill_draft(first));
        state.continuation_pending = false;
        let (_tx, rx) = mpsc::channel();
        state.network = Some(NetworkWait {
            request: AiRequest::Models,
            rx,
        });
        assert!(!state.fill_draft(first));
    }

    #[test]
    fn permissions_default_off_and_unknown_tools_are_never_authorized() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        assert!(!app.ai_tool_allowed("vectra_dev_diagnostics"));
        app.ai.consent = true;
        app.ai.app_tools = true;
        assert!(app.ai_tool_allowed("vectra_dev_diagnostics"));
        for name in [
            "vectra_dev_read",
            "vectra_command",
            "vectra_screen",
            "vectra_upload",
            "vectra_dev_reload",
            "shell",
        ] {
            assert!(!app.ai_tool_allowed(name));
        }
        let (reply, rx) = mpsc::channel();
        app.handle_mcp(
            mcp::Call {
                operation: mcp::Operation::Status,
                cancelled: ai::cancel_token(),
                reply,
            },
            &ctx,
        );
        let status = rx.recv().unwrap().unwrap();
        let state: Value =
            serde_json::from_str(status["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(state["developer_mode"], false);
        assert!(state["mcp_transport"].is_null());
        app.ai.android = true;
        assert!(app.ai_tool_allowed("vectra_command"));
        assert!(!app.ai_tool_allowed("vectra_screen"));
        app.ai.config.key = "secret-test".into();
        assert!(app.ai.blocks_reload());
        let diagnostic = app.diagnostics().to_string();
        assert!(!diagnostic.contains("secret-test"));
        app.ai.disconnect(&ctx);
        assert!(app.ai.config.key.is_empty() && !app.ai.consent && !app.ai.android);
    }
    #[test]
    fn failed_sends_keep_the_draft_and_retry_only_the_approved_result_request() {
        use std::io::{BufRead, BufReader, Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let mut first_continuation = None;
            for round in 0..4 {
                let deadline = Instant::now() + Duration::from_secs(8);
                let mut socket = loop {
                    match listener.accept() {
                        Ok((s, _)) => break s,
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(Instant::now() < deadline);
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        Err(e) => panic!("{e}"),
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(socket.try_clone().unwrap());
                let mut len = 0;
                loop {
                    let mut line = String::new();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
                        len = n.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                let messages = body["messages"].as_array().unwrap();
                assert_eq!(messages.iter().filter(|m| m["role"] == "user").count(), 1);
                let (status, result) = match round {
                    0 => ("500 Internal Server Error", "{}".into()),
                    1 => {
                        let message = json!({"role":"assistant","content":null,"tool_calls":[{"id":"one","type":"function","function":{"name":"vectra_dev_diagnostics","arguments":"{}"}}]});
                        (
                            "200 OK",
                            json!({"choices":[{"message":message}]}).to_string(),
                        )
                    }
                    2 => {
                        assert_eq!(messages.iter().filter(|m| m["role"] == "tool").count(), 1);
                        first_continuation = Some(body);
                        ("500 Internal Server Error", "{}".into())
                    }
                    _ => {
                        assert_eq!(first_continuation.take(), Some(body));
                        let message = json!({"role":"assistant","content":"Ação concluída."});
                        (
                            "200 OK",
                            json!({"choices":[{"message":message}]}).to_string(),
                        )
                    }
                };
                write!(
                    socket,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    result.len(),
                    result
                )
                .unwrap();
            }
        });
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.ai.config = Config::default();
        app.ai.config.base = format!("http://{address}/v1");
        app.ai.config.model = "fixture".into();
        app.ai.consent = true;
        app.ai.app_tools = true;
        app.ai.prompt = "Diagnóstico".into();
        app.ai_network(&ctx, AiRequest::Prompt("Diagnóstico".into()));
        let deadline = Instant::now() + Duration::from_secs(8);
        while app.ai.busy() {
            app.poll_ai(&ctx);
            assert!(Instant::now() < deadline, "{}", app.ai.status);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.ai.messages.is_empty());
        assert_eq!(app.ai.prompt, "Diagnóstico");
        assert!(app.ai.blocks_reload());
        app.ai_network(&ctx, AiRequest::Prompt("Diagnóstico".into()));
        while app.ai.pending.is_empty() {
            app.poll_ai(&ctx);
            assert!(Instant::now() < deadline, "{}", app.ai.status);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.ai.tool.is_none() && app.ai.results.is_empty());
        assert_eq!(app.ai.pending.len(), 1);
        app.approve_ai_tool(&ctx);
        while app.ai.busy() {
            app.poll_ai(&ctx);
            assert!(Instant::now() < deadline, "{}", app.ai.status);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.ai.continuation_pending && app.ai.status.contains("Retome a resposta"));
        assert!(app.ai.tool.is_none() && app.ai.pending.is_empty());
        app.ai_network(&ctx, AiRequest::Continue);
        while app.ai.busy() {
            app.poll_ai(&ctx);
            assert!(Instant::now() < deadline, "{}", app.ai.status);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!app.ai.continuation_pending && app.ai.tool.is_none());
        assert!(
            app.ai
                .display
                .iter()
                .any(|(_, text)| text == "Ação concluída.")
        );
        server.join().unwrap();
    }
    #[test]
    fn revoking_a_scope_discards_a_finished_sensitive_result() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.ai.consent = true;
        app.ai.app_tools = true;
        let (tx, rx) = mpsc::channel();
        app.ai.pending.push_back(Proposal {
            id: "other".into(),
            name: "vectra_dev_diagnostics".into(),
            args: json!({}),
            synthetic_id: false,
        });
        assert!(app.ai.busy() && app.ai.blocks_reload());
        app.ai.tool = Some(ToolWait {
            call: Proposal {
                id: "one".into(),
                name: "vectra_overview".into(),
                args: json!({}),
                synthetic_id: false,
            },
            rx,
            since: Instant::now(),
            timeout: Duration::from_secs(25),
            generation: None,
        });
        tx.send(Ok(json!({"private":"sensitive-fixture"}))).unwrap();
        app.poll_ai(&ctx);
        assert!(
            !app.ai.results[0]
                .1
                .to_string()
                .contains("sensitive-fixture")
        );
        assert_eq!(app.ai.results[0].1["isError"], true);
        assert!(app.ai.busy());
        app.ai.pending.clear();
        app.ai.results.clear();
        app.ai.continuation_pending = true;
        assert!(!app.ai.busy() && app.ai.blocks_reload());

        app.ai.note("assistente", "Manter prévia");
        assert!(app.ai.bound_history(None, 2, true));
        app.ai.messages = vec![json!({"role":"user","content":"fixture"}); 63];
        assert!(!app.ai.bound_history(None, 2, true));
        assert!(app.ai.messages.is_empty() && !app.ai.consent && app.ai.display.len() == 1);

        app.ai.messages = vec![json!({"role":"user","content":"fixture"}); 65];
        assert!(!app.ai.bound_history(None, 0, false));
        assert!(app.ai.messages.is_empty() && !app.ai.consent && app.ai.display.is_empty());

        app.ai.config.key = "sk-fixture-secret".into();
        ctx.memory_mut(|mem| {
            mem.data.insert_temp(
                egui::Id::new(AI_KEY_ID),
                egui::text_edit::TextEditState::default(),
            );
        });
        app.ai.disconnect(&ctx);
        assert!(app.ai.config.key.is_empty());
        assert!(!app.ai.blocks_reload());
        assert!(ctx.memory(|mem| {
            mem.data
                .get_temp::<egui::text_edit::TextEditState>(egui::Id::new(AI_KEY_ID))
                .is_none()
        }));
    }

    #[test]
    fn ending_android_session_and_sync_reject_reset_ai_wait_state() {
        let ctx = egui::Context::default();
        let tools = Tools {
            adb: None,
            scrcpy: None,
        };
        let mut app = VectraApp::create(&ctx, Bridge::with_tools(tools.clone()), tools);
        app.ai.consent = true;
        app.ai.android = true;
        app.ai.messages.push(json!({"role":"user","content":"olá"}));
        app.ai.pending.push_back(Proposal {
            id: "end".into(),
            name: "vectra_end_session".into(),
            args: json!({}),
            synthetic_id: false,
        });
        app.approve_ai_tool(&ctx);
        assert!(app.ai.tool.is_none());
        assert_eq!(app.ai.results.len(), 1);
        assert_eq!(app.ai.results[0].1["isError"], true);

        app.ai.prompt = "rascunho da sessão".into();
        app.command = "texto exemplo".into();
        app.reset_session_ui(&ctx);
        assert!(app.ai.prompt.is_empty() && app.command.is_empty());
        assert!(
            app.ai.messages.is_empty()
                && app.ai.results.is_empty()
                && !app.ai.consent
                && !app.ai.android
                && !app.ai.blocks_reload()
        );
    }
}
