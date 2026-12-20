use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    Fa,
    En,
}

impl Default for Language {
    fn default() -> Self {
        Self::Fa
    }
}

impl Language {
    pub fn is_rtl(self) -> bool {
        self == Self::Fa
    }

    pub fn toggle(self) -> Self {
        match self {
            Self::Fa => Self::En,
            Self::En => Self::Fa,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fa => "فارسی",
            Self::En => "English",
        }
    }
}

/// Complete bilingual strings (Persian & English).
pub struct Strings(pub Language);

impl Strings {
    pub fn t(&self, fa: &'static str, en: &'static str) -> &'static str {
        match self.0 {
            Language::Fa => fa,
            Language::En => en,
        }
    }

    pub fn app_title(&self) -> &'static str {
        self.t("سینه‌سورت — مرتب‌ساز کتابخانه فیلم و سریال", "CineSort — Media Library Organizer")
    }

    pub fn nav_setup(&self) -> &'static str { self.t("شروع و مسیرها", "Setup") }
    pub fn nav_preview(&self) -> &'static str { self.t("پیش‌نمایش", "Preview") }
    pub fn nav_history(&self) -> &'static str { self.t("تاریخچه", "History") }
    pub fn nav_settings(&self) -> &'static str { self.t("تنظیمات", "Settings") }

    pub fn portable_badge(&self) -> &'static str { self.t("حالت پورتابل", "Portable") }
    pub fn local_badge(&self) -> &'static str { self.t("حالت سیستمی", "AppData") }

    pub fn setup_heading(&self) -> &'static str { self.t("مرتب‌سازی کتابخانه", "Organize a library") }
    pub fn setup_subtitle(&self) -> &'static str {
        self.t(
            "فایل‌های ویدیویی و زیرنویس‌ها را بدون تغییر نام، به ساختار منظم Movie و Tv series منتقل می‌کند.",
            "Moves video files and companion subtitles into a clean Movie / Tv series library without renaming.",
        )
    }
    pub fn setup_subtitle_2(&self) -> &'static str {
        self.t(
            "هر اجرا ثبت ژورنال می‌شود و قابل بازگشت (Undo) است · پوشه‌ها را می‌توانید مستقیم روی پنجره بکشید و رها کنید.",
            "Every run is journaled and fully undoable · Drag & drop folders anywhere onto this window to add them.",
        )
    }
    pub fn download_folders(&self) -> &'static str { self.t("پوشه‌های مبدا (دانلودها)", "Source folders (Downloads)") }
    pub fn no_sources_yet(&self) -> &'static str { self.t("هنوز پوشه مبدایی اضافه نشده است — یک پوشه انتخاب کنید یا روی پنجره بکشید.", "No source folders added yet — pick a folder or drag & drop here.") }
    pub fn add_source(&self) -> &'static str { self.t("+ افزودن پوشه مبدا", "+ Add source folder") }
    pub fn remove(&self) -> &'static str { self.t("حذف", "Remove") }
    pub fn reveal(&self) -> &'static str { self.t("باز کردن در اکسپلورر", "Open folder") }
    pub fn destination_title(&self) -> &'static str { self.t("پوشه مقصد (کتابخانه نهایی)", "Destination library") }
    pub fn no_dest_yet(&self) -> &'static str { self.t("هنوز پوشه مقصدی انتخاب نشده است", "No destination library chosen yet") }
    pub fn choose_dest(&self) -> &'static str { self.t("انتخاب مقصد", "Choose destination") }
    pub fn scan_and_preview(&self) -> &'static str { self.t("اسکن و پیش‌نمایش", "Scan & Preview") }
    pub fn depth_label(&self) -> &'static str { self.t("عمق:", "Depth:") }
    pub fn subfolders_short(&self) -> &'static str { self.t("زیرپوشه‌ها", "Subfolders") }

    pub fn unfinished_banner(&self) -> &'static str {
        self.t(
            "اجرای ناتمام شناسایی شد (برنامه وسط انتقال بسته شده است):",
            "Interrupted run detected (app stopped mid-transfer):",
        )
    }
    pub fn close_interrupted(&self) -> &'static str { self.t("بستن به‌عنوان ناتمام", "Close as interrupted") }

    pub fn scanning_title(&self) -> &'static str { self.t("در حال اسکن و تحلیل فایل‌ها…", "Scanning & planning…") }
    pub fn scanning_sub(&self) -> &'static str {
        self.t(
            "در حال خواندن پوشه‌ها، تشخیص نام فیلم/سریال، بررسی تداخل‌ها و دریافت متادیتا.",
            "Walking folders, parsing release names, checking conflicts and fetching metadata.",
        )
    }
    pub fn cancel(&self) -> &'static str { self.t("انصراف", "Cancel") }

    pub fn preview_title(&self) -> &'static str { self.t("پیش‌نمایش مرتب‌سازی", "Preview Plan") }
    pub fn back(&self) -> &'static str { self.t("بازگشت", "Back") }
    pub fn organize_now(&self) -> &'static str { self.t("شروع انتقال", "Organize") }
    pub fn search_placeholder(&self) -> &'static str { self.t("جستجو در نام فایل یا مسیر مقصد…", "Search filenames or destinations…") }
    pub fn filter_all(&self) -> &'static str { self.t("همه", "All") }
    pub fn select_all(&self) -> &'static str { self.t("انتخاب همه آماده‌ها", "Select all ready") }
    pub fn select_none(&self) -> &'static str { self.t("لغو انتخاب همه", "Deselect all") }
    pub fn status_ready(&self) -> &'static str { self.t("آماده", "Ready") }
    pub fn status_conflict(&self) -> &'static str { self.t("تداخل", "Conflict") }
    pub fn status_review(&self) -> &'static str { self.t("نیاز به بررسی", "Needs review") }
    pub fn status_recent(&self) -> &'static str { self.t("در حال دانلود", "Downloading") }
    pub fn status_organized(&self) -> &'static str { self.t("مرتب‌شده", "Organized") }
    pub fn status_skipped(&self) -> &'static str { self.t("رد شده", "Skipped") }

    pub fn inspector_title(&self) -> &'static str { self.t("جزئیات و ویرایش", "Inspector") }
    pub fn inspector_empty(&self) -> &'static str { self.t("یک مورد را از لیست انتخاب کنید تا جزئیات و فرم ویرایش آن نمایش داده شود.", "Select an item from the list to inspect or edit it.") }
    pub fn label_title(&self) -> &'static str { self.t("عنوان", "Title") }
    pub fn label_series_title(&self) -> &'static str { self.t("نام سریال", "Series title") }
    pub fn label_year(&self) -> &'static str { self.t("سال (اختیاری)", "Year (optional)") }
    pub fn label_season(&self) -> &'static str { self.t("فصل", "Season") }
    pub fn label_episodes(&self) -> &'static str { self.t("قسمت‌ها", "Episodes") }
    pub fn label_file(&self) -> &'static str { self.t("فایل مبدا", "Source file") }
    pub fn label_dest(&self) -> &'static str { self.t("مسیر مقصد", "Target path") }
    pub fn label_size(&self) -> &'static str { self.t("حجم", "Size") }
    pub fn label_companions(&self) -> &'static str { self.t("زیرنویس‌های همراه", "Companion files") }
    pub fn label_type_movie(&self) -> &'static str { self.t("فیلم", "Movie") }
    pub fn label_type_episode(&self) -> &'static str { self.t("سریال", "TV Episode") }
    pub fn save_override_permanently(&self) -> &'static str { self.t("ذخیره دائمی این اصلاح برای اسکن‌های بعدی", "Remember this correction for future scans") }
    pub fn apply_replan(&self) -> &'static str { self.t("اعمال و برنامه‌ریزی مجدد", "Apply & Re-plan") }
    pub fn search_metadata(&self) -> &'static str { self.t("جستجو در TMDB / OMDb", "Search TMDB / OMDb") }
    pub fn conflict_resolve_title(&self) -> &'static str { self.t("حل تداخل فایل تکراری", "Resolve File Conflict") }
    pub fn conflict_keep_both(&self) -> &'static str { self.t("نگهداری هر دو (افزودن شماره)", "Keep Both (suffix)") }
    pub fn conflict_skip(&self) -> &'static str { self.t("رد کردن این فایل", "Skip File") }
    pub fn conflict_reset(&self) -> &'static str { self.t("بازنشانی تصمیم", "Reset choice") }

    pub fn running_title(&self) -> &'static str { self.t("در حال انتقال فایل‌ها…", "Organizing files…") }
    pub fn report_title(&self) -> &'static str { self.t("گزارش پایان عملیات", "Run Report") }
    pub fn report_cancelled(&self) -> &'static str { self.t("عملیات توسط کاربر متوقف شد (فایل‌های منتقل‌شده در ژورنال ثبت شدند).", "Run was cancelled by user (already moved files remain journaled).") }
    pub fn new_scan(&self) -> &'static str { self.t("اسکن جدید", "New Scan") }
    pub fn retry_failed(&self) -> &'static str { self.t("تلاش مجدد برای موارد ناموفق", "Retry Failed Items") }
    pub fn undo_this_run(&self) -> &'static str { self.t("بازگشت کامل این اجرا (Undo)", "Undo This Run") }
    pub fn confirm_undo_msg(&self) -> &'static str {
        self.t(
            "مطمئن هستید؟ تمام فایل‌های منتقل‌شده این اجرا به پوشه اصلی خود بازگردانده می‌شوند و پوشه‌های خالی ساخته شده حذف می‌گردند.",
            "Are you sure? Every file moved in this run will be returned to its original folder and empty created folders will be removed.",
        )
    }
    pub fn confirm_yes(&self) -> &'static str { self.t("بله، برگردان", "Yes, Undo") }

    pub fn history_title(&self) -> &'static str { self.t("تاریخچه اجراها و Undo", "Run History & Undo") }
    pub fn history_sub(&self) -> &'static str { self.t("تمام عملیات‌ها در دیتابیس SQLite ذخیره شده‌اند و در هر زمان قابل بازگشت هستند.", "Every run is stored in the local SQLite journal and can be rolled back.") }
    pub fn history_empty(&self) -> &'static str { self.t("هنوز هیچ اجرایی ثبت نشده است.", "No runs recorded yet.") }
    pub fn undo_btn(&self) -> &'static str { self.t("بازگشت (Undo)", "Undo") }

    pub fn settings_title(&self) -> &'static str { self.t("تنظیمات برنامه", "Settings") }
    pub fn settings_sub(&self) -> &'static str { self.t("تغییرات به‌صورت خودکار ذخیره می‌شوند.", "Changes are saved automatically.") }
    pub fn sec_appearance(&self) -> &'static str { self.t("ظاهر، زبان و حالت پورتابل", "Appearance, Language & Portable Mode") }
    pub fn sec_metadata(&self) -> &'static str { self.t("سرویس‌های متادیتا (TMDB و OMDb)", "Metadata Providers (TMDB / OMDb)") }
    pub fn sec_scanning(&self) -> &'static str { self.t("قوانین اسکن و فیلترها", "Scanning & Filters") }
    pub fn sec_naming(&self) -> &'static str { self.t("قالب نام‌گذاری پوشه‌ها", "Folder Naming Rules") }
    pub fn sec_posters(&self) -> &'static str { self.t("دانلود پوستر و کش", "Posters, Cache & Saved Overrides") }
    pub fn sec_about(&self) -> &'static str { self.t("درباره برنامه و بروزرسانی", "About & Updates") }

    pub fn theme_label(&self) -> &'static str { self.t("تم رنگی", "Color Theme") }
    pub fn theme_dark(&self) -> &'static str { self.t("تاریک (Atelier)", "Dark (Atelier)") }
    pub fn theme_standard_dark(&self) -> &'static str { self.t("تاریک معمولی", "Dark (Standard)") }
    pub fn theme_light(&self) -> &'static str { self.t("روشن (Paper)", "Light (Paper)") }
    pub fn lang_label(&self) -> &'static str { self.t("زبان رابط کاربری", "Interface Language") }
    pub fn data_dir_label(&self) -> &'static str { self.t("مسیر ذخیره داده‌ها:", "Data directory:") }

    pub fn test_tmdb(&self) -> &'static str { self.t("تست کلید TMDB", "Test TMDB") }
    pub fn test_omdb(&self) -> &'static str { self.t("تست کلید OMDb", "Test OMDb") }
    pub fn rating_imdb_only(&self) -> &'static str { self.t("فقط امتیاز IMDb استفاده شود (عدم استفاده از TMDB)", "Prefer IMDb rating only (no TMDB fallback)") }
    pub fn normalize_genres(&self) -> &'static str { self.t("یکسان‌سازی نام ژانرها (مثلاً Science Fiction → Sci-Fi)", "Normalize genre names (e.g. Science Fiction → Sci-Fi)") }

    pub fn ignore_samples(&self) -> &'static str { self.t("نادیده گرفتن فایل‌های Sample زیر ۱۰۰ مگابایت", "Ignore sample files under 100 MB") }
    pub fn include_subfolders(&self) -> &'static str { self.t("اسکن داخل زیرپوشه‌ها", "Include subfolders") }
    pub fn move_companions(&self) -> &'static str { self.t("انتقال زیرنویس‌های همراه (srt/ass/sub/...)", "Move companion subtitles (srt/ass/sub/...)") }
    pub fn age_guard(&self) -> &'static str { self.t("محافظت از فایل‌های در حال دانلود (ثانیه)", "Still-downloading age guard (seconds)") }
    pub fn max_depth(&self) -> &'static str { self.t("حداکثر عمق پوشه‌ها (سقف سراسری)", "Max folder depth (global ceiling)") }
    pub fn min_size_mb(&self) -> &'static str { self.t("حداقل حجم فایل ویدیو (مگابایت، ۰ = بدون محدودیت)", "Minimum video file size (MB, 0 = no limit)") }

    pub fn movie_folders(&self) -> &'static str { self.t("پوشه‌های فیلم (Movie)", "Movie folders") }
    pub fn series_folders(&self) -> &'static str { self.t("پوشه‌های سریال (Tv series)", "Series folders") }
    pub fn add_year(&self) -> &'static str { self.t("افزودن سال ساخت", "Add release year") }
    pub fn add_genres(&self) -> &'static str { self.t("افزودن ژانرها (نیازمند کلید متادیتا)", "Add genres (requires API key)") }
    pub fn add_rating(&self) -> &'static str { self.t("افزودن امتیاز (نیازمند کلید متادیتا)", "Add rating (requires API key)") }
    pub fn fill_missing_year(&self) -> &'static str { self.t("تکمیل خودکار سال ساخت از متادیتا", "Fill missing year from metadata") }
    pub fn max_genres(&self) -> &'static str { self.t("حداکثر تعداد ژانر در نام پوشه", "Max genres in folder name") }

    pub fn download_posters(&self) -> &'static str { self.t("ذخیره poster.jpg داخل هر پوشه مرتب‌شده", "Save poster.jpg inside each organized folder") }
    pub fn clear_cache(&self) -> &'static str { self.t("پاک‌سازی کش متادیتا", "Clear metadata cache") }
    pub fn clear_overrides(&self) -> &'static str { self.t("پاک‌سازی اصلاحات ذخیره شده", "Clear saved title overrides") }
    pub fn check_updates(&self) -> &'static str { self.t("بررسی نسخه جدید", "Check for updates") }
    pub fn download_update(&self) -> &'static str { self.t("دانلود بروزرسانی (با تایید SHA-256)", "Download update (SHA-256 verified)") }
}
