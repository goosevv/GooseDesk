'use strict';
const words = {
  ru: { heading: 'Задача для Codex',folder:'Папка проекта',pick:'Выбрать папку',session:'Сессия',prompt:'Точный текст задачи',privacy:'Codex может передать этот текст и контекст репозитория своему провайдеру. Не включай пароли, ключи и личные данные.',locked:'Пробная сборка: модели демонстрационные. Настоящий Codex не запускается.',approve:'Проверить перед запуском',confirmTitle:'Запустить эту задачу?',permission:'GooseDesk не делает коммиты и не отправляет изменения.',cancel:'Отмена',start:'Подтвердить и запустить',fresh:'Новая задача',resume:'Продолжить сессию',changed:'Данные изменились. Закрой и открой окно заново.',unsupported:'Выбери корневую папку Git-проекта на локальном диске. Сетевые папки, ссылки и связанные worktree пока не поддерживаются.',unknown:'Окно Codex сейчас недоступно.' },
  uk: { heading: 'Завдання для Codex',folder:'Папка проєкту',pick:'Вибрати папку',session:'Сесія',prompt:'Точний текст завдання',privacy:'Codex може передати цей текст і контекст репозиторію своєму провайдеру. Не додавай паролі, ключі й особисті дані.',locked:'Тестова збірка: моделі демонстраційні. Справжній Codex не запускається.',approve:'Перевірити перед запуском',confirmTitle:'Запустити це завдання?',permission:'GooseDesk не створює коміти й не надсилає зміни.',cancel:'Скасувати',start:'Підтвердити й запустити',fresh:'Нове завдання',resume:'Продовжити сесію',changed:'Дані змінилися. Закрий і відкрий вікно знову.',unsupported:'Вибери кореневу папку Git-проєкту на локальному диску. Мережеві папки, посилання й пов’язані worktree поки не підтримуються.',unknown:'Вікно Codex зараз недоступне.' },
  en: { heading: 'Review a Codex task',folder:'Project folder',pick:'Choose folder',session:'Session',prompt:'Exact task prompt',privacy:'Codex may send this text and repository context to its provider. Remove passwords, secrets and personal data before running.',locked:'Preview: model choices are examples. This build never launches the real Codex.',approve:'Review before start',confirmTitle:'Run this exact task?',permission:'GooseDesk does not commit or push changes.',cancel:'Cancel',start:'Confirm and start',fresh:'New task',resume:'Resume session',changed:'The data changed. Close and reopen the review.',unsupported:'Choose a Git project root on a local drive. Network folders, links and linked worktrees are not supported yet.',unknown:'The Codex review is not available.' }
};
const modelWords = {
  ru: {model:'Модель для этой задачи',settings:'Настройки Codex',defaultModel:'Модель по умолчанию',saveDefault:'Сохранить',cli:'Настройки Codex CLI',noModels:'Список доступных моделей не подтверждён. Можно оставить настройки Codex CLI.',taskHint:'Выбор действует только для этой задачи.',resumeHint:'Модель сохранена в сессии.',unavailable:'Эта модель сейчас недоступна. Выбери доступную для новой задачи.',saved:'Сохранённая модель сейчас не подтверждена. Выбери доступную или сбрось до настроек CLI.',confirmModel:'Модель'},
  uk: {model:'Модель для цього завдання',settings:'Налаштування Codex',defaultModel:'Модель за замовчуванням',saveDefault:'Зберегти',cli:'Налаштування Codex CLI',noModels:'Список доступних моделей не підтверджено. Можна залишити налаштування Codex CLI.',taskHint:'Вибір діє лише для цього завдання.',resumeHint:'Модель збережено в сесії.',unavailable:'Ця модель зараз недоступна. Вибери доступну для нового завдання.',saved:'Збережену модель зараз не підтверджено. Вибери доступну або скинь до налаштувань CLI.',confirmModel:'Модель'},
  en: {model:'Model for this task',settings:'Codex settings',defaultModel:'Default model',saveDefault:'Save default',cli:'Codex CLI settings',noModels:'No verified model inventory. You can keep the Codex CLI settings.',taskHint:'This choice applies only to the current task.',resumeHint:'This model belongs to the saved session.',unavailable:'This model is not available. Choose an available model for a new task.',saved:'The saved model is not currently verified. Choose an available model or reset to the CLI settings.',confirmModel:'Model'}
};
const stateWords = {
    ru: {busy:'Другая задача Codex ещё работает.',stop:'Остановить задачу',starting:'Подготовка запуска…',running:'Codex работает…',completed:'Задача завершена.',failed:'Задача не завершилась.',cancelled:'Задача остановлена.',timed_out:'Задача остановлена по лимиту времени.',output_limit:'Задача остановлена по лимиту вывода.'},
    uk: {busy:'Інше завдання Codex ще виконується.',stop:'Зупинити завдання',starting:'Підготовка запуску…',running:'Codex працює…',completed:'Завдання завершено.',failed:'Не вдалося завершити завдання.',cancelled:'Завдання зупинено.',timed_out:'Завдання зупинено за лімітом часу.',output_limit:'Завдання зупинено за лімітом виводу.'},
    en: {busy:'Another Codex task is still running.',stop:'Stop task',starting:'Starting…',running:'Codex is running…',completed:'Task complete.',failed:'The task did not complete.',cancelled:'Task stopped.',timed_out:'Task stopped at the time limit.',output_limit:'Task stopped at the output limit.'}
};
const by = id => document.getElementById(id);
const invoke = (command, payload = {}) => window.__TAURI_INTERNALS__.invoke(command,payload);
let details, t = {...words.en,...modelWords.en}, token, timer, override, defaultDraft;
let picking = false, savingModel = false, preparing = false;
function notice(e) {
  const error = by('error');
  error.hidden = false;
  error.textContent = ({review_changed:t.changed,unsupported_folder:t.unsupported,runner_unavailable:t.locked,model_unavailable:t.unavailable,invalid_model:t.unavailable})[String(e)] || t.unknown;
}
function resumedJob() {
  return details.previous.find(job => job.id === by('session').value);
}
function modelLabel(value) { return value || t.cli; }
function renderModels() {
  const list = details.models;
  const previous = resumedJob();
  const defaults = by('default-model');
  const task = by('model');
  if (defaultDraft && !list.includes(defaultDraft)) defaultDraft = undefined;
  defaults.replaceChildren(new Option(t.cli,''));
  for (const id of list) defaults.append(new Option(id,id));
  const stored = details.default_model || '';
  defaults.value = defaultDraft ?? (list.includes(stored) ? stored : '');
  defaults.disabled = details.busy || savingModel;
  by('save-default').disabled = details.busy || savingModel || defaults.value === stored;
  by('default-model-hint').textContent =
    stored && !list.includes(stored) ? t.saved : list.length ? '' : t.noModels;

  if (previous) {
    const id = previous.model || '';
    task.replaceChildren(new Option(modelLabel(id),id));
    task.disabled = true;
    by('model-hint').textContent = id && !list.includes(id) ? t.unavailable : t.resumeHint;
  } else {
    if (override && !list.includes(override)) override = undefined;
    task.replaceChildren(new Option(t.cli,''));
    for (const id of list) task.append(new Option(id,id));
    task.value = override ?? (list.includes(stored) ? stored : '');
    task.disabled = details.busy || savingModel || !list.length;
    by('model-hint').textContent = list.length ? t.taskHint : t.noModels;
  }
}
function renderStatus(value) {
  const local = stateWords[value.lang] || stateWords.en;
  const previous = resumedJob();
  by('approve').disabled = !value.run_enabled || !value.folder || value.folder_invalid
    || value.busy || preparing || savingModel || !!(previous?.model && !value.models.includes(previous.model));
  by('pick').disabled = picking || value.busy;
  by('halt').textContent = local.stop;
  by('halt').hidden = !value.active_for_card;
  by('status').textContent = value.busy && !value.active_for_card ? local.busy : local[value.recent] || '';
  if (value.busy && !timer) {
    timer = setInterval(async()=>{
      try {
        const state=await invoke('codex_review');
        if(!state.busy){clearInterval(timer);timer=undefined;}
        const changed=details.card.revision!==state.card.revision;
        if(!changed) render(state,false);
        else {renderStatus(state);notice('review_changed');by('approve').disabled=true;}
      }catch(e){clearInterval(timer);timer=undefined;notice(e);}
    },850);
  }
}
function render(value, initial) {
  details = value;
  t = {...(words[details.lang] || words.en), ...(modelWords[details.lang] || modelWords.en)};
  document.documentElement.lang = words[details.lang] ? details.lang : 'en';
  document.documentElement.classList.toggle('dark',details.dark);
  document.querySelectorAll('[data-word]').forEach(item => item.textContent = t[item.dataset.word]);
  by('breadcrumb').textContent = [details.card.project,details.card.tree,details.card.title].join(' › ');
  by('project-folder').textContent = details.folder || '—';
  if (initial) by('prompt').value = details.card.prompt;
  const session = by('session');
  const before = session.value;
  session.replaceChildren(new Option(t.fresh,''));
  for (const job of details.previous) session.append(new Option(`${t.resume}: ${job.session}`,job.id));
  if ([...session.options].some(option => option.value === before)) session.value=before;
  renderModels();
  renderStatus(details);
  by('lock').hidden = details.run_enabled;
  by('form').hidden = false;
  by('error').hidden = true;
  if (details.folder_invalid) notice('unsupported_folder');
}
by('pick').addEventListener('click',async () => {
  picking=true;by('pick').disabled=true;
  try {
    const fresh=await invoke('codex_pick_folder');
    if(fresh.card.revision!==details.card.revision) {notice('review_changed');return;}
    render(fresh,false);
  }
  catch(e) { notice(e); }
  finally { picking=false;by('pick').disabled=details.busy; }
});
by('session').addEventListener('change',()=>{renderModels();renderStatus(details);});
by('model').addEventListener('change',()=>{if(!resumedJob()) override=by('model').value;});
by('default-model').addEventListener('change',()=>{defaultDraft=by('default-model').value;renderModels();});
by('save-default').addEventListener('click',async()=>{
  if (by('save-default').disabled) return;
  const model = by('default-model').value || null;
  savingModel = true;
  renderModels();renderStatus(details);
  try {
    const next = await invoke('codex_set_default_model',{model});
    if (next.card.revision !== details.card.revision) { notice('review_changed');by('approve').disabled=true;return; }
    defaultDraft = undefined;
    render(next,false);
  } catch (e) { notice(e); }
  finally {savingModel=false;renderModels();if (!by('error').hidden && by('error').textContent===t.changed) by('approve').disabled=true; else renderStatus(details);}
});
by('approve').addEventListener('click',async () => {
  if (!details?.run_enabled || by('approve').disabled) return;
  preparing=true;renderStatus(details);
  try {
    const session=by('session');
    const text=by('prompt').value;
    const mode=session.selectedOptions[0].text;
    const folder=details.folder;
    const previous_job=session.value||null;
    const model=previous_job ? null : by('model').value || null;
    const reviewed=await invoke('codex_prepare',{draft:{revision:details.card.revision,prompt:text,previous_job,model}});
    token=reviewed.ticket;
    by('confirm-folder').textContent=folder;
    by('confirm-mode').textContent=mode;
    by('confirm-model').textContent=`${t.confirmModel}: ${modelLabel(reviewed.model)}`;
    by('confirm-prompt').textContent=text;
    by('confirmation').showModal();
  } catch(e) { notice(e); }
  finally {preparing=false;renderStatus(details);}
});
by('cancel').addEventListener('click',()=>by('confirmation').close());
by('confirmation').addEventListener('close',()=>{
  if(token) {token=undefined;void invoke('codex_cancel',{job:false}).catch(notice);}
});
by('start').addEventListener('click',async()=>{
  const ticket=token;
  token=undefined;
  by('confirmation').close();
  if(!ticket)return;
  try { await invoke('codex_start',{ticket}); render(await invoke('codex_review'),false); }
  catch(e){notice(e);}
});
by('halt').addEventListener('click',async()=>{
  by('halt').disabled=true;
  try {await invoke('codex_cancel',{job:true});render(await invoke('codex_review'),false);}
  catch(e){notice(e);}
  finally {by('halt').disabled=false;}
});
Promise.resolve().then(()=>invoke('codex_review')).then(value=>render(value,true)).catch(notice);
