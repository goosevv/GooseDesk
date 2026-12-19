//! Local list-to-branch dialog. No AI patch, export, or external communication.
use crate::{
    App, Icon, Lang, W, Workspace, api, canvas, node_menu, put_setting, setting, trap_tab,
};
use gloo_net::http::Request;
use goosedesk_core::branch_recipe::{BranchRecipe, InsertRecipe, ListError, parse_list};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use wasm_bindgen_futures::spawn_local;

#[derive(Clone)]
pub(crate) struct ListTarget {
    project: String,
    tree: String,
    parent: String,
    title: String,
    revision: u64,
    trigger: String,
}

#[derive(Deserialize)]
pub(crate) struct InsertedRecipe {
    workspace: Workspace,
    inserted_ids: Vec<String>,
}

impl InsertedRecipe {
    pub(crate) fn first_inserted(&self) -> Option<&str> {
        self.inserted_ids.first().map(String::as_str)
    }
}

#[derive(Deserialize, Serialize)]
struct LayoutUndo {
    revision: u64,
    project: String,
    tree: String,
    inserted_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_unfolded: Option<String>,
}
const UNDO_KEY: &str = "goosedesk.branch-recipe-undo";

pub(crate) async fn send(request: &InsertRecipe) -> Result<InsertedRecipe, api::Error> {
    api::decode(
        Request::post("/api/branch-recipe/insert")
            .json(request)
            .map_err(api::net)?
            .send()
            .await
            .map_err(api::net)?,
    )
    .await
}

pub(crate) fn finish(a: App, request: &InsertRecipe, inserted: InsertedRecipe) {
    let folded_before = a.folded.get_untracked();
    let auto_unfolded = request
        .parent_id
        .as_ref()
        .filter(|parent| {
            a.ids() == (request.project_id.clone(), request.tree_id.clone())
                && folded_before.contains(parent)
        })
        .cloned();
    let mut folded_after = folded_before.clone();
    if let Some(parent) = &auto_unfolded {
        folded_after.retain(|id| id != parent);
        a.folded.set(folded_after.clone());
    }
    let good_layout = a.ws.with_untracked(|ws| {
        let Some(before) = ws
            .as_ref()
            .and_then(|w| w.tree(&request.project_id, &request.tree_id))
        else {
            return false;
        };
        let Some(after) = inserted
            .workspace
            .tree(&request.project_id, &request.tree_id)
        else {
            return false;
        };
        canvas::branch_placement::preserve(
            before,
            after,
            &folded_before,
            &folded_after,
            &inserted.inserted_ids,
        )
    });
    if let Ok(value) = serde_json::to_string(&LayoutUndo {
        revision: inserted.workspace.revision,
        project: request.project_id.clone(),
        tree: request.tree_id.clone(),
        inserted_ids: inserted.inserted_ids,
        auto_unfolded,
    }) {
        put_setting(UNDO_KEY, &value);
    }
    // Successful insertion always records the previous workspace in the same
    // SQLite transaction. The shortcut can run immediately after the dialog
    // closes, even while the read of current Undo availability is in flight.
    a.undo_runtime.get_value().state.set(Some(api::UndoState {
        revision: inserted.workspace.revision,
        available: true,
    }));
    a.receive(inserted.workspace);
    a.notify(W::Saved);
    if !good_layout {
        a.error.set(
            msg(
                a.lang.get_untracked(),
                "Карточки добавлены, но не все позиции удалось сохранить.",
                "Картки додано, але не всі позиції вдалося зберегти.",
                "Cards were added, but not all positions could be saved.",
            )
            .into(),
        );
    }
    if a.ai.get_untracked() && a.tab.get_untracked() != "patch" {
        a.refresh_ai();
    }
}

pub(crate) fn before_undo(a: App, old_revision: u64, restored: &Workspace) {
    let Some(undo) = setting(UNDO_KEY).and_then(|s| serde_json::from_str::<LayoutUndo>(&s).ok())
    else {
        return;
    };
    if undo.revision != old_revision || undo.inserted_ids.is_empty() {
        return;
    }
    let folded = a.folded.get_untracked();
    a.ws.with_untracked(|current| {
        let Some(before) = current
            .as_ref()
            .and_then(|w| w.tree(&undo.project, &undo.tree))
        else {
            return;
        };
        let Some(after) = restored.tree(&undo.project, &undo.tree) else {
            return;
        };
        if undo.inserted_ids.iter().all(|id| {
            before.nodes.iter().any(|n| &n.id == id) && !after.nodes.iter().any(|n| &n.id == id)
        }) {
            let mut folded_after = folded.clone();
            if a.ids() == (undo.project.clone(), undo.tree.clone())
                && let Some(parent) = undo.auto_unfolded.as_ref()
                && after.nodes.iter().any(|node| &node.id == parent)
                && !folded_after.contains(parent)
            {
                folded_after.push(parent.clone());
                a.folded.set(folded_after.clone());
            }
            canvas::branch_placement::preserve(before, after, &folded, &folded_after, &[]);
        }
    });
    put_setting(UNDO_KEY, "");
}

fn msg(lang: Lang, ru: &'static str, uk: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::Uk => uk,
        Lang::En => en,
    }
}

pub(crate) fn label(lang: Lang) -> &'static str {
    msg(
        lang,
        "Ветка из списка",
        "Гілка зі списку",
        "Branch from list",
    )
}

pub(crate) fn open(a: App, parent: String, trigger: String) {
    if a.busy.get_untracked() || a.preview.get_untracked().is_some() {
        return;
    }
    let (project, tree) = a.ids();
    let Some((revision, title)) = a.ws.with_untracked(|ws| {
        let w = ws.as_ref()?;
        let n = w
            .tree(&project, &tree)?
            .nodes
            .iter()
            .find(|n| n.id == parent)?;
        Some((w.revision, n.title.clone()))
    }) else {
        return;
    };
    a.branch_list.set(Some(ListTarget {
        project,
        tree,
        parent,
        title,
        revision,
        trigger,
    }));
    node_menu::focus_id("branch-list-input".to_owned());
}

fn close(a: App) {
    if let Some(target) = a.branch_list.get_untracked() {
        a.branch_list.set(None);
        node_menu::focus_id(target.trigger);
    }
}

fn error_text(lang: Lang, err: ListError) -> String {
    let line = |at| format!("{} {at}: ", msg(lang, "Строка", "Рядок", "Line"));
    match err {
        ListError::Empty => String::new(),
        ListError::TooLarge => msg(
            lang,
            "Список слишком большой (до 64 КиБ).",
            "Список завеликий (до 64 КіБ).",
            "The list is too large (64 KiB limit).",
        )
        .into(),
        ListError::TooMany => msg(
            lang,
            "За раз можно добавить до 100 карточек.",
            "За раз можна додати до 100 карток.",
            "Add up to 100 cards at a time.",
        )
        .into(),
        ListError::TooDeep(n) => {
            line(n)
                + msg(
                    lang,
                    "максимум 12 уровней.",
                    "щонайбільше 12 рівнів.",
                    "12 nesting levels maximum.",
                )
        }
        ListError::Indentation(n) => {
            line(n)
                + msg(
                    lang,
                    "верните отступ к одному из предыдущих уровней.",
                    "поверніть відступ до одного з попередніх рівнів.",
                    "return the indentation to an earlier level.",
                )
        }
        ListError::Title(n) => {
            line(n)
                + msg(
                    lang,
                    "нужно название от 1 до 160 символов.",
                    "потрібна назва від 1 до 160 символів.",
                    "enter a title of 1 to 160 characters.",
                )
        }
    }
}

#[component]
pub(crate) fn BranchListDialog(a: App) -> impl IntoView {
    let input = RwSignal::new(String::new());
    let parsed = Memo::new(move |_| input.with(|s| parse_list(s)));
    let in_dialog = RwSignal::new(None::<String>);
    let stale = RwSignal::new(false);
    let gone = RwSignal::new(false);
    let commit = move |recipe: BranchRecipe| {
        let Some(target) = a.branch_list.get_untracked() else {
            return;
        };
        if stale.get_untracked()
            || gone.get_untracked()
            || a.preview.get_untracked().is_some()
            || !a.begin()
        {
            return;
        }
        in_dialog.set(None);
        let request = InsertRecipe {
            base_revision: target.revision,
            project_id: target.project,
            tree_id: target.tree,
            parent_id: Some(target.parent),
            recipe,
        };
        spawn_local(async move {
            match send(&request).await {
                Ok(inserted) => {
                    finish(a, &request, inserted);
                    close(a);
                }
                Err(error) if error.status == Some(409) => stale.set(true),
                Err(error) if error.status == Some(404) => gone.set(true),
                Err(error) => in_dialog.set(Some(error.detail)),
            }
            a.busy.set(false);
        });
    };
    let reload = move || {
        let Some(target) = a.branch_list.get_untracked() else {
            return;
        };
        if !a.begin() {
            return;
        }
        in_dialog.set(None);
        spawn_local(async move {
            match api::load().await {
                Ok(ws) => {
                    if let Some(title) = ws
                        .tree(&target.project, &target.tree)
                        .and_then(|t| t.nodes.iter().find(|n| n.id == target.parent))
                        .map(|n| n.title.clone())
                    {
                        a.branch_list.set(Some(ListTarget {
                            revision: ws.revision,
                            title,
                            ..target
                        }));
                        stale.set(false);
                        node_menu::focus_id("branch-list-input".to_owned());
                    } else {
                        gone.set(true);
                        stale.set(false);
                        node_menu::focus_id("branch-list-cancel".to_owned());
                    }
                    a.receive(ws);
                }
                Err(error) => in_dialog.set(Some(error.detail)),
            }
            a.busy.set(false);
        });
    };
    view! {
        <div class="modal-backdrop" on:click=move|e: web_sys::MouseEvent|{
            if e.target() == e.current_target() && !a.busy.get_untracked() && input.with_untracked(String::is_empty) {close(a);}
        }>
            <section class="modal branch-list" role="dialog" aria-modal="true" aria-labelledby="branch-list-title"
                on:keydown=move|e:web_sys::KeyboardEvent| match e.key().as_str() {
                    "Tab" => trap_tab(e),
                    "Escape" if !a.busy.get_untracked() => { e.prevent_default(); e.stop_propagation(); close(a); },
                    _ => (),
                }>
                <div class="modal-top"><h2 id="branch-list-title">{move||label(a.lang.get())}</h2></div>
                <p class="branch-list-target">{move||msg(a.lang.get(),"Добавить под карточкой","Додати під карткою","Add under card")}<strong>{move||a.branch_list.with(|t| t.as_ref().map(|t|t.title.clone()))}</strong></p>
                <form on:submit=move|event:web_sys::SubmitEvent| {
                    event.prevent_default();
                    if let Ok(recipe) = parsed.get_untracked() { commit(recipe); }
                }>
                    <div class="branch-list-grid">
                        <div>
                            <label class="field" for="branch-list-input">
                                <span>{move||msg(a.lang.get(),"Текст списка","Текст списку","List text")}</span>
                                <textarea id="branch-list-input" rows="7" wrap="off" spellcheck="false" aria-describedby="branch-list-help"
                                    disabled=move||a.busy.get()||gone.get()
                                    on:input=move|e| {input.set(event_target_value(&e));in_dialog.set(None);}
                                    placeholder=move||msg(a.lang.get(), "Сборка\n  Проверить обновление\n  Проверить запуск\nПубликация", "Збірка\n  Перевірити оновлення\n  Перевірити запуск\nПублікація", "Build\n  Test the updater\n  Test startup\nPublish")></textarea>
                            </label>
                            <p class="branch-list-hint" id="branch-list-help">{move||msg(a.lang.get(),"Строка = карточка. Отступ = подзадача. Поддерживаются Markdown-списки. Все карточки добавятся в статусе «В планах».","Рядок = картка. Відступ = підзавдання. Підтримуються списки Markdown. Усі картки буде додано зі статусом «У планах».","One card per line. Indent for subtasks. Markdown lists work too. Every new card starts as Planned.")}</p>
                        </div>
                        <div class="branch-list-preview">
                            <h3>{move||a.s(W::Preview)}</h3>
                            {move||match parsed.get() {
                                Ok(recipe) => {
                                    let depths = recipe.validate().unwrap_or_default();
                                    let count = recipe.nodes.len();
                                    view! {
                                        <p class="branch-list-count" aria-live="polite">{move||msg(a.lang.get(),"Карточек:","Карток:","Cards:")} " " {count}</p>
                                        <ul class="branch-list-items" aria-label=move||a.s(W::Preview)>
                                            {recipe.nodes.into_iter().zip(depths).map(|(row,depth)|view!{
                                                <li style=format!("--branch-indent:{}",depth) data-depth=depth>
                                                    <Icon name=if depth==0 {"plus"} else {"git-branch"}/><span>{row.title}</span>
                                                </li>
                                            }).collect_view()}
                                        </ul>
                                    }.into_any()
                                },
                                Err(ListError::Empty) => view!{<p class="branch-list-hint">{move||msg(a.lang.get(),"Вставьте список, чтобы увидеть структуру.","Вставте список, щоб побачити структуру.","Paste a list to see the structure here.")}</p>}.into_any(),
                                Err(error) => view!{<p class="branch-list-error" role="alert">{move||error_text(a.lang.get(),error)}</p>}.into_any(),
                            }}
                        </div>
                    </div>
                    <Show when=move||stale.get()><p class="branch-list-error" role="alert">{move||msg(a.lang.get(),"Карта изменилась. Обновите данные и проверьте список ещё раз.","Карта змінилася. Оновіть дані й перевірте список ще раз.","The map changed. Reload and review the list again.")}</p></Show>
                    <Show when=move||gone.get()><p class="branch-list-error" role="alert">{move||msg(a.lang.get(),"Этой карточки больше нет на карте. Ничего не добавлено.","Цієї картки більше немає на карті. Нічого не додано.","That card is no longer on the map. Nothing was added.")}</p></Show>
                    {move||in_dialog.get().map(|error|view!{<p class="branch-list-error" role="alert">{move||a.s(W::Failed)} {error}</p>})}
                    <div class="modal-actions">
                        <button id="branch-list-cancel" type="button" class="secondary" disabled=move||a.busy.get() on:click=move|_|close(a)>{move||a.s(W::Cancel)}</button>
                        <Show when=move||stale.get()><button type="button" class="primary" disabled=move||a.busy.get() on:click=move|_|reload()>{move||a.s(W::TransferReload)}</button></Show>
                        <Show when=move||!stale.get() && !gone.get()><button type="submit" id="branch-list-insert" class="primary" disabled=move||a.busy.get()||parsed.with(Result::is_err)><Icon name="plus"/>{move||msg(a.lang.get(),"Добавить карточки","Додати картки","Add cards")}</button></Show>
                    </div>
                </form>
            </section>
        </div>
    }
}
