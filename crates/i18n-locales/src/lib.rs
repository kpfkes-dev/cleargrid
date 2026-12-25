#![forbid(unsafe_code)]

//! ClearGrid `i18n-locales`: bidirectional formula localization, CLDR separators, RTL, UI packs.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Separators {
    pub decimal: char,
    pub thousands: char,
    pub argument: char,
    pub array_column: char,
    pub array_row: char,
}

#[derive(Debug, Clone, Copy)]
pub struct LocaleSpec {
    pub code: &'static str,
    pub direction: Direction,
    pub separators: Separators,
    pub ui: &'static [(&'static str, &'static str)],
    pub functions: &'static [(&'static str, &'static str)],
}

const SUPPORTED_CODES: &[&str] = &["en", "ru", "uk", "de", "fr", "es", "ar", "ja", "zh"];

const EN_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Home"),
    ("tab_insert", "Insert"),
    ("tab_formulas", "Formulas"),
    ("tab_data", "Data"),
    ("tab_review", "Review"),
    ("tab_view", "View"),
    ("command_palette", "Command Palette"),
    ("ready", "Ready"),
    ("start_home", "Home"),
    ("start_new", "New"),
    ("start_open", "Open"),
    ("start_options", "Options"),
    ("start_theme_dark", "Dark Theme"),
    ("start_theme_light", "Light Theme"),
    ("start_welcome", "Welcome"),
    ("start_subtitle", "Create a workbook from a template or open .xlsx / .cgrid"),
    ("start_templates", "Templates"),
    ("tpl_blank", "Blank Workbook"),
    ("tpl_blank_sub", "Clean sheet 1M x 16k"),
    ("tpl_budget", "Budget"),
    ("tpl_budget_sub", "Plan / Actual / Variance"),
    ("tpl_tracker", "Task Tracker"),
    ("tpl_tracker_sub", "Owner and progress"),
    ("tpl_schedule", "Schedule"),
    ("tpl_schedule_sub", "Phases and duration"),
    ("start_recent", "Recent"),
    ("start_pinned", "Pinned"),
    ("start_search", "Search files..."),
    ("start_no_recent", "No recent files yet"),
    ("start_no_pinned", "No pinned files yet"),
    ("start_recent_hint", "Open an .xlsx or .cgrid workbook and pin your favorites here"),
    ("options_title", "Options"),
    ("options_saved", "Options saved"),
    ("options_cancel", "Cancel"),
    ("opt_cat_general", "General"),
    ("opt_cat_formulas", "Formulas"),
    ("opt_cat_data", "Data"),
    ("opt_cat_proofing", "Proofing"),
    ("opt_cat_save", "Save"),
    ("opt_cat_language", "Language"),
    ("opt_cat_accessibility", "Accessibility"),
    ("opt_cat_advanced", "Advanced"),
    ("opt_cat_ribbon", "Customize Ribbon"),
    ("opt_cat_qat", "Quick Access Toolbar"),
    ("opt_cat_addins", "Add-ins"),
    ("opt_cat_trust", "Trust Center"),
    ("opt_theme", "Theme"),
    ("opt_theme_system", "System"),
    ("opt_theme_light", "Light"),
    ("opt_theme_dark", "Dark"),
    ("opt_default_font", "Default Font"),
    ("opt_size", "Size:"),
    ("opt_sheets_new", "Sheets in new workbook"),
    ("opt_calc_mode", "Calculation Mode"),
    ("opt_calc_auto", "Automatic"),
    ("opt_calc_except_tables", "Except Tables"),
    ("opt_calc_manual", "Manual"),
    ("opt_iterative", "Enable iterative calculation"),
    ("opt_max_iter", "Max iterations:"),
    ("opt_max_delta", "Max change (delta):"),
    ("opt_ref_style", "Reference Style"),
    ("opt_precision_displayed", "Set precision as displayed"),
    ("opt_spell_check", "Check spelling while typing"),
    ("opt_autosave", "Enable AutoSave"),
    ("opt_autosave_interval", "Interval (sec):"),
    ("opt_language_label", "Interface Language (i18n-locales)"),
    ("opt_a11y_hints", "Show keyboard and focus hints (WCAG 2.x AA)"),
    ("opt_allow_plugins", "Allow local WASM plugins (sandbox)"),
    ("opt_macro_security", "Macro & Add-in Security"),
    ("opt_allow_vba", "Allow sandboxed VBA script execution"),
    ("opt_allow_udf", "Allow trusted UDF add-ins"),
    ("ctx_cut", "Cut"),
    ("ctx_copy", "Copy"),
    ("ctx_paste", "Paste"),
    ("ctx_insert_row", "Insert Row"),
    ("ctx_delete_row", "Delete Row"),
    ("ctx_clear", "Clear Contents"),
    ("ctx_filter", "Filter"),
    ("ctx_sort_asc", "Sort A-Z"),
    ("ctx_comment", "Comment"),
    ("ctx_format_cells", "Format Cells..."),
    ("ctx_xray", "Trace / X-Ray"),
];

const RU_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Главная"),
    ("tab_insert", "Вставка"),
    ("tab_formulas", "Формулы"),
    ("tab_data", "Данные"),
    ("tab_review", "Рецензирование"),
    ("tab_view", "Вид"),
    ("command_palette", "Палитра команд"),
    ("ready", "Готово"),
    ("start_home", "Главная"),
    ("start_new", "Создать"),
    ("start_open", "Открыть"),
    ("start_options", "Параметры"),
    ("start_theme_dark", "Тёмная тема"),
    ("start_theme_light", "Светлая тема"),
    ("start_welcome", "Добро пожаловать"),
    ("start_subtitle", "Создайте таблицу из шаблона или откройте .xlsx / .cgrid"),
    ("start_templates", "Шаблоны"),
    ("tpl_blank", "Пустая книга"),
    ("tpl_blank_sub", "Чистый лист 1M × 16k"),
    ("tpl_budget", "Бюджет"),
    ("tpl_budget_sub", "План / Факт / Отклонение"),
    ("tpl_tracker", "Трекер задач"),
    ("tpl_tracker_sub", "Владелец и прогресс"),
    ("tpl_schedule", "Календарь"),
    ("tpl_schedule_sub", "Этапы и длительность"),
    ("start_recent", "Недавние"),
    ("start_pinned", "Избранное"),
    ("start_search", "Поиск файла..."),
    ("start_no_recent", "Недавних файлов пока нет"),
    ("start_no_pinned", "В избранном пока нет закреплённых файлов"),
    ("start_recent_hint", "Откройте .xlsx или .cgrid — он появится здесь с кнопкой Pin"),
    ("options_title", "Параметры"),
    ("options_saved", "Параметры сохранены"),
    ("options_cancel", "Отмена"),
    ("opt_cat_general", "Общие"),
    ("opt_cat_formulas", "Формулы"),
    ("opt_cat_data", "Данные"),
    ("opt_cat_proofing", "Правописание"),
    ("opt_cat_save", "Сохранение"),
    ("opt_cat_language", "Язык"),
    ("opt_cat_accessibility", "Специальные возможности"),
    ("opt_cat_advanced", "Дополнительно"),
    ("opt_cat_ribbon", "Настройка ленты"),
    ("opt_cat_qat", "Панель быстрого доступа"),
    ("opt_cat_addins", "Надстройки"),
    ("opt_cat_trust", "Безопасность"),
    ("opt_theme", "Тема оформления"),
    ("opt_theme_system", "Системная"),
    ("opt_theme_light", "Светлая"),
    ("opt_theme_dark", "Тёмная"),
    ("opt_default_font", "Шрифт по умолчанию"),
    ("opt_size", "Размер:"),
    ("opt_sheets_new", "Листов в новой книге"),
    ("opt_calc_mode", "Режим вычислений"),
    ("opt_calc_auto", "Автоматически"),
    ("opt_calc_except_tables", "Кроме таблиц"),
    ("opt_calc_manual", "Вручную"),
    ("opt_iterative", "Включить итеративные вычисления"),
    ("opt_max_iter", "Макс. итераций:"),
    ("opt_max_delta", "Точность (delta):"),
    ("opt_ref_style", "Стиль ссылок"),
    ("opt_precision_displayed", "Точность как на экране"),
    ("opt_spell_check", "Проверять орфографию при вводе"),
    ("opt_autosave", "Включить автосохранение"),
    ("opt_autosave_interval", "Интервал (сек):"),
    ("opt_language_label", "Язык интерфейса (i18n-locales)"),
    ("opt_a11y_hints", "Показывать подсказки клавиш и фокуса (WCAG 2.x AA)"),
    ("opt_allow_plugins", "Разрешить локальные WASM-плагины (sandbox)"),
    ("opt_macro_security", "Безопасность макросов и надстроек"),
    ("opt_allow_vba", "Разрешить безопасное исполнение VBA-скриптов"),
    ("opt_allow_udf", "Разрешить доверенные UDF-надстройки"),
    ("ctx_cut", "Вырезать"),
    ("ctx_copy", "Копировать"),
    ("ctx_paste", "Вставить"),
    ("ctx_insert_row", "Вставить строку"),
    ("ctx_delete_row", "Удалить строку"),
    ("ctx_clear", "Очистить содержимое"),
    ("ctx_filter", "Фильтр"),
    ("ctx_sort_asc", "Сортировка (A–Z)"),
    ("ctx_comment", "Примечание"),
    ("ctx_format_cells", "Формат ячеек…"),
    ("ctx_xray", "Ссылка / X-Ray"),
];

const UK_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Головна"),
    ("tab_insert", "Вставка"),
    ("tab_formulas", "Формули"),
    ("tab_data", "Дані"),
    ("tab_review", "Рецензування"),
    ("tab_view", "Вигляд"),
    ("command_palette", "Палітра команд"),
    ("ready", "Готово"),
    ("start_home", "Головна"),
    ("start_new", "Створити"),
    ("start_open", "Відкрити"),
    ("start_options", "Параметри"),
    ("start_theme_dark", "Темна тема"),
    ("start_theme_light", "Світла тема"),
    ("start_welcome", "Ласкаво просимо"),
    ("start_subtitle", "Створіть книгу з шаблону або відкрийте .xlsx / .cgrid"),
    ("start_templates", "Шаблони"),
    ("tpl_blank", "Порожня книга"),
    ("tpl_blank_sub", "Чистий аркуш 1M × 16k"),
    ("tpl_budget", "Бюджет"),
    ("tpl_budget_sub", "План / Факт / Відхилення"),
    ("tpl_tracker", "Трекер завдань"),
    ("tpl_tracker_sub", "Власник і прогрес"),
    ("tpl_schedule", "Календар"),
    ("tpl_schedule_sub", "Етапи і тривалість"),
    ("start_recent", "Недавні"),
    ("start_pinned", "Закріплені"),
    ("start_search", "Пошук файлу..."),
    ("start_no_recent", "Недавніх файлів поки немає"),
    ("start_no_pinned", "Закріплених файлів поки немає"),
    ("start_recent_hint", "Відкрийте .xlsx або .cgrid і закріпіть потрібні файли"),
    ("options_title", "Параметри"),
    ("options_saved", "Параметри збережено"),
    ("options_cancel", "Скасувати"),
    ("opt_cat_general", "Загальні"),
    ("opt_cat_formulas", "Формули"),
    ("opt_cat_data", "Дані"),
    ("opt_cat_proofing", "Правопис"),
    ("opt_cat_save", "Збереження"),
    ("opt_cat_language", "Мова"),
    ("opt_cat_accessibility", "Доступність"),
    ("opt_cat_advanced", "Додатково"),
    ("opt_cat_ribbon", "Налаштування стрічки"),
    ("opt_cat_qat", "Панель швидкого доступу"),
    ("opt_cat_addins", "Надбудови"),
    ("opt_cat_trust", "Безпека"),
    ("opt_theme", "Тема оформлення"),
    ("opt_theme_system", "Системна"),
    ("opt_theme_light", "Світла"),
    ("opt_theme_dark", "Темна"),
    ("opt_default_font", "Шрифт за замовчуванням"),
    ("opt_size", "Розмір:"),
    ("opt_sheets_new", "Аркушів у новій книзі"),
    ("opt_calc_mode", "Режим обчислень"),
    ("opt_calc_auto", "Автоматично"),
    ("opt_calc_except_tables", "Крім таблиць"),
    ("opt_calc_manual", "Вручну"),
    ("opt_iterative", "Увімкнути ітеративні обчислення"),
    ("opt_max_iter", "Макс. ітерацій:"),
    ("opt_max_delta", "Точність (delta):"),
    ("opt_ref_style", "Стиль посилань"),
    ("opt_precision_displayed", "Точність як на екрані"),
    ("opt_spell_check", "Перевіряти орфографію під час введення"),
    ("opt_autosave", "Увімкнути автозбереження"),
    ("opt_autosave_interval", "Інтервал (сек):"),
    ("opt_language_label", "Мова інтерфейсу (i18n-locales)"),
    ("opt_a11y_hints", "Показувати підказки клавіш і фокусу (WCAG 2.x AA)"),
    ("opt_allow_plugins", "Дозволити локальні WASM-плагіни (sandbox)"),
    ("opt_macro_security", "Безпека макросів і надбудов"),
    ("opt_allow_vba", "Дозволити безпечне виконання VBA-скриптів"),
    ("opt_allow_udf", "Дозволити довірені UDF-надбудови"),
    ("ctx_cut", "Вирізати"),
    ("ctx_copy", "Копіювати"),
    ("ctx_paste", "Вставити"),
    ("ctx_insert_row", "Вставити рядок"),
    ("ctx_delete_row", "Видалити рядок"),
    ("ctx_clear", "Очистити вміст"),
    ("ctx_filter", "Фільтр"),
    ("ctx_sort_asc", "Сортування (A–Z)"),
    ("ctx_comment", "Примітка"),
    ("ctx_format_cells", "Формат клітинок…"),
    ("ctx_xray", "Посилання / X-Ray"),
];

const DE_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Start"),
    ("tab_insert", "Einfügen"),
    ("tab_formulas", "Formeln"),
    ("tab_data", "Daten"),
    ("tab_review", "Prüfen"),
    ("tab_view", "Ansicht"),
    ("command_palette", "Befehlspalette"),
    ("ready", "Bereit"),
    ("start_home", "Start"),
    ("start_new", "Neu"),
    ("start_open", "Öffnen"),
    ("start_options", "Optionen"),
    ("start_theme_dark", "Dunkles Design"),
    ("start_theme_light", "Helles Design"),
    ("start_welcome", "Willkommen"),
    ("start_subtitle", "Arbeitsmappe aus Vorlage erstellen oder .xlsx / .cgrid öffnen"),
    ("start_templates", "Vorlagen"),
    ("tpl_blank", "Leere Mappe"),
    ("tpl_blank_sub", "Leeres Blatt 1M × 16k"),
    ("tpl_budget", "Budget"),
    ("tpl_budget_sub", "Plan / Ist / Abweichung"),
    ("tpl_tracker", "Aufgaben"),
    ("tpl_tracker_sub", "Verantwortlich & Fortschritt"),
    ("tpl_schedule", "Zeitplan"),
    ("tpl_schedule_sub", "Phasen und Dauer"),
    ("start_recent", "Zuletzt"),
    ("start_pinned", "Angeheftet"),
    ("start_search", "Dateien suchen..."),
    ("start_no_recent", "Noch keine letzten Dateien"),
    ("start_no_pinned", "Noch keine angehefteten Dateien"),
    ("start_recent_hint", "Öffnen Sie eine .xlsx- oder .cgrid-Datei zum Anheften"),
    ("options_title", "Optionen"),
    ("options_saved", "Optionen gespeichert"),
    ("options_cancel", "Abbrechen"),
    ("opt_cat_general", "Allgemein"),
    ("opt_cat_formulas", "Formeln"),
    ("opt_cat_data", "Daten"),
    ("opt_cat_proofing", "Rechtschreibung"),
    ("opt_cat_save", "Speichern"),
    ("opt_cat_language", "Sprache"),
    ("opt_cat_accessibility", "Barrierefreiheit"),
    ("opt_cat_advanced", "Erweitert"),
    ("opt_cat_ribbon", "Menüband anpassen"),
    ("opt_cat_qat", "Schnellzugriff"),
    ("opt_cat_addins", "Add-Ins"),
    ("opt_cat_trust", "Sicherheit"),
    ("opt_theme", "Design"),
    ("opt_theme_system", "System"),
    ("opt_theme_light", "Hell"),
    ("opt_theme_dark", "Dunkel"),
    ("opt_default_font", "Standardschriftart"),
    ("opt_size", "Größe:"),
    ("opt_sheets_new", "Blätter in neuer Mappe"),
    ("opt_calc_mode", "Berechnungsmodus"),
    ("opt_calc_auto", "Automatisch"),
    ("opt_calc_except_tables", "Außer Tabellen"),
    ("opt_calc_manual", "Manuell"),
    ("opt_iterative", "Iterative Berechnung aktivieren"),
    ("opt_max_iter", "Max. Iterationen:"),
    ("opt_max_delta", "Max. Änderung:"),
    ("opt_ref_style", "Bezugsart"),
    ("opt_precision_displayed", "Genauigkeit wie angezeigt"),
    ("opt_spell_check", "Rechtschreibung während der Eingabe"),
    ("opt_autosave", "AutoSpeichern aktivieren"),
    ("opt_autosave_interval", "Intervall (Sek.):"),
    ("opt_language_label", "Sprache (i18n-locales)"),
    ("opt_a11y_hints", "Tastatur- und Fokushinweise anzeigen (WCAG 2.x AA)"),
    ("opt_allow_plugins", "Lokale WASM-Plugins erlauben (Sandbox)"),
    ("opt_macro_security", "Makro- & Add-In-Sicherheit"),
    ("opt_allow_vba", "VBA-Skripte in Sandbox erlauben"),
    ("opt_allow_udf", "Vertrauenswürdige UDF-Add-Ins erlauben"),
    ("ctx_cut", "Ausschneiden"),
    ("ctx_copy", "Kopieren"),
    ("ctx_paste", "Einfügen"),
    ("ctx_insert_row", "Zeile einfügen"),
    ("ctx_delete_row", "Zeile löschen"),
    ("ctx_clear", "Inhalt löschen"),
    ("ctx_filter", "Filter"),
    ("ctx_sort_asc", "Sortieren (A–Z)"),
    ("ctx_comment", "Kommentar"),
    ("ctx_format_cells", "Zellen formatieren…"),
    ("ctx_xray", "Spur / X-Ray"),
];

const FR_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Accueil"),
    ("tab_insert", "Insertion"),
    ("tab_formulas", "Formules"),
    ("tab_data", "Données"),
    ("tab_review", "Révision"),
    ("tab_view", "Affichage"),
    ("command_palette", "Palette de commandes"),
    ("ready", "Prêt"),
    ("start_home", "Accueil"),
    ("start_new", "Nouveau"),
    ("start_open", "Ouvrir"),
    ("start_options", "Options"),
    ("start_theme_dark", "Thème sombre"),
    ("start_theme_light", "Thème clair"),
    ("start_welcome", "Bienvenue"),
    ("start_subtitle", "Créer un classeur depuis un modèle ou ouvrir .xlsx / .cgrid"),
    ("start_templates", "Modèles"),
    ("tpl_blank", "Classeur vierge"),
    ("tpl_blank_sub", "Feuille 1M × 16k"),
    ("tpl_budget", "Budget"),
    ("tpl_budget_sub", "Prévu / Réel / Écart"),
    ("tpl_tracker", "Suivi de tâches"),
    ("tpl_tracker_sub", "Responsable et progrès"),
    ("tpl_schedule", "Planning"),
    ("tpl_schedule_sub", "Phases et durée"),
    ("start_recent", "Récents"),
    ("start_pinned", "Épinglés"),
    ("start_search", "Rechercher un fichier..."),
    ("start_no_recent", "Aucun fichier récent"),
    ("start_no_pinned", "Aucun fichier épinglé"),
    ("start_recent_hint", "Ouvrez un fichier .xlsx ou .cgrid pour l'épingler"),
    ("options_title", "Options"),
    ("options_saved", "Options enregistrées"),
    ("options_cancel", "Annuler"),
    ("opt_cat_general", "Général"),
    ("opt_cat_formulas", "Formules"),
    ("opt_cat_data", "Données"),
    ("opt_cat_proofing", "Vérification"),
    ("opt_cat_save", "Enregistrement"),
    ("opt_cat_language", "Langue"),
    ("opt_cat_accessibility", "Accessibilité"),
    ("opt_cat_advanced", "Avancé"),
    ("opt_cat_ribbon", "Personnaliser le ruban"),
    ("opt_cat_qat", "Accès rapide"),
    ("opt_cat_addins", "Compléments"),
    ("opt_cat_trust", "Sécurité"),
    ("opt_theme", "Thème"),
    ("opt_theme_system", "Système"),
    ("opt_theme_light", "Clair"),
    ("opt_theme_dark", "Sombre"),
    ("opt_default_font", "Police par défaut"),
    ("opt_size", "Taille :"),
    ("opt_sheets_new", "Feuilles par nouveau classeur"),
    ("opt_calc_mode", "Mode de calcul"),
    ("opt_calc_auto", "Automatique"),
    ("opt_calc_except_tables", "Sauf tables"),
    ("opt_calc_manual", "Manuel"),
    ("opt_iterative", "Activer le calcul itératif"),
    ("opt_max_iter", "Itérations max. :"),
    ("opt_max_delta", "Écart max. (delta) :"),
    ("opt_ref_style", "Style de référence"),
    ("opt_precision_displayed", "Précision telle qu'affichée"),
    ("opt_spell_check", "Vérifier l'orthographe à la saisie"),
    ("opt_autosave", "Activer l'enregistrement auto"),
    ("opt_autosave_interval", "Intervalle (s) :"),
    ("opt_language_label", "Langue (i18n-locales)"),
    ("opt_a11y_hints", "Afficher les indices clavier (WCAG 2.x AA)"),
    ("opt_allow_plugins", "Autoriser les plugins WASM (sandbox)"),
    ("opt_macro_security", "Sécurité macros & compléments"),
    ("opt_allow_vba", "Autoriser les scripts VBA en sandbox"),
    ("opt_allow_udf", "Autoriser les UDF de confiance"),
    ("ctx_cut", "Couper"),
    ("ctx_copy", "Copier"),
    ("ctx_paste", "Coller"),
    ("ctx_insert_row", "Insérer une ligne"),
    ("ctx_delete_row", "Supprimer la ligne"),
    ("ctx_clear", "Effacer le contenu"),
    ("ctx_filter", "Filtrer"),
    ("ctx_sort_asc", "Trier (A–Z)"),
    ("ctx_comment", "Commentaire"),
    ("ctx_format_cells", "Format de cellule…"),
    ("ctx_xray", "Tracer / X-Ray"),
];

const ES_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "Inicio"),
    ("tab_insert", "Insertar"),
    ("tab_formulas", "Fórmulas"),
    ("tab_data", "Datos"),
    ("tab_review", "Revisar"),
    ("tab_view", "Vista"),
    ("command_palette", "Paleta de comandos"),
    ("ready", "Listo"),
    ("start_home", "Inicio"),
    ("start_new", "Nuevo"),
    ("start_open", "Abrir"),
    ("start_options", "Opciones"),
    ("start_theme_dark", "Tema oscuro"),
    ("start_theme_light", "Tema claro"),
    ("start_welcome", "Bienvenido"),
    ("start_subtitle", "Crea un libro desde plantilla o abre .xlsx / .cgrid"),
    ("start_templates", "Plantillas"),
    ("tpl_blank", "Libro en blanco"),
    ("tpl_blank_sub", "Hoja 1M × 16k"),
    ("tpl_budget", "Presupuesto"),
    ("tpl_budget_sub", "Plan / Real / Variación"),
    ("tpl_tracker", "Tareas"),
    ("tpl_tracker_sub", "Responsable y progreso"),
    ("tpl_schedule", "Calendario"),
    ("tpl_schedule_sub", "Fases y duración"),
    ("start_recent", "Recientes"),
    ("start_pinned", "Fijados"),
    ("start_search", "Buscar archivos..."),
    ("start_no_recent", "Sin archivos recientes"),
    ("start_no_pinned", "Sin archivos fijados"),
    ("start_recent_hint", "Abre un .xlsx o .cgrid para fijarlo aquí"),
    ("options_title", "Opciones"),
    ("options_saved", "Opciones guardadas"),
    ("options_cancel", "Cancelar"),
    ("opt_cat_general", "General"),
    ("opt_cat_formulas", "Fórmulas"),
    ("opt_cat_data", "Datos"),
    ("opt_cat_proofing", "Revisión"),
    ("opt_cat_save", "Guardar"),
    ("opt_cat_language", "Idioma"),
    ("opt_cat_accessibility", "Accesibilidad"),
    ("opt_cat_advanced", "Avanzado"),
    ("opt_cat_ribbon", "Cinta de opciones"),
    ("opt_cat_qat", "Acceso rápido"),
    ("opt_cat_addins", "Complementos"),
    ("opt_cat_trust", "Seguridad"),
    ("opt_theme", "Tema"),
    ("opt_theme_system", "Sistema"),
    ("opt_theme_light", "Claro"),
    ("opt_theme_dark", "Oscuro"),
    ("opt_default_font", "Fuente predeterminada"),
    ("opt_size", "Tamaño:"),
    ("opt_sheets_new", "Hojas en nuevo libro"),
    ("opt_calc_mode", "Modo de cálculo"),
    ("opt_calc_auto", "Automático"),
    ("opt_calc_except_tables", "Excepto tablas"),
    ("opt_calc_manual", "Manual"),
    ("opt_iterative", "Habilitar cálculo iterativo"),
    ("opt_max_iter", "Máx. iteraciones:"),
    ("opt_max_delta", "Cambio máx. (delta):"),
    ("opt_ref_style", "Estilo de referencia"),
    ("opt_precision_displayed", "Precisión como se muestra"),
    ("opt_spell_check", "Revisar ortografía al escribir"),
    ("opt_autosave", "Activar autoguardado"),
    ("opt_autosave_interval", "Intervalo (seg):"),
    ("opt_language_label", "Idioma (i18n-locales)"),
    ("opt_a11y_hints", "Mostrar pistas de teclado (WCAG 2.x AA)"),
    ("opt_allow_plugins", "Permitir plugins WASM (sandbox)"),
    ("opt_macro_security", "Seguridad de macros"),
    ("opt_allow_vba", "Permitir scripts VBA en sandbox"),
    ("opt_allow_udf", "Permitir complementos UDF"),
    ("ctx_cut", "Cortar"),
    ("ctx_copy", "Copiar"),
    ("ctx_paste", "Pegar"),
    ("ctx_insert_row", "Insertar fila"),
    ("ctx_delete_row", "Eliminar fila"),
    ("ctx_clear", "Borrar contenido"),
    ("ctx_filter", "Filtrar"),
    ("ctx_sort_asc", "Ordenar (A–Z)"),
    ("ctx_comment", "Comentario"),
    ("ctx_format_cells", "Formato de celdas…"),
    ("ctx_xray", "Rastrear / X-Ray"),
];

const AR_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "الرئيسية"),
    ("tab_insert", "إدراج"),
    ("tab_formulas", "الصيغ"),
    ("tab_data", "البيانات"),
    ("tab_review", "مراجعة"),
    ("tab_view", "عرض"),
    ("command_palette", "لوحة الأوامر"),
    ("ready", "جاهز"),
    ("start_home", "الرئيسية"),
    ("start_new", "جديد"),
    ("start_open", "فتح"),
    ("start_options", "خيارات"),
    ("start_theme_dark", "الوضع الداكن"),
    ("start_theme_light", "الوضع الفاتح"),
    ("start_welcome", "مرحبًا"),
    ("start_subtitle", "أنشئ مصنفًا من قالب أو افتح ملف .xlsx / .cgrid"),
    ("start_templates", "القوالب"),
    ("tpl_blank", "مصنف فارغ"),
    ("tpl_blank_sub", "ورقة 1M × 16k"),
    ("tpl_budget", "الميزانية"),
    ("tpl_budget_sub", "خطة / فعلي / فرق"),
    ("tpl_tracker", "تتبع المهام"),
    ("tpl_tracker_sub", "المسؤول والتقدم"),
    ("tpl_schedule", "الجدول"),
    ("tpl_schedule_sub", "المراحل والمدة"),
    ("start_recent", "الأخيرة"),
    ("start_pinned", "المثبتة"),
    ("start_search", "بحث عن ملف..."),
    ("start_no_recent", "لا توجد ملفات أخيرة"),
    ("start_no_pinned", "لا توجد ملفات مثبتة"),
    ("start_recent_hint", "افتح ملف .xlsx أو .cgrid لتثبيته هنا"),
    ("options_title", "خيارات"),
    ("options_saved", "تم حفظ الخيارات"),
    ("options_cancel", "إلغاء"),
    ("opt_cat_general", "عام"),
    ("opt_cat_formulas", "الصيغ"),
    ("opt_cat_data", "البيانات"),
    ("opt_cat_proofing", "التدقيق"),
    ("opt_cat_save", "حفظ"),
    ("opt_cat_language", "اللغة"),
    ("opt_cat_accessibility", "سهولة الوصول"),
    ("opt_cat_advanced", "متقدم"),
    ("opt_cat_ribbon", "تخصيص الشريط"),
    ("opt_cat_qat", "الوصول السريع"),
    ("opt_cat_addins", "الوظائف الإضافية"),
    ("opt_cat_trust", "مركز التوثيق"),
    ("opt_theme", "المظهر"),
    ("opt_theme_system", "النظام"),
    ("opt_theme_light", "فاتح"),
    ("opt_theme_dark", "داكن"),
    ("opt_default_font", "الخط الافتراضي"),
    ("opt_size", "الحجم:"),
    ("opt_sheets_new", "الأوراق في مصنف جديد"),
    ("opt_calc_mode", "وضع الحساب"),
    ("opt_calc_auto", "تلقائي"),
    ("opt_calc_except_tables", "باستثناء الجداول"),
    ("opt_calc_manual", "يدوي"),
    ("opt_iterative", "تفعيل الحساب التكراري"),
    ("opt_max_iter", "الحد الأقصى للتكرار:"),
    ("opt_max_delta", "التغير الأقصى:"),
    ("opt_ref_style", "نمط المرجع"),
    ("opt_precision_displayed", "الدقة كما تظهر"),
    ("opt_spell_check", "تدقيق إملائي أثناء الكتابة"),
    ("opt_autosave", "تفعيل الحفظ التلقائي"),
    ("opt_autosave_interval", "الفاصل (ثانية):"),
    ("opt_language_label", "لغة الواجهة (i18n-locales)"),
    ("opt_a11y_hints", "إظهار تلميحات لوحة المفاتيح"),
    ("opt_allow_plugins", "السماح بإضافات WASM"),
    ("opt_macro_security", "أمان وحدات الماكرو"),
    ("opt_allow_vba", "السماح بسكربتات VBA"),
    ("opt_allow_udf", "السماح بإضافات UDF الموثوقة"),
    ("ctx_cut", "قص"),
    ("ctx_copy", "نسخ"),
    ("ctx_paste", "لصق"),
    ("ctx_insert_row", "إدراج صف"),
    ("ctx_delete_row", "حذف صف"),
    ("ctx_clear", "مسح المحتوى"),
    ("ctx_filter", "تصفية"),
    ("ctx_sort_asc", "فرز (A–Z)"),
    ("ctx_comment", "تعليق"),
    ("ctx_format_cells", "تنسيق الخلايا…"),
    ("ctx_xray", "تتبع / X-Ray"),
];

const JA_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "ホーム"),
    ("tab_insert", "挿入"),
    ("tab_formulas", "数式"),
    ("tab_data", "データ"),
    ("tab_review", "校閲"),
    ("tab_view", "表示"),
    ("command_palette", "コマンドパレット"),
    ("ready", "準備完了"),
    ("start_home", "ホーム"),
    ("start_new", "新規"),
    ("start_open", "開く"),
    ("start_options", "オプション"),
    ("start_theme_dark", "ダークテーマ"),
    ("start_theme_light", "ライトテーマ"),
    ("start_welcome", "ようこそ"),
    ("start_subtitle", "テンプレートから作成するか .xlsx / .cgrid を開きます"),
    ("start_templates", "テンプレート"),
    ("tpl_blank", "空白のブック"),
    ("tpl_blank_sub", "1M × 16k シート"),
    ("tpl_budget", "予算"),
    ("tpl_budget_sub", "計画 / 実績 / 差異"),
    ("tpl_tracker", "タスク管理"),
    ("tpl_tracker_sub", "担当者と進捗"),
    ("tpl_schedule", "スケジュール"),
    ("tpl_schedule_sub", "フェーズと期間"),
    ("start_recent", "最近"),
    ("start_pinned", "ピン留め"),
    ("start_search", "ファイルを検索..."),
    ("start_no_recent", "最近のファイルはありません"),
    ("start_no_pinned", "ピン留めされたファイルはありません"),
    ("start_recent_hint", ".xlsx または .cgrid を開いてピン留めできます"),
    ("options_title", "オプション"),
    ("options_saved", "オプションを保存しました"),
    ("options_cancel", "キャンセル"),
    ("opt_cat_general", "全般"),
    ("opt_cat_formulas", "数式"),
    ("opt_cat_data", "データ"),
    ("opt_cat_proofing", "文章校正"),
    ("opt_cat_save", "保存"),
    ("opt_cat_language", "言語"),
    ("opt_cat_accessibility", "アクセシビリティ"),
    ("opt_cat_advanced", "詳細設定"),
    ("opt_cat_ribbon", "リボンの設定"),
    ("opt_cat_qat", "クイックアクセス"),
    ("opt_cat_addins", "アドイン"),
    ("opt_cat_trust", "セキュリティ"),
    ("opt_theme", "テーマ"),
    ("opt_theme_system", "システム"),
    ("opt_theme_light", "ライト"),
    ("opt_theme_dark", "ダーク"),
    ("opt_default_font", "既定のフォント"),
    ("opt_size", "サイズ:"),
    ("opt_sheets_new", "新規ブックのシート数"),
    ("opt_calc_mode", "計算方法"),
    ("opt_calc_auto", "自動"),
    ("opt_calc_except_tables", "テーブル以外自動"),
    ("opt_calc_manual", "手動"),
    ("opt_iterative", "反復計算を有効にする"),
    ("opt_max_iter", "最大反復回数:"),
    ("opt_max_delta", "変化の最大値:"),
    ("opt_ref_style", "参照形式"),
    ("opt_precision_displayed", "表示桁数で計算する"),
    ("opt_spell_check", "入力時にスペルチェック"),
    ("opt_autosave", "自動保存を有効にする"),
    ("opt_autosave_interval", "間隔 (秒):"),
    ("opt_language_label", "表示言語 (i18n-locales)"),
    ("opt_a11y_hints", "キーボードヒントを表示"),
    ("opt_allow_plugins", "ローカルWASMプラグインを許可"),
    ("opt_macro_security", "マクロとアドインのセキュリティ"),
    ("opt_allow_vba", "サンドボックスVBAを許可"),
    ("opt_allow_udf", "信頼済みUDFを許可"),
    ("ctx_cut", "切り取り"),
    ("ctx_copy", "コピー"),
    ("ctx_paste", "貼り付け"),
    ("ctx_insert_row", "行の挿入"),
    ("ctx_delete_row", "行の削除"),
    ("ctx_clear", "内容のクリア"),
    ("ctx_filter", "フィルター"),
    ("ctx_sort_asc", "昇順 (A–Z)"),
    ("ctx_comment", "コメント"),
    ("ctx_format_cells", "セルの書式設定…"),
    ("ctx_xray", "トレース / X-Ray"),
];

const ZH_UI: &[(&str, &str)] = &[
    ("app_name", "ClearGrid"),
    ("tab_home", "开始"),
    ("tab_insert", "插入"),
    ("tab_formulas", "公式"),
    ("tab_data", "数据"),
    ("tab_review", "审阅"),
    ("tab_view", "视图"),
    ("command_palette", "命令面板"),
    ("ready", "就绪"),
    ("start_home", "主页"),
    ("start_new", "新建"),
    ("start_open", "打开"),
    ("start_options", "选项"),
    ("start_theme_dark", "深色主题"),
    ("start_theme_light", "浅色主题"),
    ("start_welcome", "欢迎使用"),
    ("start_subtitle", "从模板创建工作簿或打开 .xlsx / .cgrid"),
    ("start_templates", "模板"),
    ("tpl_blank", "空白工作簿"),
    ("tpl_blank_sub", "1M × 16k 工作表"),
    ("tpl_budget", "预算"),
    ("tpl_budget_sub", "计划 / 实际 / 差异"),
    ("tpl_tracker", "任务跟踪"),
    ("tpl_tracker_sub", "负责人与进度"),
    ("tpl_schedule", "日程表"),
    ("tpl_schedule_sub", "阶段与工期"),
    ("start_recent", "最近"),
    ("start_pinned", "已固定"),
    ("start_search", "搜索文件..."),
    ("start_no_recent", "暂无最近文件"),
    ("start_no_pinned", "暂无固定文件"),
    ("start_recent_hint", "打开 .xlsx 或 .cgrid 文件并在此固定"),
    ("options_title", "选项"),
    ("options_saved", "选项已保存"),
    ("options_cancel", "取消"),
    ("opt_cat_general", "常规"),
    ("opt_cat_formulas", "公式"),
    ("opt_cat_data", "数据"),
    ("opt_cat_proofing", "校对"),
    ("opt_cat_save", "保存"),
    ("opt_cat_language", "语言"),
    ("opt_cat_accessibility", "辅助功能"),
    ("opt_cat_advanced", "高级"),
    ("opt_cat_ribbon", "自定义功能区"),
    ("opt_cat_qat", "快速访问工具栏"),
    ("opt_cat_addins", "加载项"),
    ("opt_cat_trust", "信任中心"),
    ("opt_theme", "主题"),
    ("opt_theme_system", "系统"),
    ("opt_theme_light", "浅色"),
    ("opt_theme_dark", "深色"),
    ("opt_default_font", "默认字体"),
    ("opt_size", "字号:"),
    ("opt_sheets_new", "新建工作簿工作表数"),
    ("opt_calc_mode", "计算模式"),
    ("opt_calc_auto", "自动"),
    ("opt_calc_except_tables", "除数据表外"),
    ("opt_calc_manual", "手动"),
    ("opt_iterative", "启用迭代计算"),
    ("opt_max_iter", "最大迭代次数:"),
    ("opt_max_delta", "最大误差:"),
    ("opt_ref_style", "引用样式"),
    ("opt_precision_displayed", "以显示精度为准"),
    ("opt_spell_check", "输入时检查拼写"),
    ("opt_autosave", "启用自动保存"),
    ("opt_autosave_interval", "间隔(秒):"),
    ("opt_language_label", "界面语言 (i18n-locales)"),
    ("opt_a11y_hints", "显示键盘与焦点提示"),
    ("opt_allow_plugins", "允许本地 WASM 插件"),
    ("opt_macro_security", "宏与加载项安全"),
    ("opt_allow_vba", "允许沙箱 VBA 脚本"),
    ("opt_allow_udf", "允许受信任的 UDF"),
    ("ctx_cut", "剪切"),
    ("ctx_copy", "复制"),
    ("ctx_paste", "粘贴"),
    ("ctx_insert_row", "插入行"),
    ("ctx_delete_row", "删除行"),
    ("ctx_clear", "清除内容"),
    ("ctx_filter", "筛选"),
    ("ctx_sort_asc", "升序 (A–Z)"),
    ("ctx_comment", "批注"),
    ("ctx_format_cells", "设置单元格格式…"),
    ("ctx_xray", "追踪 / X-Ray"),
];

const RU_FNS: &[(&str, &str)] = &[
    ("SUM", "СУММ"),
    ("AVERAGE", "СРЗНАЧ"),
    ("COUNT", "СЧЁТ"),
    ("COUNTA", "СЧЁТЗ"),
    ("IF", "ЕСЛИ"),
    ("IFERROR", "ЕСЛИОШИБКА"),
    ("AND", "И"),
    ("OR", "ИЛИ"),
    ("NOT", "НЕ"),
    ("VLOOKUP", "ВПР"),
    ("HLOOKUP", "ГПР"),
    ("XLOOKUP", "ПРОСМОТРX"),
    ("INDEX", "ИНДЕКС"),
    ("MATCH", "ПОИСКПОЗ"),
    ("SUMIF", "СУММЕСЛИ"),
    ("COUNTIF", "СЧЁТЕСЛИ"),
    ("REGEXTEST", "РЕГТЕСТ"),
    ("REGEXEXTRACT", "РЕГИЗВЛЕЧЬ"),
    ("REGEXREPLACE", "РЕГЗАМЕНИТЬ"),
];

const DE_FNS: &[(&str, &str)] = &[
    ("SUM", "SUMME"),
    ("AVERAGE", "MITTELWERT"),
    ("COUNT", "ANZAHL"),
    ("IF", "WENN"),
    ("IFERROR", "WENNFEHLER"),
    ("AND", "UND"),
    ("OR", "ODER"),
    ("NOT", "NICHT"),
    ("VLOOKUP", "SVERWEIS"),
    ("HLOOKUP", "WVERWEIS"),
    ("XLOOKUP", "XVERWEIS"),
    ("INDEX", "INDEX"),
    ("MATCH", "VERGLEICH"),
];

const FR_FNS: &[(&str, &str)] = &[
    ("SUM", "SOMME"),
    ("AVERAGE", "MOYENNE"),
    ("COUNT", "NB"),
    ("IF", "SI"),
    ("IFERROR", "SIERREUR"),
    ("AND", "ET"),
    ("OR", "OU"),
    ("NOT", "NON"),
    ("VLOOKUP", "RECHERCHEV"),
    ("HLOOKUP", "RECHERCHEH"),
    ("XLOOKUP", "RECHERCHEX"),
];

const ES_FNS: &[(&str, &str)] = &[
    ("SUM", "SUMA"),
    ("AVERAGE", "PROMEDIO"),
    ("COUNT", "CONTAR"),
    ("IF", "SI"),
    ("IFERROR", "SI.ERROR"),
    ("AND", "Y"),
    ("OR", "O"),
    ("NOT", "NO"),
    ("VLOOKUP", "BUSCARV"),
    ("HLOOKUP", "BUSCARH"),
    ("XLOOKUP", "BUSCARX"),
];

const DOT_COMMA_SEP: Separators = Separators {
    decimal: '.',
    thousands: ',',
    argument: ',',
    array_column: ',',
    array_row: ';',
};

const COMMA_SPACE_SEP: Separators = Separators {
    decimal: ',',
    thousands: ' ',
    argument: ';',
    array_column: '\\',
    array_row: ';',
};

const COMMA_DOT_SEP: Separators = Separators {
    decimal: ',',
    thousands: '.',
    argument: ';',
    array_column: '\\',
    array_row: ';',
};

pub fn supported_locales() -> &'static [&'static str] {
    SUPPORTED_CODES
}

pub fn locale_spec(code: &str) -> LocaleSpec {
    match code.to_ascii_lowercase().as_str() {
        "ru" => LocaleSpec {
            code: "ru",
            direction: Direction::Ltr,
            separators: COMMA_SPACE_SEP,
            ui: RU_UI,
            functions: RU_FNS,
        },
        "uk" => LocaleSpec {
            code: "uk",
            direction: Direction::Ltr,
            separators: COMMA_SPACE_SEP,
            ui: UK_UI,
            functions: &[],
        },
        "de" => LocaleSpec {
            code: "de",
            direction: Direction::Ltr,
            separators: COMMA_DOT_SEP,
            ui: DE_UI,
            functions: DE_FNS,
        },
        "fr" => LocaleSpec {
            code: "fr",
            direction: Direction::Ltr,
            separators: COMMA_SPACE_SEP,
            ui: FR_UI,
            functions: FR_FNS,
        },
        "es" => LocaleSpec {
            code: "es",
            direction: Direction::Ltr,
            separators: COMMA_DOT_SEP,
            ui: ES_UI,
            functions: ES_FNS,
        },
        "ar" => LocaleSpec {
            code: "ar",
            direction: Direction::Rtl,
            separators: DOT_COMMA_SEP,
            ui: AR_UI,
            functions: &[],
        },
        "ja" => LocaleSpec {
            code: "ja",
            direction: Direction::Ltr,
            separators: DOT_COMMA_SEP,
            ui: JA_UI,
            functions: &[],
        },
        "zh" => LocaleSpec {
            code: "zh",
            direction: Direction::Ltr,
            separators: DOT_COMMA_SEP,
            ui: ZH_UI,
            functions: &[],
        },
        _ => LocaleSpec {
            code: "en",
            direction: Direction::Ltr,
            separators: DOT_COMMA_SEP,
            ui: EN_UI,
            functions: &[],
        },
    }
}

pub fn is_rtl(code: &str) -> bool {
    locale_spec(code).direction == Direction::Rtl
}

pub fn ui_lookup(code: &str, key: &str) -> Option<&'static str> {
    let spec = locale_spec(code);
    spec.ui.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

pub fn ui_text(code: &str, key: &'static str) -> &'static str {
    ui_lookup(code, key)
        .or_else(|| ui_lookup("en", key))
        .unwrap_or(key)
}

pub fn locale_display_name(code: &str) -> &'static str {
    match code.to_ascii_lowercase().as_str() {
        "en" => "English (en)",
        "de" => "Deutsch (de)",
        "fr" => "Français (fr)",
        "es" => "Español (es)",
        "uk" => "Українська (uk)",
        "ru" => "Русский (ru)",
        "ar" => "العربية (ar)",
        "ja" => "日本語 (ja)",
        "zh" => "中文 (zh)",
        _ => "English (en)",
    }
}

pub fn ui_key_parity_gaps(code: &str) -> Vec<&'static str> {
    let spec = locale_spec(code);
    EN_UI
        .iter()
        .filter(|(ek, _)| !spec.ui.iter().any(|(k, _)| k == ek))
        .map(|(ek, _)| *ek)
        .collect()
}

pub fn localize_formula(canonical: &str, locale: &str) -> String {
    let spec = locale_spec(locale);
    if spec.code == "en" {
        return canonical.to_owned();
    }
    transform_formula(canonical, spec, true)
}

pub fn canonicalize_formula(localized: &str, locale: &str) -> String {
    let spec = locale_spec(locale);
    if spec.code == "en" {
        return localized.to_owned();
    }
    transform_formula(localized, spec, false)
}

fn transform_formula(input: &str, spec: LocaleSpec, to_local: bool) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 8);
    let mut i = 0;
    let mut brace_depth = 0usize;

    let src_dec = if to_local { '.' } else { spec.separators.decimal };
    let dst_dec = if to_local { spec.separators.decimal } else { '.' };
    let src_arg = if to_local { ',' } else { spec.separators.argument };
    let dst_arg = if to_local { spec.separators.argument } else { ',' };
    let src_arr = if to_local { ',' } else { spec.separators.array_column };
    let dst_arr = if to_local { spec.separators.array_column } else { ',' };

    while i < chars.len() {
        let c = chars[i];

        // Double-quoted string literal (preserve verbatim including `""` escapes).
        if c == '"' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let sc = chars[i];
                out.push(sc);
                i += 1;
                if sc == '"' {
                    if i < chars.len() && chars[i] == '"' {
                        out.push('"');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        // Single-quoted sheet name (preserve verbatim including `''` escapes).
        if c == '\'' {
            out.push(c);
            i += 1;
            while i < chars.len() {
                let sc = chars[i];
                out.push(sc);
                i += 1;
                if sc == '\'' {
                    if i < chars.len() && chars[i] == '\'' {
                        out.push('\'');
                        i += 1;
                    } else {
                        break;
                    }
                }
            }
            continue;
        }

        if c == '{' {
            brace_depth += 1;
            out.push(c);
            i += 1;
            continue;
        }
        if c == '}' {
            brace_depth = brace_depth.saturating_sub(1);
            out.push(c);
            i += 1;
            continue;
        }

        // Number token: swap decimal separator inside numeric literals.
        if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == src_dec) {
                if chars[i] == src_dec {
                    // Only treat as decimal separator when followed by a digit (avoids swallowing arg separator).
                    if i + 1 < chars.len() && chars[i + 1].is_ascii_digit() {
                        out.push(dst_dec);
                    } else {
                        break;
                    }
                } else {
                    out.push(chars[i]);
                }
                i += 1;
            }
            continue;
        }

        // Identifiers (including Unicode Cyrillic/Latin function names).
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '.') {
                i += 1;
            }
            let ident: String = chars[start..i].iter().collect();
            let is_fn_call = i < chars.len() && chars[i] == '(';
            if is_fn_call {
                let mapped = if to_local {
                    spec.functions
                        .iter()
                        .find(|(en, _)| en.eq_ignore_ascii_case(&ident))
                        .map(|(_, loc)| (*loc).to_owned())
                        .unwrap_or(ident)
                } else {
                    let up = ident.to_uppercase();
                    spec.functions
                        .iter()
                        .find(|(_, loc)| loc.to_uppercase() == up)
                        .map(|(en, _)| (*en).to_owned())
                        .unwrap_or(ident)
                };
                out.push_str(&mapped);
            } else {
                out.push_str(&ident);
            }
            continue;
        }

        if brace_depth > 0 && c == src_arr {
            out.push(dst_arr);
            i += 1;
            continue;
        }
        if brace_depth == 0 && c == src_arg {
            out.push(dst_arg);
            i += 1;
            continue;
        }

        out.push(c);
        i += 1;
    }

    out
}

/// Formats a number with locale-specific decimal point and thousands grouping separator.
pub fn format_number_locale(raw: f64, decimals: usize, locale: &str) -> String {
    let spec = locale_spec(locale);
    let n = if raw == 0.0 { 0.0 } else { raw };
    let negative = n.is_sign_negative();
    let formatted = format!("{:.decimals$}", n.abs());
    let (int_part, frac_part) = match formatted.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (formatted.as_str(), None),
    };

    let mut grouped = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, ch) in int_part.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(spec.separators.thousands);
        }
        grouped.push(ch);
    }
    let grouped_int: String = grouped.chars().rev().collect();

    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&grouped_int);
    if let Some(frac) = frac_part {
        if !frac.is_empty() {
            out.push(spec.separators.decimal);
            out.push_str(frac);
        }
    }
    out
}
