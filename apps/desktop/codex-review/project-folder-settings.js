'use strict';
const words={
  ru:{
    heading:'Локальная папка проекта',folder:'Папка на этом компьютере',
    guide:'Связь хранится только на этом компьютере. Можно выбрать обычную папку. Codex и Claude Code используют её, если это проверенный корень Git-проекта.',
    recheck:'Проверить папку',choose:'Выбрать папку',change:'Сменить папку',unlink:'Отвязать',
    unlinkTitle:'Отвязать папку от проекта?',unlinkNote:'Файлы и папки останутся на месте. Связь с GitHub не изменится.',cancel:'Отмена',
    unlinked:'Папка пока не выбрана.',local:'Папка привязана. Для передачи задачи Codex или Claude Code выберите корень Git-проекта.',
    git:'Корень Git-проекта проверен. Он доступен в окнах Codex и Claude Code.',
    changed:'Папка или Git-репозиторий больше не совпадает с сохранённым. Выберите папку заново.',
    busy:'Дождитесь закрытия другого окна выбора папки.',unsupported_folder:'Выберите папку на локальном диске, не корень диска, сетевой путь или ссылку.',
    missing_project:'Проект больше не существует.',unknown:'Не удалось открыть настройки папки.',
  },
  uk:{
    heading:'Локальна папка проєкту',folder:'Папка на цьому комп’ютері',
    guide:'Зв’язок зберігається лише на цьому комп’ютері. Можна вибрати звичайну папку. Codex і Claude Code використовують її, якщо це перевірений корінь Git-проєкту.',
    recheck:'Перевірити папку',choose:'Вибрати папку',change:'Змінити папку',unlink:'Відв’язати',
    unlinkTitle:'Відв’язати папку від проєкту?',unlinkNote:'Файли й папки залишаться на місці. Зв’язок із GitHub не зміниться.',cancel:'Скасувати',
    unlinked:'Папку ще не вибрано.',local:'Папку прив’язано. Щоб передати завдання Codex або Claude Code, виберіть корінь Git-проєкту.',
    git:'Корінь Git-проєкту перевірено. Він доступний у вікнах Codex і Claude Code.',
    changed:'Папка або Git-репозиторій більше не відповідає збереженому. Виберіть папку знову.',
    busy:'Дочекайтеся закриття іншого вікна вибору папки.',unsupported_folder:'Виберіть папку на локальному диску, а не корінь диска, мережевий шлях чи посилання.',
    missing_project:'Проєкту більше немає.',unknown:'Не вдалося відкрити налаштування папки.',
  },
  en:{
    heading:'Local project folder',folder:'Folder on this computer',
    guide:'This link is stored on this computer only. You can choose an ordinary folder. Codex and Claude Code use it if it is a verified Git project root.',
    recheck:'Recheck folder',choose:'Choose folder',change:'Change folder',unlink:'Unlink',
    unlinkTitle:'Unlink the project folder?',unlinkNote:'No files or folders will be removed. The GitHub link is unchanged.',cancel:'Cancel',
    unlinked:'No folder is linked yet.',local:'Folder linked. For Codex or Claude Code, choose the root folder of a Git project.',
    git:'Git project root verified. It is available in the Codex and Claude Code review windows.',
    changed:'The folder or Git repository no longer matches the link. Choose the folder again.',
    busy:'Close the other folder chooser first.',unsupported_folder:'Choose a folder on a fixed local disk, not a drive root, a network path, or a link.',
    missing_project:'This project no longer exists.',unknown:'Could not open the folder settings.',
  },
};
const by=id=>document.getElementById(id);
let current,pending=false,t=words.en;
const invoke=command=>window.__TAURI_INTERNALS__.invoke(command,{});
function sync() {
  by('choose-folder').disabled=pending;
  by('recheck-folder').disabled=pending;
  by('unlink-folder').disabled=pending||!current?.folder;
}
function render(state) {
  current=state;
  const lang=Object.hasOwn(words,state.lang)?state.lang:'en';
  t=words[lang];
  document.documentElement.lang=lang;
  document.documentElement.classList.toggle('dark',!!state.dark);
  document.title='GooseDesk · '+t.heading;
  const caption=by('popup-caption');
  caption.dataset.captionContext=t.heading;
  const display=caption.querySelector('.popup-caption-context');
  if (display) display.textContent=t.heading;
  document.querySelectorAll('[data-word]').forEach(el=>el.textContent=t[el.dataset.word]);
  by('project-title').textContent=state.title;
  by('folder-path').textContent=state.folder||'—';
  by('folder-status').dataset.kind=state.status;
  by('folder-status').textContent=Object.hasOwn(t,state.status)?t[state.status]:t.unknown;
  by('choose-folder').textContent=state.folder?t.change:t.choose;
  by('project-folder-form').hidden=false;
  sync();
}
async function action(command) {
  if(pending)return;
  pending=true;sync();by('error').hidden=true;
  try {render(await invoke(command));}
  catch(e){
    by('error').textContent=typeof e==='string'&&Object.hasOwn(t,e)?t[e]:t.unknown;
    by('error').hidden=false;
    if(e==='missing_project'||e==='origin_denied')by('project-folder-form').hidden=true;
  }
  finally{pending=false;sync();by('load-note').hidden=true;}
}
by('choose-folder').addEventListener('click',()=>void action('project_folder_pick'));
by('recheck-folder').addEventListener('click',()=>void action('project_folder_settings'));
by('unlink-folder').addEventListener('click',()=>{if(!pending&&current?.folder)by('unlink-approval').showModal();});
by('cancel-unlink').addEventListener('click',()=>by('unlink-approval').close());
by('confirm-unlink').addEventListener('click',()=>{
  by('unlink-approval').close();
  void action('project_folder_clear').then(()=>by('choose-folder').focus());
});
window.addEventListener('focus',()=>{
  if(current&&!pending&&!by('unlink-approval').open) void action('project_folder_settings');
});
void action('project_folder_settings');
