'use strict';

const words = {
  ru: {
    model:'Модель для этой задачи', modelDefault:'По умолчанию в GooseDesk', cliModel:'Настройки Codex CLI', modelUnknown:'Нет подтверждённого списка моделей; будет использован выбор Codex CLI.', modelInvalid:'Модель недоступна. Обновите подключение и выберите модель заново.',
    heading:'Подготовить задачу для Codex', folder:'Корень Git-проекта', pick:'Выбрать папку', cli:'Проверенный Codex CLI', refreshCli:'Проверить подключение',
    prompt:'Точный текст задачи', privacy:'Когда вы отправите задачу, Codex может передать этот текст и данные проекта своему провайдеру. Удалите пароли, ключи и личные данные.',
    locked:'Запуск недоступен: сначала подключите официальный CLI в настройках GooseDesk. Текст всё ещё можно скопировать в Codex вручную.',
    ready:'Подтверждение откроет новое окно Codex. Отправить текст можно только в самом Codex.',
    select:'Выделить текст для копирования', selected:'Текст выделен. Нажмите Ctrl+C.',
    approve:'Проверить перед открытием Codex', confirmTitle:'Открыть Codex в этой папке?',
    permission:'Откроется отдельный терминал в режиме чтения. GooseDesk не отправит задачу автоматически. В этом окне повышение доступа отключено.',
    cancel:'Отмена', start:'Подтвердить и открыть терминал', handoffTitle:'Терминал Codex открыт',
    manual:'Скопируйте проверенный текст, вставьте его в Codex и отправьте сами. Запросы разрешений появятся в самом Codex.', reviewed:'Проверенный текст',
    changed:'Карточка или папка изменилась. Откройте окно из карточки заново.', unsupported:'Выберите корень Git-проекта на локальном диске, без сетевой папки, ссылки или worktree.',
    cliError:'Папка не совпадает с проверенной поставкой Codex CLI для Windows x64.', cliInside:'Codex CLI и Git-проект должны находиться в разных, не вложенных друг в друга папках.',
    launchFailed:'Не удалось открыть терминал. Текст не отправлен.', unknown:'Окно Codex сейчас недоступно.'
  },
  uk: {
    model:'Модель для цього завдання', modelDefault:'Типова в GooseDesk', cliModel:'Налаштування Codex CLI', modelUnknown:'Немає перевіреного списку моделей; буде використано вибір Codex CLI.', modelInvalid:'Модель недоступна. Перевірте підключення й виберіть модель знову.',
    heading:'Підготувати завдання для Codex', folder:'Корінь Git-проєкту', pick:'Вибрати папку', cli:'Перевірений Codex CLI', refreshCli:'Перевірити підключення',
    prompt:'Точний текст завдання', privacy:'Коли ви надішлете завдання, Codex може передати цей текст і дані проєкту своєму постачальнику. Видаліть паролі, ключі й особисті дані.',
    locked:'Запуск недоступний: спочатку підключіть офіційний CLI в налаштуваннях GooseDesk. Текст усе ще можна скопіювати в Codex вручну.',
    ready:'Підтвердження відкриє нове вікно Codex. Надіслати текст можна лише в самому Codex.',
    select:'Виділити текст для копіювання', selected:'Текст виділено. Натисніть Ctrl+C.',
    approve:'Перевірити перед відкриттям Codex', confirmTitle:'Відкрити Codex у цій папці?',
    permission:'Відкриється окремий термінал у режимі читання. GooseDesk не надсилає завдання автоматично. У цьому вікні підвищення доступу вимкнено.',
    cancel:'Скасувати', start:'Підтвердити й відкрити термінал', handoffTitle:'Термінал Codex відкрито',
    manual:'Скопіюйте перевірений текст, вставте його в Codex і надішліть самі. Запити дозволів з’являться у самому Codex.', reviewed:'Перевірений текст',
    changed:'Картку або папку змінено. Відкрийте вікно з картки знову.', unsupported:'Виберіть корінь Git-проєкту на локальному диску, без мережевої папки, посилання чи worktree.',
    cliError:'Папка не відповідає перевіреній поставці Codex CLI для Windows x64.', cliInside:'Папки Codex CLI та Git-проєкту мають бути окремими й не можуть бути вкладеними.',
    launchFailed:'Не вдалося відкрити термінал. Текст не надіслано.', unknown:'Вікно Codex зараз недоступне.'
  },
  en: {
    model:'Model for this task', modelDefault:'GooseDesk default', cliModel:'Codex CLI settings', modelUnknown:'No verified model inventory; the CLI will choose the model.', modelInvalid:'This model is unavailable. Recheck the connection and choose another model.',
    heading:'Prepare a Codex task', folder:'Git project folder', pick:'Choose folder', cli:'Verified Codex CLI', refreshCli:'Recheck connection',
    prompt:'Exact task prompt', privacy:'When you submit the task, Codex may send this text and repository context to its provider. Remove passwords, keys and personal data.',
    locked:'Opening a terminal is unavailable: the connect the official CLI in GooseDesk settings first. You can still copy the prompt into Codex yourself.',
    ready:'Confirmation opens a fresh Codex terminal. Only Codex can submit the prompt.',
    select:'Select prompt for copying', selected:'Text selected. Press Ctrl+C to copy.',
    approve:'Review before opening Codex', confirmTitle:'Open Codex in this folder?',
    permission:'This opens a separate read-only terminal. GooseDesk does not submit the task. Permission elevation is disabled for this terminal.',
    cancel:'Cancel', start:'Confirm and open terminal', handoffTitle:'Codex terminal opened',
    manual:'Copy the reviewed prompt, paste it into Codex and send it yourself. Codex controls its own approvals.', reviewed:'Reviewed prompt',
    changed:'The card or folder changed. Reopen this review from the card.', unsupported:'Choose the root of a Git repository on a local drive, not a network folder, link or worktree.',
    cliError:'This folder does not match the verified Windows x64 Codex CLI distribution.', cliInside:'Codex CLI and the Git project require separate, non-nested folders.',
    launchFailed:'Could not open the terminal. No text was submitted.', unknown:'The Codex review is unavailable.'
  }
};
const by = id => document.getElementById(id);
const invoke = (command, payload = {}) => window.__TAURI_INTERNALS__.invoke(command,payload);
let state, token, pending, stale = false, t = words.en;

function notice(error) {
  const labels = {
    review_changed:t.changed, missing_card:t.changed, unsupported_folder:t.unsupported,
    runner_unavailable:t.locked, cli_invalid:t.cliError, cli_extra_files:t.cliError,
    cli_missing_files:t.cliError, cli_inside_project:t.cliInside, cli_launch_failed:t.launchFailed,
    invalid_model:t.modelInvalid, model_unavailable:t.modelInvalid
  };
  by('error').textContent = labels[String(error)] || t.unknown;
  by('error').hidden = false;
}
function setButtons() {
  const off = !!pending || stale || state?.busy;
  by('pick').disabled = !!off;
  by('refresh-cli').disabled = !!off;
  by('task-model').disabled = !!off || !state?.models?.length;
  by('approve').disabled = !!off || !state?.run_enabled || !state?.cli || !state?.folder ||
    state.folder_invalid || !by('prompt').value.trim();
}
function render(next, initial = false) {
  if (state && next.card.revision !== state.card.revision) {
    stale = true;
    notice('review_changed');
    setButtons();
    return;
  }
  state = next;
  t = words[state.lang] || words.en;
  document.documentElement.lang = words[state.lang] ? state.lang : 'en';
  document.documentElement.classList.toggle('dark',!!state.dark);
  document.querySelectorAll('[data-word]').forEach(element => element.textContent = t[element.dataset.word]);
  by('breadcrumb').textContent = [state.card.project,state.card.tree,state.card.title].join(' › ');
  by('project-folder').textContent = state.folder || '—';
  by('verified-cli').textContent = state.cli ? `${state.cli_version} · ${state.cli}` : '—';
  by('lock').textContent = state.run_enabled && state.cli ? t.ready : t.locked;
  const model = by('task-model');
  const selected = model.value;
  const models = state.models || [];
  const appDefault = models.includes(state.default_model) ? state.default_model : null;
  model.replaceChildren(new Option(appDefault ? t.modelDefault + ': ' + appDefault : t.cliModel,''));
  if (appDefault) model.append(new Option(t.cliModel,':cli'));
  for (const id of models) model.append(new Option(id,id));
  if (Array.from(model.options).some(option => option.value === selected)) model.value = selected;
  by('model-hint').textContent = models.length ? '' : t.modelUnknown;
  if (initial) by('prompt').value = state.card.prompt;
  by('form').hidden = false;
  by('error').hidden = true;
  setButtons();
  if (state.folder_invalid) notice('unsupported_folder');
}
function selectPrompt(id) {
  by(id).focus();
  by(id).select();
  by('status').textContent = t.selected;
}
async function pick(command) {
  if (pending || stale || !state) return;
  pending = command;
  by('error').hidden = true;
  setButtons();
  try { render(await invoke(command)); }
  catch (e) {
    notice(e);
  } finally {
    pending = undefined;
    setButtons();
  }
}
by('pick').addEventListener('click', () => pick('codex_pick_folder'));
by('refresh-cli').addEventListener('click', () => pick('codex_review'));
window.addEventListener('focus', () => {
  if (state && !by('confirmation').open && !pending && !stale) void pick('codex_review');
});
by('prompt').addEventListener('input', setButtons);
by('select-draft').addEventListener('click', () => selectPrompt('prompt'));
by('select-reviewed').addEventListener('click', () => selectPrompt('reviewed-prompt'));

by('approve').addEventListener('click', async () => {
  if (by('approve').disabled) return;
  pending = 'prepare';
  by('error').hidden = true;
  setButtons();
  try {
    const prompt = by('prompt').value;
    const choice = by('task-model').value;
    const prepared = await invoke('codex_prepare',{draft:{revision:state.card.revision,prompt,previous_job:null,model:choice && choice !== ':cli' ? choice : null,use_cli_model:choice === ':cli'}});
    token = prepared.ticket;
    by('confirm-folder').textContent = state.folder;
    by('confirm-model').textContent = t.model + ': ' + (prepared.model || t.cliModel);
    by('confirm-prompt').textContent = prompt;
    by('confirmation').showModal();
  } catch (e) { notice(e); }
  finally { pending = undefined; setButtons(); }
});
by('cancel').addEventListener('click', () => by('confirmation').close());
by('confirmation').addEventListener('close', () => {
  if (!token) return;
  token = undefined;
  pending = 'cancel';
  setButtons();
  void invoke('codex_cancel',{job:false}).catch(notice).finally(() => { pending = undefined; setButtons(); });
});
by('start').addEventListener('click', async () => {
  const ticket = token;
  token = undefined;
  by('confirmation').close();
  if (!ticket || pending || stale) return;
  pending = 'open';
  by('handoff').hidden = true;
  by('reviewed-prompt').value = '';
  by('status').textContent = '';
  setButtons();
  try {
    const approved = await invoke('codex_start',{ticket});
    if (typeof approved !== 'string' || !approved.trim()) throw 'cli_launch_failed';
    by('reviewed-prompt').value = approved;
    by('handoff').hidden = false;
    selectPrompt('reviewed-prompt');
  } catch (e) { notice(e); }
  finally { pending = undefined; setButtons(); }
});
Promise.resolve().then(() => invoke('codex_review')).then(value => render(value,true)).catch(notice);
