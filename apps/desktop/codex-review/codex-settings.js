'use strict';
(() => {
  const t = {
    ru:{
      heading:'Codex',intro:'Для приложения Codex не нужен CLI и не нужно указывать папку его установки.',desktopGuide:'На карте: нажми правой кнопкой по ветке → «Открыть в Codex Desktop» → выбери Git-папку проекта. GooseDesk запомнит папку и откроет черновик. Отправь его в Codex, когда будешь готов.',cliLabel:'Codex CLI (необязательно)',connect:'Проверить Codex CLI',check:'Проверить снова',pick:'Выбрать папку установки',waiting:'Проверяем…',privacy:'Вход выполняется только в официальном Codex CLI. GooseDesk не запрашивает пароль или ключ API.',path:'Путь к Codex CLI',models:'Доступные модели',modelHint:'Эта модель используется в новых терминалах Codex, если при открытии не выбрать другую.',modelLabel:'Модель по умолчанию',cliDefault:'По настройкам Codex CLI',empty:'CLI не вернул список моделей.',more:'Показана часть списка.',unknown:'Не проверено',ready:'Подключено',signed:'Нужен вход',unsupported:'Версия не поддерживается',start:'Только для терминала. Проверка находит CLI и проверяет вход, не запуская задач.',login:'Выполни команду в терминале, заверши вход в Codex и нажми «Проверить снова».',upgrade:'Установи поддерживаемый Codex CLI 0.179.0 для Windows x64 и повтори проверку.',authed:'В меню ветки открой окно Codex и выбери Codex CLI.',notFound:'Codex CLI не найден. Установи официальный Codex CLI или выбери папку существующей установки.',invalid:'В выбранной папке нет поддерживаемой официальной установки Codex CLI.',busy:'Codex занят. Повтори проверку чуть позже.',failed:'Не удалось проверить Codex CLI. Проверь установку и попробуй снова.',timeout:'Codex CLI не ответил вовремя. Повтори проверку.',unavailable:'Открой настройки в установленном GooseDesk.',default:'по умолчанию'
    },
    uk:{
      heading:'Codex',intro:'Для застосунку Codex не потрібен CLI й не потрібно вказувати папку його встановлення.',desktopGuide:'На мапі: натисни правою кнопкою на гілку → «Відкрити в Codex Desktop» → вибери Git-папку проєкту. GooseDesk запам’ятає папку й відкриє чернетку. Надішли її в Codex, коли будеш готовий.',cliLabel:'Codex CLI (необов’язково)',connect:'Перевірити Codex CLI',check:'Перевірити знову',pick:'Вибрати папку встановлення',waiting:'Перевіряємо…',privacy:'Вхід відбувається лише в офіційному Codex CLI. GooseDesk не запитує пароль або ключ API.',path:'Шлях до Codex CLI',models:'Доступні моделі',modelHint:'Ця модель використовується в нових терміналах Codex, якщо під час відкриття не вибрати іншу.',modelLabel:'Модель за замовчуванням',cliDefault:'За налаштуваннями Codex CLI',empty:'CLI не повернув список моделей.',more:'Показано частину списку.',unknown:'Не перевірено',ready:'Підключено',signed:'Потрібно ввійти',unsupported:'Версія не підтримується',start:'Лише для термінала. Перевірка знаходить CLI та перевіряє вхід, не запускаючи завдань.',login:'Виконай команду в терміналі, увійди в Codex і натисни «Перевірити знову».',upgrade:'Установи підтримуваний Codex CLI 0.179.0 для Windows x64 і повтори перевірку.',authed:'У меню гілки відкрий вікно Codex і вибери Codex CLI.',notFound:'Codex CLI не знайдено. Установи офіційний Codex CLI або вибери папку наявної інсталяції.',invalid:'У вибраній папці немає підтримуваної офіційної інсталяції Codex CLI.',busy:'Codex зайнятий. Повтори перевірку трохи пізніше.',failed:'Не вдалося перевірити Codex CLI. Перевір інсталяцію та спробуй знову.',timeout:'Codex CLI не відповів вчасно. Повтори перевірку.',unavailable:'Відкрий налаштування у встановленому GooseDesk.',default:'за замовчуванням'
    },
    en:{
      heading:'Codex',intro:'The Codex desktop app does not require the CLI or its installation folder.',desktopGuide:'On the map, right-click a branch → Open in Codex Desktop → choose the project’s Git folder. GooseDesk remembers the folder and opens a draft. Send it in Codex when you’re ready.',cliLabel:'Codex CLI (optional)',connect:'Check Codex CLI',check:'Check again',pick:'Choose installation folder',waiting:'Checking…',privacy:'Sign in only in the official Codex CLI. GooseDesk does not ask for a password or API key.',path:'Codex CLI path',models:'Available models',modelHint:'New Codex terminals use this model unless you choose another when opening one.',modelLabel:'Default model',cliDefault:'Use Codex CLI settings',empty:'The CLI returned no model list.',more:'Only part of the list is shown.',unknown:'Not checked',ready:'Connected',signed:'Sign-in required',unsupported:'Unsupported version',start:'Terminal only. The check locates the CLI and verifies sign-in without starting a task.',login:'Run this command in a terminal, finish signing in to Codex, then select Check again.',upgrade:'Install the supported Codex CLI 0.179.0 for Windows x64, then check again.',authed:'Open the Codex window from a branch menu, then select Codex CLI.',notFound:'Codex CLI was not found. Install the official Codex CLI or select its existing installation folder.',invalid:'The selected folder is not a supported official Codex CLI installation.',busy:'Codex is busy. Try again in a moment.',failed:'Could not check Codex CLI. Check the installation, then try again.',timeout:'Codex CLI did not respond in time. Try again.',unavailable:'Open settings in the installed GooseDesk app.',default:'default'
    }
  };
  const el = id=>document.getElementById(id);
  const write=(id,v)=>{el(id).textContent=v;};
  const bridge=window.__TAURI_INTERNALS__;
  let data=null, pending=false, err='', lang=(navigator.language||'ru').split('-')[0];
  let words=t[lang]||t.en;
  function draw(){
    const d=data||{}, conn=d.connection||{};
    if (Object.hasOwn(t,d.lang)) {lang=d.lang;words=t[lang];}
    document.documentElement.lang=Object.hasOwn(t,lang)?lang:'en';
    document.documentElement.classList.toggle('dark',typeof d.dark==='boolean'?d.dark:window.matchMedia('(prefers-color-scheme: dark)').matches);
    document.title=words.heading+' · GooseDesk';
    for(const [id,key] of Object.entries({heading:'heading',intro:'intro','desktop-guide':'desktopGuide',client:'cliLabel',privacy:'privacy','path-label':'path','models-label':'models','model-select-label':'modelLabel',truncated:'more',pick:'pick'})) write(id,words[key]);
    const status=Object.hasOwn({ready:1,signed_out:1,unsupported:1},conn.status)?conn.status:'unchecked';
    const [head,hint]={ready:['ready','authed'],signed_out:['signed','login'],unsupported:['unsupported','upgrade'],unchecked:['unknown','start']}[status];
    el('status').dataset.kind=status; write('status',pending?words.waiting:words[head]);write('hint',words[hint]);
    write('version',d.cli_version||'');write('path',d.cli||'');el('location').hidden=!d.cli;
    write('connect',status==='unchecked'?words.connect:words.check);
    el('sign-in').hidden=status!=='signed_out'; el('models-section').hidden=status!=='ready';
    const models=Array.isArray(conn.models)?conn.models:[];
    write('model-hint',models.length?words.modelHint:words.empty);
    el('models').replaceChildren();
    const select=el('model-select');
    select.replaceChildren(new Option(words.cliDefault,''));
    el('model-control').hidden=!models.length;
    select.disabled=pending||status!=='ready'||!bridge||typeof bridge.invoke!=='function';
    for(const model of models.slice(0,150)){
      if(!model || typeof model.id!=='string')continue;
      const item=document.createElement('li');select.add(new Option(model.displayName||model.id,model.id));item.textContent=(model.displayName||model.id)+(model.isDefault?' ('+words.default+')':'');el('models').append(item);
    }
    select.value=Array.from(select.options).some(option=>option.value===d.default_model)?d.default_model:'';
    el('truncated').hidden=!(conn.truncated||models.length>150);
    el('error').hidden=!err;write('error',err?words[err]:'');
    for(const id of ['pick','connect'])el(id).disabled=pending||!data||!bridge||typeof bridge.invoke!=='function';
  }
  function handleError(e){
    // Never surface native exception text: it could contain private data.
    const code=typeof e==='string'?e:'';
    const map={cli_not_found:'notFound',cli_unsupported_install:'invalid',cli_invalid:'invalid',cli_missing_files:'invalid',cli_extra_files:'invalid',probe_failed:'failed',probe_timeout:'timeout',busy:'busy',unavailable:'unavailable',cancelled:'',canceled:''};
    err=Object.hasOwn(map,code)?map[code]:'failed';
  }
  async function action(cmd,args) {
    if(pending)return;
    pending=true;err='';draw();
    try{
      if(!bridge||typeof bridge.invoke!=='function')throw 'unavailable';
      const next=await bridge.invoke(cmd,args);
      if(next && typeof next==='object' && typeof next.connection?.status==='string')data=next;
      else if(cmd!=='codex_pick_cli_settings')throw 'unavailable';
    }catch(e){
      // Do not leave an old Connected badge/model inventory visible after a failed recheck.
      if(cmd==='codex_connect' && data) data={...data,connection:{status:'unchecked'}};
      if(cmd==='codex_pick_cli_settings') {
        if(data)data={...data,cli:null,connection:{status:'unchecked'}};
        try {
          const latest=await bridge.invoke('codex_settings');
          if(typeof latest?.connection?.status==='string')data=latest;
        } catch (_) { /* Retain the disconnected state. */ }
      }
      handleError(e);
    }
    finally{pending=false;draw();}
  }
  el('connect').addEventListener('click',()=>action('codex_connect'));
  el('pick').addEventListener('click',()=>action('codex_pick_cli_settings'));
  el('model-select').addEventListener('change',event=>action('codex_set_default_model_settings',{model:event.target.value||null}));
  action('codex_settings');
})();
