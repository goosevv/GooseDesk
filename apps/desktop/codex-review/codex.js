'use strict';

const words = {
  ru: {
    model:'Модель для этой задачи', modelDefault:'По умолчанию в GooseDesk', cliModel:'Настройки Codex CLI', modelUnknown:'Нет подтверждённого списка моделей; будет использован выбор Codex CLI.', modelInvalid:'Модель недоступна. Обновите подключение и выберите модель заново.',
    heading:'Подготовить задачу для Codex', folder:'Корень Git-проекта', folderGuide:'Выбери локальную папку с исходниками и скрытой папкой .git. Для новой папки сначала выполни в ней git init.', pick:'Выбрать папку', cli:'Проверенный Codex CLI', refreshCli:'Проверить подключение',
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
    heading:'Підготувати завдання для Codex', folder:'Корінь Git-проєкту', folderGuide:'Вибери локальну папку з вихідним кодом і прихованою папкою .git. Для нової папки спочатку виконай у ній git init.', pick:'Вибрати папку', cli:'Перевірений Codex CLI', refreshCli:'Перевірити підключення',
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
    heading:'Prepare a Codex task', folder:'Git project folder', folderGuide:'Choose the local project folder containing .git. For a new folder, run git init in it first.', pick:'Choose folder', cli:'Verified Codex CLI', refreshCli:'Recheck connection',
    prompt:'Exact task prompt', privacy:'When you submit the task, Codex may send this text and repository context to its provider. Remove passwords, keys and personal data.',
    locked:'Opening a terminal is unavailable: connect the official CLI in GooseDesk settings first. You can still copy the prompt into Codex yourself.',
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
const desktop = {
  ru: {
    openIn:'Открыть в', desktopReady:'Новый локальный чат откроется с черновиком. Модель и разрешения выбираются в Codex Desktop.',
    desktopTitle:'Открыть новый чат в Codex Desktop?', desktopPermission:'Папка и проверенный текст будут переданы локальному приложению. Текст останется черновиком, пока вы не нажмёте «Отправить» в Codex.',
    desktopStart:'Открыть черновик в Codex Desktop', desktopSent:'Ссылка передана в Codex Desktop',
    desktopManual:'В Codex Desktop проверьте папку и текст в новом чате, затем нажмите «Отправить». Если поле ввода пустое, вставьте текст ниже.',
    folderOnly:'Проверить открытие без текста', folderPermission:'В Codex Desktop будет передана только папка. Скопируйте текст вручную после открытия чата.',
    folderStart:'Открыть чат без текста', folderSent:'Папка передана в Codex Desktop',
    folderManual:'В новом чате Codex Desktop вставьте проверенный текст ниже и отправьте его сами.',
    tooLong:'Текст слишком длинный для ссылки Codex Desktop. Можно сократить его или открыть чат с папкой и вставить текст вручную.',
    desktopUnavailable:'Windows не нашла обработчик Codex Desktop. Установите или обновите приложение ChatGPT. Текст можно скопировать вручную.',
    desktopFailed:'Windows не смогла открыть Codex Desktop. Задача не отправлена.',
    desktopPath:'Codex Desktop не может открыть эту папку. Выберите другую локальную папку проекта.',
    invalid:'Проверьте текст задачи. Он не должен быть пустым или содержать недопустимые символы.'
  },
  uk: {
    openIn:'Відкрити в', desktopReady:'Новий локальний чат відкриється з чернеткою. Модель і дозволи вибираються в Codex Desktop.',
    desktopTitle:'Відкрити новий чат у Codex Desktop?', desktopPermission:'Папку й перевірений текст буде передано локальному застосунку. Текст залишатиметься чернеткою, доки ви не натиснете «Надіслати» в Codex.',
    desktopStart:'Відкрити чернетку в Codex Desktop', desktopSent:'Посилання передано в Codex Desktop',
    desktopManual:'У Codex Desktop перевірте папку й текст у новому чаті, потім натисніть «Надіслати». Якщо поле вводу порожнє, вставте текст нижче.',
    folderOnly:'Перевірити відкриття без тексту', folderPermission:'У Codex Desktop буде передано лише папку. Скопіюйте текст вручну після відкриття чату.',
    folderStart:'Відкрити чат без тексту', folderSent:'Папку передано в Codex Desktop',
    folderManual:'У новому чаті Codex Desktop вставте перевірений текст нижче й надішліть його самі.',
    tooLong:'Текст задовгий для посилання Codex Desktop. Скоротіть його або відкрийте чат із папкою та вставте текст вручну.',
    desktopUnavailable:'Windows не знайшла обробник Codex Desktop. Установіть або оновіть застосунок ChatGPT. Текст можна скопіювати вручну.',
    desktopFailed:'Windows не змогла відкрити Codex Desktop. Завдання не надіслано.',
    desktopPath:'Codex Desktop не може відкрити цю папку. Виберіть іншу локальну папку проєкту.',
    invalid:'Перевірте текст завдання. Він не має бути порожнім або містити неприпустимі символи.'
  },
  en: {
    openIn:'Open in', desktopReady:'A new local chat opens with a draft. Choose the model and permissions in Codex Desktop.',
    desktopTitle:'Open a new chat in Codex Desktop?', desktopPermission:'The folder and reviewed text go to your local app. The text stays a draft until you click Send in Codex.',
    desktopStart:'Open draft in Codex Desktop', desktopSent:'Link handed to Codex Desktop',
    desktopManual:'In Codex Desktop, check the folder and text in the new chat, then click Send. If the composer is empty, paste the text below.',
    folderOnly:'Review opening without text', folderPermission:'Codex Desktop receives only the folder. Copy the draft yourself after the chat opens.',
    folderStart:'Open chat without text', folderSent:'Folder handed to Codex Desktop',
    folderManual:'Paste the reviewed text below into the new Codex Desktop chat and send it yourself.',
    tooLong:'The draft is too long for a Codex Desktop link. Shorten it, or open a chat with the folder and paste the text yourself.',
    desktopUnavailable:'Windows found no Codex Desktop handler. Install or update the ChatGPT app. You can still copy the text yourself.',
    desktopFailed:'Windows could not open Codex Desktop. No task was submitted.',
    desktopPath:'Codex Desktop cannot open this folder. Choose a different local project folder.',
    invalid:'Check the draft. It must not be empty or include unsupported characters.'
  }
};

// Only the trusted native review opener chooses the provider. Never accept a URL,
// target scheme, chat ID or provider name from a card or confirmation payload.
const claudeWords = {
  ru: {
    heading:'Задача для Claude Code', approve:'Проверить перед открытием Claude Code',
    privacy:'После отправки Claude может передать текст задачи и данные проекта своему провайдеру. Уберите пароли, ключи и личные данные.',
    desktopReady:'Claude Desktop откроет вкладку Code и попросит подтвердить папку. Задача останется черновиком.',
    desktopTitle:'Открыть черновик в Claude Code?', desktopPermission:'Ссылка передаст Claude Desktop только выбранную папку и текст ниже. Проверьте их в Claude, затем отправьте задачу сами.',
    desktopStart:'Открыть в Claude Code', desktopSent:'Ссылка передана системе для Claude Code',
    desktopManual:'В Claude Desktop подтвердите папку и проверьте текст во вкладке Code. Если черновик пуст, скопируйте текст ниже. Нажмите «Отправить», когда будете готовы.',
    folderPermission:'В Claude Desktop будет передана только папка. Вставьте полный текст вручную после открытия вкладки Code.',
    folderSent:'Ссылка на папку передана системе для Claude Code', folderManual:'Подтвердите папку во вкладке Code, вставьте проверенный текст и отправьте его сами.',
    tooLong:'Текст не помещается в ссылку. Чтобы не обрезать задачу, откройте только папку и скопируйте полный текст вручную.',
    desktopUnavailable:'Не найдено приложение для ссылки Claude Code. Установите или обновите Claude Desktop либо скопируйте текст вручную.',
    desktopFailed:'Не удалось открыть Claude Code. Задача не отправлена.',desktopPath:'Не удалось передать папку Claude Code. Выберите другую локальную папку.',unknown:'Окно Claude Code сейчас недоступно.'
  },
  uk: {
    heading:'Завдання для Claude Code', approve:'Перевірити перед відкриттям Claude Code',
    privacy:'Після надсилання Claude може передати текст завдання та дані проєкту своєму постачальнику. Вилучіть паролі, ключі й особисті дані.',
    desktopReady:'Claude Desktop відкриє вкладку Code та попросить підтвердити папку. Завдання залишиться чернеткою.',
    desktopTitle:'Відкрити чернетку в Claude Code?', desktopPermission:'Посилання передасть Claude Desktop лише вибрану папку й текст нижче. Перевірте їх у Claude, потім надішліть завдання самі.',
    desktopStart:'Відкрити в Claude Code', desktopSent:'Посилання для Claude Code передано системі',
    desktopManual:'У Claude Desktop підтвердьте папку та перевірте текст на вкладці Code. Якщо чернетка порожня, скопіюйте текст нижче. Натисніть «Надіслати», коли будете готові.',
    folderPermission:'Claude Desktop отримає лише папку. Вставте повний текст вручну після відкриття вкладки Code.',
    folderSent:'Посилання на папку для Claude Code передано системі', folderManual:'Підтвердьте папку на вкладці Code, вставте перевірений текст і надішліть його самі.',
    tooLong:'Текст не вміщується в посилання. Щоб не обрізати завдання, відкрийте лише папку та скопіюйте повний текст вручну.',
    desktopUnavailable:'Не знайдено застосунку для посилання Claude Code. Установіть або оновіть Claude Desktop чи скопіюйте текст вручну.',
    desktopFailed:'Не вдалося відкрити Claude Code. Завдання не надіслано.',desktopPath:'Не вдалося передати папку Claude Code. Виберіть іншу локальну папку.',unknown:'Вікно Claude Code зараз недоступне.'
  },
  en: {
    heading:'Task for Claude Code', approve:'Review before opening Claude Code',
    privacy:'When you send, Claude may share the task and repository context with its model provider. Remove passwords, keys and personal information.',
    desktopReady:'The Code tab in Claude Desktop will ask you to confirm the folder. The task stays an unsent draft.',
    desktopTitle:'Open a draft in Claude Code?', desktopPermission:'The link passes only the chosen folder and the text below to Claude Desktop. Check both in Claude and send the task yourself.',
    desktopStart:'Open in Claude Code', desktopSent:'Claude Code link handed to the operating system',
    desktopManual:'In Claude Desktop, confirm the folder and review the draft in the Code tab. If the composer is empty, paste the text below. Send when ready.',
    folderPermission:'Claude Desktop receives only the folder. Paste the complete text after the Code tab opens.',
    folderSent:'Claude Code folder link handed to the operating system', folderManual:'Confirm the folder in the Code tab, paste the reviewed text and send it yourself.',
    tooLong:'The draft is too long for a link. Open only the folder and copy the complete text manually instead of truncating the task.',
    desktopUnavailable:'No Claude Code link handler was found. Install or update Claude Desktop, or copy the text manually.',
    desktopFailed:'Could not open Claude Code. No task was submitted.',desktopPath:'Could not pass this folder to Claude Code. Choose another local folder.',unknown:'The Claude Code review is unavailable.'
  }
};
const unixWords = {
  ru: {
    desktopUnavailable:'Не найдено официальное приложение Codex Desktop. Установите его или скопируйте текст вручную.',
    desktopFailed:'Не удалось открыть Codex Desktop. Задача не отправлена.',
    macSelected:'Текст выделен. Нажмите ⌘C, чтобы скопировать.',
    folder:'Папка проекта', folderGuide:'Выберите папку проекта на этом компьютере. Создавать Git-репозиторий не обязательно.',
    unsupported:'Не удалось подтвердить папку. Выберите существующую папку проекта на этом компьютере.'
  },
  uk: {
    desktopUnavailable:'Не знайдено офіційного застосунку Codex Desktop. Установіть його або скопіюйте текст вручну.',
    desktopFailed:'Не вдалося відкрити Codex Desktop. Завдання не надіслано.',
    macSelected:'Текст виділено. Натисніть ⌘C, щоб скопіювати.',
    folder:'Папка проєкту', folderGuide:'Виберіть папку проєкту на цьому комп’ютері. Створювати Git-репозиторій не обов’язково.',
    unsupported:'Не вдалося підтвердити папку. Виберіть наявну папку проєкту на цьому комп’ютері.'
  },
  en: {
    desktopUnavailable:'The official Codex Desktop app was not found. Install it, or copy the draft manually.',
    desktopFailed:'Could not open Codex Desktop. No task was submitted.',
    macSelected:'Text selected. Press ⌘C to copy.',
    folder:'Project folder', folderGuide:'Choose the project folder on this computer. A Git repository is not required.',
    unsupported:'Could not validate the folder. Choose an existing project folder on this computer.'
  }
};
const by = id => document.getElementById(id);
const invoke = (command, payload = {}) => window.__TAURI_INTERNALS__.invoke(command,payload);
const targetInputs = document.querySelectorAll('input[name="codex-target"]');
const unix = value => value?.shell === 'macos' || value?.shell === 'linux';
const desktopOnly = () => unix(state) || window.__GOOSEDESK_UNIX_PROVIDER_REVIEW === true || state?.provider === 'claude';
const target = () => desktopOnly() || targetInputs[0].checked ? 'desktop' : 'cli';
let state, confirmed, pending, stale = false, folderOnlyOffered = false, t = {...words.en,...desktop.en};

function notice(error) {
  const labels = {
    review_changed:t.changed, missing_card:t.changed, unsupported_folder:t.unsupported,
    runner_unavailable:t.locked, cli_invalid:t.cliError, cli_extra_files:t.cliError,
    cli_missing_files:t.cliError, cli_inside_project:t.cliInside, cli_launch_failed:t.launchFailed,
    invalid_model:t.modelInvalid, model_unavailable:t.modelInvalid,
    desktop_unavailable:t.desktopUnavailable, desktop_launch_failed:t.desktopFailed,
    desktop_path_invalid:t.desktopPath, desktop_link_too_long:t.tooLong, invalid_input:t.invalid
  };
  const key = typeof error === 'string' ? error : '';
  if (key === 'review_changed' || key === 'missing_card') stale = true;
  by('error').textContent = Object.hasOwn(labels,key) ? labels[key] : t.unknown;
  by('error').hidden = false;
}
function setButtons() {
  const cli = target() === 'cli';
  const off = !!pending || stale || state?.busy;
  const noDraft = !!off || !state?.folder || !!state?.folder_invalid || !by('prompt').value.trim();
  by('cli-options').hidden = !cli;
  const missingApp = !cli && state?.desktop_available === false;
  by('lock').textContent = cli ? (state?.run_enabled && state.cli ? t.ready : t.locked) : (missingApp ? t.desktopUnavailable : t.desktopReady);
  document.querySelector('.target-picker').hidden = desktopOnly();
  targetInputs.forEach(input => { input.disabled = !!off || desktopOnly(); });
  by('pick').disabled = !!off;
  by('refresh-cli').disabled = !!off;
  by('task-model').disabled = !!off || !state?.models?.length;
  by('approve').disabled = noDraft || missingApp || (cli && (!state?.run_enabled || !state?.cli));
  by('folder-only').hidden = cli || !folderOnlyOffered;
  by('folder-only').disabled = noDraft || missingApp || cli || !folderOnlyOffered;
}
function render(next, initial = false) {
  if (state && (next.card.revision !== state.card.revision || next.provider !== state.provider || next.shell !== state.shell)) {
    notice('review_changed');
    setButtons();
    return;
  }
  if (state && state.folder !== next.folder) folderOnlyOffered = false;
  state = next;
  t = {...(words[state.lang] || words.en),...(desktop[state.lang] || desktop.en)};
  const isClaude = state.provider === 'claude';
  if (unix(state)) Object.assign(t,unixWords[state.lang] || unixWords.en);
  if (state.shell === 'macos') t.selected = t.macSelected;

  if (isClaude) Object.assign(t,claudeWords[state.lang] || claudeWords.en);
  const brand = isClaude ? 'Claude Code' : 'Codex';
  document.documentElement.dataset.reviewBrand = brand;
  document.title = 'GooseDesk · '+brand;
  document.querySelector('.eyebrow').textContent = 'GooseDesk / '+brand;
  const caption = document.querySelector('.popup-caption-context');
  if (caption) caption.textContent = brand;
  document.documentElement.lang = Object.hasOwn(words,state.lang) ? state.lang : 'en';
  document.documentElement.classList.toggle('dark',!!state.dark);
  document.querySelectorAll('[data-word]').forEach(element => element.textContent = t[element.dataset.word]);
  by('breadcrumb').textContent = [state.card.project,state.card.tree,state.card.title].join(' › ');
  by('project-folder').textContent = state.folder || '—';
  by('verified-cli').textContent = state.cli ? `${state.cli_version} · ${state.cli}` : '—';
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
  setButtons();
  if (state.folder_invalid) notice('unsupported_folder');
}
function selectPrompt(id) {
  by(id).focus();
  by(id).select();
  by('status').textContent = t.selected;
}
function resetHandoff() {
  by('handoff').hidden = true;
  by('reviewed-prompt').value = '';
  by('status').textContent = '';
}
async function pick(command, quiet = false) {
  if (pending || stale || !state) return;
  pending = command;
  if (!quiet) { by('error').hidden = true; resetHandoff(); }
  setButtons();
  try { render(await invoke(command)); }
  catch (e) { notice(e); }
  finally {
    pending = undefined;
    setButtons();
  }
}
by('pick').addEventListener('click', () => pick('codex_pick_folder'));
by('refresh-cli').addEventListener('click', () => pick('codex_review'));
window.addEventListener('focus', () => {
  if (state && !by('confirmation').open && !pending && !stale) void pick('codex_review',true);
});
targetInputs.forEach(input => input.addEventListener('change', () => {
  folderOnlyOffered = false;
  if (!stale && !state?.folder_invalid) by('error').hidden = true;
  resetHandoff();
  setButtons();
}));
by('prompt').addEventListener('input', () => {
  folderOnlyOffered = false;
  if (!stale && !state?.folder_invalid) by('error').hidden = true;
  setButtons();
});
by('select-draft').addEventListener('click', () => selectPrompt('prompt'));
by('select-reviewed').addEventListener('click', () => selectPrompt('reviewed-prompt'));

async function prepare(folderOnly = false) {
  if (by(folderOnly ? 'folder-only' : 'approve').disabled) return;
  pending = 'prepare';
  by('error').hidden = true;
  resetHandoff();
  setButtons();
  const destination = target();
  const isDesktop = destination === 'desktop';
  const revision = state.card.revision;
  const prompt = by('prompt').value;
  try {
    let prepared;
    if (isDesktop) {
      prepared = await invoke('codex_prepare_desktop',{draft:{provider:state.provider,revision,prompt,folder_only:folderOnly}});
      if (prepared?.folder_only !== folderOnly) throw 'desktop_launch_failed';
    } else {
      const choice = by('task-model').value;
      prepared = await invoke('codex_prepare',{draft:{revision,prompt,previous_job:null,model:choice && choice !== ':cli' ? choice : null,use_cli_model:choice === ':cli'}});
    }
    if (typeof prepared?.ticket !== 'string' || !prepared.ticket) throw 'review_changed';
    confirmed = {ticket:prepared.ticket,destination,folderOnly,prompt};
    by('confirm-title').textContent = isDesktop ? t.desktopTitle : t.confirmTitle;
    by('confirm-folder').textContent = state.folder;
    by('confirm-model').hidden = isDesktop;
    by('confirm-model').textContent = isDesktop ? '' : t.model + ': ' + (prepared.model || t.cliModel);
    by('confirm-permission').textContent = isDesktop ? (folderOnly ? t.folderPermission : t.desktopPermission) : t.permission;
    by('start').textContent = isDesktop ? (folderOnly ? t.folderStart : t.desktopStart) : t.start;
    by('confirm-prompt').textContent = prompt;
    by('confirmation').showModal();
  } catch (e) {
    folderOnlyOffered = isDesktop && !folderOnly && e === 'desktop_link_too_long';
    notice(e);
  } finally { pending = undefined; setButtons(); }
}
by('approve').addEventListener('click', () => prepare());
by('folder-only').addEventListener('click', () => prepare(true));
by('cancel').addEventListener('click', () => by('confirmation').close());
by('confirmation').addEventListener('close', () => {
  if (!confirmed) return;
  confirmed = undefined;
  pending = 'cancel';
  setButtons();
  void invoke('codex_cancel',{job:false}).catch(notice).finally(() => { pending = undefined; setButtons(); });
});
by('start').addEventListener('click', async () => {
  const request = confirmed;
  confirmed = undefined;
  by('confirmation').close();
  if (!request || pending || stale) return;
  pending = 'open';
  resetHandoff();
  setButtons();
  try {
    const isDesktop = request.destination === 'desktop';
    const args = {ticket:request.ticket};
    if (isDesktop) {
      const opened = await invoke('codex_start_desktop',args);
      const expected = request.folderOnly ? 'folder_opened' : 'draft_opened';
      if (opened?.status !== expected) throw 'desktop_launch_failed';
      by('reviewed-prompt').value = request.prompt;
      by('handoff-title').textContent = request.folderOnly ? t.folderSent : t.desktopSent;
      by('handoff-details').textContent = request.folderOnly ? t.folderManual : t.desktopManual;
      folderOnlyOffered = false;
    } else {
      const approved = await invoke('codex_start',args);
      if (typeof approved !== 'string' || !approved.trim()) throw 'cli_launch_failed';
      by('reviewed-prompt').value = approved;
      by('handoff-title').textContent = t.handoffTitle;
      by('handoff-details').textContent = t.manual;
    }
    by('handoff').hidden = false;
    if (!isDesktop || request.folderOnly) selectPrompt('reviewed-prompt');
  } catch (e) { notice(e); }
  finally { pending = undefined; setButtons(); }
});
Promise.resolve().then(() => invoke('codex_review')).then(value => render(value,true)).catch(notice);
