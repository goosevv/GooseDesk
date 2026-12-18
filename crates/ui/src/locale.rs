#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    Uk,
    En,
}
impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::Uk => "uk",
            Self::En => "en",
        }
    }
    pub fn parse(value: &str) -> Self {
        match value {
            "uk" => Self::Uk,
            "en" => Self::En,
            _ => Self::Ru,
        }
    }
}
macro_rules! words {
    ($($id:ident => $ru:literal | $uk:literal | $en:literal,)*) => {
        #[derive(Copy, Clone, Debug, PartialEq, Eq)]
        pub enum Word { $($id),* }
        pub fn text(lang: Lang, word: Word) -> &'static str { match (lang, word) {
            $((Lang::Ru, Word::$id) => $ru, (Lang::Uk, Word::$id) => $uk, (Lang::En, Word::$id) => $en,)*
        } }
    }
}
words! {
    Personal => "Личное пространство" | "Особистий простір" | "Personal workspace",
    Projects => "Проекты" | "Проєкти" | "Projects",
    Search => "Поиск" | "Пошук" | "Search",
    SearchIn => "Проекты, деревья и задачи" | "Проєкти, дерева й завдання" | "Projects, trees and tasks",
    SearchEmpty => "Ничего не найдено" | "Нічого не знайдено" | "No results",
    OpenSearch => "Открыть поиск" | "Відкрити пошук" | "Open search",
    Whole => "Всё дерево" | "Усе дерево" | "Entire tree",
    Branch => "Выбранная ветка" | "Вибрана гілка" | "Selected branch",
    Scope => "Область экспорта и правок" | "Обсяг експорту й правок" | "Export and edit scope",
    BadScope => "Правки для другой ветки. Скопируйте новый промпт для выбранной области" | "Правки для іншої гілки. Скопіюйте новий промпт для вибраної області" | "This patch targets a different branch. Copy a new prompt for the selected scope",
    Size => "Вставленный текст слишком большой" | "Вставлений текст завеликий" | "The pasted text is too large",
    CheckpointBranch => "Ветка" | "Гілка" | "Branch",
    Checkpoints => "Точки восстановления" | "Точки відновлення" | "Restore points",
    CheckpointsEmpty => "Точки восстановления появятся после применения правок ИИ" | "Точки відновлення з’являться після застосування правок ШІ" | "Restore points appear after you apply AI changes",
    Restore => "Восстановить" | "Відновити" | "Restore",
    Revision => "Версия" | "Версія" | "Revision",
    ReviewCheckpoint => "Предпросмотр восстановления" | "Попередній перегляд відновлення" | "Review restoration",
    NewProject => "Новый проект" | "Новий проєкт" | "New project",
    RenameProject => "Переименовать проект" | "Перейменувати проєкт" | "Rename project",
    NewTree => "Новое дерево" | "Нове дерево" | "New tree",
    RenameTree => "Переименовать дерево" | "Перейменувати дерево" | "Rename tree",
    NewNode => "Новая ветка" | "Нова гілка" | "New branch",
    Edit => "Редактировать" | "Редагувати" | "Edit",
    Map => "Карта проекта" | "Карта проєкту" | "Project map",
    List => "Список" | "Список" | "List",
    Tree => "Дерево" | "Дерево" | "Tree",
    Update => "Проверить обновления" | "Перевірити оновлення" | "Check for updates",
    UpdateHelp => "Открыть настройки обновления" | "Відкрити налаштування оновлення" | "Open update settings",
    UpdateDetect => "Проверяю, доступно ли обновление из приложения…" | "Перевіряю, чи доступне оновлення із застосунку…" | "Checking whether the app can update here…",
    UpdateBrowser => "Установить обновление из приложения можно только в версии для Windows. Установщик доступен на странице релизов" | "Установити оновлення із застосунку можна лише у версії для Windows. Інсталятор доступний на сторінці релізів" | "In-app updates are only available in the Windows app. Get the installer from the releases page",
    UpdateOpen => "Открыть страницу релизов" | "Відкрити сторінку релізів" | "Open releases",
    CurrentVersion => "Текущая версия" | "Поточна версія" | "Current version",
    UpdateCheck => "Проверить сейчас" | "Перевірити зараз" | "Check now",
    UpdateChecking => "Проверяю наличие новой версии…" | "Перевіряю наявність нової версії…" | "Checking for a newer version…",
    UpdateCurrent => "У вас последняя версия" | "У вас остання версія" | "You’re up to date",
    UpdateReady => "Доступна версия" | "Доступна версія" | "Available version",
    UpdateExplain => "GooseDesk скачает и проверит установщик. Когда он будет готов, приложение закроется и откроется установщик" | "GooseDesk завантажить і перевірить інсталятор. Коли він буде готовий, застосунок закриється й відкриється інсталятор" | "GooseDesk will download and verify the installer. Once it is ready, the app will close and open the installer",
    UpdateDirty => "Сначала завершите предпросмотр или очистите черновик правок. Черновик не переживёт закрытие приложения" | "Спочатку завершіть попередній перегляд або очистьте чернетку правок. Чернетка не збережеться після закриття застосунку" | "Finish reviewing or clear the draft changes first. The draft will not survive closing the app",
    UpdateInstall => "Скачать и установить" | "Завантажити й установити" | "Download and install",
    UpdateInstalling => "Скачиваю и проверяю версию" | "Завантажую й перевіряю версію" | "Downloading and verifying version",
    UpdateStarting => "Открываю установщик…" | "Відкриваю інсталятор…" | "Opening the installer…",
    UpdateFailed => "Не удалось проверить или установить обновление" | "Не вдалося перевірити або встановити оновлення" | "Could not check for or install the update",
    WindowControls => "Управление окном" | "Керування вікном" | "Window controls",
    WindowMinimize => "Свернуть окно" | "Згорнути вікно" | "Minimize window",
    WindowMaximize => "Развернуть окно" | "Розгорнути вікно" | "Maximize window",
    WindowRestore => "Восстановить размер окна" | "Відновити розмір вікна" | "Restore window size",
    WindowClose => "Закрыть окно" | "Закрити вікно" | "Close window",
    WindowCloseDiscard => "Закрыть без сохранения" | "Закрити без збереження" | "Close without saving",
    WindowDraft => "Несохранённые правки будут потеряны при закрытии окна" | "Незбережені правки буде втрачено після закриття вікна" | "Unsaved changes will be lost when the window closes",
    WindowFailed => "Не удалось изменить состояние окна" | "Не вдалося змінити стан вікна" | "Could not change the window",
    Theme => "Переключить тему" | "Перемкнути тему" | "Toggle theme",
    Language => "Язык" | "Мова" | "Language",
    Loading => "Открываю рабочее пространство…" | "Відкриваю робочий простір…" | "Opening your workspace…",
    Disconnected => "Не удалось открыть локальный сервис GooseDesk" | "Не вдалося відкрити локальний сервіс GooseDesk" | "Could not reach the local GooseDesk service",
    Retry => "Повторить" | "Повторити" | "Retry",
    Start => "С чего начнём?" | "Із чого почнемо?" | "What are you working on?",
    EmptyProjects => "Создайте проект, чтобы собрать планы, задачи и идеи в одном месте" | "Створіть проєкт, щоб зібрати плани, завдання та ідеї в одному місці" | "Create a project to bring plans, tasks and ideas together",
    EmptyTree => "Создайте ветку, чтобы начать карту проекта" | "Створіть гілку, щоб почати карту проєкту" | "Add a branch to start your project map",
    Selected => "Выбранный узел" | "Вибраний вузол" | "Selected node",
    SelectNode => "Выберите узел на карте, чтобы увидеть следующий шаг" | "Виберіть вузол на карті, щоб побачити наступний крок" | "Select a node to see its next step",
    Next => "Следующий шаг" | "Наступний крок" | "Next step",
    CanvasActions => "Действия с узлом" | "Дії з вузлом" | "Node actions",
    CanvasComment => "Добавить комментарий" | "Додати коментар" | "Add comment",
    CanvasCommentText => "Комментарий" | "Коментар" | "Comment",
    CanvasComments => "Комментарии" | "Коментарі" | "Comments",
    CanvasCommentLimit => "У этого узла уже 256 комментариев" | "Цей вузол уже має 256 коментарів" | "This node already has 256 comments",
    CanvasCommentInvalid => "Введите комментарий до 2000 символов" | "Введіть коментар до 2000 символів" | "Enter a comment of at most 2,000 characters",
    CanvasNotes => "Добавить или изменить заметку" | "Додати або змінити нотатку" | "Add or edit note",
    CanvasDelete => "Удалить ветку" | "Видалити гілку" | "Delete branch",
    CanvasDeleteCount => "Узлов будет удалено" | "Вузлів буде видалено" | "Nodes to be deleted",
    CanvasDeleteHelp => "Будут удалены этот узел и все его потомки. Сразу после удаления ветку можно вернуть через «Отменить»." | "Буде видалено цей вузол і всіх його нащадків. Одразу після видалення гілку можна повернути через «Скасувати»." | "This node and all its descendants will be deleted. You can restore the branch immediately with Undo.",
    CanvasDeleteConfirm => "Удалить" | "Видалити" | "Delete",
    Notes => "Заметки" | "Нотатки" | "Notes",
    Title => "Название" | "Назва" | "Title",
    Status => "Статус" | "Статус" | "Status",
    Kind => "Тип" | "Тип" | "Type",
    Parent => "Родительская ветка" | "Батьківська гілка" | "Parent branch",
    Root => "Верхний уровень" | "Верхній рівень" | "Top level",
    Plan => "В планах" | "У планах" | "Planned",
    Doing => "В работе" | "У роботі" | "In progress",
    Done => "Готово" | "Готово" | "Done",
    Idea => "Идея" | "Ідея" | "Idea",
    Task => "Задача" | "Завдання" | "Task",
    Milestone => "Этап" | "Етап" | "Milestone",
    Save => "Сохранить" | "Зберегти" | "Save",
    Saved => "Сохранено" | "Збережено" | "Saved",
    Cancel => "Отмена" | "Скасувати" | "Cancel",
    Close => "Закрыть" | "Закрити" | "Close",
    Ai => "Для ИИ" | "Для ШІ" | "For AI",
    Prompt => "Промпт" | "Промпт" | "Prompt",
    Changes => "Изменения" | "Зміни" | "Changes",
    Patch => "Вставить правки" | "Вставити правки" | "Paste changes",
    Paste => "Вставьте JSON, который вернул ИИ" | "Вставте JSON, який повернув ШІ" | "Paste the JSON returned by AI",
    Copy => "Скопировать" | "Скопіювати" | "Copy",
    Copied => "Скопировано" | "Скопійовано" | "Copied",
    Download => "Скачать" | "Завантажити" | "Download",
    Baseline => "Отметить точку отсчёта" | "Позначити точку відліку" | "Set change baseline",
    Preview => "Предпросмотр" | "Попередній перегляд" | "Preview",
    Review => "Предпросмотр правок ИИ" | "Попередній перегляд правок ШІ" | "Review AI changes",
    NotSaved => "Это предпросмотр. Правки ещё не сохранены" | "Це попередній перегляд. Правки ще не збережено" | "Preview only. Your workspace hasn’t changed",
    Apply => "Применить" | "Застосувати" | "Apply",
    Undo => "Отменить действие" | "Скасувати дію" | "Undo",
    Restored => "Действие отменено" | "Дію скасовано" | "Change undone",
    Applied => "Правки применены" | "Правки застосовано" | "Changes applied",
    Conflict => "Данные изменились. Скопируйте незаписанный текст и обновите карту" | "Дані змінилися. Скопіюйте незаписаний текст і оновіть карту" | "The workspace changed. Copy any unsaved text and reload the map",
    Failed => "Не удалось выполнить действие" | "Не вдалося виконати дію" | "Could not complete that action",
    Invalid => "Ожидается объект JSON" | "Очікується об’єкт JSON" | "A JSON object is required",
    ZoomIn => "Увеличить" | "Збільшити" | "Zoom in",
    ZoomOut => "Уменьшить" | "Зменшити" | "Zoom out",
    Fit => "Уместить карту" | "Умістити карту" | "Fit map",
    NoDetails => "Следующий шаг пока не указан" | "Наступний крок ще не вказано" | "No next step yet",
    DefaultTree => "Основное дерево" | "Основне дерево" | "Main tree",
    Fold => "Свернуть ветку" | "Згорнути гілку" | "Collapse branch",
    Unfold => "Развернуть ветку" | "Розгорнути гілку" | "Expand branch",
    Hide => "Скрыть боковую панель" | "Приховати бічну панель" | "Hide sidebar",
    Show => "Показать боковую панель" | "Показати бічну панель" | "Show sidebar",
}
pub fn status(lang: Lang, code: &str) -> &'static str {
    text(
        lang,
        match code {
            "done" => Word::Done,
            "doing" => Word::Doing,
            _ => Word::Plan,
        },
    )
}
pub fn kind(lang: Lang, code: &str) -> &'static str {
    text(
        lang,
        match code {
            "milestone" => Word::Milestone,
            "task" => Word::Task,
            _ => Word::Idea,
        },
    )
}
